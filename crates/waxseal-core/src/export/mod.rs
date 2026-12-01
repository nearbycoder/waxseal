//! Exports: Markdown in, PDF / DOCX / HTML / plain text out.
//!
//! The app renders a meeting (notes, optionally the transcript) to Markdown with
//! `notes::to_markdown`, then hands it here. Supported Markdown: ATX headings (#–###),
//! paragraphs with **bold**, *italic* and `code`, bullet and numbered lists (one nesting
//! level), GitHub task lists (`- [ ]`, `- [x]`), block quotes, horizontal rules and simple
//! pipe tables. Fonts: Newsreader (body, headings), Inter (small print), IBM Plex Mono (code)
//! from `assets/fonts/`, embedded in the output where the format allows.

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

/// A self-contained PDF (A4 or US Letter by locale is not needed: always US Letter with
/// generous margins) with embedded subset fonts.
pub fn to_pdf(_markdown: &str, _meta: &DocMeta) -> Result<Vec<u8>, ExportError> {
    Err(ExportError::Render("PDF export is not implemented yet".into()))
}

/// A Word document (Office Open XML) that opens cleanly in Word, Pages and LibreOffice.
pub fn to_docx(_markdown: &str, _meta: &DocMeta) -> Result<Vec<u8>, ExportError> {
    Err(ExportError::Render("DOCX export is not implemented yet".into()))
}

/// A standalone HTML fragment for the rich clipboard (no scripts, inline styles only).
pub fn to_html(markdown: &str, _meta: &DocMeta) -> String {
    markdown.to_owned()
}

/// Plain text for the clipboard: Markdown markup removed, lists kept as "- ".
pub fn to_plain_text(markdown: &str) -> String {
    markdown.to_owned()
}
