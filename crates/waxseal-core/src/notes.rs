//! Rendering a meeting as Markdown — the canonical form for display, editing, the clipboard and
//! every export format.

use std::fmt::Write as _;

use crate::export::DocMeta;
use crate::model::{Meeting, Notes};
use crate::transcript::{self, fmt_duration, write_ts};

/// What to include in an export or copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Include {
    pub notes: bool,
    pub transcript: bool,
}

impl Default for Include {
    fn default() -> Self {
        Self { notes: true, transcript: false }
    }
}

/// The notes alone (no title), as Markdown: summary, template sections, then the lists.
pub fn notes_markdown(notes: &Notes) -> String {
    let (mut out, tail) = notes_markdown_split(notes);
    write_action_items_markdown(&mut out, notes);
    out.push_str(&tail);
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

/// The notes split around the action items, for a view that shows those as a checklist: the
/// summary, sections and decisions before them, and the follow-ups after.
pub fn notes_markdown_split(notes: &Notes) -> (String, String) {
    let mut out = String::with_capacity(256 + notes.summary.len());
    if !notes.summary.trim().is_empty() {
        out.push_str("## Summary\n\n");
        out.push_str(notes.summary.trim());
        out.push_str("\n\n");
    }
    for s in &notes.sections {
        let _ = write!(out, "## {}\n\n{}\n\n", s.title, s.body.trim());
    }
    if !notes.decisions.is_empty() {
        out.push_str("## Decisions\n\n");
        for d in &notes.decisions {
            let _ = writeln!(out, "- {}", d.trim());
        }
        out.push('\n');
    }
    let mut tail = String::new();
    if !notes.follow_ups.is_empty() {
        tail.push_str("## Follow-ups\n\n");
        for f in &notes.follow_ups {
            let _ = writeln!(tail, "- {}", f.trim());
        }
        tail.push('\n');
    }
    (out, tail)
}

fn write_action_item_line(out: &mut String, a: &crate::model::ActionItem) {
    out.push_str(a.task.trim());
    match (&a.owner, &a.due) {
        (Some(o), Some(d)) => {
            let _ = write!(out, " — {o} ({d})");
        }
        (Some(o), None) => {
            let _ = write!(out, " — {o}");
        }
        (None, Some(d)) => {
            let _ = write!(out, " ({d})");
        }
        (None, None) => {}
    }
}

/// One action item as a line of text: the task, then its owner and due date.
pub fn action_item_line(a: &crate::model::ActionItem) -> String {
    let mut line = String::with_capacity(a.task.len() + 24);
    write_action_item_line(&mut line, a);
    line
}

fn write_action_items_markdown(out: &mut String, notes: &Notes) {
    if notes.action_items.is_empty() {
        return;
    }
    out.push_str("## Action items\n\n");
    for a in &notes.action_items {
        out.push_str(if a.done { "- [x] " } else { "- [ ] " });
        write_action_item_line(out, a);
        out.push('\n');
    }
    out.push('\n');
}

/// The notes the user sees: their edited Markdown if they edited, else the generated notes.
pub fn current_notes_markdown(m: &Meeting) -> Option<String> {
    m.notes_markdown.clone().or_else(|| m.notes.as_ref().map(notes_markdown))
}

pub fn transcript_markdown(m: &Meeting) -> String {
    let mut out = String::with_capacity(64 + m.segments.len() * 48);
    out.push_str("## Transcript\n\n");
    for b in transcript::blocks(m) {
        out.push_str("**[");
        write_ts(&mut out, b.start_ms);
        let _ = write!(out, "] {}:** ", m.speaker_label(&b.speaker));
        let mut first_char = true;
        for (k, &i) in b.segments.iter().enumerate() {
            let part = m.segments[i].text.trim();
            if part.is_empty() {
                continue;
            }
            if k > 0 && !first_char {
                out.push(' ');
            }
            write_escaped_inline(&mut out, part, first_char);
            first_char = false;
        }
        out.push_str("\n\n");
    }
    out
}

/// Keeps transcript text from turning into Markdown structure, writing directly into `out`.
fn write_escaped_inline(out: &mut String, text: &str, at_start: bool) {
    let bytes = text.as_bytes();
    let needs_escape =
        |idx: usize, b: u8| matches!(b, b'*' | b'_' | b'`' | b'[' | b']' | b'<' | b'>' | b'#' | b'|') || (at_start && idx == 0 && matches!(b, b'-' | b'+'));
    let mut last = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if needs_escape(i, b) {
            out.push_str(&text[last..i]);
            out.push('\\');
            out.push(b as char);
            last = i + 1;
        }
    }
    out.push_str(&text[last..]);
}

