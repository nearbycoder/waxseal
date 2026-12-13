//! Notes from a transcript with a small local model, at any length.
//!
//! A short meeting is summarized in one pass. A long one is split into parts that fit the
//! model's context window; each part is reduced to compact notes (the *map* step), those notes
//! are combined — condensed again in groups if they still don't fit (*reduce*) — and a final
//! pass writes the notes in the template's shape. Memory use is bounded by the context window,
//! not by the meeting's length, so a three-hour deposition never runs the machine out of memory.
//!
//! Every model call is constrained by a JSON grammar (`gbnf`), and the engine is behind the
//! [`Llm`] trait so all of this is tested with a scripted fake.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::Utc;
use serde_json::Value;

use crate::gbnf::{self, Shape};
use crate::ipc::ChatMessage;
use crate::model::{ActionItem, Channel, Meeting, NoteSection, Notes, Speaker, Template};
use crate::transcript;

pub trait Llm {
    /// One chat completion constrained by `grammar`.
    fn complete(&mut self, messages: &[ChatMessage], grammar: Option<&str>, max_tokens: u32) -> Result<String, String>;
    /// The context window in tokens.
    fn n_ctx(&self) -> u32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Reading part `done + 1` of `total`.
    Reading,
    /// Condensing notes from many parts.
    Combining,
    /// Writing the final notes.
    Writing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum SummarizeError {
    #[error("There's no transcript to summarize yet.")]
    Empty,
    #[error("Writing notes was cancelled.")]
    Cancelled,
    #[error("The notes model failed: {0}")]
    Model(String),
    #[error("The notes model returned something unreadable.")]
    Unreadable,
}

const FINAL_MAX_TOKENS: u32 = 2048;
const MAP_MAX_TOKENS: u32 = 1024;
const SAFETY_TOKENS: u32 = 384;

#[inline]
fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF)
}

/// A conservative token estimate: CJK characters count one each, everything else ~3.2 chars.
pub fn estimate_tokens(text: &str) -> u32 {
    let mut cjk = 0u32;
    let mut other = 0u32;
    for c in text.chars() {
        if is_cjk(c) {
            cjk += 1;
        } else {
            other += 1;
        }
    }
    cjk + other.div_ceil(3) + 1
}

/// Truncates `text` in a single pass to fit within `max_tokens` estimated tokens on a UTF-8 boundary.
fn truncate_to_tokens(text: &mut String, max_tokens: u32) {
    let mut cjk = 0u32;
    let mut other = 0u32;
    for (idx, c) in text.char_indices() {
        let (nc, no) = if is_cjk(c) { (cjk + 1, other) } else { (cjk, other + 1) };
        if nc + no.div_ceil(3) + 1 > max_tokens {
            text.truncate(idx);
            return;
        }
        cjk = nc;
        other = no;
    }
}

/// Estimated tokens for `parts.join("\n")` without allocating the joined string.
fn joined_tokens(parts: &[String]) -> u32 {
    let mut cjk = 0u32;
    let mut other = parts.len().saturating_sub(1) as u32;
    for p in parts {
        for c in p.chars() {
            if is_cjk(c) {
                cjk += 1;
            } else {
                other += 1;
            }
        }
    }
    cjk + other.div_ceil(3) + 1
}

pub fn language_name(code: Option<&str>) -> Option<&'static str> {
    Some(match code? {
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "pt" => "Portuguese",
        "nl" => "Dutch",
        "sv" => "Swedish",
        "da" => "Danish",
        "no" | "nb" => "Norwegian",
        "fi" => "Finnish",
        "pl" => "Polish",
        "cs" => "Czech",
        "ru" => "Russian",
        "uk" => "Ukrainian",
        "tr" => "Turkish",
        "el" => "Greek",
        "he" => "Hebrew",
        "ar" => "Arabic",
        "hi" => "Hindi",
        "ja" => "Japanese",
        "ko" => "Korean",
        "zh" => "Chinese",
        "vi" => "Vietnamese",
        "id" => "Indonesian",
        "ro" => "Romanian",
        "hu" => "Hungarian",
        _ => return None,
    })
}

