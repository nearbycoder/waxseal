//! Menu-bar / system-tray presence, the app menu, and the "call detected" notification.

use std::sync::Mutex;

use rune::{AppHandle, MenuItem, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};

use crate::actions;
use crate::state::{App, Screen};

static TRAY: Mutex<Option<Tray>> = Mutex::new(None);

/// The tray glyph: a ring with five impressed bars (the seal), drawn at `size` px.
fn glyph(size: u32, rgb: [u8; 3], recording: bool) -> Vec<u8> {
    let c = (size as f32 - 1.0) / 2.0;
    let r_outer = size as f32 * 0.46;
    let stroke = size as f32 * 0.085;
    let mut px = vec![0u8; (size * size * 4) as usize];
    let heights = [0.24f32, 0.42, 0.62, 0.42, 0.24];
    let bar_w = size as f32 * 0.075;
    let gap = size as f32 * 0.125;
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32, y as f32);
            let d = ((fx - c).powi(2) + (fy - c).powi(2)).sqrt();
            let ring = (stroke / 2.0 + 0.5 - (d - (r_outer - stroke / 2.0)).abs()).clamp(0.0, 1.0);
            let mut bars = 0.0f32;
            for (i, h) in heights.iter().enumerate() {
                let bx = c + (i as f32 - 2.0) * gap;
                let half_h = h * size as f32 / 2.0;
                let inside_x = (bar_w / 2.0 + 0.5 - (fx - bx).abs()).clamp(0.0, 1.0);
                let inside_y = (half_h + 0.5 - (fy - c).abs()).clamp(0.0, 1.0);
                bars = bars.max(inside_x * inside_y);
            }
            let fill = if recording { (r_outer - stroke - d + 0.5).clamp(0.0, 1.0) * 0.0 } else { 0.0 };
            let a = ring.max(bars).max(fill);
            let i = ((y * size + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], (a * 255.0).round() as u8]);
        }
    }
    px
}

fn icon(recording: bool) -> TrayIcon {
    const SIZE: u32 = 44;
    if recording {
        TrayIcon::rgba(SIZE, SIZE, glyph(SIZE, [0xC4, 0x3B, 0x30], true)).template(false)
    } else if cfg!(target_os = "macos") {
        TrayIcon::rgba(SIZE, SIZE, glyph(SIZE, [0, 0, 0], false)).template(true)
    } else {
        // Windows and Linux trays don't tint: a mid-grey reads on light and dark panels.
        TrayIcon::rgba(SIZE, SIZE, glyph(SIZE, [0x8A, 0x84, 0x7A], false)).template(false)
    }
}

fn menu(recording: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::action(if recording { "stop" } else { "record" }, if recording { "Stop recording" } else { "Start recording…" }),
        TrayItem::action("open", "Open Waxseal"),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit Waxseal"),
    ]
}

pub fn install(handle: AppHandle<App>) -> bool {
    let h = handle.clone();
    let spec = TraySpec::new(crate::APP_ID, "Waxseal", icon(false)).tooltip("Waxseal").menu(menu(false));
    match Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token } => match token {
            Some(t) => h.activate(t),
            None => h.open(),
        },
        TrayEvent::Menu(id) => match id.as_str() {
            "record" => {
                h.open();
                h.update(|s, _| actions::request_record(s, None));
            }
            "stop" => h.update(|s, _| actions::stop_recording(s)),
            "open" => h.open(),
            "quit" => h.quit(),
            _ => {}
        },
        _ => {}
    }) {
        Ok(t) => {
            *TRAY.lock().unwrap_or_else(|e| e.into_inner()) = Some(t);
            true
        }
        Err(e) => {
            eprintln!("waxseal: tray unavailable: {e}");
            false
        }
    }
}

pub fn available() -> bool {
    TRAY.lock().map(|t| t.is_some()).unwrap_or(false)
}

pub fn set_recording(on: bool) {
    if let Ok(guard) = TRAY.lock() {
        if let Some(t) = guard.as_ref() {
            let _ = t.set_icon(icon(on));
            t.set_menu(menu(on));
            t.set_tooltip(if on { "Waxseal — recording" } else { "Waxseal" });
        }
    }
}

/// macOS app-menu items.
pub fn menu_items() -> Vec<MenuItem<App>> {
    vec![
        MenuItem::about("About Waxseal", |s: &mut App, tx: &mut Tx| {
            s.screen = Screen::Settings;
            tx.scroll_into_view("settings-about");
        }),
        MenuItem::new("Settings…", |s: &mut App, _tx: &mut Tx| s.screen = Screen::Settings),
        MenuItem::new("Enter License…", |s: &mut App, _tx: &mut Tx| {
            s.license_dialog = Some(crate::state::LicenseDialog { key: rune::TextEdit::new(""), result: None, from_link: false });
        }),
    ]
}

/// Posts "call detected" as a system notification (when the platform allows).
pub fn notify_meeting(app: &str) {
    if !rune_notify::available() {
        return;
    }
    let who = if app.starts_with("a ") { "A browser call".to_owned() } else { format!("{app}") };
    let n = rune_notify::Notification::new("waxseal-detected", format!("{who} is in progress")).body("Open Waxseal to record it. Remember to get everyone's consent first.");
    let _ = rune_notify::post(&n);
}
