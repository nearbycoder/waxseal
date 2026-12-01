//! HTML for the rich clipboard: one `<div>` with inline styles only, no scripts, no external
//! resources, every piece of text escaped and only http(s)/mailto/tel links kept clickable.

use std::fmt::Write as _;

use super::DocMeta;
use super::markdown::{Align, Block, Inline, ListItem, Table, is_rtl, plain, safe_url};
use super::theme::{INK, OXBLOOD, RULE, SECONDARY, SHADE};

const SERIF: &str = "Newsreader,Georgia,'Times New Roman',serif";
const SANS: &str = "Inter,'Helvetica Neue',Arial,sans-serif";
const MONO: &str = "'IBM Plex Mono',Menlo,Consolas,monospace";

pub(crate) fn render(title: &str, blocks: &[Block], meta: &DocMeta) -> String {
    let mut out = String::with_capacity(1024);
    let _ = write!(out, "<meta charset=\"utf-8\"><div style=\"font-family:{SERIF};font-size:11pt;line-height:1.45;color:{INK}\">");
    let note = meta.header_note.trim();
    if !note.is_empty() {
        let _ = write!(
            out,
            "<p style=\"margin:0 0 6pt;font-family:{SANS};font-size:8pt;font-weight:600;letter-spacing:0.08em;text-transform:uppercase;color:{OXBLOOD}\">{}</p>",
            esc(note)
        );
    }
    if !title.is_empty() {
        let _ = write!(out, "<h1{} style=\"margin:0 0 4pt;font-size:24pt;font-weight:400;line-height:1.2;color:{INK}\">{}</h1>", dir(title), esc(title));
    }
    let subtitle = meta.subtitle.trim();
    if !subtitle.is_empty() {
        let _ = write!(out, "<p style=\"margin:0 0 18pt;font-family:{SANS};font-size:9pt;line-height:1.4;color:{SECONDARY}\">{}</p>", esc(subtitle));
    }
    write_blocks(&mut out, blocks);
    let footer = meta.footer.trim();
    if !footer.is_empty() {
        let _ = write!(out, "<p style=\"margin:18pt 0 0;font-family:{SANS};font-size:8pt;line-height:1.4;color:{SECONDARY}\">{}</p>", esc(footer));
    }
    out.push_str("</div>");
    out
}

fn write_blocks(out: &mut String, blocks: &[Block]) {
    for block in blocks {
        write_block(out, block);
    }
}

fn write_block(out: &mut String, block: &Block) {
    match block {
        Block::Heading(level, inlines) => {
            let style = match level {
                1 => "margin:18pt 0 6pt;font-size:18pt;font-weight:400;line-height:1.25".to_owned(),
                2 => format!("margin:18pt 0 6pt;padding-top:8pt;border-top:0.5pt solid {RULE};font-size:15pt;font-weight:600;line-height:1.3"),
                _ => "margin:12pt 0 4pt;font-size:12pt;font-weight:600;line-height:1.3".to_owned(),
            };
            let tag = format!("h{}", (*level).clamp(1, 3));
            let _ = write!(out, "<{tag}{} style=\"{style};color:{INK}\">", dir_of(inlines));
            write_inlines(out, inlines);
            let _ = write!(out, "</{tag}>");
        }
        Block::Paragraph(inlines) => {
            let _ = write!(out, "<p{} style=\"margin:0 0 8pt\">", dir_of(inlines));
            write_inlines(out, inlines);
            out.push_str("</p>");
        }
        Block::List { start, items } => write_list(out, *start, items),
        Block::Quote(blocks) => {
            let _ = write!(out, "<blockquote style=\"margin:0 0 8pt;padding:0 0 0 12pt;border-left:2pt solid {RULE};color:{SECONDARY}\">");
            write_blocks(out, blocks);
            out.push_str("</blockquote>");
        }
        Block::Code(code) => {
            let _ = write!(
                out,
                "<pre style=\"margin:0 0 8pt;padding:6pt 8pt;background:{SHADE};font-family:{MONO};font-size:9pt;line-height:1.4;white-space:pre-wrap\">{}</pre>",
                esc(code)
            );
        }
        Block::Rule => {
            let _ = write!(out, "<hr style=\"border:0;border-top:0.5pt solid {RULE};margin:12pt 0\">");
        }
        Block::Table(table) => write_table(out, table),
    }
}

