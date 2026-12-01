//! Headless UI tests: the real app (its spec, view, `poll` and `on_key`) driven through Rune's
//! in-process runtime with pointer and keyboard input, asserting on state, the element tree and
//! the accessibility tree.
//!
//! Nothing here opens a window or needs a GPU, a network, audio devices, the keychain or the
//! user's files. A headless run has no backend (`s.backend` is `None`), so the work a button
//! would send to the background thread stops at that boundary; where a test needs the backend's
//! answer it applies the same `Event` the backend would send. Text uses only the bundled fonts,
//! so layout is the same on macOS, Windows and Linux.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use rune::{ElementInfo, Env, FileDialogKind, Key, KeyEvent, Mods, Pick, Runtime};
use serde_json::Value;
use waxseal_core::license::{self, Entitlement};
use waxseal_core::search::Field;

use crate::scenes;
use crate::state::*;

// ---------------------------------------------------------------------------------------------
// Driving the app

/// The app at `scene`, as `--scene NAME` starts it (the scene applied to the initial state), in a
/// `size` window, light or dark, with its first frame built.
fn open(scene: &str, size: (f32, f32), dark: bool) -> Runtime<App> {
    rune::text::set_system_fonts(false);
    let f = scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}")).1;
    let mut rt = rune::App::new(crate::spec())
        .chrome(crate::CHROME)
        .init(move || {
            let mut s = crate::init_default();
            f(&mut s);
            s
        })
        .headless_runtime(size, Env::new(dark, 1.0));
    rt.frame(0.0);
    rt
}

fn open_light(scene: &str) -> Runtime<App> {
    open(scene, crate::SIZE, false)
}

/// Runs the queued input and lets motion (a dialog's entrance, a scroll) settle: half a second
/// of the runtime's virtual clock.
fn settle(rt: &mut Runtime<App>) {
    rt.frame(0.0);
    for _ in 0..15 {
        rt.frame(1.0 / 30.0);
    }
}

/// Whether `path` (an element path, `a/#0/b/c`) is named by `key`: the element's own key, or a
/// path of keys (`search/value/input`) ending at it, as `Runtime::find` resolves keys.
fn names(path: &str, key: &str) -> bool {
    let keyed: Vec<&str> = path.split('/').filter(|s| !s.starts_with('#')).collect();
    let want: Vec<&str> = key.split('/').collect();
    path.rsplit('/').next() == want.last().copied() && keyed.ends_with(&want)
}

/// The element `key` names (not one on its way out).
fn element(rt: &Runtime<App>, key: &str) -> Option<ElementInfo> {
    rt.elements().into_iter().find(|e| !e.exiting && names(&e.path, key))
}

fn shown(rt: &Runtime<App>, key: &str) -> bool {
    element(rt, key).is_some()
}

/// The middle of the part of `e` that's on screen.
fn on_screen_point(rt: &Runtime<App>, e: &ElementInfo) -> Option<(f32, f32)> {
    let [x, y, w, h] = e.visible;
    let (x0, y0) = (x.max(0.0), y.max(0.0));
    let (x1, y1) = ((x + w).min(rt.viewport.0), (y + h).min(rt.viewport.1));
    (x1 - x0 >= 1.0 && y1 - y0 >= 1.0).then(|| ((x0 + x1) / 2.0, (y0 + y1) / 2.0))
}

fn related(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

/// Where to press `e`: in view, scrolling its scroll views to it first as a person would.
fn reach(rt: &mut Runtime<App>, e: &ElementInfo) -> (f32, f32) {
    if let Some(p) = on_screen_point(rt, e) {
        return p;
    }
    let path = e.path.clone();
    rt.update(|_, tx| tx.scroll_into_view(path));
    settle(rt);
    let now = rt.elements().into_iter().find(|x| x.path == e.path && !x.exiting);
    now.and_then(|n| on_screen_point(rt, &n)).unwrap_or_else(|| panic!("{} can't be scrolled into view (its box is {:?})", e.path, e.rect))
}

/// Clicks `e` as a person would, after checking the press lands on it and not on something
/// drawn over it (a modal's scrim, another layer).
fn click_el(rt: &mut Runtime<App>, e: &ElementInfo) {
    let (x, y) = reach(rt, e);
    let hit = rt.element_at_with(x, y, Pick::new().interactive(true)).map(|p| p.path().to_owned());
    assert!(hit.as_deref().is_some_and(|h| related(h, &e.path)), "a press on {} lands on {hit:?} instead", e.path);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn click(rt: &mut Runtime<App>, key: &str) {
    let e = element(rt, key).unwrap_or_else(|| panic!("no {key:?} to click"));
    click_el(rt, &e);
}

/// A press where `key` is drawn, whatever takes it (for disabled controls).
fn press_at(rt: &mut Runtime<App>, key: &str) {
    let e = element(rt, key).unwrap_or_else(|| panic!("no {key:?} to press"));
    let (x, y) = reach(rt, &e);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn key(rt: &mut Runtime<App>, k: Key) {
    rt.key(KeyEvent { key: k, mods: Mods::default() });
    settle(rt);
}

fn shift_tab(rt: &mut Runtime<App>) {
    rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } });
    settle(rt);
}

/// ⌘`c` on macOS, Ctrl+`c` elsewhere, with the modifiers a window reports with it there.
fn command(rt: &mut Runtime<App>, c: char) {
    let mac = cfg!(target_os = "macos");
    rt.key(KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: !mac, logo: mac, ..Mods::default() } });
    settle(rt);
}

fn space(rt: &mut Runtime<App>) {
    key(rt, Key::Text(" ".into()));
}

/// Types `text` into whatever has focus, a key per character, and takes the one frame that
/// handles them.
fn type_now(rt: &mut Runtime<App>, text: &str) {
    for c in text.chars() {
        rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
    }
    rt.frame(0.0);
}

/// Types `text` into whatever has focus, then lets the window settle.
fn type_text(rt: &mut Runtime<App>, text: &str) {
    type_now(rt, text);
    settle(rt);
}

/// Replaces the text of the field `key` names, as select-all and typing does.
fn retype(rt: &mut Runtime<App>, key: &str, text: &str) {
    click(rt, key);
    command(rt, 'a');
    type_text(rt, text);
}

/// Replaces the text of the field `key` names with a paste, as select-all and ⌘V does.
fn paste_into(rt: &mut Runtime<App>, key: &str, text: &str) {
    click(rt, key);
    command(rt, 'a');
    rt.paste(text);
    settle(rt);
}

/// The focused element's path.
fn focused(rt: &Runtime<App>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused && !e.exiting).map(|e| e.path)
}

/// The focused control, named as a person would point at it: a text field by its field's key
/// (`search`, not its inner `value/input`), a segment by its control (`tabs/segment0`).
fn focus_name(rt: &Runtime<App>) -> String {
    let Some(path) = focused(rt) else { return "(nothing)".into() };
    let keyed: Vec<&str> = path.split('/').filter(|s| !s.starts_with('#')).collect();
    match keyed.as_slice() {
        [.., field, "value", "input"] | [.., field, "input"] => (*field).to_owned(),
        [.., control, segment] if segment.starts_with("segment") => format!("{control}/{segment}"),
        [.., last] => (*last).to_owned(),
        [] => path,
    }
}

/// Whether some element shows text containing `needle`.
fn shows_text(rt: &Runtime<App>, needle: &str) -> bool {
    rt.elements().iter().any(|e| !e.exiting && e.text.as_deref().is_some_and(|t| t.contains(needle)))
}

#[track_caller]
fn assert_shows(rt: &Runtime<App>, needle: &str) {
    assert!(shows_text(rt, needle), "expected the window to show {needle:?}");
}

/// What the text element `key` names says.
fn text_of(rt: &Runtime<App>, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

/// The page's headings, in order.
fn headings(rt: &Runtime<App>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| !e.exiting && e.role == "heading").filter_map(|e| e.text.or(e.label)).collect()
}

