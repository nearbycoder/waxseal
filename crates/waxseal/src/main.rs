//! Waxseal — a private, on-device meeting recorder and note-taker.

#![deny(unsafe_code)]
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod actions;
#[cfg(feature = "autopilot")]
mod autopilot;
mod scenes;
mod services;
mod state;
mod theme;
mod tray;
mod ui;
#[cfg(test)]
mod ui_tests;

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use rune::{AppSpec, Chrome, Key, KeyEvent, Latest, TextEdit, Tx, Waker};
use waxseal_core::engines::Hardware;
use waxseal_core::prefs::{Appearance, Prefs};
use waxseal_core::search::Index;
use waxseal_core::store::Library;

use services::{Backend, Cmd, Dirs};
use state::*;

pub const APP_ID: &str = "io.github.nearbycoder.waxseal";

/// True when Rune runs headless (snapshots, trees, scripts, scene listings): no backend, no
/// devices, fixtures only. Always false in a build without Rune's `tooling` feature, which
/// doesn't parse those flags, so a release build given them simply runs.
fn headless_args() -> bool {
    rune::is_headless()
}

impl App {
    pub fn fresh(prefs: Prefs, hw: Hardware) -> App {
        let now = Utc::now();
        App {
            handle: None,
            backend: None,
            hw,
            prefs,
            phase: Phase::Loading,
            protection: None,
            now,
            clock: 0.0,
            meetings: Vec::new(),
            library: Library::default(),
            index: Arc::new(std::sync::RwLock::new(Index::default())),
            selected: None,
            screen: Screen::Library,
            tab: Tab::Notes,
            search: TextEdit::new(""),
            hits: Vec::new(),
            search_results: Latest::default().debounce(std::time::Duration::from_millis(90)),
            recording: None,
            consent: None,
            jobs: HashMap::new(),
            stt_model: ModelState::Missing,
            llm_model: ModelState::Missing,
            backends: HashMap::new(),
            toast: None,
            confirm: None,
            update: None,
            notes_edit: None,
            title_edit: None,
            speaker_edit: None,
            template_edit: None,
            passcode: TextEdit::new("").secure(),
            unlock_error: None,
            passcode_form: None,
            onboarding_passcode: false,
            vocabulary: TextEdit::new(""),
            my_name: TextEdit::new("Me"),
            detected: None,
            playback: None,
            system_test: None,
            mic_permission: None,
            library_bytes: 0,
            export_menu: false,
            regenerate_open: false,
            idle_since: 0.0,
            sidebar_pane: rune_kit::shell::PaneState::new(280.0).range(220.0, 420.0),
            devices: Vec::new(),
            frozen_now: false,
            watch: services::watch::Watch::default(),
            tray_recording: false,
        }
    }
}

fn poll(s: &mut App, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    s.clock = clock;
    if !s.frozen_now {
        let now = Utc::now();
        if now.timestamp() != s.now.timestamp() {
            s.now = now;
        }
    }
    if let Some(r) = s.recording.as_mut() {
        let elapsed = (s.now - r.started).num_milliseconds().max(0) as u64;
        if elapsed / 1000 != r.elapsed_ms / 1000 {
            r.elapsed_ms = elapsed;
            changed = true;
        }
        tx.wake_after(std::time::Duration::from_millis(500));
    }
    if let Some(t) = &s.toast {
        if clock >= t.until {
            s.toast = None;
            changed = true;
        } else {
            tx.wake_after(std::time::Duration::from_secs_f64((t.until - clock).max(0.05)));
        }
    }
    if let Some(hits) = s.search_results.take() {
        s.hits = hits;
        changed = true;
    }
    // Idle lock for passcode libraries.
    if let (Some(waxseal_core::vault::Protection::Passcode { .. }), Some(minutes), Phase::Ready) = (&s.protection, s.prefs.lock_after_minutes, &s.phase)
        && s.recording.is_none()
    {
        let timeout = minutes as f64 * 60.0;
        let idle = clock - s.idle_since;
        if idle > timeout {
            if let Some(b) = &s.backend {
                b.send(Cmd::Lock);
            }
            s.idle_since = clock;
        } else {
            // Schedule a wakeup when the idle timeout expires so auto-lock fires even without input.
            tx.wake_after(std::time::Duration::from_secs_f64((timeout - idle + 0.5).max(1.0)));
        }
    }
    s.watch.detect.store(s.prefs.detect_meetings && s.phase == Phase::Ready, std::sync::atomic::Ordering::Relaxed);
    s.watch.recording.store(s.recording.is_some(), std::sync::atomic::Ordering::Relaxed);
    if s.tray_recording != s.recording.is_some() {
        s.tray_recording = s.recording.is_some();
        tray::set_recording(s.tray_recording);
    }
    changed
}