fn language_rule(meeting: &Meeting) -> String {
    match language_name(meeting.language.as_deref()) {
        Some(name) => format!("Write everything in {name}, the language of the transcript."),
        None => "Write everything in the same language as the transcript.".into(),
    }
}

fn action_item_shape() -> Shape {
    Shape::Obj(vec![("task".into(), Shape::Str), ("owner".into(), Shape::Str), ("due".into(), Shape::Str)])
}

/// The shape of a part's notes: facts per section plus the cross-cutting lists.
fn map_shape(t: &Template) -> Shape {
    let mut fields = vec![("summary".into(), Shape::Str)];
    fields.push(("points".into(), Shape::Obj(t.sections.iter().map(|s| (s.id.clone(), Shape::StrList { max: 12 })).collect())));
    if t.action_items {
        fields.push(("action_items".into(), Shape::List { item: Box::new(action_item_shape()), max: 15 }));
    }
    if t.decisions {
        fields.push(("decisions".into(), Shape::StrList { max: 12 }));
    }
    if t.follow_ups {
        fields.push(("follow_ups".into(), Shape::StrList { max: 12 }));
    }
    Shape::Obj(fields)
}

/// The shape of the final notes.
fn final_shape(t: &Template) -> Shape {
    // The short lists come before the long sections, so a section that runs long can't crowd
    // the action items out of the token budget.
    let mut fields = vec![("summary".into(), Shape::Str)];
    if t.action_items {
        fields.push(("action_items".into(), Shape::List { item: Box::new(action_item_shape()), max: 25 }));
    }
    if t.decisions {
        fields.push(("decisions".into(), Shape::StrList { max: 20 }));
    }
    if t.follow_ups {
        fields.push(("follow_ups".into(), Shape::StrList { max: 20 }));
    }
    fields.push(("sections".into(), Shape::Obj(t.sections.iter().map(|s| (s.id.clone(), Shape::Str)).collect())));
    Shape::Obj(fields)
}

fn section_list(t: &Template) -> String {
    t.sections.iter().map(|s| format!("- \"{}\" ({}): {}", s.id, s.title, s.instruction)).collect::<Vec<_>>().join("\n")
}

fn lists_rule(t: &Template) -> String {
    let mut parts = Vec::new();
    if t.action_items {
        parts.push("\"action_items\": tasks someone agreed or was asked to do — task, owner (a speaker label or name; \"\" if unclear) and due (as said, e.g. \"Friday\"; \"\" if none)");
    }
    if t.decisions {
        parts.push("\"decisions\": decisions actually made");
    }
    if t.follow_ups {
        parts.push("\"follow_ups\": open questions and things to revisit");
    }
    if parts.is_empty() { String::new() } else { format!("Also fill {}. Use an empty list when there are none.", parts.join("; ")) }
}

fn header(meeting: &Meeting, speakers: &PromptSpeakers) -> String {
    let mut out = String::with_capacity(96 + meeting.title.len());
    let _ = write!(
        out,
        "Meeting: {}\nDate: {}\nLength: {}\nSpeakers: ",
        meeting.title,
        meeting.created_at.format("%Y-%m-%d"),
        transcript::fmt_duration(meeting.duration_ms),
    );
    for (i, s) in speakers.0.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&s.label);
    }
    out
}

const GROUND_RULES: &str = "Use only what is in the source text. Never invent names, numbers, dates or facts. Refer to people by the names they use or by their speaker labels; \"Note-taker\" is the person taking these notes, \"Other party\" is whoever is on the other end of the call, and \"Participants\" is everyone heard through one room microphone. If something is unclear or inaudible, say so rather than guessing.";

/// What the model calls the default speakers. A small model treats the labels "Me" and "Them"
/// as names ("Them requested a review…"), so it sees role names instead, and action-item owners
/// are mapped back to the meeting's own labels afterwards.
fn role_name(channel: Channel) -> &'static str {
    match channel {
        Channel::Me => "Note-taker",
        Channel::Them => "Other party",
        Channel::Room => "Participants",
    }
}

fn channel_of_id(id: &str) -> Option<Channel> {
    match id {
        "me" => Some(Channel::Me),
        "them" => Some(Channel::Them),
        "room" => Some(Channel::Room),
        _ => None,
    }
}

