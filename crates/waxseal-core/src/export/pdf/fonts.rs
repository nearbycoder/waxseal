//! Fonts for the PDF: the bundled families (Newsreader, Inter, IBM Plex Mono) and, only
//! for characters none of them covers (CJK, Arabic, Hebrew, Indic, Thai…), a font the
//! operating system already has. If no font covers a character it is drawn as the bundled
//! font's "missing glyph" box.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rustybuzz::ttf_parser;

use crate::export::ExportError;

macro_rules! bundled {
    ($file:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/", $file)) as &'static [u8]
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct FaceId(pub u16);

pub(super) const SERIF: FaceId = FaceId(0);
pub(super) const SERIF_ITALIC: FaceId = FaceId(1);
pub(super) const SERIF_MEDIUM: FaceId = FaceId(2);
pub(super) const SERIF_SEMIBOLD: FaceId = FaceId(3);
pub(super) const SERIF_SEMIBOLD_ITALIC: FaceId = FaceId(4);
pub(super) const DISPLAY: FaceId = FaceId(5);
pub(super) const DISPLAY_ITALIC: FaceId = FaceId(6);
pub(super) const SANS: FaceId = FaceId(7);
pub(super) const SANS_MEDIUM: FaceId = FaceId(8);
pub(super) const SANS_SEMIBOLD: FaceId = FaceId(9);
pub(super) const SANS_ITALIC: FaceId = FaceId(10);
pub(super) const MONO: FaceId = FaceId(11);
pub(super) const MONO_MEDIUM: FaceId = FaceId(12);

const BUNDLED: [&[u8]; 13] = [
    bundled!("Newsreader16pt-Regular.ttf"),
    bundled!("Newsreader16pt-Italic.ttf"),
    bundled!("Newsreader16pt-Medium.ttf"),
    bundled!("Newsreader16pt-SemiBold.ttf"),
    bundled!("Newsreader16pt-SemiBoldItalic.ttf"),
    bundled!("Newsreader72pt-Regular.ttf"),
    bundled!("Newsreader72pt-Italic.ttf"),
    bundled!("Inter-Regular.ttf"),
    bundled!("Inter-Medium.ttf"),
    bundled!("Inter-SemiBold.ttf"),
    bundled!("Inter-Italic.ttf"),
    bundled!("IBMPlexMono-Regular.ttf"),
    bundled!("IBMPlexMono-Medium.ttf"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Family {
    Serif,
    Display,
    Sans,
    Mono,
}

/// The bundled face for a family, weight (bold) and slant.
pub(super) fn pick(family: Family, bold: bool, italic: bool) -> FaceId {
    match (family, bold, italic) {
        (Family::Serif, false, false) => SERIF,
        (Family::Serif, false, true) => SERIF_ITALIC,
        (Family::Serif | Family::Display, true, false) => SERIF_SEMIBOLD,
        (Family::Serif | Family::Display, true, true) => SERIF_SEMIBOLD_ITALIC,
        (Family::Display, false, false) => DISPLAY,
        (Family::Display, false, true) => DISPLAY_ITALIC,
        (Family::Sans, false, false) => SANS,
        (Family::Sans, false, true) => SANS_ITALIC,
        (Family::Sans, true, _) => SANS_SEMIBOLD,
        (Family::Mono, false, _) => MONO,
        (Family::Mono, true, _) => MONO_MEDIUM,
    }
}

/// Faces tried, in order, for a character the primary face lacks.
fn bundled_fallbacks(primary: FaceId) -> &'static [FaceId] {
    match primary {
        SANS | SANS_ITALIC => &[SERIF, MONO],
        SANS_MEDIUM | SANS_SEMIBOLD => &[SERIF_SEMIBOLD, MONO_MEDIUM],
        MONO => &[SANS, SERIF],
        MONO_MEDIUM => &[SANS_SEMIBOLD, SERIF_SEMIBOLD],
        SERIF_MEDIUM | SERIF_SEMIBOLD | SERIF_SEMIBOLD_ITALIC => &[SANS_SEMIBOLD, MONO_MEDIUM],
        SERIF_ITALIC | DISPLAY_ITALIC => &[SANS_ITALIC, MONO],
        _ => &[SANS, MONO],
    }
}

pub(super) struct Face<'a> {
    pub shaper: rustybuzz::Face<'a>,
    pub pdf: krilla::text::Font,
    pub upem: f32,
    /// Strikeout position above the baseline and thickness, in em.
    pub strike: (f32, f32),
    /// Precomputed ASCII coverage bitset (code points 0..128) to bypass cmap lookup on hot paths.
    ascii_mask: u128,
}

impl<'a> Face<'a> {
    fn new(data: &'a [u8], index: u32, pdf_data: krilla::Data) -> Option<Self> {
        let shaper = rustybuzz::Face::from_slice(data, index)?;
        let pdf = krilla::text::Font::new(pdf_data, index)?;
        let upem = shaper.units_per_em().max(1) as f32;
        let strike = shaper.strikeout_metrics().map(|m| (f32::from(m.position) / upem, f32::from(m.thickness) / upem)).unwrap_or((0.28, 0.06));
        let mut ascii_mask = 0u128;
        for b in 0u8..128 {
            if shaper.glyph_index(b as char).is_some() {
                ascii_mask |= 1u128 << b;
            }
        }
        Some(Face { shaper, pdf, upem, strike, ascii_mask })
    }

    #[inline]
    pub fn covers(&self, c: char) -> bool {
        if c.is_ascii() { (self.ascii_mask & (1u128 << (c as u32))) != 0 } else { self.shaper.glyph_index(c).is_some() }
    }
}

/// A font file from the operating system, loaded for some characters.
pub(super) struct SystemFont {
    data: Arc<Vec<u8>>,
    index: u32,
    chars: Vec<char>,
}

/// Parsed bundled faces cached once per process so PDF exports never re-parse the 13 TTFs.
fn bundled_faces() -> Result<&'static [Face<'static>], ExportError> {
    static CACHE: OnceLock<Option<Vec<Face<'static>>>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut faces = Vec::with_capacity(BUNDLED.len());
            for data in BUNDLED {
                faces.push(Face::new(data, 0, krilla::Data::from(data))?);
            }
            Some(faces)
        })
        .as_deref()
        .ok_or_else(|| ExportError::Render("a bundled font could not be read".into()))
}

