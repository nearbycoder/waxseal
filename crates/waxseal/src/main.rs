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
use waxseal_core::license::{self, Entitlement, TrialClock};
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
            entitlement: Entitlement::compute(&TrialClock::start(now), None, now),
            trial: TrialClock::start(now),
            license: None,
            license_dialog: None,
            license_public_key: license::embedded_public_key(),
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
            sidebar_pane: rune_kit::shell::PaneState::new(288.0).range(220.0, 420.0),
            devices: Vec::new(),
            frozen_now: false,
            watch: services::watch::Watch::default(),
            tray_recording: false,
        }
    }

    /// Restores the trial clock and license (verified offline) from preferences. The keychain's
    /// copy of the trial clock is merged in later by the backend: keychain calls can block on a
    /// system prompt, so they never run on the UI thread.
    fn load_entitlement(&mut self) {
        let now = Utc::now();
        let mut trial = self.prefs.trial.unwrap_or_else(|| TrialClock::start(now));
        trial.observe(now);
        self.trial = trial;
        self.prefs.trial = Some(trial);
        self.license = self.prefs.license_key.as_deref().and_then(|k| license::verify(k, &self.license_public_key).ok());
        self.refresh_entitlement();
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
    // Trial countdown crosses midnight without input.
    let before = s.entitlement.clone();
    s.trial.observe(s.now);
    s.refresh_entitlement();
    if s.entitlement != before {
        changed = true;
    }
    // Idle lock for passcode libraries.
    if let (Some(waxseal_core::vault::Protection::Passcode { .. }), Some(minutes), Phase::Ready) = (&s.protection, s.prefs.lock_after_minutes, &s.phase)
        && s.recording.is_none()
        && clock - s.idle_since > minutes as f64 * 60.0
    {
        if let Some(b) = &s.backend {
            b.send(Cmd::Lock);
        }
        s.idle_since = clock;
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

fn on_url(s: &mut App, url: &str, _tx: &mut Tx) {
    actions::open_url(s, url);
}

fn init_default() -> App {
    let mut s = App::fresh(Prefs::default(), Hardware { ram_bytes: 16 << 30, cores: 8, apple_silicon: true });
    scenes::fixture(&mut s);
    s
}

/// The window's size, and the smallest it can be.
const SIZE: (f32, f32) = (1180.0, 780.0);
const MIN_SIZE: (f32, f32) = (880.0, 600.0);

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
    rune::url_schemes(["waxseal"]);
    let headless = headless_args();
    if !headless && !rune::single_instance(APP_ID) {
        return;
    }
    rune::prewarm_gpu();
    let mut app = rune::App::new(spec()).on_open_url(on_url).chrome(CHROME);
    if headless {
        app.run();
        return;
    }
    let dirs = Dirs::resolve();
    let prefs = Prefs::load(&dirs.config);
    let hw = Hardware::detect();
    let appearance = prefs.appearance;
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
            s.load_entitlement();
            let backend = Backend::start(h2.clone(), s.prefs.clone(), hw, dirs.clone());
            backend.save_prefs(s.prefs.clone());
            backend.send(Cmd::Open);
            if s.prefs.check_updates {
                backend.send(Cmd::CheckUpdates { manual: false });
            }
            s.devices = waxseal_audio::capture::input_devices();
            s.backend = Some(backend);
            s
        });
    for item in tray::menu_items() {
        app = app.menu_item(item);
    }
    services::watch::start(handle.clone(), watch, tray::notify_meeting);
    if app_prefers_shortcut() {
        app = app.global_shortcut(if cfg!(target_os = "macos") { "cmd+alt+shift+r" } else { "ctrl+alt+shift+r" }, |s: &mut App, _tx: &mut Tx| {
            if s.recording.is_some() {
                actions::stop_recording(s);
            } else {
                actions::request_record(s, None);
            }
        });
    }
    let _tray = tray::install(handle.clone());
    #[cfg(target_os = "windows")]
    claim_url_scheme(handle.clone());
    #[cfg(feature = "autopilot")]
    if let Ok(plan) = std::env::var("WAXSEAL_AUTOPILOT") {
        // Float the test window so it keeps drawing (and can be captured) behind other apps.
        app = app.window_options(rune::WindowOptions { always_on_top: true, ..Default::default() });
        autopilot::start(handle.clone(), plan);
    }
    app.run();
}

/// The installer registers `waxseal://` for activation links; the portable build claims it
/// itself the first time it runs where nothing handles it yet (never taking it from another
/// install).
#[cfg(target_os = "windows")]
fn claim_url_scheme(handle: rune::AppHandle<App>) {
    if windows_registry::CURRENT_USER.open(r"Software\Classes\waxseal").is_ok() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = block_on(handle.register_url_scheme("waxseal")) {
            eprintln!("waxseal: couldn't register waxseal:// links: {e:?}");
        }
    });
}

/// Runs a future to completion on this thread.
#[cfg(target_os = "windows")]
fn block_on<F: std::future::Future>(f: F) -> F::Output {
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        match f.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::park(),
        }
    }
}

fn app_prefers_shortcut() -> bool {
    Prefs::load(&Dirs::resolve().config).global_shortcut
}
