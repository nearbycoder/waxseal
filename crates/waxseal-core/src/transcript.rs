//! Turning raw speech-to-text output into a clean, two-sided transcript.
//!
//! - Whisper's markers (`[BLANK_AUDIO]`, `(music)`) and its well-known hallucinations on
//!   near-silence ("Thanks for watching!") are dropped.
//! - **Echo removal:** without headphones, the microphone also hears the other side through the
//!   speakers, so the same words arrive on both channels. When a "Me" segment overlaps a "Them"
//!   segment in time and mostly shares its words, the "Me" copy is dropped (system audio is the
//!   clean source).

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::model::{Channel, Meeting, Segment};

/// `mm:ss`, or `h:mm:ss` past an hour.
pub fn fmt_ts(ms: u64) -> String {
    let mut out = String::with_capacity(8);
    write_ts(&mut out, ms);
    out
}

/// Appends `mm:ss`, or `h:mm:ss` past an hour, directly into `out`.
pub fn write_ts(out: &mut String, ms: u64) {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        let _ = write!(out, "{h}:{m:02}:{s:02}");
    } else {
        let _ = write!(out, "{m:02}:{s:02}");
    }
}

/// "47 min", "1 h 05 min", "35 s".
pub fn fmt_duration(ms: u64) -> String {
    let s = ms / 1000;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", (s + 30) / 60)
    } else {
        format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
    }
}

const MARKERS: &[&str] = &[
    "[blank_audio]",
    "[silence]",
    "[music]",
    "(music)",
    "[applause]",
    "(applause)",
    "[laughter]",
    "(laughs)",
    "[noise]",
    "(noise)",
    "[inaudible]",
    "♪",
    "*music*",
    "[ music ]",
    "(silence)",
];

const HALLUCINATIONS: &[&str] = &[
    "thank you.",
    "thank you",
    "thanks for watching!",
    "thanks for watching.",
    "thank you for watching.",
    "thank you for watching!",
    "please subscribe.",
    "subtitles by the amara.org community",
    "you",
    "bye.",
    "bye!",
    "okay.",
    "so",
    "the end.",
    "...",
];