/// Speaker labels as the model sees them (default labels replaced by role names) without
/// cloning the meeting's segments or notes.
struct PromptSpeakers(Vec<Speaker>);

impl PromptSpeakers {
    fn from_meeting(meeting: &Meeting) -> Self {
        let mut speakers: Vec<Speaker> = meeting
            .speakers
            .iter()
            .map(|s| {
                let label = if s.label.eq_ignore_ascii_case(s.channel.default_label()) { role_name(s.channel).into() } else { s.label.clone() };
                Speaker { id: s.id.clone(), label, channel: s.channel }
            })
            .collect();
        for id in ["me", "them", "room"] {
            if !speakers.iter().any(|s| s.id == id) && meeting.segments.iter().any(|x| x.speaker == id) {
                let channel = channel_of_id(id).expect("known id");
                speakers.push(Speaker { id: id.into(), label: role_name(channel).into(), channel });
            }
        }
        Self(speakers)
    }

    fn label<'a>(&'a self, id: &'a str) -> &'a str {
        self.0.iter().find(|s| s.id == id).map(|s| s.label.as_str()).unwrap_or(id)
    }
}

/// An owner the model gave by role name, as the meeting labels that speaker.
fn restore_owner(owner: String, meeting: &Meeting) -> String {
    let bare = owner.trim().trim_start_matches("the ").trim_start_matches("The ");
    for channel in [Channel::Me, Channel::Them, Channel::Room] {
        if bare.eq_ignore_ascii_case(role_name(channel)) {
            return meeting.speakers.iter().find(|s| s.channel == channel).map(|s| s.label.clone()).unwrap_or_else(|| channel.default_label().into());
        }
    }
    owner
}

/// Precomputed prompt fragments invariant across all map/reduce/final calls for a meeting.
struct PromptCtx {
    head: String,
    lang: String,
    sections: String,
    lists: String,
}

fn map_messages(ctx: &PromptCtx, t: &Template, part: usize, parts: usize, lines: &str) -> Vec<ChatMessage> {
    let system = format!(
        "You are a meticulous note-taker preparing {name} notes. Read part {p} of {n} of a meeting transcript and extract notes from this part only.\n{rules}\n{lang}\nReturn JSON. \"summary\": two or three sentences on what this part covered. \"points\": for each section key below, short factual bullet points (under 30 words each) from this part that belong in that section; an empty list if none.\n{sections}\n{lists}",
        name = t.name,
        p = part + 1,
        n = parts,
        rules = GROUND_RULES,
        lang = ctx.lang,
        sections = ctx.sections,
        lists = ctx.lists,
    );
    vec![ChatMessage::system(system), ChatMessage::user(format!("{}\n\nTranscript, part {} of {}:\n{}", ctx.head, part + 1, parts, lines))]
}

fn final_system(ctx: &PromptCtx, t: &Template, from_parts: bool) -> String {
    format!(
        "You are a meticulous note-taker writing {name} notes{for_whom}. {source}\nStyle: {style}\n{rules}\n{lang}\nReturn JSON. \"summary\": a 3–6 sentence overview. {lists}\n\"sections\": one entry per key below, each written as Markdown (short paragraphs, or lines starting with \"- \"). Keep each section brief: at most six points or about 100 words, fewer for a short meeting. Write \"Not discussed.\" when the meeting didn't cover it, rather than listing what wasn't said.\n{sections}",
        name = t.name,
        for_whom = if t.audience.is_empty() { String::new() } else { format!(" for {}", t.audience.to_lowercase()) },
        source = if from_parts {
            "You are given notes taken from each part of a long meeting, in order; combine them into one coherent set of notes without repeating yourself."
        } else {
            "You are given the meeting's transcript."
        },
        style = t.style,
        rules = GROUND_RULES,
        lang = ctx.lang,
        sections = ctx.sections,
        lists = ctx.lists,
    )
}

