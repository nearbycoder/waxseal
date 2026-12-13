//! HTML for the rich clipboard: one `<div>` with inline styles only, no scripts, no external
//! resources, every piece of text escaped and only http(s)/mailto/tel links kept clickable.

use std::fmt::Write as _;

use super::DocMeta;
use super::markdown::{Align, Block, Inline, ListItem, Table, is_rtl, is_rtl_inlines, safe_url};
use super::theme::{INK, OXBLOOD, RULE, SECONDARY, SHADE};

const SERIF: &str = "Newsreader,Georgia,'Times New Roman',serif";
const SANS: &str = "Inter,'Helvetica Neue',Arial,sans-serif";
const MONO: &str = "'IBM Plex Mono',Menlo,Consolas,monospace";

pub(crate) fn render(title: &str, blocks: &[Block], meta: &DocMeta) -> String {
    let mut out = String::with_capacity((blocks.len() * 256).max(1024));
    let _ = write!(out, "<meta charset=\"utf-8\"><div style=\"font-family:{SERIF};font-size:11pt;line-height:1.45;color:{INK}\">");
    let note = meta.header_note.trim();
    if !note.is_empty() {
        let _ = write!(
            out,
            "<p style=\"margin:0 0 6pt;font-family:{SANS};font-size:8pt;font-weight:600;letter-spacing:0.08em;text-transform:uppercase;color:{OXBLOOD}\">",
        );
        write_esc(&mut out, note, false);
        out.push_str("</p>");
    }
    if !title.is_empty() {
        let _ = write!(out, "<h1{} style=\"margin:0 0 4pt;font-size:24pt;font-weight:400;line-height:1.2;color:{INK}\">", dir(title));
        write_esc(&mut out, title, false);
        out.push_str("</h1>");
    }
    let subtitle = meta.subtitle.trim();
    if !subtitle.is_empty() {
        let _ = write!(out, "<p style=\"margin:0 0 18pt;font-family:{SANS};font-size:9pt;line-height:1.4;color:{SECONDARY}\">");
        write_esc(&mut out, subtitle, false);
        out.push_str("</p>");
    }
    write_blocks(&mut out, blocks);
    let footer = meta.footer.trim();
    if !footer.is_empty() {
        let _ = write!(out, "<p style=\"margin:18pt 0 0;font-family:{SANS};font-size:8pt;line-height:1.4;color:{SECONDARY}\">");
        write_esc(&mut out, footer, false);
        out.push_str("</p>");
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
            let (tag, style) = match *level {
                1 => ("h1", "margin:18pt 0 6pt;font-size:18pt;font-weight:400;line-height:1.25"),
                2 => ("h2", ""),
                _ => ("h3", "margin:12pt 0 4pt;font-size:12pt;font-weight:600;line-height:1.3"),
            };
            if *level == 2 {
                let _ = write!(
                    out,
                    "<{tag}{} style=\"margin:18pt 0 6pt;padding-top:8pt;border-top:0.5pt solid {RULE};font-size:15pt;font-weight:600;line-height:1.3;color:{INK}\">",
                    dir_of(inlines)
                );
            } else {
                let _ = write!(out, "<{tag}{} style=\"{style};color:{INK}\">", dir_of(inlines));
            }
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
                "<pre style=\"margin:0 0 8pt;padding:6pt 8pt;background:{SHADE};font-family:{MONO};font-size:9pt;line-height:1.4;white-space:pre-wrap\">",
            );
            write_esc(out, code, false);
            out.push_str("</pre>");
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
                if done {
                    let _ = write!(out, "<li{direction} style=\"list-style-type:none;margin:0 0 3pt;color:{SECONDARY}\">\u{2611}\u{a0}");
                } else {
                    let _ = write!(out, "<li{direction} style=\"list-style-type:none;margin:0 0 3pt\">\u{2610}\u{a0}");
                }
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
                let mut close = [""; 4];
                let mut n = 0usize;
                if style.bold {
                    out.push_str("<strong>");
                    close[n] = "</strong>";
                    n += 1;
                }
                if style.italic {
                    out.push_str("<em>");
                    close[n] = "</em>";
                    n += 1;
                }
                if style.strike {
                    out.push_str("<s>");
                    close[n] = "</s>";
                    n += 1;
                }
                if style.code {
                    let _ = write!(out, "<code style=\"font-family:{MONO};font-size:0.9em\">");
                    close[n] = "</code>";
                    n += 1;
                }
                write_esc(out, text, true);
                while n > 0 {
                    n -= 1;
                    out.push_str(close[n]);
                }
            }
            Inline::Link { url, content } => {
                if safe_url(url) {
                    out.push_str("<a href=\"");
                    write_esc(out, url.trim(), false);
                    let _ = write!(out, "\" style=\"color:{OXBLOOD};text-decoration:underline\">");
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
    if is_rtl_inlines(inlines) { " dir=\"rtl\"" } else { "" }
}

fn dir(text: &str) -> &'static str {
    if is_rtl(text) { " dir=\"rtl\"" } else { "" }
}

/// Appends XML/HTML-escaped `text` directly into `out`, optionally converting `\n` to `<br>`,
/// and dropping characters XML 1.0 forbids. Clean slices are copied with a single `push_str`.
pub(crate) fn write_esc(out: &mut String, text: &str, nl_to_br: bool) {
    let mut last = 0usize;
    for (i, c) in text.char_indices() {
        let repl = match c {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' => "&quot;",
            '\'' => "&#39;",
            '\n' if nl_to_br => "<br>",
            c if (c < ' ' && c != '\n' && c != '\t') || c == '\u{FFFE}' || c == '\u{FFFF}' => "",
            _ => continue,
        };
        out.push_str(&text[last..i]);
        out.push_str(repl);
        last = i + c.len_utf8();
    }
    out.push_str(&text[last..]);
}