pub(super) struct FontBook<'a> {
    bundled: &'static [Face<'static>],
    system_faces: Vec<Face<'a>>,
    /// Characters no bundled face covers → the system face chosen for them.
    system: HashMap<char, FaceId>,
}

impl<'a> FontBook<'a> {
    pub fn new(system: &'a [SystemFont]) -> Result<Self, ExportError> {
        let bundled = bundled_faces()?;
        let mut system_faces = Vec::with_capacity(system.len());
        let mut map = HashMap::new();
        for font in system {
            let Some(face) = Face::new(font.data.as_slice(), font.index, krilla::Data::from(font.data.clone())) else {
                continue;
            };
            let id = FaceId((bundled.len() + system_faces.len()) as u16);
            system_faces.push(face);
            for &c in &font.chars {
                map.entry(c).or_insert(id);
            }
        }
        Ok(FontBook { bundled, system_faces, system: map })
    }

    pub fn face(&self, id: FaceId) -> &Face<'_> {
        let idx = usize::from(id.0);
        if idx < self.bundled.len() { &self.bundled[idx] } else { &self.system_faces[idx - self.bundled.len()] }
    }

    /// The face to draw `cluster` (one grapheme) with, starting from `primary`: the first
    /// face covering all of it, else the first covering its first character, else `primary`
    /// (which then draws its missing-glyph box).
    pub fn resolve(&self, primary: FaceId, cluster: &str) -> FaceId {
        let mut chars = cluster.chars().filter(|&c| !ignorable(c));
        let Some(first) = chars.next() else {
            return primary;
        };
        let single = chars.clone().next().is_none();
        let primary_face = self.face(primary);
        if primary_face.covers(first) && (single || chars.clone().all(|c| primary_face.covers(c))) {
            return primary;
        }
        let candidates = std::iter::once(primary).chain(bundled_fallbacks(primary).iter().copied()).chain(self.system.get(&first).copied());
        let mut first_cover = None;
        for id in candidates {
            let face = self.face(id);
            if face.covers(first) {
                if single || chars.clone().all(|c| face.covers(c)) {
                    return id;
                }
                first_cover.get_or_insert(id);
            }
        }
        first_cover.unwrap_or(primary)
    }
}

