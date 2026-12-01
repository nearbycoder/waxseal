//! Small shared pieces: icons, section labels, meters, the wax button, cards.

use rune::{Color, El, Icon, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::state::App;
use crate::theme::{self, Ink};

macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {
        $(pub static $name: Icon = Icon { name: concat!("wx-", stringify!($name)), view: 16.0, body: $body };)*
    };
}

icons! {
    RECORD = r#"<circle cx="8" cy="8" r="5" fill="currentColor"/>"#;
    STOP = r#"<rect x="4" y="4" width="8" height="8" rx="1.5" fill="currentColor"/>"#;
    SEARCH = r#"<circle cx="7" cy="7" r="3.9" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M10 10L13 13" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#;
    SLIDERS = r#"<path d="M3 5H13M3 11H13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><circle cx="6" cy="5" r="1.6" fill="currentColor"/><circle cx="10.5" cy="11" r="1.6" fill="currentColor"/>"#;
    TEMPLATE = r#"<path d="M4.5 2.5H9.5L12 5V13.5H4.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M6.5 8H10M6.5 10.5H10" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#;
    LOCK = r#"<rect x="3.5" y="7" width="9" height="6.5" rx="1.5" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M5.5 7V5.5A2.5 2.5 0 0 1 10.5 5.5V7" stroke="currentColor" stroke-width="1.2" fill="none"/>"#;
    EXPORT = r#"<path d="M8 2.5V10M5 5.5L8 2.5L11 5.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3.5 9.5V13H12.5V9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#;
    IMPORT = r#"<path d="M8 2.5V10M5 7L8 10L11 7" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3.5 9.5V13H12.5V9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#;
    COPY = r#"<rect x="5.5" y="5.5" width="7" height="8" rx="1.2" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M3.5 10.5V3.8C3.5 3.1 4.1 2.5 4.8 2.5H10" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linecap="round"/>"#;
    TRASH = r#"<path d="M3 4.5H13M6.5 4.5V3H9.5V4.5M4.5 4.5L5 13.5H11L11.5 4.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#;
    PLAY = r#"<path d="M5 3.5V12.5L12.5 8Z" fill="currentColor"/>"#;
    PAUSE = r#"<rect x="4.5" y="3.5" width="2.5" height="9" rx="0.8" fill="currentColor"/><rect x="9" y="3.5" width="2.5" height="9" rx="0.8" fill="currentColor"/>"#;
    MIC = r#"<rect x="6" y="2.5" width="4" height="7" rx="2" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M4 8A4 4 0 0 0 12 8M8 12V13.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#;
    SPEAKER = r#"<path d="M3 6.5H5.5L9 3.5V12.5L5.5 9.5H3Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M11 6A3 3 0 0 1 11 10" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#;
    NOTES = r#"<path d="M3.5 4H12.5M3.5 7H12.5M3.5 10H9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><path d="M11 10.5L12 11.5L14 9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#;
    BOOKMARK = r#"<path d="M4.5 2.5H11.5V13.5L8 11L4.5 13.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#;
    CHECK = r#"<path d="M3.5 8.5L6.5 11.5L12.5 4.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#;
    WARNING = r#"<path d="M8 2.5L14 13H2Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M8 6.5V9M8 11V11.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#;
    INFO = r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M8 7.5V11M8 5V5.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#;
    PLUS = r#"<path d="M8 3.5V12.5M3.5 8H12.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#;
    CLOSE = r#"<path d="M4.5 4.5L11.5 11.5M11.5 4.5L4.5 11.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#;
    SPARK = r#"<path d="M8 2.5L9.2 6.8L13.5 8L9.2 9.2L8 13.5L6.8 9.2L2.5 8L6.8 6.8Z" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round" fill="none"/>"#;
    SEAL = r#"<circle cx="8" cy="8" r="6.2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M5 7V9M6.5 6V10M8 5V11M9.5 6V10M11 7V9" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/>"#;
    BACK = r#"<path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#;
    EDIT = r#"<path d="M10.5 3L13 5.5L6 12.5H3.5V10Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#;
    KEY = r#"<circle cx="5.5" cy="8" r="2.7" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M8.2 8H13.5M11.5 8V10M13.5 8V9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#;
}

/// "§ NOTES"-style small-caps label.
pub fn section_label(t: &str, ink: &Ink) -> El {
    text(t.to_uppercase()).font(theme::LABEL).color(ink.ink3)
}

pub fn rule(ink: &Ink) -> El {
    el().w_full().h(1.0).fill(ink.rule)
}

