//! DOCX: WordprocessingML written by hand into a zip.
//!
//! Only well-understood, widely supported constructs are used (paragraph/character styles,
//! numbering definitions, simple tables, hyperlinks, a header and a footer with PAGE and
//! NUMPAGES fields), every child element is written in schema order, all text is
//! XML-escaped with `xml:space="preserve"`, and characters XML 1.0 forbids are dropped,
//! so the file opens without repair prompts in Word, Pages and LibreOffice.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use std::sync::OnceLock;

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use super::html::write_esc;
use super::markdown::{Align, Block, Inline, ListItem, Table, is_rtl, is_rtl_inlines, plain_char_count, safe_url};
use super::theme::{INK, OXBLOOD, RULE, SECONDARY, SHADE, bare};
use super::{DocMeta, ExportError};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Text width in twips: US Letter (12240) minus two 1-inch margins.
const TEXT_WIDTH: u32 = 9360;
/// Indent per list level, in twips.
const STEP: u32 = 360;
/// Deepest list level written (numbering definitions have levels 0..=3).
const MAX_LEVEL: u32 = 3;

const SERIF: &str = "Newsreader";
const SANS: &str = "Inter";
const MONO: &str = "IBM Plex Mono";
const SYMBOL: &str = "Segoe UI Symbol";

pub(crate) fn render(title: &str, blocks: &[Block], meta: &DocMeta) -> Result<Vec<u8>, ExportError> {
    let mut w = Writer { body: String::with_capacity((blocks.len() * 384).max(2048)), ..Writer::default() };
    if !title.is_empty() {
        let ppr = PPr { style: Some("Title"), bidi: is_rtl(title), ..PPr::default() };
        w.paragraph_text(&ppr, &RPr::default(), title);
    }
    let subtitle = meta.subtitle.trim();
    if !subtitle.is_empty() {
        let ppr = PPr { style: Some("Subtitle"), bidi: is_rtl(subtitle), ..PPr::default() };
        w.paragraph_text(&ppr, &RPr::default(), subtitle);
    }
    w.blocks(blocks, &Ctx::default());
    if w.body.is_empty() {
        w.body.push_str("<w:p/>");
    }

    let note = meta.header_note.trim();
    let has_header = !note.is_empty();
    let mut parts: Vec<(&str, Cow<'static, str>)> = Vec::with_capacity(12);
    parts.push(("[Content_Types].xml", Cow::Borrowed(content_types(has_header))));
    parts.push(("_rels/.rels", Cow::Borrowed(root_rels())));
    parts.push(("docProps/core.xml", Cow::Owned(core_props(title, subtitle))));
    parts.push(("docProps/app.xml", Cow::Borrowed(app_props())));
    parts.push(("word/document.xml", Cow::Owned(w.document_xml(has_header))));
    parts.push(("word/_rels/document.xml.rels", Cow::Owned(w.document_rels(has_header))));
    parts.push(("word/styles.xml", Cow::Borrowed(styles())));
    parts.push(("word/numbering.xml", Cow::Owned(w.numbering_xml())));
    parts.push(("word/settings.xml", Cow::Borrowed(settings())));
    parts.push(("word/fontTable.xml", Cow::Borrowed(font_table())));
    parts.push(("word/footer1.xml", Cow::Owned(footer(meta.footer.trim()))));
    if has_header {
        parts.push(("word/header1.xml", Cow::Owned(header(note))));
    }
    package(&parts).map_err(|e| ExportError::Render(format!("writing DOCX: {e}")))
}

fn package(parts: &[(&str, Cow<'_, str>)]) -> zip::result::ZipResult<Vec<u8>> {
    let raw_bytes: usize = parts.iter().map(|(_, xml)| xml.len()).sum();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(raw_bytes / 3 + 2048)));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, xml) in parts {
        zip.start_file(*name, options)?;
        zip.write_all(xml.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

// --- body ------------------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Ctx {
    /// Left indent (twips) of block content at this level.
    indent: u32,
    /// List nesting level of lists started here.
    level: u32,
    quote: bool,
}

#[derive(Default)]
struct Writer {
    body: String,
    /// Hyperlink targets; relationship id `rIdLink{n}` for index n.
    links: Vec<String>,
    /// One numbering instance per ordered list: (level, start). numId = index + 2.
    ordered: Vec<(u32, u64)>,
}

#[derive(Default)]
struct PPr<'a> {
    style: Option<&'a str>,
    keep_next: bool,
    num: Option<(usize, u32)>,
    border_bottom: bool,
    /// A left tab stop (twips).
    tab: Option<u32>,
    bidi: bool,
    spacing: Option<(u32, u32)>,
    ind: Option<(u32, u32)>,
    jc: Option<&'a str>,
}

impl PPr<'_> {
    fn is_empty(&self) -> bool {
        self.style.is_none()
            && !self.keep_next
            && self.num.is_none()
            && !self.border_bottom
            && self.tab.is_none()
            && !self.bidi
            && self.spacing.is_none()
            && self.ind.is_none()
            && (self.jc.is_none() || self.bidi)
    }

    fn xml(&self, out: &mut String) {
        if self.is_empty() {
            return;
        }
        out.push_str("<w:pPr>");
        if let Some(style) = self.style {
            let _ = write!(out, "<w:pStyle w:val=\"{style}\"/>");
        }
        if self.keep_next {
            out.push_str("<w:keepNext/>");
        }
        if let Some((num, level)) = self.num {
            let _ = write!(out, "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{num}\"/></w:numPr>");
        }
        if self.border_bottom {
            let _ = write!(out, "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"{}\"/></w:pBdr>", bare(RULE));
        }
        if let Some(pos) = self.tab {
            let _ = write!(out, "<w:tabs><w:tab w:val=\"left\" w:pos=\"{pos}\"/></w:tabs>");
        }
        if self.bidi {
            out.push_str("<w:bidi/>");
        }
        if let Some((before, after)) = self.spacing {
            let _ = write!(out, "<w:spacing w:before=\"{before}\" w:after=\"{after}\"/>");
        }
        if let Some((left, hanging)) = self.ind {
            if hanging > 0 {
                let _ = write!(out, "<w:ind w:left=\"{left}\" w:hanging=\"{hanging}\"/>");
            } else {
                let _ = write!(out, "<w:ind w:left=\"{left}\"/>");
            }
        }
        if let Some(jc) = self.jc
            && !self.bidi
        {
            let _ = write!(out, "<w:jc w:val=\"{jc}\"/>");
        }
        out.push_str("</w:pPr>");
    }
}

