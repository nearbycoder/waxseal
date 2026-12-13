//! Paragraph text for the PDF: itemizing (style, font fallback, bidi level), shaping with
//! rustybuzz, line breaking (UAX #14, with forced breaks at grapheme boundaries inside
//! words too long for the line) and visual reordering of right-to-left runs.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use krilla::text::{GlyphId, KrillaGlyph};
use rustybuzz::{Direction, Script, ShapePlan, UnicodeBuffer};
use unicode_bidi::{BidiClass, ParagraphBidiInfo};
use unicode_linebreak::BreakOpportunity;
use unicode_segmentation::UnicodeSegmentation;

use super::fonts::{FaceId, FontBook};

/// Hard line breaks are stored as U+2028 (a mandatory break that is neutral for bidi).
pub(super) const LINE_SEPARATOR: char = '\u{2028}';

/// Tolerance for width comparisons, in points.
const EPS: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TextStyle {
    pub face: FaceId,
    pub size: f32,
    pub color: [u8; 3],
    /// Extra space after each glyph, in em.
    pub tracking: f32,
    pub strike: bool,
    /// Index into the document's link table.
    pub link: Option<u32>,
}

/// Paragraph text with styled spans that cover it contiguously.
#[derive(Clone, Debug, Default)]
pub(super) struct Para {
    pub text: String,
    pub spans: Vec<(Range<usize>, TextStyle)>,
}

impl Para {
    pub fn new(text: &str, style: TextStyle) -> Self {
        let mut para = Para::default();
        para.push(text, style);
        para
    }

    /// Appends text; newlines become hard breaks, tabs spaces, other controls are dropped.
    pub fn push(&mut self, text: &str, style: TextStyle) {
        let start = self.text.len();
        for c in text.chars() {
            match c {
                '\n' => self.text.push(LINE_SEPARATOR),
                '\t' => self.text.push(' '),
                c if c.is_control() => {}
                c => self.text.push(c),
            }
        }
        let end = self.text.len();
        if end == start {
            return;
        }
        match self.spans.last_mut() {
            Some((range, last)) if *last == style && range.end == start => range.end = end,
            _ => self.spans.push((start..end, style)),
        }
    }
}

/// A laid-out line: pieces in visual order, x relative to the line start.
#[derive(Debug)]
pub(super) struct Line {
    pub width: f32,
    pub pieces: Vec<Piece>,
    /// The paragraph's base direction is right-to-left.
    pub rtl: bool,
}

/// Glyphs of one face and style, drawn in one go.
#[derive(Debug)]
pub(super) struct Piece {
    pub x: f32,
    pub width: f32,
    pub face: FaceId,
    pub style: TextStyle,
    pub glyphs: Vec<KrillaGlyph>,
    /// The paragraph text; glyph text ranges index into it.
    pub text: Rc<str>,
}

#[derive(Clone, Copy, Debug)]
struct Glyph {
    id: u32,
    /// Byte range of the cluster in the paragraph text.
    start: usize,
    end: usize,
    /// In em.
    advance: f32,
    x_offset: f32,
    y_offset: f32,
}

#[derive(Debug)]
struct Run {
    range: Range<usize>,
    glyphs: Range<usize>,
    face: FaceId,
    style: TextStyle,
    level: u8,
}

/// A shaped paragraph, ready to be broken into lines of any width.
pub(super) struct Shaped {
    text: Rc<str>,
    glyphs: Vec<Glyph>,
    runs: Vec<Run>,
    /// `cum[i]`: advance (points) of all clusters starting before byte `i`.
    cum: Vec<f32>,
    /// Bytes where a cluster starts (or the text ends).
    cluster_start: Vec<bool>,
    rtl: bool,
}

/// A glyph as shaped, in font units, with its cluster relative to the shaped text.
#[derive(Clone, Copy, Debug)]
struct RawGlyph {
    id: u32,
    start: u32,
    end: u32,
    advance: i32,
    x_offset: i32,
    y_offset: i32,
}

pub(super) struct Shaper<'b, 'a> {
    book: &'b FontBook<'a>,
    plans: HashMap<(FaceId, Direction, Script), ShapePlan>,
    words: Vec<HashMap<String, Rc<[RawGlyph]>>>,
    /// Reused across words via `GlyphBuffer::clear()` to avoid per-word heap allocations.
    buffer: Option<UnicodeBuffer>,
}

impl<'b, 'a> Shaper<'b, 'a> {
    pub fn new(book: &'b FontBook<'a>) -> Self {
        Shaper { book, plans: HashMap::new(), words: Vec::new(), buffer: None }
    }

    pub fn book(&self) -> &'b FontBook<'a> {
        self.book
    }

    /// Lays out `para` in lines no wider than `width` points.
    pub fn lines(&mut self, para: &Para, width: f32) -> Vec<Line> {
        self.shape(para).lines(width)
    }