/// The brand mark: a small seal with an impressed waveform.
pub fn seal(size: f32, ink: &Ink) -> El {
    row()
        .size(size, size)
        .radius(size / 2.0)
        .fill(ink.wax)
        .center()
        .a11y_hidden()
        .child(icon(&SEAL, size * 0.66).color(if ink.dark { Color::from_oklab([0.2, 0.02, 0.02, 1.0]) } else { ink.on_wax }))
}

/// A wordmark: seal + "Waxseal" in the display serif.
pub fn wordmark(ink: &Ink) -> El {
    row().gap(8.0).center_y().child(seal(22.0, ink)).child(text("Waxseal").font(rune::TextStyle::new(19.0, 400.0).family(theme::DISPLAY)).color(ink.ink))
}

/// The primary call to action in wax red.
pub fn wax_button(key: &str, label: &str, ic: Option<&'static Icon>, ink: &Ink, enabled: bool, f: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let fg = ink.on_wax;
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(enabled)
        .h(34.0)
        .px(14.0)
        .gap(8.0)
        .center()
        .radius(6.0)
        .fill(if enabled { ink.wax } else { ink.wax.alpha(0.45) })
        .focus_ring(2.0, 2.0, ink.wax.alpha(0.5));
    if enabled {
        b = b.hover_fill(ink.wax2).press_fill(ink.wax.mix(Color::BLACK, 0.15)).cursor(rune::Cursor::Pointer).on_press_tx(f);
    } else {
        b = b.disabled(true);
    }
    if let Some(i) = ic {
        b = b.child(icon(i, 14.0).color(fg));
    }
    b.child(text(label.to_owned()).font(theme::UI_MEDIUM).color(fg))
}

/// A quiet bordered button for secondary actions.
pub fn quiet_button(key: &str, label: &str, ic: Option<&'static Icon>, ink: &Ink, f: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .h(30.0)
        .px(11.0)
        .gap(6.0)
        .center()
        .radius(6.0)
        .border(1.0, ink.rule)
        .hover_fill(ink.paper3)
        .cursor(rune::Cursor::Pointer)
        .focus_ring(2.0, 2.0, ink.wax.alpha(0.45))
        .on_press_tx(f);
    if let Some(i) = ic {
        b = b.child(icon(i, 14.0).color(ink.ink2));
    }
    b.child(text(label.to_owned()).font(theme::UI_MEDIUM).color(ink.ink))
}

/// A text link.
pub fn link(key: &str, label: &str, ink: &Ink, f: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    text(label.to_owned())
        .key(key.to_owned())
        .role("link")
        .focusable(true)
        .font(theme::UI)
        .color(ink.link)
        .cursor(rune::Cursor::Pointer)
        .on_press_tx(f)
}

/// A horizontal level meter `METER_W` points wide. The fill slides in from the left on a live
/// offset the recorder updates ~25 times a second, so it moves without rebuilding the view.
pub fn meter(key: &str, offset: &rune::Live<[f32; 2]>, color: Color, ink: &Ink) -> El {
    row()
        .key(key.to_owned())
        .w(crate::state::METER_W)
        .h(6.0)
        .radius(3.0)
        .fill(ink.paper3)
        .clip_rounded(3.0)
        .a11y_hidden()
        .child(el().key(format!("{key}-fill")).w(crate::state::METER_W).h_full().fill(color).live_offset(offset))
}

/// A slim determinate progress bar with an accessible name.
pub fn progress(key: &str, fraction: f32, label: &str, width: f32, ink: &Ink) -> El {
    let f = fraction.clamp(0.0, 1.0);
    row()
        .key(key.to_owned())
        .role("progressbar")
        .label(label.to_owned())
        .range_value(f as f64 * 100.0, 0.0, 100.0)
        .w(width)
        .h(4.0)
        .radius(2.0)
        .fill(ink.paper3)
        .child(el().w_frac(f).h_full().radius(2.0).fill(ink.wax))
}

/// A bordered card on paper-2.
pub fn card(ink: &Ink) -> El {
    col().w_full().padding(16.0).gap(10.0).radius(8.0).fill(ink.paper2).border(1.0, ink.rule)
}

pub fn pill(t: &str, fg: Color, bg: Color) -> El {
    row().h(20.0).px(8.0).radius(10.0).fill(bg).center().child(text(t.to_owned()).font(theme::SMALL_MEDIUM).color(fg))
}

pub fn muted(t: impl Into<String>, ink: &Ink) -> El {
    text(t.into()).font(theme::SMALL).color(ink.ink3).wrap()
}

pub fn body(t: impl Into<String>, ink: &Ink) -> El {
    text(t.into()).font(theme::UI).color(ink.ink2).wrap()
}

pub fn kit_ref(k: &Kit) -> &Kit {
    k
}