/// Whether any of the element `key` names is on screen (inside the window and its scroll views).
fn on_screen(rt: &Runtime<App>, key: &str) -> bool {
    element(rt, key).is_some_and(|e| on_screen_point(rt, &e).is_some())
}

/// The texts inside the element `key` names, in order.
fn texts_in(rt: &Runtime<App>, key: &str) -> Vec<String> {
    let Some(e) = element(rt, key) else { return Vec::new() };
    let prefix = format!("{}/", e.path);
    rt.elements().into_iter().filter(|c| !c.exiting && c.path.starts_with(&prefix)).filter_map(|c| c.text).collect()
}

/// Every node of the accessibility tree, without its children.
fn a11y_nodes(rt: &Runtime<App>) -> Vec<Value> {
    fn walk(n: &Value, out: &mut Vec<Value>) {
        let mut own = n.clone();
        if let Some(o) = own.as_object_mut() {
            o.remove("children");
        }
        out.push(own);
        for c in n.get("children").and_then(Value::as_array).into_iter().flatten() {
            walk(c, out);
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

/// The accessibility node keyed `key` (the first, in reading order).
fn a11y(rt: &Runtime<App>, key: &str) -> Value {
    a11y_nodes(rt).into_iter().find(|n| n["key"] == key).unwrap_or_else(|| panic!("no accessibility node keyed {key:?}"))
}

fn has_state(node: &Value, state: &str) -> bool {
    node["states"].as_array().is_some_and(|s| s.iter().any(|v| v == state))
}

fn a11y_name(node: &Value) -> &str {
    node["name"].as_str().unwrap_or("")
}

/// The toast on screen, if any.
fn toast(rt: &Runtime<App>) -> Option<String> {
    shown(rt, "toast").then(|| texts_in(rt, "toast").join(" "))
}

/// Routes the search worker's wake to the test, as `AppSpec::setup` routes it to the window.
fn search_waker(rt: &mut Runtime<App>) -> mpsc::Receiver<()> {
    let (tx, rx) = mpsc::channel();
    rt.state.search_results.set_waker(Arc::new(move || {
        let _ = tx.send(());
    }));
    rx
}

/// Waits for the search worker's answer to land, then takes the frame whose `poll` shows it.
fn await_search(rt: &mut Runtime<App>, woke: &mpsc::Receiver<()>) {
    woke.recv_timeout(Duration::from_secs(30)).expect("the search worker answers");
    settle(rt);
}

/// A `waxseal://` link the system hands the app, as Rune's headless runner delivers
/// `{"open_url": …}` to `App::on_open_url`.
fn open_link(rt: &mut Runtime<App>, url: &str) {
    rt.update(|s, tx| crate::on_url(s, url, tx));
    settle(rt);
}

fn apply(rt: &mut Runtime<App>, ev: Event) {
    rt.update(|s, tx| s.apply(ev, tx));
    settle(rt);
}

// ---------------------------------------------------------------------------------------------
// License keys signed with the public test seed (docs/spec/license-test-vector.json: bytes
// 0x01..0x20, published for tests and never a real key).

fn test_signing_key() -> SigningKey {
    SigningKey::from_bytes(&std::array::from_fn(|i| i as u8 + 1))
}

fn test_public_key() -> [u8; 32] {
    test_signing_key().verifying_key().to_bytes()
}

/// `WAX1-` + base64url(payload ‖ Ed25519 signature over the context and payload).
fn sign_key(signer: &SigningKey, payload: &str) -> String {
    let mut msg = license::CONTEXT.to_vec();
    msg.extend_from_slice(payload.as_bytes());
    let mut blob = payload.as_bytes().to_vec();
    blob.extend_from_slice(&signer.sign(&msg).to_bytes());
    format!("{}{}", license::PREFIX, base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(blob))
}

fn mint(name: &str, email: &str) -> String {
    let payload = format!(
        r#"{{"v":1,"lid":"lic_UITEST0000000001","prd":"waxseal","maj":1,"em":{},"nm":{},"iat":1764460800,"ed":"standard"}}"#,
        serde_json::to_string(email).unwrap(),
        serde_json::to_string(name).unwrap()
    );
    sign_key(&test_signing_key(), &payload)
}

/// Trusts the public test key instead of this build's.
fn trust_test_key(rt: &mut Runtime<App>) {
    rt.update(|s, _| s.license_public_key = test_public_key());
}

#[test]
fn minted_test_keys_match_the_spec_vector() {
    let v: Value = serde_json::from_str(include_str!("../../../docs/spec/license-test-vector.json")).unwrap();
    let public = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(test_public_key());
    assert_eq!(public, v["public_key_b64url"].as_str().unwrap());
    assert_eq!(sign_key(&test_signing_key(), v["payload_json"].as_str().unwrap()), v["license_key"].as_str().unwrap());
    let lic = license::verify(&mint("Jane Doe", "jane@example.com"), &test_public_key()).unwrap();
    assert_eq!(lic.holder(), "Jane Doe <jane@example.com>");
    // The app trusts its own key, not the test one, until a test swaps it in.
    let rt = open_light("library");
    assert_eq!(rt.state.license_public_key, license::embedded_public_key());
    assert!(license::verify(&mint("Jane Doe", "jane@example.com"), &rt.state.license_public_key).is_err());
}

// ---------------------------------------------------------------------------------------------
// 1. Every scene, in both appearances, at the minimum and default window sizes

/// Roles a person operates, enabled or not: each needs a name a screen reader can say.
const CONTROLS: &[&str] = &[
    "button",
    "default-button",
    "check-box",
    "switch",
    "radio-button",
    "text-input",
    "multiline-text-input",
    "password-input",
    "search-input",
    "combo-box",
    "tab",
    "link",
    "menu-item",
    "list-box-option",
    "slider",
    "splitter",
    "spin-button",
    "toggle-button",
];

/// Controls, and anything else that takes a click or focus (a meeting row), with no name.
fn unnamed_controls(rt: &Runtime<App>) -> Vec<String> {
    a11y_nodes(rt)
        .into_iter()
        .filter(|n| {
            let operable = n["actions"].as_array().is_some_and(|a| a.iter().any(|x| x == "click" || x == "focus"));
            operable || CONTROLS.contains(&n["role"].as_str().unwrap_or(""))
        })
        .filter(|n| a11y_name(n).trim().is_empty())
        .map(|n| format!("{} {:?} has no accessible name", n["role"], n["key"]))
        .collect()
}

/// Focusable controls drawn outside the window where nothing scrolls them into it: at the
/// minimum size, these couldn't be reached.
fn controls_out_of_reach(rt: &Runtime<App>) -> Vec<String> {
    let all = rt.elements();
    let by_path: std::collections::HashMap<&str, &ElementInfo> = all.iter().map(|e| (e.path.as_str(), e)).collect();
    let (w, h) = rt.viewport;
    let mut out = Vec::new();
    for e in all.iter().filter(|e| e.focusable && !e.inert && !e.exiting) {
        let mut scrolls = [false; 2];
        let mut p = e.path.as_str();
        while let Some(i) = p.rfind('/') {
            p = &p[..i];
            if let Some(a) = by_path.get(p) {
                scrolls[0] |= a.scroll_axes[0];
                scrolls[1] |= a.scroll_axes[1];
            }
        }
        let [x, y, ew, eh] = e.rect;
        let across = scrolls[0] || (x >= -0.5 && x + ew <= w + 0.5);
        let down = scrolls[1] || (y >= -0.5 && y + eh <= h + 0.5);
        if !across || !down {
            out.push(format!("{} ({:?}) is at {:?}, outside the {w}×{h} window", e.path, e.label, e.rect));
        }
    }
    out
}

fn luma(c: rune::Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

fn check_every_scene(size: (f32, f32), dark: bool) {
    let mut problems = Vec::new();
    for (name, _) in scenes::SCENES {
        let mut rt = open(name, size, dark);
        // Entrance motion and timers keep running without trouble.
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        if rt.instances.is_empty() {
            problems.push(format!("{name}: drew nothing"));
        }
        match element(&rt, "root") {
            Some(root) if (luma(root.fill) < 0.1) != dark => problems.push(format!("{name}: the page isn't {}", if dark { "dark" } else { "light" })),
            Some(_) => {}
            None => problems.push(format!("{name}: no root view")),
        }
        problems.extend(unnamed_controls(&rt).into_iter().map(|p| format!("{name}: {p}")));
        problems.extend(rt.elements().into_iter().filter(|e| e.path.contains("#dup")).map(|e| format!("{name}: duplicate sibling key at {}", e.path)));
        problems.extend(controls_out_of_reach(&rt).into_iter().map(|p| format!("{name}: {p}")));
    }
    assert!(problems.is_empty(), "{} problem(s) at {size:?}, {}:\n{}", problems.len(), if dark { "dark" } else { "light" }, problems.join("\n"));
}

#[test]
fn every_scene_renders_light_at_the_minimum_size() {
    check_every_scene(crate::MIN_SIZE, false);
}

#[test]
fn every_scene_renders_light_at_the_default_size() {
    check_every_scene(crate::SIZE, false);
}

#[test]
fn every_scene_renders_dark_at_the_minimum_size() {
    check_every_scene(crate::MIN_SIZE, true);
}

#[test]
fn every_scene_renders_dark_at_the_default_size() {
    check_every_scene(crate::SIZE, true);
}

/// In the smallest window: Stop stays on screen while recording, and the template list scrolls
/// to its last template and New template.
#[test]
fn the_smallest_window_still_reaches_stop_and_every_template() {
    let mut rt = open("recording", crate::MIN_SIZE, false);
    assert!(on_screen(&rt, "stop") && on_screen(&rt, "bookmark"));
    click(&mut rt, "stop");
    assert!(rt.state.recording.is_none());

    let mut rt = open("templates-custom", crate::MIN_SIZE, false);
    assert!(!on_screen(&rt, "template-new"), "below the fold at first");
    click(&mut rt, "template-new");
    let editing = rt.state.template_edit.as_ref().expect("a new template to edit");
    assert_eq!((editing.name.text.as_str(), editing.template.builtin), ("New template", false));
    click(&mut rt, "tl-t_DEMOCUSTOM");
    assert_eq!(rt.state.template_edit.as_ref().map(|e| e.template.id.as_str()), Some("t_DEMOCUSTOM"));
}

// ---------------------------------------------------------------------------------------------
// 2. Onboarding

fn step(rt: &Runtime<App>) -> OnboardingStep {
    match rt.state.phase {
        Phase::Onboarding(s) => s,
        ref p => panic!("not onboarding: {p:?}"),
    }
}

#[test]
fn onboarding_walks_every_step_with_its_buttons() {
    let mut rt = open_light("onboarding-welcome");
    // As on a first run: nothing downloaded, nothing heard yet.
    rt.update(|s, _| {
        s.stt_model = ModelState::Missing;
        s.llm_model = ModelState::Missing;
        s.prefs.onboarded = false;
    });
    settle(&mut rt);

    assert_eq!(step(&rt), OnboardingStep::Welcome);
    assert_eq!(headings(&rt), ["Meeting notes, sealed."]);
    assert!(!shown(&rt, "onboarding-back"), "the first step has nowhere to go back to");
    click(&mut rt, "onboarding-next");

    // Privacy: an optional passcode, asked for here and checked before going on.
    assert_eq!(step(&rt), OnboardingStep::Privacy);
    assert_eq!(headings(&rt), ["Your library is encrypted"]);
    assert!(!shown(&rt, "ob-pass-1"));
    click(&mut rt, "onboarding-passcode-switch");
    assert!(rt.state.onboarding_passcode);
    assert!(!shown(&rt, "passcode-dialog"), "Settings' passcode dialog must not open over onboarding's own fields");
    assert!(has_state(&a11y(&rt, "onboarding-passcode-switch"), "checked"));
    click(&mut rt, "onboarding-next");
    assert_eq!(step(&rt), OnboardingStep::Privacy, "an empty passcode doesn't pass");
    assert_eq!(text_of(&rt, "ob-pass-error").as_deref(), Some("Use at least 8 characters."));
    click(&mut rt, "ob-pass-1/value/input");
    type_text(&mut rt, "correct horse battery");
    click(&mut rt, "ob-pass-2/value/input");
    type_text(&mut rt, "correct horse batter");
    click(&mut rt, "onboarding-next");
    assert_eq!(step(&rt), OnboardingStep::Privacy, "passcodes that don't match don't pass");
    assert_eq!(text_of(&rt, "ob-pass-error").as_deref(), Some("The passcodes don't match."));
    let alert = a11y(&rt, "ob-pass-error");
    assert_eq!((alert["role"].as_str(), a11y_name(&alert)), (Some("alert"), "The passcodes don't match."), "a screen reader hears it");
    retype(&mut rt, "ob-pass-2/value/input", "correct horse battery");
    click(&mut rt, "onboarding-next");
    assert_eq!(step(&rt), OnboardingStep::Permissions);

    // Permissions: what the system reports about the microphone and system audio (the
    // backend's checks), with a retry for each.
    assert_eq!(headings(&rt), ["Hearing both sides"]);
    assert_shows(&rt, "Checking the microphone");
    apply(&mut rt, Event::MicPermission(false));
    apply(&mut rt, Event::SystemAudioTest(Err("System audio is silent — permission may be missing, or the output is muted.".into())));
    assert_shows(&rt, "No sound from the microphone.");
    assert_shows(&rt, "System audio is silent");
    click(&mut rt, "mic-check");
    assert_eq!(rt.state.mic_permission, None);
    assert_shows(&rt, "Checking the microphone");
    apply(&mut rt, Event::MicPermission(true));
    apply(&mut rt, Event::SystemAudioTest(Ok(-24.0)));
    assert_shows(&rt, "The microphone is working.");
    assert_shows(&rt, "Waxseal heard a test tone at -24 dB. System audio works.");

    // Back keeps what was chosen.
    click(&mut rt, "onboarding-back");
    assert_eq!(step(&rt), OnboardingStep::Privacy);
    assert!(rt.state.onboarding_passcode && shown(&rt, "ob-pass-1"));
    click(&mut rt, "onboarding-next");
    assert_eq!(step(&rt), OnboardingStep::Permissions);
    click(&mut rt, "onboarding-next");

    // Models: what this computer gets, downloaded on the way on (the download is the backend's).
    assert_eq!(step(&rt), OnboardingStep::Models);
    assert_eq!(headings(&rt), ["Two models, chosen for this computer"]);
    assert!(shown(&rt, "dl-Speech recognition") && shown(&rt, "dl-Notes"));
    click(&mut rt, "onboarding-next");
    assert!(matches!(rt.state.stt_model, ModelState::Downloading { .. }), "{:?}", rt.state.stt_model);
    assert!(matches!(rt.state.llm_model, ModelState::Downloading { .. }), "{:?}", rt.state.llm_model);

    // Consent, with the guide a click away and back.
    assert_eq!(step(&rt), OnboardingStep::Consent);
    assert_eq!(headings(&rt), ["Record with consent"]);
    assert_shows(&rt, crate::ui::dialogs::CONSENT_SCRIPT);
    click(&mut rt, "ob-guide");
    assert_eq!(rt.state.screen, Screen::ConsentGuide);
    assert_eq!(a11y_name(&a11y(&rt, "guide-back")), "Back");
    click(&mut rt, "guide-back");
    assert_eq!((rt.state.screen, step(&rt)), (Screen::Library, OnboardingStep::Consent));
    click(&mut rt, "onboarding-next");

    // Finish.
    assert_eq!(step(&rt), OnboardingStep::Finish);
    assert_eq!(headings(&rt), ["You're ready"]);
    assert!(has_state(&a11y(&rt, "ob-updates"), "checked"));
    click(&mut rt, "ob-updates");
    assert!(!rt.state.prefs.check_updates);
    // What "Open Waxseal" hands the backend to create the library with.
    assert_eq!(rt.state.passcode_form.as_ref().map(|f| f.first.text.as_str()), Some("correct horse battery"));
    click(&mut rt, "onboarding-done");
    assert_eq!(rt.state.phase, Phase::Ready);
    assert!(rt.state.prefs.onboarded);
    assert!(rt.state.passcode_form.is_none(), "the passcode isn't kept around");
    assert_shows(&rt, "Your meetings, sealed.");
    assert!(shown(&rt, "empty-record"));
}

/// Settings' passcode dialog: the same checks as onboarding's, then the backend takes over.
#[test]
fn adding_a_passcode_in_settings_checks_it_before_handing_it_over() {
    let mut rt = open_light("settings");
    assert_shows(&rt, "Encrypted · key in your system keychain");
    click(&mut rt, "set-passcode");
    assert_eq!(a11y_name(&a11y(&rt, "passcode-dialog")), "Protect with a passcode");
    click(&mut rt, "pass-1/value/input");
    type_text(&mut rt, "correct horse battery");
    click(&mut rt, "pass-2/value/input");
    type_text(&mut rt, "correct horse batter");
    click(&mut rt, "pass-save");
    let alert = a11y(&rt, "pass-error");
    assert_eq!((alert["role"].as_str(), a11y_name(&alert)), (Some("alert"), "The passcodes don't match."));
    retype(&mut rt, "pass-2/value/input", "correct horse battery");
    click(&mut rt, "pass-save");
    // Handed to the backend: the button waits for its answer.
    let form = rt.state.passcode_form.as_ref().expect("the dialog stays while the backend works");
    assert!(form.busy && form.error.is_none());
    assert!(has_state(&a11y(&rt, "pass-save"), "disabled"));
    let protection =
        waxseal_core::vault::Protection::Passcode { kdf: waxseal_core::crypto::KdfParams::DEFAULT, salt: String::new(), wrapped_key: String::new() };
    apply(&mut rt, Event::ProtectionChanged(protection));
    assert!(rt.state.passcode_form.is_none() && !shown(&rt, "passcode-dialog"));
    assert_eq!(toast(&rt).as_deref(), Some("Library protection updated."));
    assert_shows(&rt, "Encrypted · passcode required");
    assert_eq!(a11y_name(&a11y(&rt, "set-passcode")), "Change passcode");
    assert!(shown(&rt, "remove-passcode") && shown(&rt, "lock-after"));
}

// ---------------------------------------------------------------------------------------------
// 3. Recording, up to the backend

#[test]
fn record_opens_the_consent_reminder_which_gates_start() {
    let mut rt = open_light("library");
    assert_eq!(a11y_name(&a11y(&rt, "record")), "Record");
    click(&mut rt, "record");
    let c = rt.state.consent.as_ref().expect("Record asks about consent first");
    assert!(!c.confirmed);
    assert!(rt.state.recording.is_none());
    assert_eq!(a11y_name(&a11y(&rt, "consent-dialog")), "Before you record");
    assert_shows(&rt, "Tell everyone you're recording, and get their agreement first.");

    // Start waits for the confirmation.
    assert!(has_state(&a11y(&rt, "consent-start"), "disabled"));
    press_at(&mut rt, "consent-start");
    assert!(rt.state.recording.is_none() && rt.state.consent.is_some());
    click(&mut rt, "consent-check");
    assert!(rt.state.consent.as_ref().unwrap().confirmed);
    assert!(has_state(&a11y(&rt, "consent-check"), "checked"));
    assert!(!has_state(&a11y(&rt, "consent-start"), "disabled"));
    click(&mut rt, "consent-check");
    assert!(has_state(&a11y(&rt, "consent-start"), "disabled"), "unticking takes it back");

    // Choosing a template.
    assert_eq!(rt.state.consent.as_ref().unwrap().template_id, rt.state.library.default_template);
    click(&mut rt, "consent-template-trigger");
    assert!(rt.state.consent.as_ref().unwrap().template_open);
    let soap = rt
        .elements()
        .into_iter()
        .find(|e| !e.exiting && e.role == "option" && e.label.as_deref().is_some_and(|l| l.starts_with("Progress note (SOAP) — ")))
        .expect("the SOAP template is offered");
    click_el(&mut rt, &soap);
    let c = rt.state.consent.as_ref().unwrap();
    assert_eq!(c.template_id, "soap");
    assert!(!c.template_open);
    assert!(a11y(&rt, "consent-template-trigger")["value"].as_str().is_some_and(|v| v.starts_with("Progress note (SOAP)")));

    // Cancel closes it without recording.
    click(&mut rt, "consent-cancel");
    assert!(rt.state.consent.is_none() && rt.state.recording.is_none());
    assert!(!shown(&rt, "consent-dialog"));

    // ⌘R opens it too, afresh; Escape closes it.
    command(&mut rt, 'r');
    let c = rt.state.consent.as_ref().expect("⌘R asks about consent first");
    assert!(!c.confirmed);
    assert_eq!(c.template_id, rt.state.library.default_template);
    key(&mut rt, Key::Escape);
    assert!(rt.state.consent.is_none());
    assert!(!shown(&rt, "consent-dialog"));
}

#[test]
fn a_confirmed_recording_starts_and_stops_at_the_backend_boundary() {
    let mut rt = open_light("library");
    let before = rt.state.meetings.len();
    command(&mut rt, 'r');
    click(&mut rt, "consent-mode/segment1");
    assert_eq!(rt.state.consent.as_ref().unwrap().mode, RecordMode::Room);
    assert_shows(&rt, "One microphone in the room.");
    retype(&mut rt, "consent-title/value/input", "Site visit");
    click(&mut rt, "consent-check");
    click(&mut rt, "consent-start");

    let r = rt.state.recording.as_ref().expect("recording");
    assert_eq!((r.mic.clone(), r.system.clone()), (SourceUi::Starting, SourceUi::Off));
    assert!(rt.state.consent.is_none());
    assert_eq!(rt.state.meetings.len(), before + 1);
    let m = rt.state.selected_meeting().unwrap();
    assert_eq!((m.title.as_str(), &m.status), ("Site visit", &waxseal_core::model::MeetingStatus::Recording));
    assert_eq!(rt.state.tab, Tab::Transcript);
    for k in ["recording-panel", "timer", "stop", "bookmark", "meter-mic"] {
        assert!(shown(&rt, k), "{k} while recording");
    }
    assert!(!shown(&rt, "meter-system"), "in person there's no system audio to meter");
    assert_shows(&rt, "In-person mode: microphone only.");
    assert_shows(&rt, "Listening…");
    assert!(a11y_name(&a11y(&rt, "record")).starts_with("Recording · "));

    click(&mut rt, "stop");
    assert!(rt.state.recording.is_none());
    assert_eq!(rt.state.selected_meeting().unwrap().status, waxseal_core::model::MeetingStatus::Ready);
    assert!(!shown(&rt, "recording-panel"));
    assert_eq!(toast(&rt).as_deref(), Some("Nothing was transcribed in that recording."));
}

#[test]
fn recording_shows_stop_mark_moment_the_timer_and_both_meters() {
    let mut rt = open_light("recording");
    rt.check_live_only(false);
    let stop = a11y(&rt, "stop");
    assert_eq!((stop["role"].as_str(), a11y_name(&stop)), (Some("button"), "Stop"));
    assert!(stop["actions"].as_array().is_some_and(|a| a.iter().any(|x| x == "click")));
    let mark = a11y(&rt, "bookmark");
    assert_eq!((mark["role"].as_str(), a11y_name(&mark)), (Some("button"), "Mark moment"));
    let timer = element(&rt, "timer").unwrap();
    assert_eq!((timer.role, timer.label.as_deref(), timer.text.as_deref()), ("timer", Some("Elapsed 12:34"), Some("12:34")));

    // Both meters, each under its source, filled to its level.
    assert_shows(&rt, "Me (microphone) · MacBook Pro Microphone");
    assert_shows(&rt, "Them (system audio) · MacBook Pro Speakers");
    let fill = |rt: &Runtime<App>, key: &str| {
        let meter = element(rt, key).unwrap_or_else(|| panic!("no {key}"));
        assert_eq!(meter.rect[2], METER_W);
        element(rt, &format!("{key}-fill")).unwrap().rect[0] - meter.rect[0]
    };
    assert!((fill(&rt, "meter-mic") - meter_offset(0.42)[0]).abs() < 0.5);
    assert!((fill(&rt, "meter-system") - meter_offset(0.68)[0]).abs() < 0.5);
    // The recorder moves them ~25 times a second without rebuilding the view.
    let commits = rt.stats.commits;
    rt.state.recording.as_ref().unwrap().mic_level.set(meter_offset(0.9));
    for _ in 0..5 {
        rt.frame(1.0 / 60.0);
    }
    assert!((fill(&rt, "meter-mic") - meter_offset(0.9)[0]).abs() < 0.5);
    assert_eq!(rt.stats.commits, commits);

    click(&mut rt, "bookmark");
    let m = rt.state.meeting("m_DEMO000000000009").unwrap();
    assert_eq!(m.bookmarks.iter().map(|b| (b.at_ms, b.label.as_str())).collect::<Vec<_>>(), [(754_000, "Moment 1")]);
    assert_eq!(toast(&rt).as_deref(), Some("Marked 12:34"));

    // Stop ends it (with no backend, at once) and hands the transcript to the notes writer,
    // since notes are written when a recording ends and the notes model is ready.
    click(&mut rt, "stop");
    assert!(rt.state.recording.is_none());
    let m = rt.state.meeting("m_DEMO000000000009").unwrap();
    assert_eq!((m.duration_ms, &m.status), (754_000, &waxseal_core::model::MeetingStatus::Summarizing));
    assert_eq!(rt.state.jobs.get("m_DEMO000000000009"), Some(&Job::Summarizing { stage: "Starting".into(), fraction: 0.0 }));
    assert!(!shown(&rt, "recording-panel"));
    assert_eq!(a11y_name(&a11y(&rt, "record")), "Record");
    assert!(a11y_name(&a11y(&rt, "row-m_DEMO000000000009")).ends_with(", Writing notes"));
}

// ---------------------------------------------------------------------------------------------
// 4. The trial

#[test]
fn an_expired_trial_gates_recording_but_not_reading_searching_or_exporting() {
    let mut rt = open_light("trial-expired");
    let woke = search_waker(&mut rt);
    assert!(matches!(rt.state.entitlement, Entitlement::TrialExpired { .. }));
    assert!(texts_in(&rt, "trial-ended").iter().any(|t| t.starts_with("Your trial has ended. Your meetings are still here")));
    assert_eq!(a11y_name(&a11y(&rt, "record")), "Record (activate)");
    assert_eq!(a11y_name(&a11y(&rt, "license-chip")), "Trial ended — activate to record. Open license settings");

    // Record asks for a license instead of consent: by button and by ⌘R.
    click(&mut rt, "record");
    assert!(rt.state.consent.is_none() && rt.state.recording.is_none());
    assert_eq!(a11y_name(&a11y(&rt, "license-dialog")), "Activate Waxseal to record");
    assert_shows(&rt, "To record new meetings, activate Waxseal.");
    click(&mut rt, "license-cancel");
    assert!(rt.state.license_dialog.is_none());
    command(&mut rt, 'r');
    assert!(rt.state.license_dialog.is_some() && rt.state.consent.is_none());
    key(&mut rt, Key::Escape);
    assert!(rt.state.license_dialog.is_none());

    // Opening another meeting.
    click(&mut rt, "row-m_DEMO000000000003");
    assert_eq!(rt.state.selected.as_deref(), Some("m_DEMO000000000003"));
    assert!(headings(&rt).iter().any(|h| h == "Acme — Q4 operating review"));
    assert_shows(&rt, "Margins fell two points on freight");

    // Searching.
    command(&mut rt, 'k');
    type_text(&mut rt, "aquifer");
    await_search(&mut rt, &woke);
    assert_eq!(rt.state.hits.iter().map(|h| h.meeting_id.as_str()).collect::<Vec<_>>(), ["m_DEMO000000000004"]);
    click(&mut rt, "hit-0");
    assert_eq!((rt.state.selected.as_deref(), rt.state.tab), (Some("m_DEMO000000000004"), Tab::Transcript));

    // Exporting: the save dialog asks where (writing the file is the backend's).
    click(&mut rt, "export");
    assert!(rt.state.export_menu);
    click(&mut rt, "export-pdf-all");
    let (kind, options) = rt.file_dialog().expect("Export asks where to save");
    assert_eq!((kind, options.title.as_str()), (FileDialogKind::Save, "Export"));
    assert!(options.file_name.as_deref().is_some_and(|n| n.ends_with(".pdf")), "{:?}", options.file_name);
    rt.resolve_file_dialog(Some(std::env::temp_dir().join("waxseal-ui-test-export.pdf"))).unwrap();
    settle(&mut rt);
    assert_eq!(toast(&rt), None);

    // And copying.
    click(&mut rt, "export");
    click(&mut rt, "copy-transcript");
    let copied = rt.copy_request.take().expect("Copy transcript writes the clipboard");
    assert!(copied.content().text().contains("the aquifer has fallen about twelve metres"));
    assert_eq!(toast(&rt).as_deref(), Some("Transcript copied."));
}

#[test]
fn the_trial_counts_down_where_you_can_see_it() {
    let mut rt = open_light("library");
    assert!(matches!(rt.state.entitlement, Entitlement::Trial { days_left: 11, .. }));
    assert_eq!(a11y_name(&a11y(&rt, "license-chip")), "Trial · 11 days left. Open license settings");
    assert!(!shown(&rt, "trial-ending"), "no banner while plenty of the trial is left");
    click(&mut rt, "license-chip");
    assert_eq!(rt.state.screen, Screen::Settings);
    assert_eq!(texts_in(&rt, "license-card").first().map(String::as_str), Some("Trial · 11 days left"));

    let mut rt = open_light("trial-ending");
    assert!(texts_in(&rt, "trial-ending").iter().any(|t| t == "2 days left in your trial."));
    assert_eq!(a11y_name(&a11y(&rt, "license-chip")), "Trial · 2 days left. Open license settings");
    // On the last day it says so, in the singular.
    rt.update(|s, _| {
        let now = scenes::fixed_now();
        s.trial =
            license::TrialClock { started_at: (now - chrono::Duration::days(14) + chrono::Duration::hours(5)).timestamp(), last_seen_at: now.timestamp() };
        s.refresh_entitlement();
    });
    settle(&mut rt);
    assert!(texts_in(&rt, "trial-ending").iter().any(|t| t == "1 day left in your trial."));
    assert_eq!(a11y_name(&a11y(&rt, "license-chip")), "Trial · 1 day left. Open license settings");
    // Buying opens the purchase page in the browser (recorded here, never opened).
    click(&mut rt, "trial-buy");
    assert_eq!(rt.take_url_requests(), [crate::actions::BUY_URL]);
}

// ---------------------------------------------------------------------------------------------
// 5. Activating a license

const FORMAT_ERROR: &str = "That doesn't look like a Waxseal license key. Keys start with WAX1-.";

#[test]
fn the_license_dialog_explains_bad_keys_and_activates_a_good_one() {
    let mut rt = open_light("settings");
    trust_test_key(&mut rt);
    click(&mut rt, "license-enter");
    assert_eq!(a11y_name(&a11y(&rt, "license-dialog")), "Activate Waxseal");
    assert_shows(&rt, "Paste the license key from your purchase email or the purchase page.");
    assert!(has_state(&a11y(&rt, "license-activate"), "disabled"));

    let error = |rt: &Runtime<App>| texts_in(rt, "license-error").join(" ");
    paste_into(&mut rt, "license-key/input", "hello");
    assert_eq!(error(&rt), FORMAT_ERROR);
    assert!(has_state(&a11y(&rt, "license-error"), "live-polite"), "a screen reader hears the verdict");
    assert!(has_state(&a11y(&rt, "license-activate"), "disabled"));
    let good = mint("Jane Doe", "jane@example.com");
    let mut tampered: Vec<char> = good.chars().collect();
    let i = tampered.len() - 10;
    tampered[i] = if tampered[i] == 'A' { 'B' } else { 'A' };
    paste_into(&mut rt, "license-key/input", &tampered.into_iter().collect::<String>());
    assert_eq!(error(&rt), "This license key isn't valid. Check that it was copied completely.");
    let other = sign_key(&test_signing_key(), r#"{"v":1,"lid":"lic_X","prd":"otherapp","maj":1,"em":"jane@example.com","nm":"","iat":0,"ed":""}"#);
    paste_into(&mut rt, "license-key/input", &other);
    assert_eq!(error(&rt), "This key is for a different product.");
    assert!(has_state(&a11y(&rt, "license-activate"), "disabled"));
    assert!(rt.state.license.is_none());

    // The real key, pasted from an email with its line breaks.
    let wrapped = good.chars().collect::<Vec<_>>().chunks(40).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("\n");
    paste_into(&mut rt, "license-key/input", &wrapped);
    assert!(!shown(&rt, "license-error"));
    assert_eq!(texts_in(&rt, "license-ok"), ["Valid license for Jane Doe <jane@example.com>"]);
    assert!(has_state(&a11y(&rt, "license-ok"), "live-polite"));
    assert!(!has_state(&a11y(&rt, "license-activate"), "disabled"));
    click(&mut rt, "license-activate");

    assert!(rt.state.license_dialog.is_none());
    assert!(rt.state.entitlement.is_licensed());
    assert_eq!(rt.state.license.as_ref().map(|l| l.holder()).as_deref(), Some("Jane Doe <jane@example.com>"));
    assert_eq!(rt.state.prefs.license_key.as_deref(), Some(good.as_str()), "kept without the line breaks");
    assert_eq!(toast(&rt).as_deref(), Some("Waxseal is activated. Thank you, Jane Doe."));
    assert_eq!(texts_in(&rt, "license-card").first().map(String::as_str), Some("Waxseal is activated"));
    click(&mut rt, "settings-back");
    assert_eq!(a11y_name(&a11y(&rt, "license-chip")), "Licensed. Open license settings");
}

#[test]
fn an_activation_link_opens_the_dialog_ready_to_confirm() {
    let mut rt = open_light("trial-expired");
    trust_test_key(&mut rt);
    // Other links do nothing.
    open_link(&mut rt, "waxseal://settings?key=WAX1-x");
    assert!(rt.state.license_dialog.is_none());
    // A link with a bad key says what's wrong.
    open_link(&mut rt, "waxseal://activate?key=WAX1-nope");
    assert!(rt.state.license_dialog.as_ref().is_some_and(|d| d.from_link));
    assert_eq!(texts_in(&rt, "license-error").join(" "), FORMAT_ERROR);
    click(&mut rt, "license-cancel");

    // A good one: checked already, waiting for a confirmation.
    let key_text = mint("Jane Doe", "jane@example.com");
    open_link(&mut rt, &format!("waxseal://activate?key={key_text}"));
    assert_eq!(a11y_name(&a11y(&rt, "license-dialog")), "Activate Waxseal");
    assert_shows(&rt, "Confirm to activate Waxseal on this computer.");
    assert_eq!(texts_in(&rt, "license-ok"), ["Valid license for Jane Doe <jane@example.com>"]);
    assert!(rt.state.license.is_none(), "a link alone doesn't activate");
    // Return confirms: Activate is the dialog's default button.
    key(&mut rt, Key::Enter);
    assert!(rt.state.license_dialog.is_none());
    assert!(rt.state.entitlement.is_licensed());
    assert_eq!(rt.state.prefs.license_key.as_deref(), Some(key_text.as_str()));
    assert_eq!(a11y_name(&a11y(&rt, "record")), "Record");
    assert!(!shown(&rt, "trial-ended"));
    // Recording is open again.
    click(&mut rt, "record");
    assert!(rt.state.consent.is_some());
}

#[test]
fn deactivating_asks_for_confirmation_first() {
    let mut rt = open_light("licensed");
    assert_eq!(texts_in(&rt, "license-card").first().map(String::as_str), Some("Waxseal is activated"));
    assert_shows(&rt, "Licensed to Jane Doe <jane@example.com>");
    click(&mut rt, "license-deactivate");
    assert_eq!(rt.state.confirm, Some(Confirm::Deactivate));
    assert_eq!(a11y_name(&a11y(&rt, "confirm-dialog")), "Deactivate this computer?");
    assert_shows(&rt, "Recording stops working here until you activate again.");
    assert!(rt.state.entitlement.is_licensed(), "nothing changes until it's confirmed");
    click(&mut rt, "confirm-cancel");
    assert!(rt.state.confirm.is_none() && rt.state.entitlement.is_licensed());

    click(&mut rt, "license-deactivate");
    assert_eq!(a11y_name(&a11y(&rt, "confirm-ok")), "Deactivate");
    click(&mut rt, "confirm-ok");
    assert!(rt.state.confirm.is_none());
    assert!(rt.state.license.is_none() && rt.state.prefs.license_key.is_none());
    assert!(matches!(rt.state.entitlement, Entitlement::Trial { days_left: 11, .. }));
    assert_eq!(toast(&rt).as_deref(), Some("This computer is deactivated. Your key works on another computer."));
    assert_eq!(texts_in(&rt, "license-card").first().map(String::as_str), Some("Trial · 11 days left"));
}

#[test]
fn return_never_confirms_a_destructive_dialog() {
    // Return presses the focused button on Windows and Linux, and the default button everywhere:
    // in a destructive confirmation that must be Cancel, wherever focus is.
    let mut rt = open_light("confirm-delete");
    assert_eq!(rt.state.confirm, Some(Confirm::DeleteMeeting("m_DEMO000000000001".into())));
    key(&mut rt, Key::Enter);
    assert!(rt.state.confirm.is_none(), "Return cancels");
    assert!(rt.state.meetings.iter().any(|m| m.id == "m_DEMO000000000001"), "nothing was deleted");

    let mut rt = open_light("licensed");
    click(&mut rt, "license-deactivate");
    key(&mut rt, Key::Tab);
    key(&mut rt, Key::Enter);
    assert!(rt.state.confirm.is_none() && rt.state.entitlement.is_licensed(), "still licensed");
}

#[test]
fn a_failed_passcode_change_leaves_the_form_ready_to_retry() {
    let mut rt = open_light("settings");
    rt.update(|s, _| {
        s.passcode_form = Some(PasscodeForm::new());
        if let Some(f) = s.passcode_form.as_mut() {
            f.busy = true;
        }
    });
    rt.update(|s, tx| s.apply(Event::PasscodeFailed("The passcode wasn't set: the keychain refused".into()), tx));
    let f = rt.state.passcode_form.as_ref().expect("the form stays open");
    assert!(!f.busy, "it can be submitted again");
    assert_eq!(f.error.as_deref(), Some("The passcode wasn't set: the keychain refused"));
}

// ---------------------------------------------------------------------------------------------
// 6. When things go wrong: a message, and a way forward

#[test]
fn a_wrong_passcode_says_so_and_lets_you_try_again() {
    let mut rt = open_light("locked-error");
    let alert = a11y(&rt, "unlock-error");
    assert_eq!((alert["role"].as_str(), a11y_name(&alert)), (Some("alert"), "That passcode isn't right"));
    assert!(has_state(&a11y(&rt, "unlock"), "disabled"), "nothing to unlock with yet");
    click(&mut rt, "unlock-passcode/value/input");
    type_text(&mut rt, "hunter22");
    assert!(!has_state(&a11y(&rt, "unlock"), "disabled"));
    // Return tries it; the error goes while the backend checks.
    key(&mut rt, Key::Enter);
    assert!(rt.state.unlock_error.is_none() && !shown(&rt, "unlock-error"));
    // Wrong again: said again, the field cleared and focused for another try.
    apply(&mut rt, Event::UnlockFailed("That passcode isn't right".into()));
    assert_eq!(a11y_name(&a11y(&rt, "unlock-error")), "That passcode isn't right");
    assert!(rt.state.passcode.text.is_empty());
    assert_eq!(focus_name(&rt), "unlock-passcode");
    type_text(&mut rt, "correct horse");
    click(&mut rt, "unlock");
    assert!(rt.state.unlock_error.is_none());
}

#[test]
fn a_library_that_wont_open_explains_and_says_what_to_do() {
    let mut rt = open_light("failed");
    assert_eq!(headings(&rt), ["Waxseal couldn't open your library"]);
    assert_shows(&rt, "The key for your library is missing from the system keychain.");
    assert_shows(&rt, "Nothing has been deleted. Quit and reopen Waxseal to try again.");
    // Nothing behind it pretends to work meanwhile.
    command(&mut rt, ',');
    command(&mut rt, 'r');
    assert_eq!(rt.state.screen, Screen::Library);
    assert!(rt.state.consent.is_none() && rt.state.license_dialog.is_none());
    assert_eq!(headings(&rt), ["Waxseal couldn't open your library"]);
}

#[test]
fn an_error_toast_is_announced_and_goes_away_by_itself() {
    let mut rt = open_light("error-toast");
    let t = a11y(&rt, "toast");
    assert_eq!(t["role"], "status");
    assert!(has_state(&t, "live-polite"));
    assert_eq!(a11y_name(&t), "Couldn't start audio capture: no microphone was found");
    // It doesn't get in the way.
    click(&mut rt, "record");
    assert!(rt.state.consent.is_some());
    key(&mut rt, Key::Escape);
    // An error toast stays six seconds.
    rt.update(|s, _| s.toast("Couldn't start audio capture: no microphone was found", true));
    rt.frame(5.0);
    assert!(toast(&rt).is_some());
    rt.frame(1.5);
    settle(&mut rt);
    assert_eq!(toast(&rt), None);
}

#[test]
fn an_invalid_license_key_explains_and_offers_ways_forward() {
    let mut rt = open_light("license-invalid");
    assert_eq!(texts_in(&rt, "license-error").join(" "), FORMAT_ERROR);
    assert!(has_state(&a11y(&rt, "license-activate"), "disabled"));
    // Buy one, or recover a lost one (both open in the browser: recorded here, never opened).
    click(&mut rt, "license-recover");
    click(&mut rt, "license-buy");
    assert_eq!(rt.take_url_requests(), [format!("{}recover/", crate::actions::SITE_URL), crate::actions::BUY_URL.to_owned()]);
    // Or fix the key.
    trust_test_key(&mut rt);
    paste_into(&mut rt, "license-key/input", &mint("Jane Doe", "jane@example.com"));
    assert!(!shown(&rt, "license-error"));
    assert!(!has_state(&a11y(&rt, "license-activate"), "disabled"));
    // Or not now.
    click(&mut rt, "license-cancel");
    assert!(rt.state.license_dialog.is_none() && rt.state.license.is_none());
}

#[test]
fn denied_permissions_say_what_to_fix_and_let_you_retry_or_go_on() {
    let mut rt = open_light("onboarding-permissions-denied");
    assert_shows(&rt, "No sound from the microphone.");
    if cfg!(target_os = "macos") {
        assert_shows(&rt, "Allow Waxseal in System Settings → Privacy & Security → Microphone, then check again.");
    } else {
        assert_shows(&rt, "Check that one is connected and not muted.");
    }
    assert_shows(&rt, "System audio is silent — permission may be missing, or the output is muted.");
    assert_eq!(a11y_name(&a11y(&rt, "mic-check")), "Check again");
    assert_eq!(a11y_name(&a11y(&rt, "system-test")), "Play a test tone");
    click(&mut rt, "system-test");
    assert_eq!(rt.state.system_test, None);
    assert!(!shows_text(&rt, "System audio is silent"));
    click(&mut rt, "mic-check");
    assert_eq!(rt.state.mic_permission, None);
    assert_shows(&rt, "Checking the microphone");
    // It doesn't hold you up.
    click(&mut rt, "onboarding-next");
    assert_eq!(step(&rt), OnboardingStep::Models);
}

// ---------------------------------------------------------------------------------------------
// 7. The keyboard

#[test]
fn tab_moves_focus_through_the_library_in_reading_order() {
    let mut rt = open_light("library");
    assert_eq!(focused(&rt), None);
    let mut order = Vec::new();
    for _ in 0..18 {
        key(&mut rt, Key::Tab);
        order.push(focus_name(&rt));
    }
    assert_eq!(
        order,
        [
            "record",
            "search",
            "row-m_DEMO000000000001",
            "import",
            "nav-templates",
            "nav-settings",
            "license-chip",
            "tabs/segment0",
            "export",
            "delete",
            "ai-0",
            "ai-1",
            "ai-2",
            "notes-edit",
            "notes-redo",
            "play",
            "sidebar-toggle",
            "record",
        ]
    );
    shift_tab(&mut rt);
    assert_eq!(focus_name(&rt), "sidebar-toggle", "Shift-Tab goes back");

    // The meeting list is one stop; arrows move along it, opening each meeting.
    key(&mut rt, Key::Tab);
    key(&mut rt, Key::Tab);
    key(&mut rt, Key::Tab);
    assert_eq!(focus_name(&rt), "row-m_DEMO000000000001");
    key(&mut rt, Key::Down);
    assert_eq!(focus_name(&rt), "row-m_DEMO000000000002");
    assert_eq!(rt.state.selected.as_deref(), Some("m_DEMO000000000002"));
}

/// Rune follows AppKit on every platform: Space presses the focused control, Return the
/// window's or dialog's default button (a focused text field's submit comes first).
#[test]
fn space_presses_the_focused_control_and_return_the_default_button() {
    let mut rt = open_light("library");
    key(&mut rt, Key::Tab);
    assert_eq!(focus_name(&rt), "record");
    space(&mut rt);
    assert!(rt.state.consent.is_some(), "Space on Record opens the consent reminder");
    for _ in 0..12 {
        if focus_name(&rt) == "consent-check" {
            break;
        }
        key(&mut rt, Key::Tab);
    }
    assert_eq!(focus_name(&rt), "consent-check");
    space(&mut rt);
    assert!(rt.state.consent.as_ref().unwrap().confirmed, "Space ticks the focused checkbox");
    key(&mut rt, Key::Enter);
    assert!(rt.state.consent.is_none() && rt.state.recording.is_some(), "Return presses Start recording, the default button");
    command(&mut rt, 'r');
    assert!(rt.state.recording.is_none(), "⌘R stops it");

    // Onboarding's Continue is each step's default button.
    let mut rt = open_light("onboarding-welcome");
    key(&mut rt, Key::Enter);
    assert_eq!(step(&rt), OnboardingStep::Privacy);
}

#[test]
fn escape_closes_dialogs_menus_and_screens() {
    let mut rt = open_light("library");
    // The consent reminder, its template list first.
    command(&mut rt, 'r');
    click(&mut rt, "consent-template-trigger");
    key(&mut rt, Key::Escape);
    assert!(rt.state.consent.as_ref().is_some_and(|c| !c.template_open), "first the list");
    key(&mut rt, Key::Escape);
    assert!(rt.state.consent.is_none(), "then the dialog");
    // The export menu.
    command(&mut rt, 'e');
    assert!(rt.state.export_menu && shown(&rt, "export-menu"));
    key(&mut rt, Key::Escape);
    assert!(!rt.state.export_menu);
    // A confirmation, without doing what it asks.
    click(&mut rt, "delete");
    assert!(rt.state.confirm.is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.confirm.is_none());
    assert_eq!(rt.state.meetings.len(), 6);
    // The rename-speaker and write-notes dialogs.
    click(&mut rt, "notes-redo");
    assert!(rt.state.regenerate_open);
    key(&mut rt, Key::Escape);
    assert!(!rt.state.regenerate_open);
    click(&mut rt, "tabs/segment1");
    click(&mut rt, "spk-2000");
    assert!(rt.state.speaker_edit.is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.speaker_edit.is_none());
    // Settings and Templates go back to the library, and the license dialog closes on the way.
    click(&mut rt, "license-chip");
    click(&mut rt, "license-enter");
    assert!(rt.state.license_dialog.is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.license_dialog.is_none());
    assert_eq!(rt.state.screen, Screen::Settings);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.screen, Screen::Library);
    click(&mut rt, "nav-templates");
    assert_eq!(rt.state.screen, Screen::Templates);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.screen, Screen::Library);
    // The "call detected" offer.
    rt.update(|s, _| s.detected = Some("Zoom".into()));
    settle(&mut rt);
    assert!(shown(&rt, "detected"));
    key(&mut rt, Key::Escape);
    assert!(rt.state.detected.is_none() && !shown(&rt, "detected"));
}

#[test]
fn command_comma_opens_settings() {
    let mut rt = open_light("library");
    command(&mut rt, ',');
    assert_eq!(rt.state.screen, Screen::Settings);
    assert!(shown(&rt, "settings-recording"));
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.screen, Screen::Library);
    // Even while typing in a field.
    command(&mut rt, 'k');
    type_text(&mut rt, "Rivera");
    command(&mut rt, ',');
    assert_eq!(rt.state.screen, Screen::Settings);
    // Not while the library is locked.
    let mut rt = open_light("locked");
    command(&mut rt, ',');
    assert_eq!(rt.state.screen, Screen::Library);
    assert!(shown(&rt, "unlock"));
}

#[test]
fn command_k_or_f_focuses_search_and_typing_finds_meetings() {
    let mut rt = open_light("library");
    // A longer pause before searching than the app's 90 ms, so a slow machine still sees the
    // wait before the answer lands.
    rt.state.search_results = rune::Latest::default().debounce(Duration::from_secs(1));
    let woke = search_waker(&mut rt);
    command(&mut rt, 'k');
    assert_eq!(focus_name(&rt), "search");
    type_now(&mut rt, "Denver");
    assert_eq!(rt.state.search.text, "Denver");
    assert_eq!(a11y_name(&a11y(&rt, "results")), "Searching…");
    await_search(&mut rt, &woke);
    assert_eq!(a11y_name(&a11y(&rt, "results")), "1 result");
    assert!(a11y_name(&a11y(&rt, "hit-0")).starts_with("Rivera v. Northwind — intake call, "));
    assert!(!shown(&rt, "group-Today") && !shown(&rt, "row-m_DEMO000000000002"), "results replace the meeting list");

    // Clearing the query brings the meetings back.
    command(&mut rt, 'a');
    key(&mut rt, Key::Backspace);
    assert!(rt.state.hits.is_empty() && !shown(&rt, "results"));
    assert!(shown(&rt, "row-m_DEMO000000000002"));

    // ⌘F does the same, from another screen.
    click(&mut rt, "nav-settings");
    assert_eq!(rt.state.screen, Screen::Settings);
    command(&mut rt, 'f');
    assert_eq!(rt.state.screen, Screen::Library);
    assert_eq!(focus_name(&rt), "search");
    type_text(&mut rt, "zebra crossing");
    await_search(&mut rt, &woke);
    assert_eq!(a11y_name(&a11y(&rt, "results")), "0 results");
    assert_shows(&rt, "No meetings match.");
}

// ---------------------------------------------------------------------------------------------
// 8. Search results open where the match is

/// Searches for `query` from the keyboard and returns its only match (shown as row `hit-0`).
fn search_one(rt: &mut Runtime<App>, woke: &mpsc::Receiver<()>, query: &str) -> waxseal_core::search::Hit {
    command(rt, 'k');
    type_text(rt, query);
    await_search(rt, woke);
    assert_eq!(rt.state.hits.len(), 1, "{query:?} matches one meeting");
    rt.state.hits[0].clone()
}

#[test]
fn a_notes_match_opens_the_notes() {
    let mut rt = open_light("library");
    let woke = search_waker(&mut rt);
    click(&mut rt, "tabs/segment1");
    assert_eq!(rt.state.tab, Tab::Transcript);
    let hit = search_one(&mut rt, &woke, "limitation");
    assert_eq!((hit.meeting_id.as_str(), hit.field), ("m_DEMO000000000001", Field::Notes));
    assert!(a11y_name(&a11y(&rt, "hit-0")).contains(", Notes: "));
    click(&mut rt, "hit-0");
    assert_eq!(rt.state.tab, Tab::Notes);
    assert!(shown(&rt, "notes-body") && on_screen(&rt, "tabs"));
}

#[test]
fn a_transcript_match_opens_the_transcript_at_that_line() {
    let mut rt = open_light("library");
    let woke = search_waker(&mut rt);
    // The line is far down the transcript: out of sight when the transcript opens.
    click(&mut rt, "tabs/segment1");
    assert!(shown(&rt, "seg-177000") && !on_screen(&rt, "seg-177000"));
    click(&mut rt, "tabs/segment0");
    let hit = search_one(&mut rt, &woke, "blamed");
    assert_eq!((hit.meeting_id.as_str(), hit.field, hit.at_ms), ("m_DEMO000000000001", Field::Transcript, Some(177_000)));
    assert!(a11y_name(&a11y(&rt, "hit-0")).contains(", Ms. Rivera: "));
    click(&mut rt, "hit-0");
    assert_eq!(rt.state.tab, Tab::Transcript);
    assert!(on_screen(&rt, "seg-177000"), "the matching line is scrolled into view");
}

#[test]
fn a_transcript_match_inside_a_longer_turn_opens_at_that_turn() {
    let mut rt = open_light("library");
    let woke = search_waker(&mut rt);
    // Transcript rows are speaker turns. Say Ms. Rivera's last answers ran together: her lines
    // from 2:32 to 3:16 are one turn, so no row starts at the matching line (2:57).
    rt.update(|s, _| {
        let m = s.meeting_mut("m_DEMO000000000001").unwrap();
        m.segments[10].speaker = "them".into();
    });
    click(&mut rt, "tabs/segment1");
    assert!(!shown(&rt, "seg-177000") && !shown(&rt, "seg-161000"));
    assert!(shown(&rt, "seg-152000") && !on_screen(&rt, "seg-152000"));
    click(&mut rt, "tabs/segment0");
    let hit = search_one(&mut rt, &woke, "blamed");
    assert_eq!(hit.at_ms, Some(177_000));
    click(&mut rt, "hit-0");
    assert_eq!(rt.state.tab, Tab::Transcript);
    assert!(on_screen(&rt, "seg-152000"), "the turn holding the matching line is scrolled into view");
}