    pub fn shape(&mut self, para: &Para) -> Shaped {
        let text: &str = &para.text;
        let bidi = (!text.is_ascii() && text.chars().any(strong_rtl)).then(|| ParagraphBidiInfo::new(text, None));
        let levels = bidi.as_ref().map(|b| b.levels.as_slice());
        let rtl = bidi.as_ref().is_some_and(|b| b.paragraph_level.is_rtl());

        let mut glyphs = Vec::with_capacity(text.len());
        let mut runs = Vec::new();
        for (range, face, style, level) in self.itemize(para, levels) {
            let first = glyphs.len();
            self.shape_run(text, range.clone(), face, style, level % 2 == 1, &mut glyphs);
            runs.push(Run { range, glyphs: first..glyphs.len(), face, style, level });
        }

        // Accumulate per-byte cluster advances into `cum[start + 1]`, then prefix-sum in place.
        let mut cum = vec![0.0f32; text.len() + 1];
        let mut cluster_start = vec![false; text.len() + 1];
        for run in &runs {
            for g in &glyphs[run.glyphs.clone()] {
                if g.start < text.len() {
                    cum[g.start + 1] += g.advance * run.style.size;
                }
                cluster_start[g.start] = true;
            }
        }
        cluster_start[text.len()] = true;
        let mut sum = 0.0f32;
        for c in &mut cum[1..] {
            sum += *c;
            *c = sum;
        }
        Shaped { text: Rc::from(text), glyphs, runs, cum, cluster_start, rtl }
    }

    /// Splits the paragraph into runs of one style, face and bidi level.
    fn itemize(&self, para: &Para, levels: Option<&[unicode_bidi::Level]>) -> Vec<(Range<usize>, FaceId, TextStyle, u8)> {
        let mut items = Vec::new();
        for (range, style) in &para.spans {
            let text = &para.text[range.clone()];
            if levels.is_none() && text.bytes().all(|b| (0x20..0x7f).contains(&b)) {
                items.push((range.clone(), style.face, *style, 0));
                continue;
            }
            let mut current: Option<(usize, FaceId, u8)> = None;
            for (offset, grapheme) in text.grapheme_indices(true) {
                let pos = range.start + offset;
                let level = levels.map_or(0, |l| l[pos].number());
                // Spaces come from the primary face when it has them (fallback fonts often
                // have very wide ones), so they may split a fallback run.
                let face = self.book.resolve(style.face, grapheme);
                match current {
                    Some((_, f, l)) if f == face && l == level => {}
                    Some((start, f, l)) => {
                        items.push((start..pos, f, *style, l));
                        current = Some((pos, face, level));
                    }
                    None => current = Some((pos, face, level)),
                }
            }
            if let Some((start, face, level)) = current {
                items.push((start..range.end, face, *style, level));
            }
        }
        items
    }

    fn shape_run(&mut self, text: &str, range: Range<usize>, face_id: FaceId, style: TextStyle, rtl: bool, out: &mut Vec<Glyph>) {
        let scale = 1.0 / self.book.face(face_id).upem;
        let emit = |raw: &[RawGlyph], offset: usize, out: &mut Vec<Glyph>| {
            out.extend(raw.iter().map(|g| Glyph {
                id: g.id,
                start: offset + g.start as usize,
                end: offset + g.end as usize,
                advance: g.advance as f32 * scale + style.tracking,
                x_offset: g.x_offset as f32 * scale,
                y_offset: g.y_offset as f32 * scale,
            }));
        };
        let run = &text[range.clone()];
        if rtl {
            emit(&self.shape_text(face_id, run, true), range.start, out);
            return;
        }
        // Left-to-right text is shaped word by word (and space by space), each distinct word
        // once per face: a long transcript repeats most of its words.
        let face_idx = usize::from(face_id.0);
        if self.words.len() <= face_idx {
            self.words.resize_with(face_idx + 1, HashMap::new);
        }
        for (offset, segment) in segments(run) {
            if let Some(raw) = self.words[face_idx].get(segment) {
                emit(raw, range.start + offset, out);
            } else {
                let raw: Rc<[RawGlyph]> = self.shape_text(face_id, segment, false).into();
                emit(&raw, range.start + offset, out);
                self.words[face_idx].insert(segment.to_owned(), raw);
            }
        }
    }

