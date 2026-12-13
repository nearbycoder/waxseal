//! Blocks → a "galley" of items (lines, spaces, rules, table row slices), then pages.
//!
//! Each item has a height, drawing ops relative to its top-left corner and a flag saying
//! whether a page break may come before it. Paragraph lines carry widow/orphan control (no
//! single first or last line of a paragraph alone on a page), headings keep with the first
//! lines of what follows, table rows stay together and table headers repeat after a break.

use std::ops::Range;

use super::fonts::{Family, pick};
use super::text::{Line, Para, Shaped, Shaper, TextStyle};
use super::{BODY_W, INK, OXBLOOD, RULE, SECONDARY, SHADE};
use crate::export::DocMeta;
use crate::export::markdown::{Align, Block, Inline, ListItem, Style, Table, plain, safe_url};

#[derive(Clone, Copy, Debug)]
pub(super) struct Spec {
    pub family: Family,
    pub bold: bool,
    pub size: f32,
    pub leading: f32,
    pub color: [u8; 3],
    pub tracking: f32,
}

const fn spec(family: Family, bold: bool, size: f32, leading: f32, color: [u8; 3]) -> Spec {
    Spec { family, bold, size, leading, color, tracking: 0.0 }
}

pub(super) const BODY: Spec = spec(Family::Serif, false, 11.0, 16.0, INK);
const TITLE: Spec = spec(Family::Display, false, 24.0, 29.0, INK);
const NOTE: Spec = Spec { tracking: 0.09, ..spec(Family::Sans, true, 7.5, 11.0, OXBLOOD) };
const SUBTITLE: Spec = spec(Family::Sans, false, 9.0, 13.0, SECONDARY);
const H1: Spec = spec(Family::Display, false, 18.0, 23.0, INK);
const H2: Spec = spec(Family::Serif, true, 15.0, 19.0, INK);
const H3: Spec = spec(Family::Serif, true, 12.0, 16.0, INK);
const CODE: Spec = spec(Family::Mono, false, 9.0, 13.0, INK);
const CELL: Spec = spec(Family::Serif, false, 10.0, 14.0, INK);
const HEAD_CELL: Spec = Spec { tracking: 0.02, ..spec(Family::Sans, true, 8.0, 12.0, SECONDARY) };
pub(super) const SMALL: Spec = spec(Family::Sans, false, 8.0, 10.0, SECONDARY);
pub(super) const RUNNING_HEAD: Spec = Spec { tracking: 0.09, ..spec(Family::Sans, true, 7.0, 10.0, OXBLOOD) };

/// Marker column of list items.
const LIST_INDENT: f32 = 18.0;
/// Text indent of block quotes; the bar sits in this gutter.
const QUOTE_INDENT: f32 = 14.0;
const QUOTE_BAR: f32 = 1.5;
const CODE_PAD: f32 = 8.0;
const CELL_PAD_X: f32 = 5.0;
const CELL_PAD_Y: f32 = 3.5;

/// Drawing operations, positioned relative to the top-left of their item.
#[derive(Debug)]
pub(super) enum Op {
    Text { x: f32, baseline: f32, line: Line },
    Rect { x: f32, y: f32, w: f32, h: f32, color: [u8; 3] },
    Check { x: f32, y: f32, size: f32, done: bool },
}

#[derive(Debug, Default)]
pub(super) struct Item {
    pub height: f32,
    /// No page break may come before this item.
    pub keep: bool,
    /// Pure spacing, dropped at the top of a page.
    pub space: bool,
    pub ops: Vec<Op>,
    /// A heading: (level, title) for the PDF outline.
    pub outline: Option<(u8, String)>,
    /// The table header (index into `Galley::headers`) to repeat if this item starts a page.
    pub header: Option<usize>,
}

pub(super) struct Galley {
    pub items: Vec<Item>,
    /// Item ranges of table header rows.
    pub headers: Vec<Range<usize>>,
    /// Link targets, indexed by `TextStyle::link`.
    pub links: Vec<String>,
}

/// Where block content goes and how it looks.
#[derive(Clone, Debug)]
struct Ctx {
    x: f32,
    width: f32,
    /// x of the quote bars to draw beside this content.
    bars: Vec<f32>,
    /// Overrides the text colour (quotes, completed tasks).
    color: Option<[u8; 3]>,
    /// Inside a list item: tighter spacing.
    tight: bool,
    list_depth: usize,
}