pub fn subtitle(m: &Meeting) -> String {
    let local = m.created_at.with_timezone(&chrono::Local);
    let mut out = String::with_capacity(64);
    let _ = write!(out, "{} · {} · ", local.format("%a %-d %b %Y, %H:%M"), fmt_duration(m.duration_ms));
    for (i, s) in m.speakers.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&s.label);
    }
    out
}

pub fn doc_meta(m: &Meeting, header_note: &str) -> DocMeta {
    DocMeta { title: m.title.clone(), subtitle: subtitle(m), header_note: header_note.to_owned(), footer: "Exported from Waxseal".into() }
}

/// The full document body (without the title, which `DocMeta` carries).
pub fn document_markdown(m: &Meeting, include: Include) -> String {
    let mut out = String::new();
    if include.notes {
        match current_notes_markdown(m) {
            Some(n) => out.push_str(&n),
            None => out.push_str("_No notes yet._\n"),
        }
    }
    if include.transcript && !m.segments.is_empty() {
        if !out.is_empty() {
            out.push_str("\n---\n\n");
        }
        out.push_str(&transcript_markdown(m));
    }
    out
}

/// A Markdown file that stands alone: title, details line, then the document.
pub fn standalone_markdown(m: &Meeting, include: Include, header_note: &str) -> String {
    let mut out = String::with_capacity(256);
    let _ = write!(out, "# {}\n\n_{}_\n\n", m.title.trim(), subtitle(m));
    if !header_note.is_empty() {
        let _ = write!(out, "> {header_note}\n\n");
    }
    out.push_str(&document_markdown(m, include));
    out
}

/// A file name for exports: the title with unsafe characters removed, plus the date.
pub fn file_stem(m: &Meeting) -> String {
    let mut out = String::with_capacity(72);
    let _ = write!(out, "{} ", m.created_at.with_timezone(&chrono::Local).format("%Y-%m-%d"));
    let prefix_len = out.len();
    let mut chars_written = 0usize;
    let mut pending_space = false;
    for c in m.title.chars() {
        if c.is_alphanumeric() || c == '-' {
            if pending_space && chars_written > 0 {
                if chars_written + 1 >= 60 {
                    break;
                }
                out.push(' ');
                chars_written += 1;
            }
            if chars_written >= 60 {
                break;
            }
            out.push(c);
            chars_written += 1;
            pending_space = false;
        } else {
            pending_space = true;
        }
    }
    if out.len() == prefix_len {
        out.push_str("Meeting");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ActionItem, MeetingSource, NoteSection, Segment};
    use chrono::Utc;

    fn meeting() -> Meeting {
        let mut m = Meeting::new("Q4 review: Acme/Globex", MeetingSource::Recorded { app: None, mic: true, system: true }, "general", Utc::now());
        m.segments.push(Segment { id: 0, speaker: "me".into(), start_ms: 0, end_ms: 2000, text: "Let's start with *numbers*.".into(), edited: false });
        m.segments.push(Segment { id: 1, speaker: "them".into(), start_ms: 3000, end_ms: 5000, text: "- Revenue is up.".into(), edited: false });
        m.duration_ms = 5000;
        m.notes = Some(Notes {
            template_id: "general".into(),
            generated_at: Utc::now(),
            model: None,
            summary: "Revenue is up.".into(),
            sections: vec![NoteSection { id: "discussion".into(), title: "Discussion".into(), body: "- Q4 numbers".into() }],
            action_items: vec![ActionItem { task: "Send deck".into(), owner: Some("Me".into()), due: Some("Friday".into()), done: false }],
            decisions: vec!["Ship it".into()],
            follow_ups: vec![],
        });
        m
    }

    #[test]
    fn renders_notes_and_transcript() {
        let m = meeting();
        let md = document_markdown(&m, Include { notes: true, transcript: true });
        assert!(md.contains("## Summary\n\nRevenue is up."));
        assert!(md.contains("- [ ] Send deck — Me (Friday)"));
        assert!(md.contains("## Decisions\n\n- Ship it"));
        assert!(md.contains("**[00:00] Me:** Let's start with \\*numbers\\*."));
        assert!(md.contains("**[00:03] Them:** \\- Revenue is up."));
        assert!(!md.contains("## Follow-ups"));
    }

    #[test]
    fn edited_notes_win() {
        let mut m = meeting();
        m.notes_markdown = Some("My own notes.\n".into());
        assert_eq!(document_markdown(&m, Include::default()), "My own notes.\n");
    }

    #[test]
    fn file_stems_are_safe() {
        let m = meeting();
        let stem = file_stem(&m);
        assert!(stem.ends_with("Q4 review Acme Globex"), "{stem}");
        assert!(!stem.contains('/') && !stem.contains(':'));
    }
}