    /// Shapes `text` with one face; clusters are byte offsets into `text`.
    fn shape_text(&mut self, face_id: FaceId, text: &str, rtl: bool) -> Vec<RawGlyph> {
        let face = self.book.face(face_id);
        let mut buffer = self.buffer.take().unwrap_or_default();
        for (i, c) in text.char_indices() {
            buffer.add(if c == LINE_SEPARATOR { ' ' } else { c }, i as u32);
        }
        buffer.set_direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight });
        buffer.guess_segment_properties();
        let key = (face_id, buffer.direction(), buffer.script());
        let plan = self.plans.entry(key).or_insert_with(|| ShapePlan::new(&face.shaper, key.1, Some(key.2), None, &[]));
        let output = rustybuzz::shape_with_plan(&face.shaper, plan, buffer);

        let infos = output.glyph_infos();
        let positions = output.glyph_positions();
        let len = text.len() as u32;
        let non_decreasing = infos.windows(2).all(|w| w[0].cluster <= w[1].cluster);
        let raw = if non_decreasing {
            // Fast path (virtually all LTR words): clusters are monotonic so we find each
            // cluster's end in O(n) with zero auxiliary allocations.
            let mut out = Vec::with_capacity(infos.len());
            let mut i = 0;
            while i < infos.len() {
                let start = infos[i].cluster;
                let mut j = i + 1;
                while j < infos.len() && infos[j].cluster == start {
                    j += 1;
                }
                let end = infos.get(j).map_or(len, |next| next.cluster);
                for k in i..j {
                    let pos = positions[k];
                    out.push(RawGlyph { id: infos[k].glyph_id, start, end, advance: pos.x_advance, x_offset: pos.x_offset, y_offset: pos.y_offset });
                }
                i = j;
            }
            out
        } else {
            // General path (RTL or reordered clusters): sort distinct cluster starts once.
            let mut starts: Vec<u32> = infos.iter().map(|i| i.cluster).collect();
            starts.sort_unstable();
            starts.dedup();
            let end_of = |start: u32| match starts.binary_search(&start) {
                Ok(i) => starts.get(i + 1).copied().unwrap_or(len),
                Err(_) => len,
            };
            infos
                .iter()
                .zip(positions)
                .map(|(info, pos)| RawGlyph {
                    id: info.glyph_id,
                    start: info.cluster,
                    end: end_of(info.cluster),
                    advance: pos.x_advance,
                    x_offset: pos.x_offset,
                    y_offset: pos.y_offset,
                })
                .collect()
        };
        self.buffer = Some(output.clear());
        raw
    }
}

/// Splits text into alternating stretches of spaces and non-spaces, with byte offsets.
fn segments(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let bytes = text.as_bytes();
    let mut start = 0;
    std::iter::from_fn(move || {
        let space = *bytes.get(start)? == b' ';
        let len = bytes[start..].iter().position(|&b| (b == b' ') != space).unwrap_or(bytes.len() - start);
        let segment = (start, &text[start..start + len]);
        start += len;
        Some(segment)
    })
}

impl Shaped {
    /// Width of the whole paragraph on one line.
    pub fn natural_width(&self) -> f32 {
        self.cum[trim_end(&self.text, 0, self.text.len())]
    }

    /// Width of the widest unbreakable stretch (the narrowest the paragraph can be set
    /// without breaking inside words).
    pub fn min_width(&self) -> f32 {
        let mut widest: f32 = 0.0;
        let mut start = 0;
        for (pos, _) in unicode_linebreak::linebreaks(&self.text) {
            widest = widest.max(self.width(start, pos));
            start = pos;
        }
        widest
    }

    fn width(&self, start: usize, end: usize) -> f32 {
        self.cum[trim_end(&self.text, start, end).max(start)] - self.cum[start]
    }

    /// Breaks into lines no wider than `max` points.
    pub fn lines(&self, max: f32) -> Vec<Line> {
        if self.text.is_empty() {
            return Vec::new();
        }
        self.break_lines(max).into_iter().map(|range| self.line(range)).collect()
    }

    fn break_lines(&self, max: f32) -> Vec<Range<usize>> {
        let text: &str = &self.text;
        let mut lines = Vec::new();
        let mut start = 0;
        let mut last_ok: Option<usize> = None;
        for (pos, kind) in unicode_linebreak::linebreaks(text) {
            if pos > start && self.width(start, pos) > max + EPS {
                if let Some(ok) = last_ok.take()
                    && ok > start
                {
                    lines.push(start..ok);
                    start = ok;
                }
                while self.width(start, pos) > max + EPS {
                    let cut = self.forced_cut(start, pos, max);
                    if cut <= start || cut >= pos {
                        break;
                    }
                    lines.push(start..cut);
                    start = cut;
                }
            }
            match kind {
                BreakOpportunity::Mandatory => {
                    lines.push(start..pos);
                    start = pos;
                    last_ok = None;
                }
                BreakOpportunity::Allowed => last_ok = Some(pos),
            }
        }
        if start < text.len() {
            lines.push(start..text.len());
        }
        lines
    }