/// Case-insensitive byte search for an ASCII-lowercase needle inside UTF-8 `haystack`.
/// Because every byte of an ASCII needle is `< 0x80` and UTF-8 multi-byte sequences only use
/// bytes `>= 0x80`, any match is guaranteed to fall on valid UTF-8 character boundaries.
fn find_ascii_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    let first = n[0];
    let mut i = 0;
    let limit = h.len() - n.len();
    while i <= limit {
        if h[i].to_ascii_lowercase() == first && h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Cleans one recognised segment; `None` when nothing worth keeping is left.
pub fn clean_text(text: &str, no_speech: f32) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stripped: std::borrow::Cow<'_, str> = if trimmed.bytes().any(|b| matches!(b, b'[' | b'(' | b'*')) || trimmed.contains('♪') {
        let mut t = trimmed.to_owned();
        for &m in MARKERS {
            if m.is_ascii() {
                while let Some(pos) = find_ascii_ci(&t, m) {
                    t.replace_range(pos..pos + m.len(), " ");
                }
            } else {
                while let Some(pos) = t.find(m) {
                    t.replace_range(pos..pos + m.len(), " ");
                }
            }
        }
        std::borrow::Cow::Owned(t)
    } else {
        std::borrow::Cow::Borrowed(trimmed)
    };

    // Single-pass whitespace normalization and leading/trailing dash/space trim.
    let mut norm = String::with_capacity(stripped.len());
    let mut has_alnum = false;
    for word in stripped.split_whitespace() {
        if !norm.is_empty() {
            norm.push(' ');
        }
        norm.push_str(word);
        if !has_alnum && word.chars().any(char::is_alphanumeric) {
            has_alnum = true;
        }
    }
    if !has_alnum {
        return None;
    }
    let trimmed_norm = norm.trim_matches(|c: char| c == '-' || c.is_whitespace());
    if trimmed_norm.is_empty() || !trimmed_norm.chars().any(char::is_alphanumeric) {
        return None;
    }
    if no_speech > 0.6 && HALLUCINATIONS.iter().any(|h| trimmed_norm.eq_ignore_ascii_case(h)) {
        return None;
    }
    if trimmed_norm.len() == norm.len() { Some(collapse_repeats(norm)) } else { Some(collapse_repeats(trimmed_norm.to_owned())) }
}

/// Whisper sometimes loops: "I think so. I think so. I think so. I think so." Keep two.
fn collapse_repeats(t: String) -> String {
    if t.bytes().filter(|&b| matches!(b, b'.' | b'?' | b'!')).count() < 3 {
        return t;
    }
    let sentences: Vec<&str> = t.split_inclusive(['.', '?', '!']).collect();
    if sentences.len() < 4 {
        return t;
    }
    let mut out = String::with_capacity(t.len());
    let mut prev_trimmed: Option<&str> = None;
    let mut run = 0;
    for s in sentences {
        let cur = s.trim();
        if prev_trimmed == Some(cur) {
            run += 1;
            if run >= 2 {
                continue;
            }
        } else {
            run = 0;
            prev_trimmed = Some(cur);
        }
        out.push_str(s);
    }
    let trimmed = out.trim();
    if trimmed.len() == out.len() { out } else { trimmed.to_owned() }
}

enum WordSet<'a> {
    AsciiSmall(Vec<&'a str>),
    Unicode(HashSet<String>),
}

impl<'a> WordSet<'a> {
    fn from_text(text: &'a str) -> Self {
        if text.is_ascii() {
            let words: Vec<&'a str> = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
            if words.len() <= 32 {
                return Self::AsciiSmall(words);
            }
            let set = words.into_iter().map(str::to_ascii_lowercase).collect();
            return Self::Unicode(set);
        }
        let set = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        Self::Unicode(set)
    }

    fn overlap_of(&self, a: &str) -> f32 {
        match self {
            Self::AsciiSmall(wb) => {
                if wb.is_empty() {
                    return 0.0;
                }
                let mut total = 0usize;
                let mut matched = 0usize;
                for w in a.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
                    total += 1;
                    if w.is_ascii() && wb.iter().any(|b| b.eq_ignore_ascii_case(w)) {
                        matched += 1;
                    }
                }
                if total == 0 { 0.0 } else { matched as f32 / total as f32 }
            }
            Self::Unicode(wb) => {
                if wb.is_empty() {
                    return 0.0;
                }
                let mut total = 0usize;
                let mut matched = 0usize;
                let mut buf = String::new();
                for w in a.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
                    total += 1;
                    buf.clear();
                    if w.is_ascii() {
                        buf.push_str(w);
                        buf.make_ascii_lowercase();
                    } else {
                        for c in w.chars() {
                            for lc in c.to_lowercase() {
                                buf.push(lc);
                            }
                        }
                    }
                    if wb.contains(&buf) {
                        matched += 1;
                    }
                }
                if total == 0 { 0.0 } else { matched as f32 / total as f32 }
            }
        }
    }
}

/// Share of `a`'s words that also appear in `b` (0..1).
pub fn overlap(a: &str, b: &str) -> f32 {
    WordSet::from_text(b).overlap_of(a)
}

fn overlaps_in_time(a: &Segment, b: &Segment, slack_ms: u64) -> bool {
    a.start_ms <= b.end_ms.saturating_add(slack_ms) && b.start_ms <= a.end_ms.saturating_add(slack_ms)
}

const ECHO_SIMILARITY: f32 = 0.6;
const ECHO_SLACK_MS: u64 = 1500;

fn speaker_channel(speakers: &[crate::model::Speaker], id: &str) -> Option<Channel> {
    speakers.iter().find(|s| s.id == id).map(|s| s.channel)
}