/// Notes for one part, kept as readable text for the next stage (fewer tokens than JSON).
fn render_part(label: &str, v: &Value, t: &Template) -> String {
    let mut out = String::with_capacity(512);
    let _ = writeln!(out, "{label}\nSummary: {}", v["summary"].as_str().unwrap_or("").trim());
    for s in &t.sections {
        if let Some(arr) = v["points"][&s.id].as_array() {
            let mut wrote_header = false;
            for item in arr.iter().filter_map(Value::as_str) {
                if !wrote_header {
                    let _ = writeln!(out, "[{}]", s.title);
                    wrote_header = true;
                }
                let _ = writeln!(out, "- {}", item.trim());
            }
        }
    }
    let list = |key: &str, title: &str, out: &mut String| {
        if let Some(arr) = v[key].as_array().filter(|a| !a.is_empty()) {
            let _ = writeln!(out, "[{title}]");
            for item in arr {
                if let Some(s) = item.as_str() {
                    let _ = writeln!(out, "- {}", s.trim());
                } else {
                    let task = item["task"].as_str().unwrap_or("").trim();
                    let owner = item["owner"].as_str().unwrap_or("").trim();
                    let due = item["due"].as_str().unwrap_or("").trim();
                    match (owner.is_empty(), due.is_empty()) {
                        (true, true) => {
                            let _ = writeln!(out, "- {task}");
                        }
                        (false, true) => {
                            let _ = writeln!(out, "- {task} ({owner})");
                        }
                        (true, false) => {
                            let _ = writeln!(out, "- {task} ({due})");
                        }
                        (false, false) => {
                            let _ = writeln!(out, "- {task} ({owner}; {due})");
                        }
                    }
                }
            }
        }
    };
    list("action_items", "Action items", &mut out);
    list("decisions", "Decisions", &mut out);
    list("follow_ups", "Follow-ups", &mut out);
    out
}

fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text.trim()).ok().or_else(|| serde_json::from_str::<Value>(&gbnf::repair_json(text)).ok()).filter(Value::is_object)
}

fn opt(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty() && !s.eq_ignore_ascii_case("none") && !s.eq_ignore_ascii_case("n/a")).then(|| s.to_owned())
}