/// Characters that never need a glyph of their own (controls, joiners, variation selectors,
/// bidi marks, line separators). Spaces do need one (ideographic and thin spaces are not in
/// every font).
pub(super) fn ignorable(c: char) -> bool {
    matches!(c, '\u{2028}' | '\u{2029}')
        || c.is_control()
        || matches!(c,
            '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
            | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}' | '\u{E0000}'..='\u{E0FFF}')
}

// --- system fallback -------------------------------------------------------------------------

/// Rough script groups, used to decide which system fonts are worth opening for a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    Han,
    Kana,
    Hangul,
    Arabic,
    Hebrew,
    Indic,
    Thai,
    Symbol,
    Emoji,
    Other,
}

fn group_of(c: char) -> Group {
    match u32::from(c) {
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF65..=0xFF9F => Group::Kana,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFFA0..=0xFFDC => Group::Hangul,
        0x2E80..=0x2FFF
        | 0x3000..=0x303F
        | 0x3100..=0x312F
        | 0x31A0..=0x31EF
        | 0x3200..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF64
        | 0xFFE0..=0xFFEF
        | 0x20000..=0x3FFFF => Group::Han,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x0870..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => Group::Arabic,
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => Group::Hebrew,
        0x0900..=0x0DFF | 0xA8E0..=0xA8FF | 0x11000..=0x111FF => Group::Indic,
        0x0E00..=0x0EFF => Group::Thai,
        0x1F000..=0x1FAFF => Group::Emoji,
        0x2000..=0x2BFF => Group::Symbol,
        _ => Group::Other,
    }
}

struct Candidate {
    /// File name; on Linux it is searched for under the usual font directories.
    file: &'static str,
    groups: &'static [Group],
}

const fn cand(file: &'static str, groups: &'static [Group]) -> Candidate {
    Candidate { file, groups }
}

use Group::{Arabic, Emoji, Han, Hangul, Hebrew, Indic, Kana, Other, Symbol, Thai};
const ANY: &[Group] = &[Han, Kana, Hangul, Arabic, Hebrew, Indic, Thai, Symbol, Emoji, Other];

#[cfg(target_os = "macos")]
const CANDIDATES: &[Candidate] = &[
    cand("/System/Library/Fonts/Supplemental/Songti.ttc", &[Han]),
    cand("/System/Library/Fonts/ヒラギノ明朝 ProN.ttc", &[Kana, Han]),
    cand("/System/Library/Fonts/Hiragino Sans GB.ttc", &[Han]),
    cand("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", &[Kana, Han]),
    cand("/System/Library/Fonts/Supplemental/AppleMyungjo.ttf", &[Hangul]),
    cand("/System/Library/Fonts/AppleSDGothicNeo.ttc", &[Hangul, Han]),
    cand("/System/Library/Fonts/GeezaPro.ttc", &[Arabic]),
    cand("/System/Library/Fonts/SFArabic.ttf", &[Arabic]),
    cand("/System/Library/Fonts/SFHebrew.ttf", &[Hebrew]),
    cand("/System/Library/Fonts/ArialHB.ttc", &[Hebrew]),
    cand("/System/Library/Fonts/Kohinoor.ttc", &[Indic]),
    cand("/System/Library/Fonts/Supplemental/Thonburi.ttc", &[Thai]),
    cand("/System/Library/Fonts/ThonburiUI.ttc", &[Thai]),
    cand("/System/Library/Fonts/Apple Symbols.ttf", &[Symbol, Other]),
    cand("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", ANY),
];

