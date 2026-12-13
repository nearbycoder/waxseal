//! Markdown → a small block/inline model shared by every exporter.
//!
//! The model only knows what the exporters render: headings, paragraphs, lists (with task
//! items), block quotes, code blocks, rules and tables, with bold/italic/code/strikethrough
//! text, links and hard line breaks. Everything else degrades to text. Container nesting is
//! capped at [`MAX_NESTING`] (deeper content is flattened into its parent) so the exporters,
//! which walk the tree recursively, have bounded depth whatever the input.

use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Lists and quotes nested deeper than this are flattened into their parent.
pub(crate) const MAX_NESTING: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Inline {
    Text(String, Style),
    /// `content` never contains another link.
    Link {
        url: String,
        content: Vec<Inline>,
    },
    Break,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Table {
    pub aligns: Vec<Align>,
    pub header: Vec<Vec<Inline>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

impl Table {
    /// Number of columns: the widest of the header, the alignment row and any body row.
    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).chain([self.header.len(), self.aligns.len()]).max().unwrap_or(0)
    }

    pub fn align(&self, col: usize) -> Align {
        self.aligns.get(col).copied().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListItem {
    /// `Some(checked)` for a GitHub task list item.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Block {
    /// Level 1–3 (deeper headings are reported as 3).
    Heading(u8, Vec<Inline>),
    Paragraph(Vec<Inline>),
    /// `start` is `Some(first number)` for an ordered list.
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Quote(Vec<Block>),
    /// A fenced or indented code block, without its trailing newline.
    Code(String),
    Rule,
    Table(Table),
}

/// Parses `markdown`. `smart` turns straight quotes, `--` and `...` into typographic
/// punctuation (used for the rich formats, not for plain text).
pub(crate) fn parse(markdown: &str, smart: bool) -> Vec<Block> {
    let mut options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    if smart {
        options |= Options::ENABLE_SMART_PUNCTUATION;
    }
    let mut builder = Builder::default();
    for event in Parser::new_ext(markdown, options) {
        builder.event(event);
    }
    builder.finish()
}

/// The text of some inlines with all markup removed (links keep their text only).
pub(crate) fn plain(inlines: &[Inline]) -> String {
    let mut out = String::with_capacity(plain_byte_len(inlines));
    plain_into(inlines, &mut out);
    out
}

fn plain_byte_len(inlines: &[Inline]) -> usize {
    let mut len = 0usize;
    for inline in inlines {
        match inline {
            Inline::Text(text, _) => len += text.len(),
            Inline::Link { content, .. } => len += plain_byte_len(content),
            Inline::Break => len += 1,
        }
    }
    len
}

/// Number of Unicode scalar values across `inlines` without allocating a flattened string.
pub(crate) fn plain_char_count(inlines: &[Inline]) -> usize {
    let mut count = 0usize;
    for inline in inlines {
        match inline {
            Inline::Text(text, _) => count += text.chars().count(),
            Inline::Link { content, .. } => count += plain_char_count(content),
            Inline::Break => count += 1,
        }
    }
    count
}

fn plain_into(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(text, _) => out.push_str(text),
            Inline::Link { content, .. } => plain_into(content, out),
            Inline::Break => out.push('\n'),
        }
    }
}

/// Removes characters that are not allowed in XML 1.0 (and are never useful in a document):
/// C0 controls other than tab and newline, and the non-characters U+FFFE/U+FFFF. Carriage
/// returns become newlines.
pub(crate) fn clean_text(text: &str) -> std::borrow::Cow<'_, str> {
    let bad = |c: char| (c < ' ' && c != '\t' && c != '\n') || c == '\u{FFFE}' || c == '\u{FFFF}';
    if !text.contains(bad) {
        return text.into();
    }
    text.chars()
        .filter_map(|c| match c {
            '\r' => Some('\n'),
            c if bad(c) => None,
            c => Some(c),
        })
        .collect::<String>()
        .into()
}