/// Adds a segment, keeping time order and removing echoed copies. Returns false when the
/// segment itself was dropped as an echo.
pub fn insert_segment(meeting: &mut Meeting, mut seg: Segment) -> bool {
    let ch = speaker_channel(&meeting.speakers, &seg.speaker);
    let max_start = seg.end_ms.saturating_add(ECHO_SLACK_MS);
    if ch == Some(Channel::Me) {
        let hi = meeting.segments.partition_point(|o| o.start_ms <= max_start);
        // Scan backwards from the newest candidate — echoes nearly always sit right at the tail.
        let echoed = meeting.segments[..hi].iter().rev().any(|o| {
            overlaps_in_time(&seg, o, ECHO_SLACK_MS)
                && speaker_channel(&meeting.speakers, &o.speaker) == Some(Channel::Them)
                && overlap(&seg.text, &o.text) >= ECHO_SIMILARITY
        });
        if echoed {
            return false;
        }
    } else if ch == Some(Channel::Them) {
        let speakers = &meeting.speakers;
        let them_words = WordSet::from_text(&seg.text);
        meeting.segments.retain(|o| {
            if o.edited || o.start_ms > max_start || !overlaps_in_time(o, &seg, ECHO_SLACK_MS) {
                return true;
            }
            let me = speaker_channel(speakers, &o.speaker) == Some(Channel::Me);
            !(me && them_words.overlap_of(&o.text) >= ECHO_SIMILARITY)
        });
    }
    let seg_end = seg.end_ms;
    seg.id = meeting.next_segment_id();
    let pos = meeting.segments.partition_point(|s| s.start_ms <= seg.start_ms);
    meeting.segments.insert(pos, seg);
    meeting.duration_ms = meeting.duration_ms.max(seg_end);
    true
}

/// A run of consecutive segments by the same speaker, for display.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub speaker: String,
    pub start_ms: u64,
    pub end_ms: u64,
    /// Indices into `meeting.segments`.
    pub segments: Vec<usize>,
}

/// Groups segments into speaker blocks, starting a new block after a 20 s pause.
pub fn blocks(meeting: &Meeting) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for (i, s) in meeting.segments.iter().enumerate() {
        match out.last_mut() {
            Some(b) if b.speaker == s.speaker && s.start_ms <= b.end_ms + 20_000 => {
                b.end_ms = b.end_ms.max(s.end_ms);
                b.segments.push(i);
            }
            _ => out.push(Block { speaker: s.speaker.clone(), start_ms: s.start_ms, end_ms: s.end_ms, segments: vec![i] }),
        }
    }
    out
}

/// `[mm:ss] Speaker: text` lines, one per block, for prompts and plain exports.
pub fn lines(meeting: &Meeting) -> Vec<String> {
    lines_with(meeting, |id| meeting.speaker_label(id))
}

/// Like [`lines`], with a custom speaker label resolver (avoids cloning `Meeting` when
/// substituting role names for LLM prompts).
pub(crate) fn lines_with<'a>(meeting: &'a Meeting, mut label: impl FnMut(&'a str) -> &'a str) -> Vec<String> {
    let mut out = Vec::new();
    let segs = &meeting.segments;
    let mut i = 0;
    while i < segs.len() {
        let first = &segs[i];
        let speaker = first.speaker.as_str();
        let mut end_ms = first.end_ms;
        let mut text_len = first.text.len();
        let mut j = i + 1;
        while j < segs.len() && segs[j].speaker == speaker && segs[j].start_ms <= end_ms.saturating_add(20_000) {
            end_ms = end_ms.max(segs[j].end_ms);
            text_len += 1 + segs[j].text.len();
            j += 1;
        }
        let who = label(speaker);
        let mut line = String::with_capacity(14 + who.len() + text_len);
        line.push('[');
        write_ts(&mut line, first.start_ms);
        line.push_str("] ");
        line.push_str(who);
        line.push_str(": ");
        for (k, seg) in segs[i..j].iter().enumerate() {
            if k > 0 {
                line.push(' ');
            }
            line.push_str(&seg.text);
        }
        out.push(line);
        i = j;
    }
    out
}