    /// The last grapheme (and cluster) boundary in `start..end` that keeps the line within
    /// `max`; at least one grapheme so lines always make progress.
    fn forced_cut(&self, start: usize, end: usize, max: f32) -> usize {
        let mut first = None;
        let mut best = None;
        for (offset, _) in self.text[start..end].grapheme_indices(true).skip(1) {
            let b = start + offset;
            if !self.cluster_start[b] {
                continue;
            }
            first.get_or_insert(b);
            if self.cum[b] - self.cum[start] <= max + EPS {
                best = Some(b);
            } else {
                break;
            }
        }
        best.or(first).unwrap_or(end)
    }

    fn line(&self, range: Range<usize>) -> Line {
        let start = range.start;
        let end = trim_end(&self.text, start, range.end);
        // Runs are in logical order and clusters are monotonic within a run (rising for
        // left-to-right, falling for right-to-left), so both can be binary-searched.
        let first_run = self.runs.partition_point(|r| r.range.end <= start);
        let run_slice = &self.runs[first_run..];
        let mut has_rtl = false;
        for run in run_slice.iter().take_while(|r| r.range.start < end) {
            if run.level % 2 == 1 {
                has_rtl = true;
                break;
            }
        }
        if !has_rtl {
            // Fast path for all-LTR lines: build final visual pieces directly in one Vec without
            // temporary `(level, Piece)` wrapping or UAX #9 L2 reordering.
            let mut pieces = Vec::new();
            let mut x = 0.0f32;
            for run in run_slice.iter().take_while(|r| r.range.start < end) {
                let size = run.style.size;
                let all = &self.glyphs[run.glyphs.clone()];
                let lo = all.partition_point(|g| g.start < start);
                let hi = all.partition_point(|g| g.start < end);
                if hi <= lo {
                    continue;
                }
                let mut glyphs = Vec::with_capacity(hi - lo);
                let mut width = 0.0f32;
                for g in &all[lo..hi] {
                    width += g.advance * size;
                    glyphs.push(KrillaGlyph::new(GlyphId::new(g.id), g.advance, g.x_offset, g.y_offset, 0.0, g.start..g.end, None));
                }
                pieces.push(Piece { x, width, face: run.face, style: run.style, glyphs, text: self.text.clone() });
                x += width;
            }
            return Line { width: x, pieces, rtl: self.rtl };
        }
        let mut pieces: Vec<(u8, Piece)> = Vec::new();
        for run in run_slice.iter().take_while(|r| r.range.start < end) {
            let size = run.style.size;
            let all = &self.glyphs[run.glyphs.clone()];
            let (lo, hi) = if run.level % 2 == 1 {
                (all.partition_point(|g| g.start >= end), all.partition_point(|g| g.start >= start))
            } else {
                (all.partition_point(|g| g.start < start), all.partition_point(|g| g.start < end))
            };
            if hi <= lo {
                continue;
            }
            let mut glyphs = Vec::with_capacity(hi - lo);
            let mut width = 0.0f32;
            for g in &all[lo..hi] {
                width += g.advance * size;
                glyphs.push(KrillaGlyph::new(GlyphId::new(g.id), g.advance, g.x_offset, g.y_offset, 0.0, g.start..g.end, None));
            }
            let piece = Piece { x: 0.0, width, face: run.face, style: run.style, glyphs, text: self.text.clone() };
            pieces.push((run.level, piece));
        }
        reorder(&mut pieces);
        let mut x = 0.0;
        let pieces: Vec<Piece> = pieces
            .into_iter()
            .map(|(_, mut piece)| {
                piece.x = x;
                x += piece.width;
                piece
            })
            .collect();
        Line { width: x, pieces, rtl: self.rtl }
    }
}

/// Reorders pieces (in logical order, with their bidi levels) into visual order (UAX #9 L2).
fn reorder(pieces: &mut [(u8, Piece)]) {
    let Some(max) = pieces.iter().map(|(l, _)| *l).max() else {
        return;
    };
    let Some(min_odd) = pieces.iter().map(|(l, _)| *l).filter(|l| l % 2 == 1).min() else {
        return;
    };
    for level in (min_odd..=max).rev() {
        let mut i = 0;
        while i < pieces.len() {
            if pieces[i].0 >= level {
                let mut j = i;
                while j < pieces.len() && pieces[j].0 >= level {
                    j += 1;
                }
                pieces[i..j].reverse();
                i = j;
            } else {
                i += 1;
            }
        }
    }
}

fn strong_rtl(c: char) -> bool {
    use BidiClass::{AL, R, RLE, RLI, RLO};
    matches!(unicode_bidi::bidi_class(c), R | AL | RLE | RLO | RLI)
}

/// `end` moved back over trailing spaces and line separators.
fn trim_end(text: &str, start: usize, end: usize) -> usize {
    let trimmed = text[start..end].trim_end_matches(|c: char| c.is_whitespace() && c != '\u{A0}' && c != '\u{202F}');
    start + trimmed.len()
}