fn setup(s: &mut App, waker: Waker) {
    s.search_results.set_waker(waker);
}

fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.idle_since = s.clock;
    match &ev.key {
        Key::Command('r') => {
            if s.recording.is_some() {
                actions::stop_recording(s);
            } else {
                actions::request_record(s, None);
            }
            true
        }
        Key::Command(',') => {
            if s.phase == Phase::Ready {
                s.screen = Screen::Settings;
            }
            true
        }
        Key::Command('k') | Key::Command('f') => {
            s.screen = Screen::Library;
            tx.focus("search", true);
            true
        }
        Key::Command('e') => {
            if s.selected.is_some() && s.phase == Phase::Ready {
                s.export_menu = !s.export_menu;
            }
            true
        }
        Key::Command('l') => {
            if let Some(b) = &s.backend {
                b.send(Cmd::Lock);
            }
            true
        }
        Key::Escape => {
            if s.export_menu {
                s.export_menu = false;
                return true;
            }
            if s.detected.is_some() {
                s.detected = None;
                return true;
            }
            if s.screen != Screen::Library && s.phase == Phase::Ready {
                s.screen = Screen::Library;
                return true;
            }
            false
        }
        _ => false,
    }
}

fn init_default() -> App {
    let mut s = App::fresh(Prefs::default(), Hardware { ram_bytes: 16 << 30, cores: 8, apple_silicon: true });
    scenes::fixture(&mut s);
    s
}

/// The window's default size (fits comfortably within 1024×768 displays including OS chrome),
/// and the smallest it can be resized to.
const SIZE: (f32, f32) = (980.0, 680.0);
const MIN_SIZE: (f32, f32) = (860.0, 580.0);

const CHROME: Chrome = Chrome { full_size_content: true, traffic_lights: Some((18.0, 18.0)), drag_regions: true };

/// The window's spec: what `main` runs, and what the UI tests drive headless.
fn spec() -> AppSpec<App> {
    AppSpec::<App> {
        scenes: scenes::SCENES,
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        min_size: Some(MIN_SIZE),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Waxseal", SIZE, init_default, ui::view)
    }
}

fn main() {
    let headless = headless_args();
    if !headless && !rune::single_instance(APP_ID) {
        return;
    }
    rune::prewarm_gpu();
    let mut app = rune::App::new(spec()).chrome(CHROME);
    if headless {
        app.run();
        return;
    }
    let dirs = Dirs::resolve();
    Prefs::cleanup_legacy(&dirs.config);
    let prefs = Prefs::load(&dirs.config);
    let hw = Hardware::detect();
    let appearance = prefs.appearance;
    let global_shortcut = prefs.global_shortcut;
    let handle = app.handle();
    let watch = services::watch::Watch::default();
    let w2 = watch.clone();
    let h2 = handle.clone();
    app = app
        .color_scheme(match appearance {
            Appearance::System => rune::ColorScheme::System,
            Appearance::Light => rune::ColorScheme::Light,
            Appearance::Dark => rune::ColorScheme::Dark,
        })
        .keep_running()
        .standard_menus()
        .on_quit_request_with_reason(actions::quit_request)
        .on_quit(actions::on_quit)
        .on_close(|s: &mut App, tx: &mut Tx| {
            // Closing the window keeps recording; quitting needs the tray or ⌘Q.
            if s.recording.is_none() && !cfg!(target_os = "macos") && !tray::available() {
                tx.quit();
            }
        })
        .init(move || {
            let mut s = App::fresh(prefs.clone(), hw);
            s.handle = Some(h2.clone());
            s.watch = w2.clone();
            let backend = Backend::start(h2.clone(), s.prefs.clone(), hw, dirs.clone());
            // The backend enumerates input devices off the UI thread and checks for updates daily.
            backend.send(Cmd::Open);
            s.backend = Some(backend);
            s
        });
    for item in tray::menu_items() {
        app = app.menu_item(item);
    }
    services::watch::start(handle.clone(), watch, tray::notify_meeting);
    if global_shortcut {
        app = app.global_shortcut(if cfg!(target_os = "macos") { "cmd+alt+shift+r" } else { "ctrl+alt+shift+r" }, |s: &mut App, _tx: &mut Tx| {
            if s.recording.is_some() {
                actions::stop_recording(s);
            } else {
                actions::request_record(s, None);
            }
        });
    }
    let _tray = tray::install(handle.clone());
    #[cfg(feature = "autopilot")]
    if let Ok(plan) = std::env::var("WAXSEAL_AUTOPILOT") {
        // Float the test window so it keeps drawing (and can be captured) behind other apps.
        let mut opts = rune::WindowOptions::default();
        opts.always_on_top = true;
        app = app.window_options(opts);
        autopilot::start(handle.clone(), plan);
    }
    app.run();
}