/// Whether a link target is safe to make clickable. Anything else (`javascript:`, `file:`,
/// relative paths) is rendered as text only.
pub(crate) fn safe_url(url: &str) -> bool {
    let url = url.trim();
    let bytes = url.as_bytes();
    let has_safe_scheme = [b"http://".as_slice(), b"https://".as_slice(), b"mailto:".as_slice(), b"tel:".as_slice()]
        .iter()
        .any(|p| bytes.len() >= p.len() && bytes[..p.len()].eq_ignore_ascii_case(p));
    has_safe_scheme && !url.chars().any(|c| c.is_control() || c == ' ')
}

/// Whether the first strongly directional character of `text` is right-to-left.
pub(crate) fn is_rtl(text: &str) -> bool {
    strong_dir(text).unwrap_or(false)
}

/// Whether the first strongly directional character across `inlines` is right-to-left,
/// without allocating a flattened string.
pub(crate) fn is_rtl_inlines(inlines: &[Inline]) -> bool {
    strong_dir_inlines(inlines).unwrap_or(false)
}

fn strong_dir(text: &str) -> Option<bool> {
    use unicode_bidi::BidiClass::{AL, L, R};
    for c in text.chars() {
        match unicode_bidi::bidi_class(c) {
            L => return Some(false),
            R | AL => return Some(true),
            _ => {}
        }
    }
    None
}

fn strong_dir_inlines(inlines: &[Inline]) -> Option<bool> {
    for inline in inlines {
        match inline {
            Inline::Text(text, _) => {
                if let Some(dir) = strong_dir(text) {
                    return Some(dir);
                }
            }
            Inline::Link { content, .. } => {
                if let Some(dir) = strong_dir_inlines(content) {
                    return Some(dir);
                }
            }
            Inline::Break => {}
        }
    }
    None
}