#[derive(Clone, Copy, Default)]
struct RPr {
    style: Option<&'static str>,
    font: Option<&'static str>,
    bold: bool,
    italic: bool,
    strike: bool,
    color: Option<&'static str>,
    size: Option<u32>,
    rtl: bool,
}

impl RPr {
    fn is_empty(&self) -> bool {
        self.style.is_none() && self.font.is_none() && !self.bold && !self.italic && !self.strike && self.color.is_none() && self.size.is_none() && !self.rtl
    }

    fn xml(&self, out: &mut String) {
        if self.is_empty() {
            return;
        }
        out.push_str("<w:rPr>");
        if let Some(style) = self.style {
            let _ = write!(out, "<w:rStyle w:val=\"{style}\"/>");
        }
        if let Some(font) = self.font {
            let _ = write!(out, "<w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:eastAsia=\"{font}\" w:cs=\"{font}\"/>");
        }
        if self.bold {
            out.push_str("<w:b/><w:bCs/>");
        }
        if self.italic {
            out.push_str("<w:i/><w:iCs/>");
        }
        if self.strike {
            out.push_str("<w:strike/>");
        }
        if let Some(color) = self.color {
            let _ = write!(out, "<w:color w:val=\"{}\"/>", bare(color));
        }
        if let Some(size) = self.size {
            let _ = write!(out, "<w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/>");
        }
        if self.rtl {
            out.push_str("<w:rtl/>");
        }
        out.push_str("</w:rPr>");
    }
}

impl Writer {
    fn paragraph_text(&mut self, ppr: &PPr<'_>, rpr: &RPr, text: &str) {
        self.body.push_str("<w:p>");
        ppr.xml(&mut self.body);
        runs(&mut self.body, rpr, text);
        self.body.push_str("</w:p>");
    }