/// Splits transcript lines into chunks of at most `budget` estimated tokens (a single huge
/// line is split by characters respecting CJK token weights).
pub fn chunk_lines(lines: &[String], budget: u32) -> Vec<String> {
    let budget = budget.max(2);
    let mut chunks = Vec::new();
    let mut cur = String::new();
    let mut cur_tokens = 0;
    for line in lines {
        let t = estimate_tokens(line) + 1;
        if t > budget {
            // Split an overlong line on UTF-8 boundaries while keeping every piece <= budget tokens.
            if !cur.is_empty() {
                chunks.push(std::mem::take(&mut cur));
                cur_tokens = 0;
            }
            let mut start = 0usize;
            let mut cjk = 0u32;
            let mut other = 0u32;
            for (idx, c) in line.char_indices() {
                let (nc, no) = if is_cjk(c) { (cjk + 1, other) } else { (cjk, other + 1) };
                if idx > start && nc + no.div_ceil(3) + 1 > budget {
                    chunks.push(line[start..idx].to_owned());
                    start = idx;
                    if is_cjk(c) {
                        cjk = 1;
                        other = 0;
                    } else {
                        cjk = 0;
                        other = 1;
                    }
                } else {
                    cjk = nc;
                    other = no;
                }
            }
            if start < line.len() {
                chunks.push(line[start..].to_owned());
            }
            continue;
        }
        if cur_tokens + t > budget && !cur.is_empty() {
            chunks.push(std::mem::take(&mut cur));
            cur_tokens = 0;
        }
        cur.push_str(line);
        cur.push('\n');
        cur_tokens += t;
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks
}

pub fn summarize(
    llm: &mut dyn Llm,
    meeting: &Meeting,
    template: &Template,
    model_name: &str,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<Notes, SummarizeError> {
    let speakers = PromptSpeakers::from_meeting(meeting);
    let lines = transcript::lines_with(meeting, |id| speakers.label(id));
    if lines.is_empty() {
        return Err(SummarizeError::Empty);
    }
    let check = || {
        if cancel.load(Ordering::Relaxed) { Err(SummarizeError::Cancelled) } else { Ok(()) }
    };
    let n_ctx = llm.n_ctx().max(2048);
    let ctx = PromptCtx { head: header(meeting, &speakers), lang: language_rule(meeting), sections: section_list(template), lists: lists_rule(template) };
    let final_sys_direct = final_system(&ctx, template, false);
    let final_fixed = estimate_tokens(&final_sys_direct) + estimate_tokens(&ctx.head) + FINAL_MAX_TOKENS + SAFETY_TOKENS;
    let whole_tokens = joined_tokens(&lines);
    let final_grammar = gbnf::grammar(&final_shape(template));

    // Short meeting: one pass.
    let (source, from_parts) = if final_fixed + whole_tokens <= n_ctx {
        let cap: usize = ctx.head.len() + 14 + lines.iter().map(|l| l.len() + 1).sum::<usize>();
        let mut src = String::with_capacity(cap);
        src.push_str(&ctx.head);
        src.push_str("\n\nTranscript:\n");
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                src.push('\n');
            }
            src.push_str(line);
        }
        (src, false)
    } else {
        // Map: notes per part.
        let probe = map_messages(&ctx, template, 0, 1, "");
        let map_fixed: u32 = probe.iter().map(|m| estimate_tokens(&m.content)).sum::<u32>() + MAP_MAX_TOKENS + SAFETY_TOKENS + 16;
        let budget = n_ctx.saturating_sub(map_fixed).max(512);
        let chunks = chunk_lines(&lines, budget);
        let map_grammar = gbnf::grammar(&map_shape(template));
        let mut parts: Vec<String> = Vec::with_capacity(chunks.len());
        for (i, chunk) in chunks.iter().enumerate() {
            check()?;
            progress(Progress { stage: Stage::Reading, done: i, total: chunks.len() });
            let msgs = map_messages(&ctx, template, i, chunks.len(), chunk);
            let out = llm.complete(&msgs, Some(&map_grammar), MAP_MAX_TOKENS).map_err(SummarizeError::Model)?;
            let v = parse_json(&out).ok_or(SummarizeError::Unreadable)?;
            let span = span_of(chunk);
            parts.push(render_part(&format!("Part {} of {}{}", i + 1, chunks.len(), span), &v, template));
        }
        progress(Progress { stage: Stage::Reading, done: chunks.len(), total: chunks.len() });

        // Reduce until the combined part notes fit the final pass.
        let room = n_ctx.saturating_sub(final_fixed).max(512);
        let mut round = 0;
        let reduce_sys = format!(
            "You are condensing notes taken from consecutive parts of a long meeting into one set of notes for those parts, keeping every fact, name, number, date, decision and action item, and removing repetition.\n{}\n{}\nReturn JSON in the same structure: \"summary\", \"points\" per section key, and the lists.\n{}\n{}",
            GROUND_RULES, ctx.lang, ctx.sections, ctx.lists
        );
        while joined_tokens(&parts) > room && parts.len() > 1 {
            check()?;
            round += 1;
            let groups = group_by_budget(&parts, room);
            let total = groups.len();
            let mut next = Vec::with_capacity(total);
            for (gi, range) in groups.into_iter().enumerate() {
                check()?;
                progress(Progress { stage: Stage::Combining, done: gi, total });
                let group = &parts[range];
                if group.len() == 1 {
                    next.push(group[0].clone());
                    continue;
                }
                let cap: usize = ctx.head.len() + 2 + group.iter().map(|g| g.len() + 1).sum::<usize>();
                let mut user = String::with_capacity(cap);
                user.push_str(&ctx.head);
                user.push_str("\n\n");
                for (j, part) in group.iter().enumerate() {
                    if j > 0 {
                        user.push('\n');
                    }
                    user.push_str(part);
                }
                let msgs = [ChatMessage::system(reduce_sys.clone()), ChatMessage::user(user)];
                let out = llm.complete(&msgs, Some(&map_grammar), MAP_MAX_TOKENS).map_err(SummarizeError::Model)?;
                let v = parse_json(&out).ok_or(SummarizeError::Unreadable)?;
                next.push(render_part(&format!("Parts (round {round}, group {})", gi + 1), &v, template));
            }
            if next.len() >= parts.len() {
                // Couldn't shrink further; truncate rather than overflow the context.
                break;
            }
            parts = next;
        }
        let mut joined = parts.join("\n");
        truncate_to_tokens(&mut joined, room);
        let mut src = String::with_capacity(ctx.head.len() + 40 + joined.len());
        src.push_str(&ctx.head);
        src.push_str("\n\nNotes from each part of the meeting:\n");
        src.push_str(&joined);
        (src, true)
    };

    check()?;
    progress(Progress { stage: Stage::Writing, done: 0, total: 1 });
    let final_sys = if from_parts { final_system(&ctx, template, true) } else { final_sys_direct };
    let msgs = vec![ChatMessage::system(final_sys), ChatMessage::user(source)];
    let out = llm.complete(&msgs, Some(&final_grammar), FINAL_MAX_TOKENS).map_err(SummarizeError::Model)?;
    let v = parse_json(&out).ok_or(SummarizeError::Unreadable)?;
    progress(Progress { stage: Stage::Writing, done: 1, total: 1 });
    let mut notes = notes_from_value(&v, template, model_name);
    for item in &mut notes.action_items {
        item.owner = item.owner.take().map(|o| restore_owner(o, meeting));
    }
    Ok(notes)
}

