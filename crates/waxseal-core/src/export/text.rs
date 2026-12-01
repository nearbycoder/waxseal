//! Plain text: markup removed, structure kept with simple conventions ("- " bullets, "1. "
//! numbers, "[ ] " / "[x] " tasks, "> " quotes, four-space code, " | " table cells).

use super::markdown::{Block, Inline, ListItem};

pub(crate) fn render(blocks: &[Block]) -> String {
    blocks_lines(blocks, "\n").join("\n")
}

/// Lines of a sequence of blocks; `gap` separates blocks ("\n" = blank line between them).
fn blocks_lines(blocks: &[Block], gap: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for block in blocks {
        let lines = block_lines(block);
        if lines.is_empty() {
            continue;
        }
        if !out.is_empty() && !gap.is_empty() {
            out.push(String::new());
        }
        out.extend(lines);
    }
    out
}

fn block_lines(block: &Block) -> Vec<String> {
    match block {
        Block::Heading(_, inlines) | Block::Paragraph(inlines) => inline_text(inlines).split('\n').map(str::to_owned).collect(),
        Block::List { start, items } => list_lines(*start, items),
        Block::Quote(blocks) => blocks_lines(blocks, "\n").into_iter().map(|l| if l.is_empty() { ">".to_owned() } else { format!("> {l}") }).collect(),
        Block::Code(code) => code.split('\n').map(|l| if l.is_empty() { String::new() } else { format!("    {l}") }).collect(),
        Block::Rule => vec!["---".to_owned()],
        Block::Table(table) => {
            let row = |cells: &[Vec<Inline>]| -> String {
                cells.iter().map(|c| inline_text(c).replace('\n', " ")).collect::<Vec<_>>().join(" | ").trim_end().to_owned()
            };
            let mut lines = Vec::new();
            if !table.header.is_empty() {
                lines.push(row(&table.header));
            }
            lines.extend(table.rows.iter().map(|r| row(r)));
            lines.retain(|l| !l.trim().is_empty());
            lines
        }
    }
}

fn list_lines(start: Option<u64>, items: &[ListItem]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let marker = match (item.task, start) {
            (Some(true), _) => "[x] ".to_owned(),
            (Some(false), _) => "[ ] ".to_owned(),
            (None, Some(n)) => format!("{}. ", n.saturating_add(i as u64)),
            (None, None) => "- ".to_owned(),
        };
        let pad = " ".repeat(marker.chars().count());
        let lines = blocks_lines(&item.blocks, "");
        if lines.is_empty() {
            out.push(marker.trim_end().to_owned());
            continue;
        }
        for (j, line) in lines.into_iter().enumerate() {
            if j == 0 {
                out.push(format!("{marker}{line}"));
            } else if line.is_empty() {
                out.push(String::new());
            } else {
                out.push(format!("{pad}{line}"));
            }
        }
    }
    out
}

/// Inline content as text; hard breaks become '\n'. Links show their URL in parentheses
/// unless the text already is the URL.
fn inline_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(text, style) if style.strike => {
                out.push_str("~~");
                out.push_str(text);
                out.push_str("~~");
            }
            Inline::Text(text, _) => out.push_str(text),
            Inline::Link { url, content } => {
                let text = inline_text(content);
                out.push_str(&text);
                let bare = url.strip_prefix("mailto:").unwrap_or(url);
                if !url.is_empty() && text.trim() != url && text.trim() != bare {
                    out.push_str(" (");
                    out.push_str(url);
                    out.push(')');
                }
            }
            Inline::Break => out.push('\n'),
        }
    }
    out
}