    fn paragraph(&mut self, ppr: &PPr<'_>, base: &RPr, prefix: &str, inlines: &[Inline]) {
        self.body.push_str("<w:p>");
        ppr.xml(&mut self.body);
        self.body.push_str(prefix);
        self.inlines(inlines, base);
        self.body.push_str("</w:p>");
    }

    fn inlines(&mut self, inlines: &[Inline], base: &RPr) {
        for inline in inlines {
            match inline {
                Inline::Text(text, style) => {
                    let mut rpr = *base;
                    rpr.bold |= style.bold;
                    rpr.italic |= style.italic;
                    rpr.strike |= style.strike;
                    if style.code {
                        rpr.font = Some(MONO);
                        rpr.size = Some(base.size.map_or(19, |s| s * 9 / 10));
                    }
                    runs(&mut self.body, &rpr, text);
                }
                Inline::Link { url, content } if safe_url(url) => {
                    self.links.push(url.trim().to_owned());
                    let _ = write!(self.body, "<w:hyperlink r:id=\"rIdLink{}\" w:history=\"1\">", self.links.len());
                    let rpr = RPr { style: Some("Hyperlink"), ..*base };
                    self.inlines(content, &rpr);
                    self.body.push_str("</w:hyperlink>");
                }
                Inline::Link { content, .. } => self.inlines(content, base),
                Inline::Break => self.body.push_str("<w:r><w:br/></w:r>"),
            }
        }
    }

    fn blocks(&mut self, blocks: &[Block], ctx: &Ctx) {
        for block in blocks {
            self.block(block, ctx);
        }
    }

    fn block(&mut self, block: &Block, ctx: &Ctx) {
        let ind = (ctx.indent > 0).then_some((ctx.indent, 0));
        match block {
            Block::Heading(level, inlines) => {
                let style = match level {
                    1 => "Heading1",
                    2 => "Heading2",
                    _ => "Heading3",
                };
                let ppr = PPr { style: Some(style), bidi: is_rtl_inlines(inlines), ind, ..PPr::default() };
                self.paragraph(&ppr, &RPr::default(), "", inlines);
            }
            Block::Paragraph(inlines) => {
                let style = ctx.quote.then_some("Quote");
                let ppr = PPr { style, bidi: is_rtl_inlines(inlines), ind, ..PPr::default() };
                self.paragraph(&ppr, &RPr::default(), "", inlines);
            }
            Block::List { start, items } => self.list(*start, items, ctx),
            Block::Quote(blocks) => self.blocks(blocks, &Ctx { indent: ctx.indent + STEP, quote: true, ..*ctx }),
            Block::Code(code) => {
                let ppr = PPr { style: Some("Code"), ind: Some((ctx.indent + 120, 0)), ..PPr::default() };
                self.paragraph_text(&ppr, &RPr::default(), code);
            }
            Block::Rule => {
                let ppr = PPr { border_bottom: true, spacing: Some((120, 240)), ind, ..PPr::default() };
                self.body.push_str("<w:p>");
                ppr.xml(&mut self.body);
                self.body.push_str("</w:p>");
            }
            Block::Table(table) => self.table(table, ctx),
        }
    }

    fn list(&mut self, start: Option<u64>, items: &[ListItem], ctx: &Ctx) {
        let level = ctx.level.min(MAX_LEVEL);
        let num = match start {
            Some(n) => {
                self.ordered.push((level, n));
                self.ordered.len() + 1
            }
            None => 1,
        };
        let text_indent = ctx.indent + STEP * (level + 1);
        for item in items {
            let (first, rest) = match item.blocks.split_first() {
                Some((Block::Paragraph(inlines), rest)) => (inlines.as_slice(), rest),
                _ => (&[][..], &item.blocks[..]),
            };
            let bidi = is_rtl_inlines(first);
            match item.task {
                Some(done) => {
                    let ppr = PPr { style: Some("TaskList"), tab: Some(text_indent), bidi, ind: Some((text_indent, STEP)), ..PPr::default() };
                    let symbol = RPr { font: Some(SYMBOL), ..RPr::default() };
                    let base = RPr { color: done.then_some(SECONDARY), ..RPr::default() };
                    self.body.push_str("<w:p>");
                    ppr.xml(&mut self.body);
                    runs(&mut self.body, &symbol, if done { "\u{2611}" } else { "\u{2610}" });
                    self.body.push_str("<w:r><w:tab/></w:r>");
                    self.inlines(first, &base);
                    self.body.push_str("</w:p>");
                }
                None => {
                    let style = if start.is_some() { "ListNumber" } else { "ListBullet" };
                    let ppr = PPr { style: Some(style), num: Some((num, level)), bidi, ind: Some((text_indent, STEP)), ..PPr::default() };
                    self.paragraph(&ppr, &RPr::default(), "", first);
                }
            }
            let nested = Ctx { indent: ctx.indent, level: ctx.level + 1, quote: ctx.quote };
            for block in rest {
                match block {
                    // A nested list indents by its own level.
                    Block::List { .. } => self.block(block, &nested),
                    _ => self.block(block, &Ctx { indent: text_indent, ..nested }),
                }
            }
        }
    }