fn write_list(out: &mut String, start: Option<u64>, items: &[ListItem]) {
    let tasks_only = items.iter().all(|i| i.task.is_some());
    let pad = if tasks_only { "4pt" } else { "20pt" };
    match start {
        Some(n) if n != 1 => {
            let _ = write!(out, "<ol start=\"{n}\" style=\"margin:0 0 8pt;padding-left:{pad}\">");
        }
        Some(_) => {
            let _ = write!(out, "<ol style=\"margin:0 0 8pt;padding-left:{pad}\">");
        }
        None => {
            let _ = write!(out, "<ul style=\"margin:0 0 8pt;padding-left:{pad}\">");
        }
    }
    for item in items {
        let first_text = match item.blocks.first() {
            Some(Block::Paragraph(inlines)) => Some(inlines),
            _ => None,
        };
        let direction = first_text.map(|i| dir_of(i)).unwrap_or("");
        match item.task {
            Some(done) => {
                let color = if done { format!(";color:{SECONDARY}") } else { String::new() };
                let _ = write!(out, "<li{direction} style=\"list-style-type:none;margin:0 0 3pt{color}\">");
                out.push_str(if done { "\u{2611}\u{a0}" } else { "\u{2610}\u{a0}" });
            }
            None => {
                let _ = write!(out, "<li{direction} style=\"margin:0 0 3pt\">");
            }
        }
        let rest = match first_text {
            Some(inlines) => {
                write_inlines(out, inlines);
                &item.blocks[1..]
            }
            None => &item.blocks[..],
        };
        write_blocks(out, rest);
        out.push_str("</li>");
    }
    out.push_str(if start.is_some() { "</ol>" } else { "</ul>" });
}

fn write_table(out: &mut String, table: &Table) {
    let cols = table.columns();
    if cols == 0 {
        return;
    }
    out.push_str("<table style=\"border-collapse:collapse;margin:0 0 10pt;width:100%\">");
    let align = |c: usize| match table.align(c) {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    };
    if !table.header.is_empty() {
        out.push_str("<thead><tr>");
        for c in 0..cols {
            let cell = table.header.get(c).map(Vec::as_slice).unwrap_or(&[]);
            let _ = write!(
                out,
                "<th{} style=\"text-align:{};vertical-align:bottom;padding:3pt 6pt;border-top:1pt solid {RULE};border-bottom:0.75pt solid {RULE};font-family:{SANS};font-size:8.5pt;font-weight:600;color:{SECONDARY}\">",
                dir_of(cell),
                align(c)
            );
            write_inlines(out, cell);
            out.push_str("</th>");
        }
        out.push_str("</tr></thead>");
    }
    out.push_str("<tbody>");
    for row in &table.rows {
        out.push_str("<tr>");
        for c in 0..cols {
            let cell = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
            let _ = write!(out, "<td{} style=\"text-align:{};vertical-align:top;padding:3pt 6pt;border-bottom:0.5pt solid {RULE}\">", dir_of(cell), align(c));
            write_inlines(out, cell);
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
}

fn write_inlines(out: &mut String, inlines: &[Inline]) {
    for inline in inlines {
        match inline {
            Inline::Text(text, style) => {
                let mut close = Vec::new();
                if style.bold {
                    out.push_str("<strong>");
                    close.push("</strong>");
                }
                if style.italic {
                    out.push_str("<em>");
                    close.push("</em>");
                }
                if style.strike {
                    out.push_str("<s>");
                    close.push("</s>");
                }
                if style.code {
                    let _ = write!(out, "<code style=\"font-family:{MONO};font-size:0.9em\">");
                    close.push("</code>");
                }
                out.push_str(&esc(text).replace('\n', "<br>"));
                for tag in close.iter().rev() {
                    out.push_str(tag);
                }
            }
            Inline::Link { url, content } => {
                if safe_url(url) {
                    let _ = write!(out, "<a href=\"{}\" style=\"color:{OXBLOOD};text-decoration:underline\">", esc(url.trim()));
                    write_inlines(out, content);
                    out.push_str("</a>");
                } else {
                    write_inlines(out, content);
                }
            }
            Inline::Break => out.push_str("<br>"),
        }
    }
}

fn dir_of(inlines: &[Inline]) -> &'static str {
    dir(&plain(inlines))
}

fn dir(text: &str) -> &'static str {
    if is_rtl(text) { " dir=\"rtl\"" } else { "" }
}

/// Escapes text for HTML content and double- or single-quoted attributes.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c < ' ' && c != '\n' && c != '\t') || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}