/// Lowercase letters, digits and spaces of some text, for loose title comparison.
pub(crate) fn normalized(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        if word.is_ascii() {
            for b in word.bytes() {
                out.push(b.to_ascii_lowercase() as char);
            }
        } else {
            for c in word.chars() {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

/// Splits the document title off the body. If the body starts with a level-1 heading that
/// repeats `title` it is dropped; if `title` is empty, a leading level-1 heading becomes it.
pub(crate) fn take_title(mut blocks: Vec<Block>, title: &str) -> (String, Vec<Block>) {
    if let Some(Block::Heading(1, inlines)) = blocks.first() {
        let heading = plain(inlines);
        if title.trim().is_empty() {
            blocks.remove(0);
            return (heading.trim().to_owned(), blocks);
        }
        if normalized(&heading) == normalized(title) {
            blocks.remove(0);
        }
    }
    (title.trim().to_owned(), blocks)
}

// ---------------------------------------------------------------------------------------------

#[derive(Debug)]
enum FrameKind {
    Root,
    Quote,
    List { start: Option<u64>, items: Vec<ListItem> },
    Item { task: Option<bool> },
}

#[derive(Debug)]
struct Frame {
    kind: FrameKind,
    blocks: Vec<Block>,
    /// Too deep to keep as its own container: on close its content joins the parent.
    flattened: bool,
}

#[derive(Debug)]
enum InlineTarget {
    Paragraph,
    /// A paragraph opened implicitly by inline content in a tight list item.
    Implicit,
    Heading(u8),
    Cell,
    Html,
}

#[derive(Debug)]
struct InlineCtx {
    target: InlineTarget,
    items: Vec<Inline>,
    link: Option<(String, Vec<Inline>)>,
}

#[derive(Debug, Default)]
struct TableBuild {
    table: Table,
    row: Vec<Vec<Inline>>,
}

#[derive(Debug)]
struct Builder {
    frames: Vec<Frame>,
    inline: Option<InlineCtx>,
    code: Option<String>,
    table: Option<TableBuild>,
    strong: u32,
    emphasis: u32,
    strike: u32,
    code_depth: u32,
    html_comment: bool,
}

impl Default for Builder {
    fn default() -> Self {
        let mut frames = Vec::with_capacity(6);
        frames.push(Frame { kind: FrameKind::Root, blocks: Vec::with_capacity(16), flattened: false });
        Builder { frames, inline: None, code: None, table: None, strong: 0, emphasis: 0, strike: 0, code_depth: 0, html_comment: false }
    }
}

impl Builder {
    fn style(&self) -> Style {
        Style { bold: self.strong > 0, italic: self.emphasis > 0, code: self.code_depth > 0, strike: self.strike > 0 }
    }

    /// Container depth (lists and quotes) of the innermost frame.
    fn nesting(&self) -> usize {
        self.frames.iter().filter(|f| matches!(f.kind, FrameKind::Quote | FrameKind::List { .. }) && !f.flattened).count()
    }

    fn push_block(&mut self, block: Block) {
        if let Some(table) = &mut self.table {
            // Block content inside a table cell cannot happen in CommonMark; keep the text.
            if let Block::Paragraph(inlines) = block {
                table.row.push(inlines);
            }
            return;
        }
        self.frames.last_mut().expect("root frame").blocks.push(block);
    }

    fn open_inline(&mut self, target: InlineTarget) {
        self.close_inline();
        self.inline = Some(InlineCtx { target, items: Vec::new(), link: None });
    }

    fn close_inline(&mut self) {
        let Some(mut ctx) = self.inline.take() else {
            return;
        };
        if let Some((url, content)) = ctx.link.take() {
            push_inline(&mut ctx.items, Inline::Link { url, content });
        }
        trim_inlines(&mut ctx.items);
        match ctx.target {
            InlineTarget::Heading(level) => {
                if !ctx.items.is_empty() {
                    self.push_block(Block::Heading(level, ctx.items));
                }
            }
            InlineTarget::Cell => {
                if let Some(table) = &mut self.table {
                    table.row.push(ctx.items);
                }
            }
            InlineTarget::Paragraph | InlineTarget::Implicit | InlineTarget::Html => {
                if !ctx.items.is_empty() {
                    self.push_block(Block::Paragraph(ctx.items));
                }
            }
        }
    }

    /// Adds inline content, opening an implicit paragraph if needed.
    fn inline(&mut self, inline: Inline) {
        if self.inline.is_none() {
            self.inline = Some(InlineCtx { target: InlineTarget::Implicit, items: Vec::new(), link: None });
        }
        let ctx = self.inline.as_mut().expect("inline context");
        match &mut ctx.link {
            Some((_, content)) => push_inline(content, inline),
            None => push_inline(&mut ctx.items, inline),
        }
    }

    fn text(&mut self, text: &str) {
        let text = clean_text(text);
        if text.is_empty() {
            return;
        }
        let style = self.style();
        self.inline(Inline::Text(text.into_owned(), style));
    }

    fn open_frame(&mut self, kind: FrameKind) {
        self.close_inline();
        let deep = matches!(kind, FrameKind::Quote | FrameKind::List { .. }) && self.nesting() >= MAX_NESTING;
        let parent_flattened = matches!(kind, FrameKind::Item { .. }) && self.frames.last().is_some_and(|f| f.flattened);
        self.frames.push(Frame { kind, blocks: Vec::new(), flattened: deep || parent_flattened });
    }

    fn close_frame(&mut self) {
        self.close_inline();
        if self.frames.len() <= 1 {
            return; // unbalanced end tag; never pop the root
        }
        let frame = self.frames.pop().expect("frame");
        let parent = self.frames.last_mut().expect("root frame");
        if frame.flattened {
            if let FrameKind::List { items, .. } = frame.kind {
                for item in items {
                    parent.blocks.extend(item.blocks);
                }
            }
            parent.blocks.extend(frame.blocks);
            return;
        }
        match frame.kind {
            FrameKind::Root => {}
            FrameKind::Quote => parent.blocks.push(Block::Quote(frame.blocks)),
            FrameKind::List { start, items } => parent.blocks.push(Block::List { start, items }),
            FrameKind::Item { task } => {
                let item = ListItem { task, blocks: frame.blocks };
                match &mut parent.kind {
                    FrameKind::List { items, .. } => items.push(item),
                    _ => parent.blocks.extend(item.blocks),
                }
            }
        }
    }

    fn event(&mut self, event: Event<'_>) {
        if let Some(code) = &mut self.code {
            match event {
                Event::Text(text) => code.push_str(&clean_text(&text)),
                Event::End(TagEnd::CodeBlock) => {
                    let mut code = self.code.take().unwrap_or_default();
                    while code.ends_with('\n') {
                        code.pop();
                    }
                    self.push_block(Block::Code(code));
                }
                _ => {}
            }
            return;
        }
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            Event::Code(text) => {
                self.code_depth += 1;
                self.text(&text);
                self.code_depth -= 1;
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => self.text(&text),
            Event::Html(html) => {
                // Raw block HTML is shown as text, line by line (comments are dropped).
                let line = html.trim_end_matches('\n');
                let trimmed = line.trim();
                if self.html_comment || trimmed.starts_with("<!--") {
                    self.html_comment = !trimmed.contains("-->");
                    return;
                }
                if self.inline.as_ref().is_some_and(|c| !c.items.is_empty()) {
                    self.inline(Inline::Break);
                }
                self.text(line);
            }
            Event::InlineHtml(html) => {
                if is_br_tag(&html) {
                    self.inline(Inline::Break);
                } else if !html.trim_start().starts_with("<!--") {
                    self.text(&html);
                }
            }
            Event::FootnoteReference(label) => self.text(&format!("[{label}]")),
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.inline(Inline::Break),
            Event::Rule => {
                self.close_inline();
                self.push_block(Block::Rule);
            }
            Event::TaskListMarker(checked) => {
                if let Some(FrameKind::Item { task }) = self.frames.iter_mut().rev().map(|f| &mut f.kind).find(|k| matches!(k, FrameKind::Item { .. })) {
                    *task = Some(checked);
                }
            }
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                if self.table.is_none() {
                    self.open_inline(InlineTarget::Paragraph);
                }
            }
            Tag::Heading { level, .. } => {
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                };
                self.open_inline(InlineTarget::Heading(level));
            }
            Tag::BlockQuote(_) => self.open_frame(FrameKind::Quote),
            Tag::CodeBlock(_) => {
                self.close_inline();
                self.code = Some(String::new());
            }
            Tag::HtmlBlock => self.open_inline(InlineTarget::Html),
            Tag::List(start) => self.open_frame(FrameKind::List { start, items: Vec::new() }),
            Tag::Item => self.open_frame(FrameKind::Item { task: None }),
            Tag::Table(aligns) => {
                self.close_inline();
                let aligns = aligns
                    .into_iter()
                    .map(|a| match a {
                        Alignment::Center => Align::Center,
                        Alignment::Right => Align::Right,
                        Alignment::Left | Alignment::None => Align::Left,
                    })
                    .collect();
                self.table = Some(TableBuild { table: Table { aligns, ..Table::default() }, row: Vec::new() });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(table) = &mut self.table {
                    table.row.clear();
                }
            }
            Tag::TableCell => self.open_inline(InlineTarget::Cell),
            Tag::Emphasis => self.emphasis += 1,
            Tag::Strong => self.strong += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => {
                if self.inline.is_none() {
                    self.inline = Some(InlineCtx { target: InlineTarget::Implicit, items: Vec::new(), link: None });
                }
                let ctx = self.inline.as_mut().expect("inline context");
                if let Some((url, content)) = ctx.link.take() {
                    push_inline(&mut ctx.items, Inline::Link { url, content });
                }
                ctx.link = Some((clean_text(&dest_url).trim().to_owned(), Vec::new()));
            }
            // Images: their alt text arrives as text events and is kept as text.
            Tag::Image { .. } => {}
            Tag::FootnoteDefinition(_) | Tag::DefinitionList | Tag::DefinitionListTitle | Tag::DefinitionListDefinition | Tag::MetadataBlock(_) => {
                self.open_inline(InlineTarget::Paragraph)
            }
            Tag::Superscript | Tag::Subscript => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::HtmlBlock
            | TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::MetadataBlock(_) => self.close_inline(),
            TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item => self.close_frame(),
            TagEnd::CodeBlock => {}
            TagEnd::Table => {
                self.close_inline();
                if let Some(build) = self.table.take() {
                    self.push_block(Block::Table(build.table));
                }
            }
            TagEnd::TableHead => {
                self.close_inline();
                if let Some(table) = &mut self.table {
                    table.table.header = std::mem::take(&mut table.row);
                }
            }
            TagEnd::TableRow => {
                self.close_inline();
                if let Some(table) = &mut self.table {
                    let row = std::mem::take(&mut table.row);
                    table.table.rows.push(row);
                }
            }
            TagEnd::TableCell => self.close_inline(),
            TagEnd::Emphasis => self.emphasis = self.emphasis.saturating_sub(1),
            TagEnd::Strong => self.strong = self.strong.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => {
                if let Some(ctx) = &mut self.inline
                    && let Some((url, mut content)) = ctx.link.take()
                {
                    trim_inlines(&mut content);
                    if content.is_empty() {
                        content.push(Inline::Text(url.clone(), Style::default()));
                    }
                    push_inline(&mut ctx.items, Inline::Link { url, content });
                }
            }
            TagEnd::Image | TagEnd::Superscript | TagEnd::Subscript => {}
        }
    }

    fn finish(mut self) -> Vec<Block> {
        if let Some(code) = self.code.take() {
            self.push_block(Block::Code(code));
        }
        self.close_inline();
        if let Some(build) = self.table.take() {
            self.push_block(Block::Table(build.table));
        }
        while self.frames.len() > 1 {
            self.close_frame();
        }
        self.frames.pop().map(|f| f.blocks).unwrap_or_default()
    }
}

/// Appends an inline, merging adjacent text with the same style.
fn push_inline(items: &mut Vec<Inline>, inline: Inline) {
    if let Inline::Text(text, style) = &inline
        && let Some(Inline::Text(last, last_style)) = items.last_mut()
        && last_style == style
    {
        last.push_str(text);
        return;
    }
    items.push(inline);
}

/// Checks whether an inline HTML snippet is `<br>`, `<br/>`, or `</br>` ignoring ASCII
/// case and whitespace, without heap-allocating.
fn is_br_tag(html: &str) -> bool {
    let mut buf = [0u8; 6];
    let mut n = 0usize;
    for c in html.chars() {
        if c.is_whitespace() {
            continue;
        }
        if !c.is_ascii() || n >= buf.len() {
            return false;
        }
        buf[n] = (c as u8).to_ascii_lowercase();
        n += 1;
    }
    matches!(&buf[..n], b"<br>" | b"<br/>" | b"</br>")
}

/// Drops leading/trailing whitespace and breaks of a paragraph.
fn trim_inlines(items: &mut Vec<Inline>) {
    while matches!(items.last(), Some(Inline::Break)) {
        items.pop();
    }
    let leading_breaks = items.iter().take_while(|i| matches!(i, Inline::Break)).count();
    if leading_breaks > 0 {
        items.drain(..leading_breaks);
    }
    if let Some(Inline::Text(text, _)) = items.first_mut() {
        let lead = text.len() - text.trim_start().len();
        if lead > 0 {
            text.drain(..lead);
        }
    }
    if let Some(Inline::Text(text, _)) = items.last_mut() {
        text.truncate(text.trim_end().len());
    }
    items.retain(|i| !matches!(i, Inline::Text(t, _) if t.is_empty()));
}