    fn table(&mut self, table: &Table, ctx: &Ctx) {
        let cols = table.columns();
        if cols == 0 {
            return;
        }
        let avail = TEXT_WIDTH.saturating_sub(ctx.indent).max(1440);
        // Column widths in proportion to (capped) content length.
        let weight = |c: usize| -> u32 {
            let longest =
                std::iter::once(&table.header).chain(table.rows.iter()).filter_map(|row| row.get(c)).map(|cell| plain_char_count(cell)).max().unwrap_or(0);
            longest.clamp(3, 40) as u32 + 4
        };
        let weights: Vec<u32> = (0..cols).map(weight).collect();
        let total: u32 = weights.iter().sum();
        let widths: Vec<u32> = weights.iter().map(|w| avail * w / total.max(1)).collect();

        let rule = bare(RULE);
        let _ = write!(self.body, "<w:tbl><w:tblPr><w:tblW w:w=\"{avail}\" w:type=\"dxa\"/>");
        if ctx.indent > 0 {
            let _ = write!(self.body, "<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>", ctx.indent);
        }
        let _ = write!(
            self.body,
            "<w:tblBorders>\
             <w:top w:val=\"single\" w:sz=\"8\" w:space=\"0\" w:color=\"{rule}\"/>\
             <w:bottom w:val=\"single\" w:sz=\"8\" w:space=\"0\" w:color=\"{rule}\"/>\
             <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{rule}\"/>\
             </w:tblBorders><w:tblLayout w:type=\"fixed\"/><w:tblCellMar>\
             <w:top w:w=\"50\" w:type=\"dxa\"/><w:left w:w=\"100\" w:type=\"dxa\"/>\
             <w:bottom w:w=\"50\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/>\
             </w:tblCellMar></w:tblPr><w:tblGrid>"
        );
        for w in &widths {
            let _ = write!(self.body, "<w:gridCol w:w=\"{w}\"/>");
        }
        self.body.push_str("</w:tblGrid>");
        if !table.header.is_empty() {
            let base = RPr { font: Some(SANS), bold: true, color: Some(SECONDARY), size: Some(17), ..RPr::default() };
            self.row(table, &table.header, &widths, true, &base);
        }
        for row in &table.rows {
            let base = RPr { size: Some(20), ..RPr::default() };
            self.row(table, row, &widths, false, &base);
        }
        self.body.push_str("</w:tbl>");
        // A small spacer: Word merges adjacent tables and needs a paragraph after a final one.
        self.body.push_str(
            "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/><w:rPr><w:sz w:val=\"12\"/></w:rPr></w:pPr></w:p>",
        );
    }

    fn row(&mut self, table: &Table, cells: &[Vec<Inline>], widths: &[u32], header: bool, base: &RPr) {
        self.body.push_str("<w:tr>");
        if header {
            self.body.push_str("<w:trPr><w:tblHeader/></w:trPr>");
        }
        for (c, width) in widths.iter().enumerate() {
            let cell = cells.get(c).map(Vec::as_slice).unwrap_or(&[]);
            let _ = write!(self.body, "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>");
            let jc = match table.align(c) {
                Align::Left => None,
                Align::Center => Some("center"),
                Align::Right => Some("right"),
            };
            let ppr = PPr { bidi: is_rtl_inlines(cell), spacing: Some((0, 0)), jc, ..PPr::default() };
            self.paragraph(&ppr, base, "", cell);
            self.body.push_str("</w:tc>");
        }
        self.body.push_str("</w:tr>");
    }

