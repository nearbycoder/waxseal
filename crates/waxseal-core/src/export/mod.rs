//! Exports: Markdown in, PDF / DOCX / HTML / plain text out.
//!
//! The app renders a meeting (notes, optionally the transcript) to Markdown with
//! `notes::to_markdown`, then hands it here. Supported Markdown: ATX headings (#–###),
//! paragraphs with **bold**, *italic* and `code`, links, hard line breaks, bullet and numbered
//! lists (with nesting), GitHub task lists (`- [ ]`, `- [x]`), block quotes, horizontal rules,
//! code blocks and simple pipe tables; anything else degrades to text. Fonts: Newsreader
//! (body, headings), Inter (small print), IBM Plex Mono (code) from `assets/fonts/`, embedded
//! in the PDF; the DOCX names them with fallbacks (Georgia, Calibri, Consolas).
//!
//! All four exporters share one parse ([`markdown`]) so they agree on structure. If the
//! Markdown starts with a level-1 heading that repeats [`DocMeta::title`] it is not printed
//! twice; with an empty title, such a heading becomes the title.

mod docx;
mod html;
mod markdown;
mod pdf;
mod text;
mod theme;

#[cfg(test)]
mod tests;

/// Document-level information printed around the body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocMeta {
    /// Title on the first page / document title property.
    pub title: String,
    /// One line under the title, e.g. "Tue 2 Dec 2026 · 47 min · Me, Dr. Patel".
    pub subtitle: String,
    /// Optional notice above the body, e.g. "Privileged & confidential — attorney work product".
    pub header_note: String,
    /// Small print in the footer of every page, e.g. "Exported from Waxseal".
    pub footer: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("export failed: {0}")]
    Render(String),
}

/// A self-contained PDF (always US Letter with 1-inch margins) with embedded subset fonts,
/// an outline of the headings, clickable links and "page N of M" footers.
///
/// Characters the bundled fonts lack (CJK, Arabic, Hebrew, Indic, Thai…) are drawn with a
/// font the operating system already has; characters no font covers (e.g. colour emoji on
/// macOS) show as empty boxes.
pub fn to_pdf(markdown: &str, meta: &DocMeta) -> Result<Vec<u8>, ExportError> {
    let (title, blocks) = markdown::take_title(markdown::parse(markdown, true), &meta.title);
    pdf::render(&title, &blocks, meta, true)
}

/// A Word document (Office Open XML) that opens cleanly in Word, Pages and LibreOffice.
pub fn to_docx(markdown: &str, meta: &DocMeta) -> Result<Vec<u8>, ExportError> {
    let (title, blocks) = markdown::take_title(markdown::parse(markdown, true), &meta.title);
    docx::render(&title, &blocks, meta)
}

/// A standalone HTML fragment for the rich clipboard (no scripts, inline styles only).
pub fn to_html(markdown: &str, meta: &DocMeta) -> String {
    let (title, blocks) = markdown::take_title(markdown::parse(markdown, true), &meta.title);
    html::render(&title, &blocks, meta)
}

/// Plain text for the clipboard: Markdown markup removed, lists kept as "- " (numbered ones
/// as "1. "), task items as "[ ] " / "[x] ", headings on their own lines, links as
/// "text (url)".
pub fn to_plain_text(markdown: &str) -> String {
    text::render(&markdown::parse(markdown, false))
}