#[cfg(target_os = "windows")]
const CANDIDATES: &[Candidate] = &[
    cand("simsun.ttc", &[Han]),
    cand("msyh.ttc", &[Han]),
    cand("yumin.ttf", &[Kana, Han]),
    cand("msmincho.ttc", &[Kana, Han]),
    cand("YuGothR.ttc", &[Kana, Han]),
    cand("msgothic.ttc", &[Kana, Han]),
    cand("batang.ttc", &[Hangul]),
    cand("malgun.ttf", &[Hangul, Han]),
    cand("times.ttf", &[Arabic, Hebrew, Other]),
    cand("segoeui.ttf", &[Arabic, Hebrew, Symbol, Other]),
    cand("Nirmala.ttf", &[Indic]),
    cand("mangal.ttf", &[Indic]),
    cand("leelawui.ttf", &[Thai]),
    cand("tahoma.ttf", &[Thai, Arabic, Hebrew]),
    cand("seguisym.ttf", &[Symbol, Emoji, Other]),
    cand("seguiemj.ttf", &[Emoji]),
    cand("arialuni.ttf", ANY),
];

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const CANDIDATES: &[Candidate] = &[
    cand("NotoSerifCJK-Regular.ttc", &[Han, Kana, Hangul]),
    cand("NotoSerifCJKsc-Regular.otf", &[Han]),
    cand("NotoSerifCJKjp-Regular.otf", &[Kana, Han]),
    cand("NotoSerifCJKkr-Regular.otf", &[Hangul]),
    cand("NotoSansCJK-Regular.ttc", &[Han, Kana, Hangul]),
    cand("NotoSansCJKsc-Regular.otf", &[Han]),
    cand("NotoSansCJKjp-Regular.otf", &[Kana, Han]),
    cand("NotoSansCJKkr-Regular.otf", &[Hangul]),
    cand("wqy-zenhei.ttc", &[Han, Kana, Hangul]),
    cand("wqy-microhei.ttc", &[Han, Kana, Hangul]),
    cand("DroidSansFallbackFull.ttf", &[Han, Kana, Hangul]),
    cand("NanumMyeongjo.ttf", &[Hangul]),
    cand("NanumGothic.ttf", &[Hangul]),
    cand("NotoNaskhArabic-Regular.ttf", &[Arabic]),
    cand("NotoSansArabic-Regular.ttf", &[Arabic]),
    cand("NotoSerifHebrew-Regular.ttf", &[Hebrew]),
    cand("NotoSansHebrew-Regular.ttf", &[Hebrew]),
    cand("NotoSerifDevanagari-Regular.ttf", &[Indic]),
    cand("NotoSansDevanagari-Regular.ttf", &[Indic]),
    cand("NotoSerifThai-Regular.ttf", &[Thai]),
    cand("NotoSansThai-Regular.ttf", &[Thai]),
    cand("NotoSansSymbols2-Regular.ttf", &[Symbol, Emoji]),
    cand("NotoSansSymbols-Regular.ttf", &[Symbol]),
    cand("DejaVuSerif.ttf", &[Symbol, Hebrew, Arabic, Other]),
    cand("DejaVuSans.ttf", &[Symbol, Hebrew, Arabic, Other]),
    cand("FreeSerif.otf", ANY),
    cand("FreeSerif.ttf", ANY),
];

/// Font files larger than this are not loaded (they are read into memory whole).
const MAX_FILE: u64 = 96 * 1024 * 1024;

/// Finds system fonts for characters yielded by `visit` that no bundled face covers.
pub(super) fn system_fonts_from(visit: impl FnOnce(&mut dyn FnMut(&str))) -> Vec<SystemFont> {
    let Ok(bundled) = bundled_faces() else {
        return Vec::new();
    };
    let mut missing = BTreeSet::new();
    let (mut kana, mut hangul) = (false, false);
    let mut scan = |text: &str| {
        if text.is_ascii() {
            return;
        }
        for c in text.chars() {
            if c.is_ascii() || ignorable(c) {
                continue;
            }
            match group_of(c) {
                Group::Kana => kana = true,
                Group::Hangul => hangul = true,
                _ => {}
            }
            if !missing.contains(&c) && !bundled.iter().any(|f| f.covers(c)) {
                missing.insert(c);
            }
        }
    };
    visit(&mut scan);
    if missing.is_empty() {
        return Vec::new();
    }

    // Han characters prefer a Japanese font next to kana and a Korean one next to hangul.
    let order = candidate_order(if kana {
        Some(Group::Kana)
    } else if hangul {
        Some(Group::Hangul)
    } else {
        None
    });

    // Each character goes to the first candidate (in order) that covers it; a file is only
    // opened if it is meant for a script that still has uncovered characters.
    let mut found = Vec::new();
    for candidate in order {
        let wanted: Vec<char> = missing.iter().copied().filter(|&c| candidate.groups.contains(&group_of(c))).collect();
        if wanted.is_empty() {
            continue;
        }
        let Some(mut font) = load(candidate.file) else {
            continue;
        };
        if let Ok(face) = ttf_parser::Face::parse(&font.data, font.index) {
            font.chars = wanted.into_iter().filter(|&c| face.glyph_index(c).is_some()).collect();
        }
        for c in &font.chars {
            missing.remove(c);
        }
        if !font.chars.is_empty() {
            found.push(font);
        }
        if missing.is_empty() {
            break;
        }
    }
    found
}