    fn document_xml(&self, has_header: bool) -> String {
        let mut out = String::with_capacity(self.body.len() + 1024);
        out.push_str(XML_DECL);
        let _ = write!(out, "<w:document xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\"><w:body>");
        out.push_str(&self.body);
        out.push_str("<w:sectPr>");
        if has_header {
            out.push_str("<w:headerReference w:type=\"default\" r:id=\"rIdHeader\"/>");
        }
        out.push_str(
            "<w:footerReference w:type=\"default\" r:id=\"rIdFooter\"/>\
             <w:pgSz w:w=\"12240\" w:h=\"15840\"/>\
             <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>\
             <w:cols w:space=\"720\"/></w:sectPr></w:body></w:document>",
        );
        out
    }

    fn document_rels(&self, has_header: bool) -> String {
        const T: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let mut out = String::from(XML_DECL);
        out.push_str("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (id, kind, target) in [
            ("rIdStyles", "styles", "styles.xml"),
            ("rIdNumbering", "numbering", "numbering.xml"),
            ("rIdSettings", "settings", "settings.xml"),
            ("rIdFontTable", "fontTable", "fontTable.xml"),
            ("rIdFooter", "footer", "footer1.xml"),
        ] {
            let _ = write!(out, "<Relationship Id=\"{id}\" Type=\"{T}/{kind}\" Target=\"{target}\"/>");
        }
        if has_header {
            let _ = write!(out, "<Relationship Id=\"rIdHeader\" Type=\"{T}/header\" Target=\"header1.xml\"/>");
        }
        for (i, url) in self.links.iter().enumerate() {
            let _ = write!(out, "<Relationship Id=\"rIdLink{}\" Type=\"{T}/hyperlink\" Target=\"", i + 1);
            write_esc(&mut out, url, false);
            out.push_str("\" TargetMode=\"External\"/>");
        }
        out.push_str("</Relationships>");
        out
    }