pub(super) fn build(shaper: &mut Shaper<'_, '_>, title: &str, meta: &DocMeta, blocks: &[Block]) -> Galley {
    let mut b = Builder { shaper, items: Vec::with_capacity(blocks.len().saturating_mul(4).max(16)), headers: Vec::new(), links: Vec::new(), glue: false };
    let ctx = Ctx { x: 0.0, width: BODY_W, bars: Vec::new(), color: None, tight: false, list_depth: 0 };

    let note = meta.header_note.trim();
    let subtitle = meta.subtitle.trim();
    if !note.is_empty() {
        let para = Para::new(&note.to_uppercase(), style_for(&NOTE, Style::default(), None));
        b.lines(&para, &NOTE, &ctx, Vec::new(), None);
        b.space(9.0, &ctx);
        b.glue = true;
    }
    if !title.is_empty() {
        let para = Para::new(title, style_for(&TITLE, Style::default(), None));
        b.lines(&para, &TITLE, &ctx, Vec::new(), None);
        b.glue = true;
        if !subtitle.is_empty() {
            b.space(5.0, &ctx);
        }
    }
    if !subtitle.is_empty() {
        let para = Para::new(subtitle, style_for(&SUBTITLE, Style::default(), None));
        b.lines(&para, &SUBTITLE, &ctx, Vec::new(), None);
    }
    if !b.items.is_empty() {
        b.space(26.0, &ctx);
    }
    b.blocks(blocks, &ctx);
    Galley { items: b.items, headers: b.headers, links: b.links }
}

struct Builder<'s, 'b, 'a> {
    shaper: &'s mut Shaper<'b, 'a>,
    items: Vec<Item>,
    headers: Vec<Range<usize>>,
    links: Vec<String>,
    /// The next item must stay with the previous one (after headings and title lines).
    glue: bool,
}

/// Space (before, after) around a block.
fn spacing(block: &Block, ctx: &Ctx) -> (f32, f32) {
    match block {
        Block::Heading(1, _) => (26.0, 8.0),
        Block::Heading(2, _) => (20.0, 6.0),
        Block::Heading(..) => (14.0, 4.0),
        Block::Paragraph(_) | Block::List { .. } if ctx.tight => (0.0, 4.0),
        Block::Paragraph(_) | Block::List { .. } => (0.0, 8.0),
        Block::Quote(_) | Block::Code(_) => (4.0, 8.0),
        Block::Rule => (4.0, 4.0),
        Block::Table(_) => (6.0, 10.0),
    }
}

pub(super) fn style_for(spec: &Spec, style: Style, link: Option<u32>) -> TextStyle {
    let bold = spec.bold || style.bold;
    let (face, size) = if style.code { (pick(Family::Mono, bold, false), spec.size * 0.88) } else { (pick(spec.family, bold, style.italic), spec.size) };
    TextStyle { face, size, color: spec.color, tracking: spec.tracking, strike: style.strike, link }
}

