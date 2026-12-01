//! Rendering a meeting as Markdown — the canonical form for display, editing, the clipboard and
//! every export format.

use crate::export::DocMeta;
use crate::model::{Meeting, Notes};
use crate::transcript::{self, fmt_duration, fmt_ts};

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
    let (head, tail) = notes_markdown_split(notes);
    let out = format!("{head}{}{tail}", action_items_markdown(notes));
    out.trim_end().to_owned() + "\n"
}

/// The notes split around the action items, for a view that shows those as a checklist: the
/// summary, sections and decisions before them, and the follow-ups after.
pub fn notes_markdown_split(notes: &Notes) -> (String, String) {
    let mut out = String::new();
    if !notes.summary.trim().is_empty() {
        out.push_str("## Summary\n\n");
        out.push_str(notes.summary.trim());
        out.push_str("\n\n");
    }
    for s in &notes.sections {
        out.push_str(&format!("## {}\n\n{}\n\n", s.title, s.body.trim()));
    }
    if !notes.decisions.is_empty() {
        out.push_str("## Decisions\n\n");
        for d in &notes.decisions {
            out.push_str(&format!("- {}\n", d.trim()));
        }
        out.push('\n');
    }
    let mut tail = String::new();
    if !notes.follow_ups.is_empty() {
        tail.push_str("## Follow-ups\n\n");
        for f in &notes.follow_ups {
            tail.push_str(&format!("- {}\n", f.trim()));
        }
        tail.push('\n');
    }
    (out, tail)
}

/// One action item as a line of text: the task, then its owner and due date.
pub fn action_item_line(a: &crate::model::ActionItem) -> String {
    let mut line = a.task.trim().to_owned();
    match (&a.owner, &a.due) {
        (Some(o), Some(d)) => line.push_str(&format!(" — {o} ({d})")),
        (Some(o), None) => line.push_str(&format!(" — {o}")),
        (None, Some(d)) => line.push_str(&format!(" ({d})")),
        (None, None) => {}
    }
    line
}

fn action_items_markdown(notes: &Notes) -> String {
    if notes.action_items.is_empty() {
        return String::new();
    }
    let mut out = String::from("## Action items\n\n");
    for a in &notes.action_items {
        out.push_str(&format!("- [{}] {}\n", if a.done { "x" } else { " " }, action_item_line(a)));
    }
    out.push('\n');
    out
}

/// The notes the user sees: their edited Markdown if they edited, else the generated notes.
pub fn current_notes_markdown(m: &Meeting) -> Option<String> {
    m.notes_markdown.clone().or_else(|| m.notes.as_ref().map(notes_markdown))
}

pub fn transcript_markdown(m: &Meeting) -> String {
    let mut out = String::from("## Transcript\n\n");
    for b in transcript::blocks(m) {
        let text = b.segments.iter().map(|&i| m.segments[i].text.trim()).collect::<Vec<_>>().join(" ");
        out.push_str(&format!("**[{}] {}:** {}\n\n", fmt_ts(b.start_ms), m.speaker_label(&b.speaker), escape_inline(&text)));
    }
    out
}

/// Keeps transcript text from turning into Markdown structure.
fn escape_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.chars().enumerate() {
        if matches!(c, '*' | '_' | '`' | '[' | ']' | '<' | '>' | '#' | '|') || (i == 0 && matches!(c, '-' | '+')) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub fn subtitle(m: &Meeting) -> String {
    let local = m.created_at.with_timezone(&chrono::Local);
    let who = m.speakers.iter().map(|s| s.label.as_str()).collect::<Vec<_>>().join(", ");
    format!("{} · {} · {}", local.format("%a %-d %b %Y, %H:%M"), fmt_duration(m.duration_ms), who)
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
    let mut out = format!("# {}\n\n_{}_\n\n", m.title.trim(), subtitle(m));
    if !header_note.is_empty() {
        out.push_str(&format!("> {header_note}\n\n"));
    }
    out.push_str(&document_markdown(m, include));
    out
}

/// A file name for exports: the title with unsafe characters removed, plus the date.
pub fn file_stem(m: &Meeting) -> String {
    let title: String = m.title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if title.is_empty() { "Meeting".to_owned() } else { title.chars().take(60).collect() };
    format!("{} {}", m.created_at.with_timezone(&chrono::Local).format("%Y-%m-%d"), title)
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