    fn numbering_xml(&self) -> String {
        let mut out = String::from(XML_DECL);
        let _ = write!(out, "<w:numbering xmlns:w=\"{W_NS}\">");
        // 1: bullets, 2: decimal / letter / roman.
        let bullets = ["\u{2022}", "\u{2013}", "\u{2022}", "\u{2013}"];
        let numbers = [("decimal", "%1."), ("lowerLetter", "%2."), ("lowerRoman", "%3."), ("decimal", "%4.")];
        out.push_str("<w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
        for (level, text) in bullets.iter().enumerate() {
            let left = STEP * (level as u32 + 1);
            let _ = write!(
                out,
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"{text}\"/>\
                 <w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"{STEP}\"/></w:pPr>\
                 <w:rPr><w:rFonts w:ascii=\"{SERIF}\" w:hAnsi=\"{SERIF}\"/><w:color w:val=\"{}\"/></w:rPr></w:lvl>",
                bare(SECONDARY)
            );
        }
        out.push_str("</w:abstractNum>");
        out.push_str("<w:abstractNum w:abstractNumId=\"2\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
        for (level, (format, text)) in numbers.iter().enumerate() {
            let left = STEP * (level as u32 + 1);
            let _ = write!(
                out,
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/>\
                 <w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"{STEP}\"/></w:pPr></w:lvl>"
            );
        }
        out.push_str("</w:abstractNum>");
        out.push_str("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"1\"/></w:num>");
        for (i, (level, start)) in self.ordered.iter().enumerate() {
            let start = (*start).min(i32::MAX as u64);
            let _ = write!(
                out,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"2\"/><w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>",
                i + 2
            );
        }
        out.push_str("</w:numbering>");
        out
    }
}

/// Writes `text` as runs with `rpr`: tabs and newlines become `<w:tab/>` / `<w:br/>`, and
/// right-to-left stretches get their own runs marked `<w:rtl/>`.
fn runs(out: &mut String, rpr: &RPr, text: &str) {
    for_each_direction_segment(text, |segment, rtl| {
        let rpr = RPr { rtl, ..*rpr };
        out.push_str("<w:r>");
        rpr.xml(out);
        let mut first = true;
        for line in segment.split('\n') {
            if !first {
                out.push_str("<w:br/>");
            }
            first = false;
            let mut first_piece = true;
            for piece in line.split('\t') {
                if !first_piece {
                    out.push_str("<w:tab/>");
                }
                first_piece = false;
                if !piece.is_empty() {
                    out.push_str("<w:t xml:space=\"preserve\">");
                    write_esc(out, piece, false);
                    out.push_str("</w:t>");
                }
            }
        }
        out.push_str("</w:r>");
    });
}

/// Calls `emit` for each stretch of one direction (neutral characters join the stretch they
/// follow). Pure ASCII and text without right-to-left characters invoke `emit` once with zero
/// heap allocations.
fn for_each_direction_segment(text: &str, mut emit: impl FnMut(&str, bool)) {
    use unicode_bidi::BidiClass::{AL, L, R};
    if text.is_ascii() || !text.chars().any(|c| matches!(unicode_bidi::bidi_class(c), R | AL)) {
        emit(text, false);
        return;
    }
    let mut start = 0;
    let mut current: Option<bool> = None;
    for (i, c) in text.char_indices() {
        let strong = match unicode_bidi::bidi_class(c) {
            L => Some(false),
            R | AL => Some(true),
            _ => None,
        };
        if let Some(dir) = strong {
            match current {
                None => current = Some(dir),
                Some(cur) if cur != dir => {
                    emit(&text[start..i], cur);
                    start = i;
                    current = Some(dir);
                }
                _ => {}
            }
        }
    }
    emit(&text[start..], current.unwrap_or(false));
}

// --- package parts ---------------------------------------------------------------------------

fn content_types(has_header: bool) -> &'static str {
    static WITH_HEADER: OnceLock<String> = OnceLock::new();
    static WITHOUT_HEADER: OnceLock<String> = OnceLock::new();
    let slot = if has_header { &WITH_HEADER } else { &WITHOUT_HEADER };
    slot.get_or_init(|| {
        const WML: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
        let mut out = String::from(XML_DECL);
        out.push_str(
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>",
        );
        for (part, kind) in [
            ("/word/document.xml", "document.main+xml"),
            ("/word/styles.xml", "styles+xml"),
            ("/word/numbering.xml", "numbering+xml"),
            ("/word/settings.xml", "settings+xml"),
            ("/word/fontTable.xml", "fontTable+xml"),
            ("/word/footer1.xml", "footer+xml"),
        ] {
            let _ = write!(out, "<Override PartName=\"{part}\" ContentType=\"{WML}.{kind}\"/>");
        }
        if has_header {
            let _ = write!(out, "<Override PartName=\"/word/header1.xml\" ContentType=\"{WML}.header+xml\"/>");
        }
        out.push_str(
            "<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
             <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\
             </Types>",
        );
        out
    })
}

fn root_rels() -> &'static str {
    static PART: OnceLock<String> = OnceLock::new();
    PART.get_or_init(|| {
        let mut out = String::from(XML_DECL);
        out.push_str(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
             <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
             <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>\
             </Relationships>",
        );
        out
    })
}

fn core_props(title: &str, subject: &str) -> String {
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let mut out = String::from(XML_DECL);
    out.push_str(
        "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">",
    );
    if !title.is_empty() {
        out.push_str("<dc:title>");
        write_esc(&mut out, title, false);
        out.push_str("</dc:title>");
    }
    if !subject.is_empty() {
        out.push_str("<dc:subject>");
        write_esc(&mut out, subject, false);
        out.push_str("</dc:subject>");
    }
    let _ = write!(
        out,
        "<dcterms:created xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:created>\
         <dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified></cp:coreProperties>"
    );
    out
}

fn app_props() -> &'static str {
    static PART: OnceLock<String> = OnceLock::new();
    PART.get_or_init(|| {
        let mut out = String::from(XML_DECL);
        out.push_str(
            "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" \
             xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">\
             <Application>Waxseal</Application><DocSecurity>0</DocSecurity></Properties>",
        );
        out
    })
}

