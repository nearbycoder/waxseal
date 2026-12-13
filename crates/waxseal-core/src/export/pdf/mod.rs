//! PDF: US Letter, 1-inch margins, Newsreader body with Inter small print, fonts embedded as
//! subsets. Text is shaped with rustybuzz and broken into lines here; krilla writes the file.

mod fonts;
mod layout;
mod text;

use chrono::{Datelike, Timelike};
use krilla::action::LinkAction;
use krilla::annotation::{LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::{DateTime, Metadata};
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::{Document, SerializeSettings};

use self::fonts::FontBook;
use self::layout::{Galley, Op, RUNNING_HEAD, SMALL, style_for};
use self::text::{Line, Para, Shaper};
use super::markdown::{Block, Inline, Style};
use super::theme::{self, rgb as hex};
use super::{DocMeta, ExportError};

const PAGE_W: f32 = 612.0;
const PAGE_H: f32 = 792.0;
const MARGIN: f32 = 72.0;
const BODY_W: f32 = PAGE_W - 2.0 * MARGIN;
const BODY_H: f32 = PAGE_H - 2.0 * MARGIN;
/// Baselines of the running head (pages after the first) and the footer.
const HEAD_BASELINE: f32 = 46.0;
const FOOT_BASELINE: f32 = PAGE_H - 42.0;

const INK: [u8; 3] = hex(theme::INK);
const SECONDARY: [u8; 3] = hex(theme::SECONDARY);
const RULE: [u8; 3] = hex(theme::RULE);
const OXBLOOD: [u8; 3] = hex(theme::OXBLOOD);
const SHADE: [u8; 3] = hex(theme::SHADE);

pub(crate) fn render(title: &str, blocks: &[Block], meta: &DocMeta, compress: bool) -> Result<Vec<u8>, ExportError> {
    let note_upper = meta.header_note.to_uppercase();
    let system = fonts::system_fonts_from(|emit| {
        emit(title);
        emit(&meta.subtitle);
        emit(&note_upper);
        emit(&meta.footer);
        visit_text(blocks, emit);
    });
    match render_with(&system, title, blocks, meta, compress) {
        // A system font that cannot be embedded must not sink the export: those characters
        // become missing-glyph boxes instead.
        Err(_) if !system.is_empty() => render_with(&[], title, blocks, meta, compress),
        result => result,
    }
}

fn render_with(system: &[fonts::SystemFont], title: &str, blocks: &[Block], meta: &DocMeta, compress: bool) -> Result<Vec<u8>, ExportError> {
    let book = FontBook::new(system)?;
    let mut shaper = Shaper::new(&book);
    let galley = layout::build(&mut shaper, title, meta, blocks);
    let pages = layout::paginate(&galley, BODY_H);
    draw(&mut shaper, &galley, &pages, title, meta, compress)
}

fn draw(
    shaper: &mut Shaper<'_, '_>,
    galley: &Galley,
    pages: &[Vec<(f32, usize)>],
    title: &str,
    meta: &DocMeta,
    compress: bool,
) -> Result<Vec<u8>, ExportError> {
    let book = shaper.book();
    let settings = SerializeSettings { compress_content_streams: compress, ..SerializeSettings::default() };
    let mut document = Document::new_with(settings);
    let page_settings = PageSettings::from_wh(PAGE_W, PAGE_H).ok_or_else(|| ExportError::Render("bad page size".into()))?;

    let small = style_for(&SMALL, Style::default(), None);
    let footer = shaper.lines(&Para::new(meta.footer.trim(), small), BODY_W * 0.72);
    let note = meta.header_note.trim().to_uppercase();
    let running_head = shaper.lines(&Para::new(&note, style_for(&RUNNING_HEAD, Style::default(), None)), BODY_W);

    let mut headings = Vec::new();
    for (index, placements) in pages.iter().enumerate() {
        let mut page = document.start_page_with(page_settings.clone());
        let mut links: Vec<(Rect, String)> = Vec::new();
        let mut surface = page.surface();
        let mut last_fill: Option<[u8; 3]> = None;
        for &(y, k) in placements {
            let item = &galley.items[k];
            let top = MARGIN + y;
            if let Some((level, text)) = &item.outline {
                headings.push((*level, text.clone(), index, top));
            }
            for op in &item.ops {
                draw_op(&mut surface, book, op, MARGIN, top, &galley.links, &mut links, &mut last_fill);
            }
        }
        if index > 0
            && let Some(line) = running_head.first()
        {
            draw_line(&mut surface, book, line, MARGIN, HEAD_BASELINE, &[], &mut links, &mut last_fill);
        }
        for (i, line) in footer.iter().take(2).enumerate() {
            draw_line(&mut surface, book, line, MARGIN, FOOT_BASELINE + i as f32 * SMALL.leading, &[], &mut links, &mut last_fill);
        }
        let folio = format!("page {} of {}", index + 1, pages.len());
        if let Some(line) = shaper.lines(&Para::new(&folio, small), BODY_W).first() {
            draw_line(&mut surface, book, line, PAGE_W - MARGIN - line.width, FOOT_BASELINE, &[], &mut links, &mut last_fill);
        }
        surface.finish();
        for (rect, url) in links {
            page.add_annotation(LinkAnnotation::new(rect, Target::Action(LinkAction::new(url).into())).into());
        }
        page.finish();
    }

    if !headings.is_empty() {
        let mut outline = Outline::new();
        let mut i = 0;
        for node in outline_nodes(&headings, &mut i, 0) {
            outline.push_child(node);
        }
        document.set_outline(outline);
    }
    document.set_metadata(metadata(title, meta));
    document.finish().map_err(|e| ExportError::Render(format!("writing PDF: {e}")))
}

/// The text of every laid-out line, page by page (for tests).
#[cfg(test)]
pub(crate) fn page_lines(title: &str, blocks: &[Block], meta: &DocMeta) -> Vec<Vec<String>> {
    let note_upper = meta.header_note.to_uppercase();
    let system = fonts::system_fonts_from(|emit| {
        emit(title);
        emit(&meta.subtitle);
        emit(&note_upper);
        visit_text(blocks, emit);
    });
    let book = FontBook::new(&system).expect("fonts");
    let mut shaper = Shaper::new(&book);
    let galley = layout::build(&mut shaper, title, meta, blocks);
    let pages = layout::paginate(&galley, BODY_H);
    let line_text = |line: &Line| {
        let mut out = String::new();
        for piece in &line.pieces {
            let mut last = None;
            for glyph in &piece.glyphs {
                if last != Some(glyph.text_range.clone()) {
                    out.push_str(&piece.text[glyph.text_range.clone()]);
                    last = Some(glyph.text_range.clone());
                }
            }
        }
        out
    };
    pages
        .iter()
        .map(|placements| {
            placements
                .iter()
                .flat_map(|&(_, k)| &galley.items[k].ops)
                .filter_map(|op| match op {
                    Op::Text { line, .. } => Some(line_text(line)),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn outline_nodes(headings: &[(u8, String, usize, f32)], i: &mut usize, parent: u8) -> Vec<OutlineNode> {
    let mut nodes = Vec::new();
    while let Some((level, text, page, y)) = headings.get(*i) {
        if *level <= parent {
            break;
        }
        *i += 1;
        let mut node = OutlineNode::new(text.clone(), XyzDestination::new(*page, Point::from_xy(MARGIN, *y)));
        for child in outline_nodes(headings, i, *level) {
            node.push_child(child);
        }
        nodes.push(node);
    }
    nodes
}

fn metadata(title: &str, meta: &DocMeta) -> Metadata {
    let now = chrono::Utc::now();
    let date = DateTime::new(now.year().clamp(0, 9999) as u16)
        .month(now.month() as u8)
        .day(now.day() as u8)
        .hour(now.hour() as u8)
        .minute(now.minute() as u8)
        .second(now.second() as u8)
        .utc_offset_hour(0)
        .utc_offset_minute(0);
    let mut metadata = Metadata::new().creator("Waxseal".to_owned()).creation_date(date);
    if !title.is_empty() {
        metadata = metadata.title(title.to_owned());
    }
    if !meta.subtitle.trim().is_empty() {
        metadata = metadata.description(meta.subtitle.trim().to_owned());
    }
    metadata
}

fn fill(color: [u8; 3]) -> Fill {
    Fill { paint: rgb::Color::new(color[0], color[1], color[2]).into(), opacity: NormalizedF32::ONE, rule: Default::default() }
}

fn set_fill_cached(surface: &mut Surface<'_>, color: [u8; 3], last_fill: &mut Option<[u8; 3]>) {
    if *last_fill != Some(color) {
        surface.set_fill(Some(fill(color)));
        *last_fill = Some(color);
    }
}

fn fill_rect(surface: &mut Surface<'_>, x: f32, y: f32, w: f32, h: f32, color: [u8; 3], last_fill: &mut Option<[u8; 3]>) {
    let Some(rect) = Rect::from_xywh(x, y, w.max(0.01), h.max(0.01)) else {
        return;
    };
    let mut path = PathBuilder::new();
    path.push_rect(rect);
    if let Some(path) = path.finish() {
        set_fill_cached(surface, color, last_fill);
        surface.draw_path(&path);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_op(
    surface: &mut Surface<'_>,
    book: &FontBook<'_>,
    op: &Op,
    x0: f32,
    y0: f32,
    link_table: &[String],
    links: &mut Vec<(Rect, String)>,
    last_fill: &mut Option<[u8; 3]>,
) {
    match op {
        Op::Text { x, baseline, line } => draw_line(surface, book, line, x0 + x, y0 + baseline, link_table, links, last_fill),
        Op::Rect { x, y, w, h, color } => fill_rect(surface, x0 + x, y0 + y, *w, *h, *color, last_fill),
        Op::Check { x, y, size, done } => {
            checkbox(surface, x0 + x, y0 + y, *size, *done);
            *last_fill = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    surface: &mut Surface<'_>,
    book: &FontBook<'_>,
    line: &Line,
    x: f32,
    baseline: f32,
    link_table: &[String],
    links: &mut Vec<(Rect, String)>,
    last_fill: &mut Option<[u8; 3]>,
) {
    // (link, x0, x1, size) of the link run being collected.
    let mut open: Option<(u32, f32, f32, f32)> = None;
    let mut close = |open: &mut Option<(u32, f32, f32, f32)>| {
        if let Some((link, x0, x1, size)) = open.take()
            && let Some(url) = link_table.get(link as usize)
            && let Some(rect) = Rect::from_ltrb(x0, baseline - size * 0.82, x1, baseline + size * 0.26)
        {
            links.push((rect, url.clone()));
        }
    };
    for piece in &line.pieces {
        let face = book.face(piece.face);
        let size = piece.style.size;
        let px = x + piece.x;
        set_fill_cached(surface, piece.style.color, last_fill);
        surface.draw_glyphs(Point::from_xy(px, baseline), &piece.glyphs, face.pdf.clone(), &piece.text, size, false);
        if piece.style.strike {
            let (position, thickness) = face.strike;
            let h = (thickness * size).max(0.4);
            fill_rect(surface, px, baseline - position * size - h / 2.0, piece.width, h, piece.style.color, last_fill);
        }
        match (piece.style.link, &mut open) {
            (Some(link), Some((open_link, _, x1, _))) if *open_link == link => *x1 = px + piece.width,
            (Some(link), _) => {
                close(&mut open);
                open = Some((link, px, px + piece.width, size));
            }
            (None, _) => close(&mut open),
        }
    }
    close(&mut open);
}

fn checkbox(surface: &mut Surface<'_>, x: f32, y: f32, size: f32, done: bool) {
    let stroke = |color: [u8; 3], width: f32| Stroke {
        paint: rgb::Color::new(color[0], color[1], color[2]).into(),
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    surface.set_fill(None);
    if let Some(rect) = Rect::from_xywh(x, y, size, size) {
        let mut path = PathBuilder::new();
        path.push_rect(rect);
        if let Some(path) = path.finish() {
            surface.set_stroke(Some(stroke(SECONDARY, 0.7)));
            surface.draw_path(&path);
        }
    }
    if done {
        let mut path = PathBuilder::new();
        path.move_to(x + size * 0.2, y + size * 0.52);
        path.line_to(x + size * 0.42, y + size * 0.76);
        path.line_to(x + size * 0.82, y + size * 0.22);
        if let Some(path) = path.finish() {
            surface.set_stroke(Some(stroke(INK, 1.1)));
            surface.draw_path(&path);
        }
    }
    surface.set_stroke(None);
}

/// Streams all text of the blocks (and link targets) to `emit`, for picking fallback fonts
/// without copying the entire document into a single buffer.
fn visit_text(blocks: &[Block], emit: &mut dyn FnMut(&str)) {
    fn inlines(items: &[Inline], emit: &mut dyn FnMut(&str)) {
        for inline in items {
            match inline {
                Inline::Text(text, _) => emit(text),
                Inline::Link { url, content } => {
                    emit(url);
                    inlines(content, emit);
                }
                Inline::Break => {}
            }
        }
    }
    for block in blocks {
        match block {
            Block::Heading(_, items) | Block::Paragraph(items) => inlines(items, emit),
            Block::List { items, .. } => {
                for item in items {
                    visit_text(&item.blocks, emit);
                }
            }
            Block::Quote(blocks) => visit_text(blocks, emit),
            Block::Code(code) => emit(code),
            Block::Rule => {}
            Block::Table(table) => {
                for cell in table.header.iter().chain(table.rows.iter().flatten()) {
                    inlines(cell, emit);
                }
            }
        }
    }
}