impl Builder<'_, '_, '_> {
    fn push(&mut self, mut item: Item) {
        if !item.space {
            item.keep |= std::mem::take(&mut self.glue);
        } else {
            item.keep |= self.glue;
        }
        self.items.push(item);
    }

    /// Vertical space; consecutive plain spaces collapse to the larger one.
    fn space(&mut self, height: f32, ctx: &Ctx) {
        if height <= 0.0 {
            return;
        }
        let ops = bars(ctx, height);
        if ops.is_empty()
            && let Some(last) = self.items.last_mut()
            && last.space
            && last.ops.is_empty()
        {
            last.height = last.height.max(height);
            last.keep |= self.glue;
            return;
        }
        self.push(Item { height, space: true, ops, ..Item::default() });
    }

    fn link(&mut self, url: &str) -> u32 {
        self.links.push(url.trim().to_owned());
        (self.links.len() - 1) as u32
    }

    fn para(&mut self, inlines: &[Inline], spec: &Spec) -> Para {
        let mut para = Para::default();
        self.push_inlines(&mut para, inlines, spec, None);
        para
    }

    fn push_inlines(&mut self, para: &mut Para, inlines: &[Inline], spec: &Spec, link: Option<u32>) {
        for inline in inlines {
            match inline {
                Inline::Text(text, style) => {
                    let mut ts = style_for(spec, *style, link);
                    if link.is_some() {
                        ts.color = OXBLOOD;
                    }
                    para.push(text, ts);
                }
                Inline::Link { url, content } => {
                    let id = safe_url(url).then(|| self.link(url));
                    self.push_inlines(para, content, spec, id);
                    let text = plain(content);
                    let bare = url.strip_prefix("mailto:").unwrap_or(url);
                    if !url.trim().is_empty() && text.trim() != url.trim() && text.trim() != bare.trim() {
                        let quiet = TextStyle { color: SECONDARY, ..style_for(spec, Style::default(), None) };
                        para.push(" (", quiet);
                        para.push(url.trim(), TextStyle { link: id, ..quiet });
                        para.push(")", quiet);
                    }
                }
                Inline::Break => para.push("\n", style_for(spec, Style::default(), None)),
            }
        }
    }

    /// Recolours a paragraph (quotes, completed tasks); links keep their colour.
    fn recolor(para: &mut Para, color: Option<[u8; 3]>) {
        if let Some(color) = color {
            for (_, style) in &mut para.spans {
                if style.link.is_none() {
                    style.color = color;
                }
            }
        }
    }

    /// Lays out a paragraph as line items. `marker` ops are added to the first line, positioned
    /// relative to its baseline (their `y` is added to the baseline). Returns the number of lines.
    fn lines(&mut self, para: &Para, spec: &Spec, ctx: &Ctx, marker: Vec<Op>, outline: Option<(u8, String)>) -> usize {
        let lines = self.shaper.lines(para, ctx.width.max(24.0));
        let n = lines.len();
        let baseline = (spec.leading - spec.size) / 2.0 + 0.76 * spec.size;
        let mut marker = Some(marker);
        let mut outline = outline;
        if n == 0 {
            // An empty paragraph (e.g. a list item with no text) still shows its marker.
            let mut ops = bars(ctx, spec.leading);
            ops.extend(shift(marker.take().unwrap_or_default(), baseline));
            self.push(Item { height: spec.leading, ops, outline: outline.take(), ..Item::default() });
            return 0;
        }
        for (i, line) in lines.into_iter().enumerate() {
            let keep = i > 0 && (i == 1 || i + 1 == n);
            let mut ops = bars(ctx, spec.leading);
            if i == 0 {
                ops.extend(shift(marker.take().unwrap_or_default(), baseline));
            }
            let x = if line.rtl { ctx.x + (ctx.width - line.width).max(0.0) } else { ctx.x };
            ops.push(Op::Text { x, baseline, line });
            self.push(Item { height: spec.leading, keep, ops, outline: outline.take(), ..Item::default() });
        }
        n
    }

    fn blocks(&mut self, blocks: &[Block], ctx: &Ctx) {
        let mut after: Option<f32> = None;
        for block in blocks {
            let (before, next_after) = spacing(block, ctx);
            if let Some(after) = after {
                self.space(after.max(before), ctx);
            }
            self.block(block, ctx);
            after = Some(next_after);
        }
    }

    fn block(&mut self, block: &Block, ctx: &Ctx) {
        match block {
            Block::Heading(level, inlines) => {
                let spec = match level {
                    1 => H1,
                    2 => H2,
                    _ => H3,
                };
                if *level == 2 {
                    // Hairline above the section title.
                    let ops = vec![Op::Rect { x: ctx.x, y: 0.0, w: ctx.width, h: 0.6, color: RULE }];
                    self.push(Item { height: 11.0, ops, ..Item::default() });
                    self.glue = true;
                }
                let mut para = self.para(inlines, &spec);
                Self::recolor(&mut para, ctx.color);
                let title = plain(inlines).trim().to_owned();
                let outline = (!title.is_empty() && ctx.list_depth == 0).then_some((*level, title));
                self.lines(&para, &spec, ctx, Vec::new(), outline);
                self.glue = true;
            }
            Block::Paragraph(inlines) => {
                let mut para = self.para(inlines, &BODY);
                Self::recolor(&mut para, ctx.color);
                self.lines(&para, &BODY, ctx, Vec::new(), None);
            }
            Block::List { start, items } => self.list(*start, items, ctx),
            Block::Quote(blocks) => {
                let mut bars = ctx.bars.clone();
                bars.push(ctx.x + 1.0);
                let inner = Ctx { x: ctx.x + QUOTE_INDENT, width: (ctx.width - QUOTE_INDENT).max(48.0), bars, color: Some(SECONDARY), ..ctx.clone() };
                self.blocks(blocks, &inner);
            }
            Block::Code(code) => self.code(code, ctx),
            Block::Rule => {
                let mut ops = bars(ctx, 12.0);
                ops.push(Op::Rect { x: ctx.x, y: 6.0, w: ctx.width, h: 0.6, color: RULE });
                self.push(Item { height: 12.0, ops, ..Item::default() });
            }
            Block::Table(table) => self.table(table, ctx),
        }
    }

    fn list(&mut self, start: Option<u64>, items: &[ListItem], ctx: &Ctx) {
        let inner = Ctx { x: ctx.x + LIST_INDENT, width: (ctx.width - LIST_INDENT).max(48.0), tight: true, list_depth: ctx.list_depth + 1, ..ctx.clone() };
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.space(3.0, ctx);
            }
            let item_ctx = Ctx { color: if item.task == Some(true) { Some(SECONDARY) } else { inner.color }, ..inner.clone() };
            let marker = self.marker(start.map(|n| n.saturating_add(i as u64)), item.task, ctx);
            let (first, rest) = match item.blocks.split_first() {
                Some((Block::Paragraph(inlines), rest)) => (Some(inlines), rest),
                _ => (None, &item.blocks[..]),
            };
            match first {
                Some(inlines) => {
                    let mut para = self.para(inlines, &BODY);
                    Self::recolor(&mut para, item_ctx.color);
                    self.lines(&para, &BODY, &item_ctx, marker, None);
                }
                None => {
                    self.lines(&Para::default(), &BODY, &item_ctx, marker, None);
                }
            }
            if !rest.is_empty() {
                self.space(3.0, &item_ctx);
                self.blocks(rest, &item_ctx);
            }
        }
    }

    /// Bullet, number or checkbox for a list item, relative to the first line's baseline.
    fn marker(&mut self, number: Option<u64>, task: Option<bool>, ctx: &Ctx) -> Vec<Op> {
        if let Some(done) = task {
            let size = 7.6;
            return vec![Op::Check { x: ctx.x + 1.5, y: -size + 0.4, size, done }];
        }
        let (text, color): (std::borrow::Cow<'static, str>, [u8; 3]) = match number {
            Some(n) => (std::borrow::Cow::Owned(format!("{n}.")), INK),
            None => (std::borrow::Cow::Borrowed(if ctx.list_depth.is_multiple_of(2) { "\u{2022}" } else { "\u{2013}" }), SECONDARY),
        };
        let para = Para::new(&text, TextStyle { color, ..style_for(&BODY, Style::default(), None) });
        let Some(line) = self.shaper.lines(&para, LIST_INDENT * 4.0).into_iter().next() else {
            return Vec::new();
        };
        let x = match number {
            Some(_) => ctx.x + LIST_INDENT - 5.0 - line.width,
            None => ctx.x + 3.0,
        };
        vec![Op::Text { x, baseline: 0.0, line }]
    }

    fn code(&mut self, code: &str, ctx: &Ctx) {
        let para = Para::new(code, style_for(&CODE, Style::default(), None));
        let lines = self.shaper.lines(&para, (ctx.width - 2.0 * CODE_PAD).max(24.0));
        let shade = |h: f32| Op::Rect { x: ctx.x, y: 0.0, w: ctx.width, h, color: SHADE };
        let mut ops = bars(ctx, CODE_PAD * 0.75);
        ops.push(shade(CODE_PAD * 0.75));
        self.push(Item { height: CODE_PAD * 0.75, ops, ..Item::default() });
        let n = lines.len();
        let baseline = (CODE.leading - CODE.size) / 2.0 + 0.76 * CODE.size;
        for (i, line) in lines.into_iter().enumerate() {
            let mut ops = bars(ctx, CODE.leading);
            ops.push(shade(CODE.leading));
            ops.push(Op::Text { x: ctx.x + CODE_PAD, baseline, line });
            let keep = i < 2 || i + 1 == n;
            self.push(Item { height: CODE.leading, keep, ops, ..Item::default() });
        }
        let mut ops = bars(ctx, CODE_PAD * 0.75);
        ops.push(shade(CODE_PAD * 0.75));
        self.push(Item { height: CODE_PAD * 0.75, keep: true, ops, ..Item::default() });
    }

    fn table(&mut self, table: &Table, ctx: &Ctx) {
        let cols = table.columns();
        if cols == 0 {
            return;
        }
        // Shape every cell once and reuse the shaped paragraphs for both width calculation
        // and final line breaking.
        let has_header = !table.header.is_empty();
        let header: Vec<Shaped> = if has_header {
            (0..cols)
                .map(|c| {
                    let para = self.cell_para(table.header.get(c), &HEAD_CELL, ctx);
                    self.shaper.shape(&para)
                })
                .collect()
        } else {
            Vec::new()
        };
        let rows: Vec<Vec<Shaped>> = table
            .rows
            .iter()
            .map(|row| {
                (0..cols)
                    .map(|c| {
                        let para = self.cell_para(row.get(c), &CELL, ctx);
                        self.shaper.shape(&para)
                    })
                    .collect()
            })
            .collect();
        let widths = column_widths(cols, &header, &rows, ctx.width);

        let header_start = self.items.len();
        if has_header {
            self.row(table, &header, &widths, ctx, RowKind::Header, None);
        }
        let header_range = header_start..self.items.len();
        let header_id = (!header_range.is_empty()).then(|| {
            self.headers.push(header_range);
            self.headers.len() - 1
        });
        let count = rows.len();
        for (i, row) in rows.iter().enumerate() {
            let kind = match (i, header_id.is_some(), i + 1 == count) {
                (0, true, last) => RowKind::FirstAfterHeader { last },
                (0, false, last) => RowKind::First { last },
                (_, _, true) => RowKind::Last,
                _ => RowKind::Middle,
            };
            self.row(table, row, &widths, ctx, kind, header_id);
        }
    }

    fn cell_para(&mut self, cell: Option<&Vec<Inline>>, spec: &Spec, ctx: &Ctx) -> Para {
        let mut para = self.para(cell.map(Vec::as_slice).unwrap_or(&[]), spec);
        Self::recolor(&mut para, ctx.color.filter(|_| spec.color == INK));
        para
    }

    fn row(&mut self, table: &Table, cells: &[Shaped], widths: &[f32], ctx: &Ctx, kind: RowKind, header: Option<usize>) {
        let spec = if kind == RowKind::Header { HEAD_CELL } else { CELL };
        let cell_lines: Vec<Vec<Line>> = cells.iter().zip(widths).map(|(shaped, w)| shaped.lines((w - 2.0 * CELL_PAD_X).max(8.0))).collect();
        let n = cell_lines.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let baseline = (spec.leading - spec.size) / 2.0 + 0.76 * spec.size;
        let table_w: f32 = widths.iter().sum();
        let (top_rule, bottom_rule) = match kind {
            RowKind::Header => (Some(0.9), None),
            RowKind::First { last } => (Some(0.9), last.then_some(0.9)),
            RowKind::FirstAfterHeader { last } => (Some(0.6), last.then_some(0.9)),
            RowKind::Middle => (Some(0.4), None),
            RowKind::Last => (Some(0.4), Some(0.9)),
        };
        let mut lines: Vec<std::vec::IntoIter<Line>> = cell_lines.into_iter().map(Vec::into_iter).collect();
        for slice in 0..n {
            let first = slice == 0;
            let last = slice + 1 == n;
            let top = if first { CELL_PAD_Y } else { 0.0 };
            let height = spec.leading + top + if last { CELL_PAD_Y } else { 0.0 };
            let mut ops = bars(ctx, height);
            if first && let Some(t) = top_rule {
                ops.push(Op::Rect { x: ctx.x, y: 0.0, w: table_w, h: t, color: RULE });
            }
            let mut x = ctx.x;
            for (c, w) in widths.iter().enumerate() {
                if let Some(line) = lines[c].next() {
                    let inner = w - 2.0 * CELL_PAD_X;
                    let offset = match (table.align(c), line.rtl) {
                        (Align::Right, _) | (Align::Left, true) => inner - line.width,
                        (Align::Center, _) => (inner - line.width) / 2.0,
                        (Align::Left, false) => 0.0,
                    };
                    ops.push(Op::Text { x: x + CELL_PAD_X + offset.max(0.0), baseline: top + baseline, line });
                }
                x += w;
            }
            if last && let Some(t) = bottom_rule {
                ops.push(Op::Rect { x: ctx.x, y: height - t, w: table_w, h: t, color: RULE });
            }
            // Rows of up to six lines stay together; longer ones may break, but not after
            // their first or before their last line. A header stays with the first row.
            let keep = if first { matches!(kind, RowKind::FirstAfterHeader { .. }) } else { n <= 6 || slice == 1 || last || kind == RowKind::Header };
            let header = if kind == RowKind::Header { None } else { header };
            self.push(Item { height, keep, ops, header, ..Item::default() });
        }
    }
}