/// The last ~`chars` characters a channel said, as context for the next transcription chunk.
pub fn tail_for(meeting: &Meeting, speaker: &str, chars: usize) -> String {
    if chars == 0 {
        return String::new();
    }
    let mut parts: Vec<&str> = Vec::new();
    let mut total = 0usize;
    for s in meeting.segments.iter().rev().filter(|s| s.speaker == speaker) {
        let t = s.text.trim();
        if t.is_empty() {
            continue;
        }
        parts.push(t);
        total += t.len() + usize::from(parts.len() > 1);
        if total >= chars {
            break;
        }
    }
    if parts.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(total);
    for (i, p) in parts.into_iter().rev().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(p);
    }
    if out.len() > chars {
        let mut start = out.len() - chars;
        while !out.is_char_boundary(start) {
            start += 1;
        }
        out.drain(..start);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MeetingSource;
    use chrono::Utc;

    fn call() -> Meeting {
        Meeting::new("Call", MeetingSource::Recorded { app: None, mic: true, system: true }, "general", Utc::now())
    }

    fn seg(speaker: &str, start: u64, end: u64, text: &str) -> Segment {
        Segment { id: 0, speaker: speaker.into(), start_ms: start, end_ms: end, text: text.into(), edited: false }
    }

    #[test]
    fn timestamps_and_durations() {
        assert_eq!(fmt_ts(65_000), "01:05");
        assert_eq!(fmt_ts(3_725_000), "1:02:05");
        assert_eq!(fmt_duration(35_000), "35 s");
        assert_eq!(fmt_duration(47 * 60_000), "47 min");
        assert_eq!(fmt_duration(65 * 60_000), "1 h 05 min");
    }

    #[test]
    fn cleans_markers_and_hallucinations() {
        assert_eq!(clean_text(" [BLANK_AUDIO] ", 0.1), None);
        assert_eq!(clean_text("Thanks for watching!", 0.9), None);
        assert_eq!(clean_text("Thanks for watching!", 0.1).as_deref(), Some("Thanks for watching!"));
        assert_eq!(clean_text("(music) Let's begin.", 0.0).as_deref(), Some("Let's begin."));
        assert_eq!(clean_text("- ", 0.0), None);
        assert_eq!(clean_text("Yes. Yes. Yes. Yes. Yes. Okay.", 0.0).as_deref(), Some("Yes. Yes. Okay."));
    }

    #[test]
    fn drops_mic_echo_of_system_audio() {
        let mut m = call();
        assert!(insert_segment(&mut m, seg("them", 1000, 4000, "We can deliver the revised draft by Friday.")));
        // The mic heard the same thing through the speakers.
        assert!(!insert_segment(&mut m, seg("me", 1200, 4100, "we can deliver the revised draft by friday")));
        // The user's own words are kept.
        assert!(insert_segment(&mut m, seg("me", 4500, 6000, "Great, Friday works for us.")));
        assert_eq!(m.segments.len(), 2);

        // Echo arriving first is removed when the clean copy lands.
        let mut m = call();
        assert!(insert_segment(&mut m, seg("me", 1200, 4100, "The deposition moved to March ninth.")));
        assert!(insert_segment(&mut m, seg("them", 1000, 4000, "The deposition moved to March ninth.")));
        assert_eq!(m.segments.len(), 1);
        assert_eq!(m.segments[0].speaker, "them");
    }

    #[test]
    fn keeps_order_and_groups_blocks() {
        let mut m = call();
        insert_segment(&mut m, seg("me", 5000, 6000, "Second."));
        insert_segment(&mut m, seg("me", 1000, 2000, "First."));
        insert_segment(&mut m, seg("them", 7000, 8000, "Third."));
        let texts: Vec<_> = m.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["First.", "Second.", "Third."]);
        assert_eq!(blocks(&m).len(), 2);
        assert_eq!(lines(&m)[0], "[00:01] Me: First. Second.");
        assert_eq!(m.duration_ms, 8000);
        assert_eq!(tail_for(&m, "me", 100), "First. Second.");
    }
}