fn span_of(chunk: &str) -> String {
    let first = chunk.lines().next().and_then(|l| l.strip_prefix('[')).and_then(|l| l.split(']').next());
    let last = chunk.lines().last().and_then(|l| l.strip_prefix('[')).and_then(|l| l.split(']').next());
    match (first, last) {
        (Some(a), Some(b)) => format!(" ({a}–{b})"),
        _ => String::new(),
    }
}

fn group_by_budget(parts: &[String], budget: u32) -> Vec<std::ops::Range<usize>> {
    let mut groups: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0usize;
    let mut tokens = 0u32;
    for (i, p) in parts.iter().enumerate() {
        let t = estimate_tokens(p);
        if tokens + t > budget && i > start {
            groups.push(start..i);
            start = i;
            tokens = 0;
        }
        tokens += t;
    }
    if start < parts.len() {
        groups.push(start..parts.len());
    }
    groups
}

/// Builds `Notes` from the final JSON, tolerating missing or oddly-typed fields.
pub fn notes_from_value(v: &Value, t: &Template, model_name: &str) -> Notes {
    let strs = |key: &str| -> Vec<String> { v[key].as_array().map(|a| a.iter().filter_map(Value::as_str).filter_map(opt).collect()).unwrap_or_default() };
    let sections = t
        .sections
        .iter()
        .map(|s| {
            let body = match &v["sections"][&s.id] {
                Value::String(x) => x.trim().to_owned(),
                Value::Array(items) => items.iter().filter_map(Value::as_str).map(|x| format!("- {}", x.trim())).collect::<Vec<_>>().join("\n"),
                _ => String::new(),
            };
            NoteSection { id: s.id.clone(), title: s.title.clone(), body: if body.is_empty() { "Not discussed.".into() } else { body } }
        })
        .collect();
    let action_items = v["action_items"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|i| {
                    let task = opt(i["task"].as_str().or_else(|| i.as_str()).unwrap_or(""))?;
                    Some(ActionItem { task, owner: opt(i["owner"].as_str().unwrap_or("")), due: opt(i["due"].as_str().unwrap_or("")), done: false })
                })
                .collect()
        })
        .unwrap_or_default();
    Notes {
        template_id: t.id.clone(),
        generated_at: Utc::now(),
        model: Some(model_name.to_owned()),
        summary: v["summary"].as_str().unwrap_or("").trim().to_owned(),
        sections,
        action_items,
        decisions: strs("decisions"),
        follow_ups: strs("follow_ups"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MeetingSource, Segment};
    use crate::templates;

    /// A fake model: answers map/merge calls with part notes and the final call with notes
    /// naming every part it saw, recording each prompt's size.
    struct Fake {
        n_ctx: u32,
        calls: Vec<(usize, u32)>,
        grammars: usize,
    }

    impl Llm for Fake {
        fn complete(&mut self, messages: &[ChatMessage], grammar: Option<&str>, max_tokens: u32) -> Result<String, String> {
            let prompt: u32 = messages.iter().map(|m| estimate_tokens(&m.content)).sum();
            assert!(prompt + max_tokens <= self.n_ctx, "prompt {prompt} + {max_tokens} exceeds n_ctx {}", self.n_ctx);
            self.calls.push((messages.len(), prompt));
            if grammar.is_some() {
                self.grammars += 1;
            }
            let user = &messages[1].content;
            if messages[0].content.contains("\"sections\"") && !messages[0].content.contains("condensing") && !messages[0].content.contains("Read part") {
                let parts = user.matches("Part ").count();
                return Ok(format!(
                    r#"{{"summary":"Discussed the contract dispute ({parts} parts).","sections":{{"matter":"Client: Rivera.","facts":"- Signed 3 March (Rivera)","issues":"","advice":"Not discussed.","deadlines":"- Friday","open_questions":"None"}},"action_items":[{{"task":"Send engagement letter","owner":"Me","due":"Friday"}},{{"task":"","owner":"","due":""}}],"decisions":["Proceed"],"follow_ups":["n/a","Check invoices"]}}"#
                ));
            }
            // Map or merge: several long facts (so a reduce round is needed), cut off mid-way to
            // exercise repair.
            let fact = "Delivery of the first shipment was six weeks late according to the client, who documented every missed date in writing";
            let facts = (0..8).map(|i| format!("\"{fact} ({i})\"")).collect::<Vec<_>>().join(",");
            Ok(format!(r#"{{"summary":"A part.","points":{{"facts":[{facts}]}},"action_items":[],"decisions":["Proceed"],"follow_ups":["Check invoi"#))
        }
        fn n_ctx(&self) -> u32 {
            self.n_ctx
        }
    }

    fn meeting(minutes: u64) -> Meeting {
        let mut m = Meeting::new("Rivera intake", MeetingSource::Recorded { app: None, mic: true, system: true }, "legal_memo", Utc::now());
        m.language = Some("en".into());
        for i in 0..minutes * 4 {
            let speaker = if i % 2 == 0 { "me" } else { "them" };
            m.segments.push(Segment {
                id: i as u32,
                speaker: speaker.into(),
                start_ms: i * 15_000,
                end_ms: i * 15_000 + 14_000,
                text: "The contract was signed in March and delivery was six weeks late, which is the heart of the dispute we discussed at length today."
                    .into(),
                edited: false,
            });
        }
        m.duration_ms = minutes * 60_000;
        m
    }

    fn legal() -> Template {
        templates::builtin().into_iter().find(|t| t.id == "legal_memo").unwrap()
    }

    #[test]
    fn short_meeting_is_one_pass() {
        let mut llm = Fake { n_ctx: 8192, calls: vec![], grammars: 0 };
        let mut stages = Vec::new();
        let notes = summarize(&mut llm, &meeting(5), &legal(), "Fake 1B", &mut |p| stages.push(p.stage), &AtomicBool::new(false)).unwrap();
        assert_eq!(llm.calls.len(), 1);
        assert_eq!(llm.grammars, 1);
        assert_eq!(notes.sections.len(), legal().sections.len());
        assert_eq!(notes.sections.iter().find(|s| s.id == "issues").unwrap().body, "Not discussed.");
        assert_eq!(notes.action_items.len(), 1, "empty action items are dropped");
        assert_eq!(notes.action_items[0].owner.as_deref(), Some("Me"));
        assert_eq!(notes.follow_ups, vec!["Check invoices".to_string()], "n/a is dropped");
        assert_eq!(notes.model.as_deref(), Some("Fake 1B"));
        assert!(stages.contains(&Stage::Writing));
    }

    /// Records the prompt and names the other party as an action-item owner.
    struct Roles {
        prompt: String,
    }

    impl Llm for Roles {
        fn complete(&mut self, messages: &[ChatMessage], _grammar: Option<&str>, _max_tokens: u32) -> Result<String, String> {
            self.prompt = messages.iter().map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n");
            Ok(r#"{"summary":"The other party asked for a draft.","sections":{},"action_items":[{"task":"Send the draft","owner":"Other party","due":"Friday"},{"task":"Review it","owner":"the note-taker","due":""},{"task":"File it","owner":"Dana","due":""}],"decisions":[],"follow_ups":[]}"#.into())
        }
        fn n_ctx(&self) -> u32 {
            8192
        }
    }

    #[test]
    fn default_speakers_are_roles_to_the_model() {
        let mut m = meeting(2);
        m.speakers = vec![
            Speaker { id: "me".into(), label: "Me".into(), channel: Channel::Me },
            Speaker { id: "them".into(), label: "Them".into(), channel: Channel::Them },
        ];
        let mut llm = Roles { prompt: String::new() };
        let notes = summarize(&mut llm, &m, &legal(), "Fake", &mut |_| {}, &AtomicBool::new(false)).unwrap();
        assert!(llm.prompt.contains("] Other party: ") && llm.prompt.contains("] Note-taker: "), "{}", llm.prompt);
        assert!(!llm.prompt.contains("] Them: ") && !llm.prompt.contains("] Me: "));
        assert!(llm.prompt.contains("Speakers: Note-taker, Other party"));
        let owners: Vec<_> = notes.action_items.iter().map(|a| a.owner.clone().unwrap_or_default()).collect();
        assert_eq!(owners, ["Them", "Me", "Dana"], "owners come back as the meeting's labels");

        // A renamed speaker keeps its name, and owners map to it.
        m.speakers[1].label = "Ms. Rivera".into();
        let notes = summarize(&mut llm, &m, &legal(), "Fake", &mut |_| {}, &AtomicBool::new(false)).unwrap();
        assert!(llm.prompt.contains("] Ms. Rivera: "));
        assert_eq!(notes.action_items[0].owner.as_deref(), Some("Ms. Rivera"));
        // Segments without speaker records (imported audio) get role names too.
        m.speakers.clear();
        summarize(&mut llm, &m, &legal(), "Fake", &mut |_| {}, &AtomicBool::new(false)).unwrap();
        assert!(llm.prompt.contains("] Other party: "));
    }

    #[test]
    fn long_meeting_maps_then_reduces_within_context() {
        // Three hours on a small context window.
        let mut llm = Fake { n_ctx: 4096, calls: vec![], grammars: 0 };
        let mut stages = Vec::new();
        let notes = summarize(&mut llm, &meeting(180), &legal(), "Fake", &mut |p| stages.push(p.stage), &AtomicBool::new(false)).unwrap();
        assert!(llm.calls.len() > 10, "many map calls: {}", llm.calls.len());
        assert!(stages.contains(&Stage::Reading));
        assert!(stages.contains(&Stage::Combining), "a reduce round was needed");
        assert!(!notes.summary.is_empty());
        assert_eq!(llm.grammars, llm.calls.len(), "every call is grammar-constrained");
    }

    #[test]
    fn empty_and_cancelled() {
        let mut llm = Fake { n_ctx: 8192, calls: vec![], grammars: 0 };
        let mut m = meeting(1);
        m.segments.clear();
        assert_eq!(summarize(&mut llm, &m, &legal(), "x", &mut |_| {}, &AtomicBool::new(false)).unwrap_err(), SummarizeError::Empty);
        assert_eq!(summarize(&mut llm, &meeting(180), &legal(), "x", &mut |_| {}, &AtomicBool::new(true)).unwrap_err(), SummarizeError::Cancelled);
    }

    #[test]
    fn chunking_respects_budget() {
        let lines: Vec<String> = (0..100).map(|i| format!("[00:{i:02}] Me: {}", "word ".repeat(30))).collect();
        let chunks = chunk_lines(&lines, 300);
        assert!(chunks.len() > 5);
        assert!(chunks.iter().all(|c| estimate_tokens(c) <= 320));
        let huge = vec!["x".repeat(10_000)];
        assert!(chunk_lines(&huge, 300).len() > 5);
        let huge_cjk = vec!["会議の議事録".repeat(300)];
        let cjk_chunks = chunk_lines(&huge_cjk, 300);
        assert!(cjk_chunks.len() >= 6);
        assert!(cjk_chunks.iter().all(|c| estimate_tokens(c) <= 300));
        assert_eq!(estimate_tokens("会議の議事録"), 7);
    }
}