/// Column widths: natural widths if they fit, otherwise shared out above each column's
/// longest word in proportion to how much more it would like.
fn column_widths(cols: usize, header: &[Shaped], rows: &[Vec<Shaped>], avail: f32) -> Vec<f32> {
    let mut natural = vec![0.0f32; cols];
    let mut minimum = vec![0.0f32; cols];
    let all_rows = std::iter::once(header).filter(|h| !h.is_empty()).chain(rows.iter().map(Vec::as_slice));
    for row in all_rows {
        for (c, shaped) in row.iter().enumerate() {
            natural[c] = natural[c].max(shaped.natural_width() + 2.0 * CELL_PAD_X);
            minimum[c] = minimum[c].max(shaped.min_width().min(avail / 3.0) + 2.0 * CELL_PAD_X);
        }
    }
    for c in 0..cols {
        minimum[c] = minimum[c].max(24.0);
        natural[c] = natural[c].max(minimum[c]);
    }
    let total_natural: f32 = natural.iter().sum();
    if total_natural <= avail {
        // Spread the spare room evenly so the table spans the measure.
        let extra = (avail - total_natural) / cols as f32;
        return natural.iter().map(|w| w + extra).collect();
    }
    let total_min: f32 = minimum.iter().sum();
    if total_min >= avail {
        return minimum.iter().map(|w| w * avail / total_min).collect();
    }
    let want: f32 = natural.iter().zip(&minimum).map(|(n, m)| n - m).sum();
    let spare = avail - total_min;
    natural.iter().zip(&minimum).map(|(n, m)| m + (n - m) * spare / want.max(0.01)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowKind {
    Header,
    First { last: bool },
    FirstAfterHeader { last: bool },
    Middle,
    Last,
}

/// Quote bars for an item of `height`.
fn bars(ctx: &Ctx, height: f32) -> Vec<Op> {
    ctx.bars.iter().map(|&x| Op::Rect { x, y: 0.0, w: QUOTE_BAR, h: height, color: RULE }).collect()
}

/// Moves ops positioned relative to a baseline to item coordinates.
fn shift(ops: Vec<Op>, baseline: f32) -> Vec<Op> {
    ops.into_iter()
        .map(|op| match op {
            Op::Text { x, baseline: b, line } => Op::Text { x, baseline: b + baseline, line },
            Op::Rect { x, y, w, h, color } => Op::Rect { x, y: y + baseline, w, h, color },
            Op::Check { x, y, size, done } => Op::Check { x, y: y + baseline, size, done },
        })
        .collect()
}

/// Distributes items over pages of `height`: placements of (y, item index) per page.
pub(super) fn paginate(galley: &Galley, height: f32) -> Vec<Vec<(f32, usize)>> {
    let items = &galley.items;
    let mut pages = Vec::new();
    let mut i = 0;
    loop {
        while i < items.len() && items[i].space {
            i += 1;
        }
        if i >= items.len() {
            break;
        }
        let mut placed: Vec<(f32, usize)> = Vec::new();
        let mut y = 0.0;
        if !pages.is_empty()
            && let Some(h) = items[i].header
        {
            for k in galley.headers[h].clone() {
                placed.push((y, k));
                y += items[k].height;
            }
        }
        let repeated = placed.len();
        let start = i;
        let mut last_break: Option<usize> = None;
        while i < items.len() {
            let item = &items[i];
            if i > start && !item.keep {
                last_break = Some(i);
            }
            // Invisible spacing may hang below the last line; anything drawn may not.
            let invisible = item.space && item.ops.is_empty();
            if i > start && y + item.height > height + 0.01 && !invisible {
                let at = last_break.unwrap_or(i);
                placed.truncate(repeated + (at - start));
                i = at;
                break;
            }
            placed.push((y, i));
            y += item.height;
            i += 1;
        }
        // Spacing at the bottom of a page is not drawn anyway; drop it from the placements.
        while placed.last().is_some_and(|&(_, k)| items[k].space && items[k].ops.is_empty()) {
            placed.pop();
        }
        pages.push(placed);
    }
    if pages.is_empty() {
        pages.push(Vec::new());
    }
    pages
}
