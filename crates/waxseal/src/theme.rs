//! Waxseal's look: warm paper and lamplight palettes, oxblood wax, Newsreader for reading and
//! Inter for controls (docs/spec/brand.md).

use std::sync::OnceLock;

use rune::{Color, Family, TextStyle};
use rune_kit::{Kit, PaletteSeed};

pub const SERIF: Family = Family::Named("Newsreader 16pt");
pub const DISPLAY: Family = Family::Named("Newsreader 72pt");

/// Font files registered with Rune (they replace its built-in Inter, so Inter is listed too).
pub static FONTS: &[&[u8]] = &[
    include_bytes!("../../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/Newsreader16pt-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Newsreader16pt-Italic.ttf"),
    include_bytes!("../../../assets/fonts/Newsreader16pt-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Newsreader16pt-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/Newsreader72pt-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Newsreader72pt-Italic.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexMono-Regular.ttf"),
];
pub const FAMILIES: (&str, &str) = ("Inter", "IBM Plex Mono");

fn c(hex: &str) -> Color {
    rune::color::hex(hex).expect("valid colour")
}

/// The palette, one per appearance.
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub dark: bool,
    pub paper: Color,
    pub paper2: Color,
    pub paper3: Color,
    pub ink: Color,
    pub ink2: Color,
    pub ink3: Color,
    pub rule: Color,
    pub wax: Color,
    pub wax2: Color,
    /// Accent colour for text and small icons on paper (brighter than `wax` in dark mode so
    /// it keeps AA contrast against dark lamplight paper while `wax` stays rich oxblood for fills).
    pub wax_ink: Color,
    pub wax_tint: Color,
    pub on_wax: Color,
    pub gilt: Color,
    pub link: Color,
    pub sage: Color,
    /// "Them" in transcripts and meters.
    pub them: Color,
}

impl Ink {
    pub fn get(dark: bool) -> Ink {
        static LIGHT: OnceLock<Ink> = OnceLock::new();
        static DARK: OnceLock<Ink> = OnceLock::new();
        if dark {
            *DARK.get_or_init(|| Ink {
                dark: true,
                paper: c("#14110E"),
                paper2: c("#1C1814"),
                paper3: c("#26211B"),
                ink: c("#EFE8DC"),
                ink2: c("#C2B8A8"),
                ink3: c("#978C7C"),
                rule: c("#352E26"),
                wax: c("#B53B30"),
                wax2: c("#C9493D"),
                wax_ink: c("#E57265"),
                wax_tint: c("#291916"),
                on_wax: c("#FFF8F2"),
                gilt: c("#C9A564"),
                link: c("#8DB3D6"),
                sage: c("#8FB592"),
                them: c("#8DB3D6"),
            })
        } else {
            *LIGHT.get_or_init(|| Ink {
                dark: false,
                paper: c("#F6F1E7"),
                paper2: c("#EFE7D8"),
                paper3: c("#E6DBC8"),
                ink: c("#1D1A16"),
                ink2: c("#4A433B"),
                ink3: c("#6F665A"),
                rule: c("#D8CCB6"),
                wax: c("#8B2A22"),
                wax2: c("#A6342A"),
                wax_ink: c("#8B2A22"),
                wax_tint: c("#F2E2DC"),
                on_wax: c("#FFF8F2"),
                gilt: c("#9C7A3C"),
                link: c("#24425E"),
                sage: c("#4F6B52"),
                them: c("#24425E"),
            })
        }
    }
}

/// rune-kit's semantic tokens, seeded from the palette and cached per appearance.
pub fn kit(ink: &Ink) -> &'static Kit {
    static LIGHT: OnceLock<Kit> = OnceLock::new();
    static DARK: OnceLock<Kit> = OnceLock::new();
    let build = || {
        let mut k = Kit::from_palette(PaletteSeed { bg: ink.paper, fg: ink.ink, accent: ink.wax });
        k.c.bg_deep = ink.paper2;
        k.c.border_muted = ink.rule;
        k.c.knob = if ink.dark { ink.ink } else { ink.on_wax };
        k.c.knob_on = ink.on_wax;
        k.radius.sm = 4.0;
        k.radius.md = 6.0;
        k
    };
    if ink.dark { DARK.get_or_init(build) } else { LIGHT.get_or_init(build) }
}

/// Notes read like a document: serif body and headings in the palette's ink.
pub fn markdown(k: &Kit, ink: &Ink) -> rune_kit::MarkdownStyle {
    rune_kit::MarkdownStyle::from_kit(k)
        .body_font(READING)
        .heading_font(1, TextStyle::new(24.0, 500.0).family(SERIF).lh(30.0))
        .heading_font(2, SUBHEAD.lh(24.0))
        .heading_font(3, TextStyle::new(15.0, 600.0).family(SERIF).lh(22.0))
        .heading_color(ink.ink)
        .text(ink.ink)
        .muted(ink.ink2)
        .link(ink.link)
        .rule(ink.rule)
        .strong_color(ink.ink)
        .quote(ink.wax.alpha(0.6), 2.0, 14.0, ink.ink2)
        .heading_margin(2, 22.0, 8.0)
        .paragraph_margin(0.0, 10.0)
}

// Type scale. Serif for reading, sans for controls.
pub const TITLE: TextStyle = TextStyle::new(30.0, 400.0).family(DISPLAY).lh(36.0).tracking(-0.3);
pub const HEADING: TextStyle = TextStyle::new(21.0, 500.0).family(SERIF).lh(28.0);
pub const SUBHEAD: TextStyle = TextStyle::new(16.0, 600.0).family(SERIF).lh(22.0);
pub const READING: TextStyle = TextStyle::new(15.5, 400.0).family(SERIF).lh(25.0);
pub const READING_ITALIC: TextStyle = TextStyle::new(15.5, 400.0).family(SERIF).lh(25.0).italic();
pub const UI: TextStyle = TextStyle::new(13.0, 400.0).lh(18.0);
pub const UI_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0);
pub const SMALL: TextStyle = TextStyle::new(11.5, 400.0).lh(16.0);
pub const SMALL_MEDIUM: TextStyle = TextStyle::new(11.5, 500.0).lh(16.0);
/// Small caps-like section labels: "§ NOTES".
pub const LABEL: TextStyle = TextStyle::new(10.5, 600.0).lh(14.0).tracking(1.1);
pub const MONO: TextStyle = TextStyle::new(11.5, 400.0).family(Family::Mono).lh(16.0).features("'tnum' 1");
pub const TIMER: TextStyle = TextStyle::new(40.0, 400.0).family(DISPLAY).lh(44.0).features("'tnum' 1, 'lnum' 1");