/// Candidates in the order to try them: those for `prefer` first, catch-all fonts last.
fn candidate_order(prefer: Option<Group>) -> Vec<&'static Candidate> {
    let mut order: Vec<&Candidate> = CANDIDATES.iter().collect();
    if let Some(group) = prefer {
        order.sort_by_key(|c| (c.groups.len() == ANY.len(), !c.groups.contains(&group)));
    }
    order
}

fn load(file: &str) -> Option<SystemFont> {
    let path = locate(file)?;
    if std::fs::metadata(&path).ok()?.len() > MAX_FILE {
        return None;
    }
    let data = std::fs::read(&path).ok()?;
    let index = best_face(&data)?;
    Some(SystemFont { data: Arc::new(data), index, chars: Vec::new() })
}

/// The regular-weight upright face of a font file (or collection) that can be embedded.
fn best_face(data: &[u8]) -> Option<u32> {
    let count = ttf_parser::fonts_in_collection(data).unwrap_or(1);
    let mut best: Option<(u16, u32)> = None;
    for index in 0..count.min(64) {
        let Ok(face) = ttf_parser::Face::parse(data, index) else {
            continue;
        };
        let tables = face.tables();
        let outlines = tables.glyf.is_some() || tables.cff.is_some() || tables.cff2.is_some();
        let restricted = matches!(face.permissions(), Some(ttf_parser::Permissions::Restricted));
        if !outlines || restricted || face.is_italic() {
            continue;
        }
        let distance = face.weight().to_number().abs_diff(400);
        if best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| index)
}

fn locate(file: &str) -> Option<PathBuf> {
    let path = Path::new(file);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }
    // Index system font directories once per process so multi-script fallback avoids
    // walking `/usr/share/fonts` (or `%WINDIR%\Fonts`) repeatedly.
    static INDEX: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let mut map = HashMap::new();
        for dir in font_dirs() {
            index_dir(&dir, 4, &mut map);
        }
        map
    });
    index.get(&file.to_ascii_lowercase()).cloned()
}

#[cfg(target_os = "windows")]
fn font_dirs() -> Vec<PathBuf> {
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let mut dirs = vec![windir.join("Fonts")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
    }
    dirs
}

#[cfg(not(target_os = "windows"))]
fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/share/fonts"), PathBuf::from("/usr/local/share/fonts")];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/share/fonts"));
        dirs.push(home.join(".fonts"));
    }
    dirs
}

/// Indexes font files under `dir` (and up to `depth` subdirectories) keyed by lowercase name.
fn index_dir(dir: &Path, depth: u32, map: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            subdirs.push(path);
        } else {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            map.entry(name).or_insert(path);
        }
    }
    if depth == 0 {
        return;
    }
    subdirs.sort();
    for d in subdirs {
        index_dir(&d, depth - 1, map);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catch_all_fallbacks_come_last() {
        for prefer in [None, Some(Group::Kana), Some(Group::Hangul)] {
            let order = candidate_order(prefer);
            let first_catch_all = order.iter().position(|c| c.groups.len() == ANY.len()).expect("a catch-all font");
            assert!(order[first_catch_all..].iter().all(|c| c.groups.len() == ANY.len()), "{prefer:?}");
            if let Some(group) = prefer {
                let specific = order.iter().position(|c| c.groups.len() != ANY.len() && c.groups.contains(&group));
                assert_eq!(specific, Some(0), "{prefer:?}");
            }
        }
    }

    #[test]
    fn bundled_faces_cover_latin_cyrillic_greek() {
        let book = FontBook::new(&[]).unwrap();
        for c in "Aé—“”…·€§ПриветΩλ".chars() {
            let face = book.resolve(SERIF, &c.to_string());
            assert!(book.face(face).covers(c), "{c}");
        }
        // Newsreader has no Cyrillic: Inter steps in.
        assert_eq!(book.resolve(SERIF, "П"), SANS);
        assert_eq!(book.resolve(SERIF_SEMIBOLD, "П"), SANS_SEMIBOLD);
        // Nothing bundled covers CJK: the primary face is kept (and draws its missing-glyph box).
        assert_eq!(book.resolve(SERIF, "会"), SERIF);
    }
}