fn settings() -> &'static str {
    static PART: OnceLock<String> = OnceLock::new();
    PART.get_or_init(|| {
        let mut out = String::from(XML_DECL);
        let _ = write!(
            out,
            "<w:settings xmlns:w=\"{W_NS}\"><w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"720\"/>\
             <w:characterSpacingControl w:val=\"doNotCompress\"/><w:compat>\
             <w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/>\
             </w:compat></w:settings>"
        );
        out
    })
}

fn font_table() -> &'static str {
    static PART: OnceLock<String> = OnceLock::new();
    PART.get_or_init(|| {
        let mut out = String::from(XML_DECL);
        let _ = write!(out, "<w:fonts xmlns:w=\"{W_NS}\">");
        for (name, alt, family, pitch) in [
            // Comma-separated alternatives, tried in order when the font is missing.
            (SERIF, Some("Georgia,Times New Roman"), "roman", "variable"),
            (SANS, Some("Calibri,Arial"), "swiss", "variable"),
            (MONO, Some("Consolas,Courier New"), "modern", "fixed"),
            ("Georgia", None, "roman", "variable"),
            ("Times New Roman", None, "roman", "variable"),
            ("Calibri", None, "swiss", "variable"),
            ("Arial", None, "swiss", "variable"),
            ("Consolas", None, "modern", "fixed"),
            ("Courier New", None, "modern", "fixed"),
            (SYMBOL, None, "swiss", "variable"),
        ] {
            let _ = write!(out, "<w:font w:name=\"{name}\">");
            if let Some(alt) = alt {
                let _ = write!(out, "<w:altName w:val=\"{alt}\"/>");
            }
            let _ = write!(out, "<w:family w:val=\"{family}\"/><w:pitch w:val=\"{pitch}\"/></w:font>");
        }
        out.push_str("</w:fonts>");
        out
    })
}

fn header(note: &str) -> String {
    let mut out = String::from(XML_DECL);
    let _ = write!(out, "<w:hdr xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\"><w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr>");
    runs(&mut out, &RPr::default(), note);
    out.push_str("</w:p></w:hdr>");
    out
}

fn footer(text: &str) -> String {
    let write_field = |out: &mut String, instr: &str| {
        let _ = write!(
            out,
            "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r>\
             <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>"
        );
    };
    let mut out = String::from(XML_DECL);
    let _ = write!(out, "<w:ftr xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\"><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr>");
    runs(&mut out, &RPr::default(), text);
    out.push_str("<w:r><w:tab/><w:t xml:space=\"preserve\">page </w:t></w:r>");
    write_field(&mut out, "PAGE");
    out.push_str("<w:r><w:t xml:space=\"preserve\"> of </w:t></w:r>");
    write_field(&mut out, "NUMPAGES");
    out.push_str("</w:p></w:ftr>");
    out
}

