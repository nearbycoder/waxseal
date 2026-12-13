//! Plain text: markup removed, structure kept with simple conventions ("- " bullets, "1. "
//! numbers, "[ ] " / "[x] " tasks, "> " quotes, four-space code, " | " table cells).

use std::fmt::Write as _;

use super::markdown::{Block, Inline, ListItem};

pub(crate) fn render(blocks: &[Block]) -> String {
    let mut w = Writer { out: String::with_capacity((blocks.len() * 128).max(256)), scratch: String::new(), cell: String::new(), stack: Vec::new() };
    w.blocks(blocks, true);
    w.out
}

enum Frame {
    Quote,
    List { marker: String, pad: usize, used: bool },
}

struct Writer {
    out: String,
    scratch: String,
    cell: String,
    stack: Vec<Frame>,
}

impl Writer {
    fn emit_line(&mut self, line: &str) {
        if !self.out.is_empty() {
            self.out.push('\n');
        }
        if line.is_empty() {
            // Find the innermost frame that still emits a visible marker on an empty line
            // (a blockquote `>`, or a list item's first line).
            let last_visible = self.stack.iter().rposition(|f| match f {
                Frame::Quote => true,
                Frame::List { used, .. } => !*used,
            });
            let Some(last) = last_visible else {
                return;
            };
            for f in &mut self.stack[..last] {
                match f {
                    Frame::Quote => self.out.push_str("> "),
                    Frame::List { marker, pad, used } => {
                        if !*used {
                            self.out.push_str(marker);
                            *used = true;
                        } else {
                            for _ in 0..*pad {
                                self.out.push(' ');
                            }
                        }
                    }
                }
            }
            match &mut self.stack[last] {
                Frame::Quote => self.out.push('>'),
                Frame::List { marker, used, .. } => {
                    self.out.push_str(marker);
                    *used = true;
                }
            }
            return;
        }
        for f in &mut self.stack {
            match f {
                Frame::Quote => self.out.push_str("> "),
                Frame::List { marker, pad, used } => {
                    if !*used {
                        self.out.push_str(marker);
                        *used = true;
                    } else {
                        for _ in 0..*pad {
                            self.out.push(' ');
                        }
                    }
                }
            }
        }
        self.out.push_str(line);
    }

    /// Emits `blocks`, returning `true` if at least one line was emitted.
    fn blocks(&mut self, blocks: &[Block], gap: bool) -> bool {
        let mut emitted = false;
        for block in blocks {
            if !block_has_lines(block) {
                continue;
            }
            if emitted && gap {
                self.emit_line("");
            }
            if self.block(block) {
                emitted = true;
            }
        }
        emitted
    }

    fn block(&mut self, block: &Block) -> bool {
        match block {
            Block::Heading(_, inlines) | Block::Paragraph(inlines) => {
                let mut text = std::mem::take(&mut self.scratch);
                text.clear();
                inline_text_into(inlines, &mut text);
                for line in text.split('\n') {
                    self.emit_line(line);
                }
                self.scratch = text;
                true
            }
            Block::List { start, items } => self.list(*start, items),
            Block::Quote(blocks) => {
                self.stack.push(Frame::Quote);
                let any = self.blocks(blocks, true);
                self.stack.pop();
                any
            }
            Block::Code(code) => {
                let mut buf = std::mem::take(&mut self.scratch);
                for line in code.split('\n') {
                    if line.is_empty() {
                        self.emit_line("");
                    } else {
                        buf.clear();
                        buf.push_str("    ");
                        buf.push_str(line);
                        self.emit_line(&buf);
                    }
                }
                self.scratch = buf;
                true
            }
            Block::Rule => {
                self.emit_line("---");
                true
            }
            Block::Table(table) => {
                let mut emitted = false;
                let mut row_buf = std::mem::take(&mut self.scratch);
                let mut cell_buf = std::mem::take(&mut self.cell);
                let all_rows = std::iter::once(&table.header).filter(|h| !h.is_empty()).chain(table.rows.iter());
                for cells in all_rows {
                    row_buf.clear();
                    for (i, c) in cells.iter().enumerate() {
                        if i > 0 {
                            row_buf.push_str(" | ");
                        }
                        cell_buf.clear();
                        inline_text_into(c, &mut cell_buf);
                        if cell_buf.contains('\n') {
                            for ch in cell_buf.chars() {
                                row_buf.push(if ch == '\n' { ' ' } else { ch });
                            }
                        } else {
                            row_buf.push_str(&cell_buf);
                        }
                    }
                    let trimmed_end = row_buf.trim_end();
                    if !trimmed_end.trim().is_empty() {
                        self.emit_line(trimmed_end);
                        emitted = true;
                    }
                }
                self.scratch = row_buf;
                self.cell = cell_buf;
                emitted
            }
        }
    }

    fn list(&mut self, start: Option<u64>, items: &[ListItem]) -> bool {
        if items.is_empty() {
            return false;
        }
        for (i, item) in items.iter().enumerate() {
            let mut marker = String::with_capacity(8);
            match (item.task, start) {
                (Some(true), _) => marker.push_str("[x] "),
                (Some(false), _) => marker.push_str("[ ] "),
                (None, Some(n)) => {
                    let _ = write!(marker, "{}. ", n.saturating_add(i as u64));
                }
                (None, None) => marker.push_str("- "),
            }
            let pad = marker.chars().count();
            self.stack.push(Frame::List { marker, pad, used: false });
            let emitted = self.blocks(&item.blocks, false);
            let Some(Frame::List { marker, .. }) = self.stack.pop() else {
                unreachable!();
            };
            if !emitted {
                self.emit_line(marker.trim_end());
            }
        }
        true
    }
}

/// Fast check whether `block` produces at least one line (used only to decide inter-block gaps).
fn block_has_lines(block: &Block) -> bool {
    match block {
        Block::Heading(_, _) | Block::Paragraph(_) | Block::Code(_) | Block::Rule => true,
        Block::List { items, .. } => !items.is_empty(),
        Block::Quote(blocks) => blocks.iter().any(block_has_lines),
        Block::Table(table) => {
            let mut buf = String::new();
            std::iter::once(&table.header).filter(|h| !h.is_empty()).chain(table.rows.iter()).any(|cells| {
                cells.iter().any(|c| {
                    buf.clear();
                    inline_text_into(c, &mut buf);
                    !buf.trim().is_empty()
                })
            })
        }
    }
}

/// Appends inline content as plain text into `out`; hard breaks become '\n'.
/// Links show their URL in parentheses unless the text already is the URL.
fn inline_text_into(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(text, style) if style.strike => {
                out.push_str("~~");
                out.push_str(text);
                out.push_str("~~");
            }
            Inline::Text(text, _) => out.push_str(text),
            Inline::Link { url, content } => {
                let start = out.len();
                inline_text_into(content, out);
                let bare = url.strip_prefix("mailto:").unwrap_or(url);
                let text_trimmed = out[start..].trim();
                if !url.is_empty() && text_trimmed != url && text_trimmed != bare {
                    out.push_str(" (");
                    out.push_str(url);
                    out.push(')');
                }
            }
            Inline::Break => out.push('\n'),
        }
    }
}