fn styles() -> &'static str {
    static PART: OnceLock<String> = OnceLock::new();
    PART.get_or_init(|| {
        let (ink, secondary, rule, oxblood, shade) = (bare(INK), bare(SECONDARY), bare(RULE), bare(OXBLOOD), bare(SHADE));
        let fonts = |f: &str| format!("<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:cs=\"{f}\"/>");
        let (serif, sans, mono) = (fonts(SERIF), fonts(SANS), fonts(MONO));
        let mut out = String::from(XML_DECL);
        let _ = write!(
            out,
            "<w:styles xmlns:w=\"{W_NS}\">\
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{SERIF}\" w:hAnsi=\"{SERIF}\" w:cs=\"Times New Roman\"/>\
<w:color w:val=\"{ink}\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"348\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
<w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\"><w:name w:val=\"Default Paragraph Font\"/>\
<w:uiPriority w:val=\"1\"/><w:semiHidden/><w:unhideWhenUsed/></w:style>\
<w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\"><w:name w:val=\"Normal Table\"/><w:uiPriority w:val=\"99\"/>\
<w:semiHidden/><w:unhideWhenUsed/><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/>\
<w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>\
<w:style w:type=\"numbering\" w:default=\"1\" w:styleId=\"NoList\"><w:name w:val=\"No List\"/><w:uiPriority w:val=\"99\"/>\
<w:semiHidden/><w:unhideWhenUsed/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>\
<w:uiPriority w:val=\"10\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:after=\"80\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr>\
<w:rPr>{serif}<w:kern w:val=\"28\"/><w:sz w:val=\"48\"/><w:szCs w:val=\"48\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Subtitle\"><w:name w:val=\"Subtitle\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>\
<w:uiPriority w:val=\"11\"/><w:qFormat/><w:pPr><w:spacing w:after=\"360\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr>\
<w:rPr>{sans}<w:color w:val=\"{secondary}\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>\
<w:uiPriority w:val=\"9\"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before=\"480\" w:after=\"120\" w:line=\"276\" w:lineRule=\"auto\"/>\
<w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr>{serif}<w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>\
<w:uiPriority w:val=\"9\"/><w:unhideWhenUsed/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/>\
<w:pBdr><w:top w:val=\"single\" w:sz=\"4\" w:space=\"8\" w:color=\"{rule}\"/></w:pBdr>\
<w:spacing w:before=\"400\" w:after=\"120\" w:line=\"276\" w:lineRule=\"auto\"/><w:outlineLvl w:val=\"1\"/></w:pPr>\
<w:rPr>{serif}<w:b/><w:bCs/><w:sz w:val=\"30\"/><w:szCs w:val=\"30\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading3\"><w:name w:val=\"heading 3\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>\
<w:uiPriority w:val=\"9\"/><w:unhideWhenUsed/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/>\
<w:spacing w:before=\"280\" w:after=\"80\" w:line=\"276\" w:lineRule=\"auto\"/><w:outlineLvl w:val=\"2\"/></w:pPr>\
<w:rPr>{serif}<w:b/><w:bCs/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>\
<w:uiPriority w:val=\"29\"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val=\"single\" w:sz=\"12\" w:space=\"8\" w:color=\"{rule}\"/></w:pBdr>\
<w:ind w:left=\"360\"/></w:pPr><w:rPr><w:color w:val=\"{secondary}\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"ListBullet\"><w:name w:val=\"List Bullet\"/><w:basedOn w:val=\"Normal\"/>\
<w:uiPriority w:val=\"99\"/><w:unhideWhenUsed/><w:pPr><w:spacing w:after=\"60\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"ListNumber\"><w:name w:val=\"List Number\"/><w:basedOn w:val=\"Normal\"/>\
<w:uiPriority w:val=\"99\"/><w:unhideWhenUsed/><w:pPr><w:spacing w:after=\"60\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"TaskList\"><w:name w:val=\"Task List\"/><w:basedOn w:val=\"Normal\"/>\
<w:qFormat/><w:pPr><w:spacing w:after=\"60\"/><w:ind w:left=\"360\" w:hanging=\"360\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Code\"><w:name w:val=\"Code\"/><w:basedOn w:val=\"Normal\"/>\
<w:qFormat/><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{shade}\"/><w:spacing w:after=\"160\" w:line=\"264\" w:lineRule=\"auto\"/>\
<w:ind w:left=\"120\" w:right=\"120\"/></w:pPr><w:rPr>{mono}<w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Header\"><w:name w:val=\"header\"/><w:basedOn w:val=\"Normal\"/><w:uiPriority w:val=\"99\"/>\
<w:unhideWhenUsed/><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
<w:rPr>{sans}<w:b/><w:bCs/><w:caps/><w:color w:val=\"{oxblood}\"/><w:spacing w:val=\"12\"/><w:sz w:val=\"15\"/><w:szCs w:val=\"15\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Footer\"><w:name w:val=\"footer\"/><w:basedOn w:val=\"Normal\"/><w:uiPriority w:val=\"99\"/>\
<w:unhideWhenUsed/><w:pPr><w:tabs><w:tab w:val=\"right\" w:pos=\"{TEXT_WIDTH}\"/></w:tabs><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
<w:rPr>{sans}<w:color w:val=\"{secondary}\"/><w:sz w:val=\"16\"/><w:szCs w:val=\"16\"/></w:rPr></w:style>\
<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:basedOn w:val=\"DefaultParagraphFont\"/>\
<w:uiPriority w:val=\"99\"/><w:unhideWhenUsed/><w:rPr><w:color w:val=\"{oxblood}\"/><w:u w:val=\"single\"/></w:rPr></w:style>\
</w:styles>"
        );
        out
    })
}
