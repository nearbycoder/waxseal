//! First run (welcome → privacy → permissions → models → consent → finish), the unlock screen,
//! and the loading and failure states.

use std::borrow::Cow;

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use waxseal_core::engines::{self, ModelKind};

use super::widgets::*;
use crate::services::Cmd;
use crate::state::*;
use crate::theme::{self, Ink};

fn frame(ink: &Ink, step: Option<OnboardingStep>, content: El) -> El {
    let mut c = col().key("onboarding").w_full().h_full().fill(ink.paper).center().padding(32.0).window_drag();
    if let Some(step) = step {
        let mut dots = row().gap(6.0).mb(22.0).a11y_hidden();
        for s in OnboardingStep::ALL {
            dots = dots.child(el().size(if s == step { 18.0 } else { 6.0 }, 6.0).radius(3.0).fill(if s.index() <= step.index() { ink.wax } else { ink.rule }));
        }
        c = c.child(dots);
    }
    c.child(col().key("onboarding-card").w(560.0).gap(16.0).no_window_drag().child(content))
}

fn nav(ink: &Ink, back: bool, next_label: &str, next_enabled: bool, next: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let mut r = row().w_full().justify_between().center_y().mt(10.0);
    r = r.child(if back {
        quiet_button("onboarding-back", "Back", Some(&BACK), ink, |s, _| {
            if let Phase::Onboarding(step) = s.phase {
                s.phase = Phase::Onboarding(step.prev());
            }
        })
    } else {
        el()
    });
    r.child(wax_button("onboarding-next", next_label, None, ink, next_enabled, next).default_button())
}

fn advance(s: &mut App) {
    if let Phase::Onboarding(step) = s.phase {
        s.phase = Phase::Onboarding(step.next());
    }
}

fn promise(ic: &'static rune::Icon, title: &str, detail: &str, ink: &Ink) -> El {
    row()
        .w_full()
        .gap(12.0)
        .child(row().size(30.0, 30.0).radius(15.0).fill(ink.paper2).border(1.0, ink.rule).center().child(icon(ic, 14.0).color(ink.wax_ink)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title.to_owned()).font(theme::UI_MEDIUM).color(ink.ink))
                .child(text(detail.to_owned()).font(theme::UI).color(ink.ink2).wrap()),
        )
}

fn welcome(ink: &Ink) -> El {
    col()
        .gap(16.0)
        .child(seal(56.0, ink))
        .child(text("Meeting notes, sealed.").font(theme::TITLE).color(ink.ink).role("heading").level(1))
        .child(text("Waxseal records your calls and meetings, transcribes them, and writes structured notes — all on this computer. Nothing is uploaded. There is no account.").font(theme::READING).color(ink.ink2).wrap())
        .child(promise(&MIC, "Both sides of the call", "Your microphone and the call's audio, kept apart so the transcript knows who said what.", ink))
        .child(promise(&LOCK, "Privilege-grade privacy", "Encrypted at rest. Speech recognition and notes run on this computer.", ink))
        .child(promise(&NOTES, "Notes in your format", "Legal memos, SOAP and DAP progress notes, consulting recaps, interviews and more.", ink))
        .child(nav(ink, false, "Get started", true, |s, _| advance(s)))
}

fn privacy(s: &App, k: &Kit, ink: &Ink) -> El {
    let use_pass = s.onboarding_passcode;
    let form = s.passcode_form.as_ref();
    let mut c = col()
        .gap(14.0)
        .child(section_label("§ 1 · Privacy", ink))
        .child(text("Your library is encrypted").font(theme::HEADING).color(ink.ink).role("heading").level(1))
        .child(text("Every meeting is encrypted with a key that never leaves this computer. By default the key lives in your system keychain, so Waxseal opens without a prompt while you're logged in.").font(theme::READING).color(ink.ink2).wrap())
        .child(
            card(ink).child(super::settings::setting(k, ink, "onboarding-passcode-switch", use_pass, "Also require a passcode to open Waxseal", "For shared or less-trusted computers. A forgotten passcode can't be recovered.", |s: &mut App| {
                s.onboarding_passcode = !s.onboarding_passcode;
                s.passcode_form = s.onboarding_passcode.then(PasscodeForm::new);
            })),
        );
    if let (true, Some(f)) = (use_pass, form) {
        c = c
            .child(
                TextInput::new(&f.first)
                    .label("Passcode")
                    .placeholder("At least 8 characters")
                    .secure()
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.passcode_form.as_mut().expect("form").first)
                    .build(k)
                    .key("ob-pass-1"),
            )
            .child(
                TextInput::new(&f.second)
                    .label("Repeat passcode")
                    .placeholder("Repeat passcode")
                    .secure()
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.passcode_form.as_mut().expect("form").second)
                    .build(k)
                    .key("ob-pass-2"),
            );
        if let Some(e) = &f.error {
            c = c.child(text(e.clone()).font(theme::UI).color(ink.wax_ink).key("ob-pass-error").role("alert"));
        }
    }
    c.child(nav(ink, true, "Continue", true, |s, _| {
        if s.onboarding_passcode
            && let Some(f) = s.passcode_form.as_mut()
        {
            if f.first.text.chars().count() < 8 {
                f.error = Some("Use at least 8 characters.".into());
                return;
            }
            if f.first.text != f.second.text {
                f.error = Some("The passcodes don't match.".into());
                return;
            }
            f.error = None;
        }
        advance(s);
        if let Some(b) = &s.backend {
            b.send(Cmd::CheckMic);
        }
    }))
}

fn status_row(label: &str, ok: Option<bool>, detail: &str, ink: &Ink, action: Option<El>) -> El {
    let (ic, color) = match ok {
        Some(true) => (&CHECK, ink.sage),
        Some(false) => (&WARNING, ink.wax_ink),
        None => (&INFO, ink.ink3),
    };
    let mut r = row().w_full().gap(12.0).center_y().child(icon(ic, 16.0).color(color)).child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .child(text(label.to_owned()).font(theme::UI_MEDIUM).color(ink.ink))
            .child(text(detail.to_owned()).font(theme::SMALL).color(ink.ink2).wrap()),
    );
    if let Some(a) = action {
        r = r.child(a);
    }
    card(ink).child(r)
}

fn permissions(s: &App, ink: &Ink) -> El {
    let mic_detail = match s.mic_permission {
        Some(true) => "The microphone is working.",
        Some(false) => {
            if cfg!(target_os = "macos") {
                "No sound from the microphone. Allow Waxseal in System Settings → Privacy & Security → Microphone, then check again."
            } else {
                "No sound from the microphone. Check that one is connected and not muted."
            }
        }
        None => "Checking the microphone… (your system may ask for permission)",
    };
    let (sys_ok, sys_detail): (Option<bool>, Cow<'_, str>) = match &s.system_test {
        Some(Ok(db)) => (Some(true), Cow::Owned(format!("Waxseal heard a test tone at {db:.0} dB. System audio works."))),
        Some(Err(e)) => (Some(false), Cow::Borrowed(e.as_str())),
        None => (
            None,
            Cow::Borrowed(if cfg!(target_os = "macos") {
                "Records the other side of calls. macOS 14.2 or later asks once for permission to record system audio."
            } else if cfg!(target_os = "windows") {
                "Records the other side of calls from your speakers or headset. No permission is needed."
            } else {
                "Records the other side of calls through PipeWire or PulseAudio. No permission is needed."
            }),
        ),
    };
    col()
        .gap(14.0)
        .child(section_label("§ 2 · Audio", ink))
        .child(text("Hearing both sides").font(theme::HEADING).color(ink.ink).role("heading").level(1))
        .child(
            text(
                "Waxseal listens to your microphone (you) and your computer's audio output (everyone else on the call). It never joins your meetings as a bot.",
            )
            .font(theme::READING)
            .color(ink.ink2)
            .wrap(),
        )
        .child(status_row(
            "Microphone",
            s.mic_permission,
            mic_detail,
            ink,
            Some(quiet_button("mic-check", "Check again", None, ink, |s, _| {
                s.mic_permission = None;
                if let Some(b) = &s.backend {
                    b.send(Cmd::CheckMic);
                }
            })),
        ))
        .child(status_row(
            "System audio",
            sys_ok,
            &sys_detail,
            ink,
            Some(quiet_button("system-test", "Play a test tone", Some(&SPEAKER), ink, |s, _| {
                s.system_test = None;
                if let Some(b) = &s.backend {
                    b.send(Cmd::TestSystemAudio);
                }
            })),
        ))
        .child(muted(
            "Tip: wear headphones on calls. Without them, your microphone also hears the other side; Waxseal removes most of the echo from the transcript.",
            ink,
        ))
        .child(nav(ink, true, "Continue", true, |s, _| advance(s)))
}

fn model_card(s: &App, kind: ModelKind, rec: (&'static engines::ModelSpec, &'static engines::ModelSpec), ink: &Ink) -> El {
    let chosen = |id: &Option<String>, fallback: &'static engines::ModelSpec| id.as_deref().and_then(engines::find).unwrap_or(fallback);
    let spec = match kind {
        ModelKind::Speech => chosen(&s.prefs.stt_model, rec.0),
        ModelKind::Notes => chosen(&s.prefs.llm_model, rec.1),
    };
    let state = if kind == ModelKind::Speech { &s.stt_model } else { &s.llm_model };
    let title = if kind == ModelKind::Speech { "Speech recognition" } else { "Notes" };
    let (detail, action): (String, El) = match state {
        ModelState::Ready => (
            "Downloaded and verified.".into(),
            row().gap(6.0).center_y().child(icon(&CHECK, 14.0).color(ink.sage)).child(text("Ready").font(theme::UI_MEDIUM).color(ink.sage)),
        ),
        ModelState::Downloading { done, total } => (
            format!("{} of {}", engines::human_bytes(*done), engines::human_bytes(*total)),
            col()
                .gap(4.0)
                .items_end()
                .child(progress(&format!("progress-{title}"), *done as f32 / (*total).max(1) as f32, &format!("Downloading {}", spec.name), 140.0, ink))
                .child(text(format!("{}%", done * 100 / (*total).max(1))).font(theme::SMALL_MEDIUM).color(ink.ink2)),
        ),
        ModelState::Failed(e) => (e.clone(), quiet_button(&format!("dl-{title}"), "Retry", None, ink, move |s, _| download(s, spec))),
        ModelState::Missing => (
            format!("{} download, verified with SHA-256.", spec.size_label()),
            quiet_button(&format!("dl-{title}"), "Download", Some(&IMPORT), ink, move |s, _| download(s, spec)),
        ),
    };
    card(ink).key(format!("model-{title}")).child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(section_label(title, ink))
                    .child(text(format!("{} — {}", spec.name, spec.detail)).font(theme::UI_MEDIUM).color(ink.ink).wrap())
                    .child(text(detail).font(theme::SMALL).color(ink.ink3).wrap()),
            )
            .child(action),
    )
}

pub fn download(s: &mut App, spec: &'static engines::ModelSpec) {
    match spec.kind {
        ModelKind::Speech => {
            s.prefs.stt_model = Some(spec.id.to_owned());
            s.stt_model = ModelState::Downloading { done: 0, total: spec.bytes };
        }
        ModelKind::Notes => {
            s.prefs.llm_model = Some(spec.id.to_owned());
            s.llm_model = ModelState::Downloading { done: 0, total: spec.bytes };
        }
    }
    s.save_prefs();
    if let Some(b) = &s.backend {
        b.send(Cmd::Download(spec));
    }
}

fn models(s: &App, ink: &Ink) -> El {
    let gb = s.hw.ram_gb();
    let rec = engines::recommend(&s.hw);
    col()
        .gap(14.0)
        .child(section_label("§ 3 · On-device models", ink))
        .child(text("Two models, chosen for this computer").font(theme::HEADING).color(ink.ink).role("heading").level(1))
        .child(text(format!("This computer has {gb} GB of memory{}. These are the one-time downloads Waxseal needs to work offline from now on. You can change them later in Settings.", if s.hw.apple_silicon { " and Apple silicon" } else { "" })).font(theme::READING).color(ink.ink2).wrap())
        .child(model_card(s, ModelKind::Speech, rec, ink))
        .child(model_card(s, ModelKind::Notes, rec, ink))
        .child(muted("Downloads continue in the background. You can record right away; transcription catches up when the speech model is ready.", ink))
        .child(nav(ink, true, "Continue", true, |s, _| {
            let (stt, llm) = engines::recommend(&s.hw);
            for kind in [ModelKind::Speech, ModelKind::Notes] {
                let missing = if kind == ModelKind::Speech { s.stt_model == ModelState::Missing } else { s.llm_model == ModelState::Missing };
                if missing {
                    let spec = if kind == ModelKind::Speech { s.prefs.stt_model.as_deref().and_then(engines::find).unwrap_or(stt) } else { s.prefs.llm_model.as_deref().and_then(engines::find).unwrap_or(llm) };
                    download(s, spec);
                }
            }
            advance(s);
        }))
}

fn consent_step(ink: &Ink) -> El {
    col()
        .gap(14.0)
        .child(section_label("§ 4 · Consent", ink))
        .child(text("Record with consent").font(theme::HEADING).color(ink.ink).role("heading").level(1))
        .child(text("Before every recording, Waxseal reminds you to tell everyone and get their agreement. Recording laws differ: some places require every participant's consent, and many professional codes do too.").font(theme::READING).color(ink.ink2).wrap())
        .child(card(ink).child(text(format!("“{}”", super::dialogs::CONSENT_SCRIPT)).font(theme::READING_ITALIC).color(ink.ink).wrap()).child(muted("A script you can read aloud. Copy it any time from the consent reminder.", ink)))
        .child(link("ob-guide", "Read the recording-consent guide", ink, |s, _| s.screen = Screen::ConsentGuide))
        .child(nav(ink, true, "I understand", true, |s, _| advance(s)))
}

fn finish(s: &App, k: &Kit, ink: &Ink) -> El {
    col()
        .gap(14.0)
        .child(section_label("§ 5 · Updates", ink))
        .child(text("You're ready").font(theme::HEADING).color(ink.ink).role("heading").level(1))
        .child(
            text("Waxseal makes no network requests of its own except downloading models and, if you allow it, checking for updates.")
                .font(theme::READING)
                .color(ink.ink2)
                .wrap(),
        )
        .child(card(ink).child(super::settings::setting(
            k,
            ink,
            "ob-updates",
            s.prefs.check_updates,
            "Check for updates once a day",
            "Fetches a small signed file from the Waxseal website. Nothing about you or your meetings is sent.",
            |s: &mut App| s.prefs.check_updates = !s.prefs.check_updates,
        )))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .mt(10.0)
                .child(quiet_button("onboarding-back", "Back", Some(&BACK), ink, |s, _| s.phase = Phase::Onboarding(OnboardingStep::Consent)))
                .child(
                    wax_button("onboarding-done", "Open Waxseal", None, ink, true, |s, _| {
                        let passcode = if s.onboarding_passcode { s.passcode_form.as_ref().map(|f| f.first.text.clone()) } else { None };
                        s.passcode_form = None;
                        s.prefs.onboarded = true;
                        s.save_prefs();
                        s.phase = Phase::Loading;
                        if let Some(b) = &s.backend {
                            b.send(Cmd::CreateVault { passcode });
                        } else {
                            s.phase = Phase::Ready;
                        }
                    })
                    .default_button(),
                ),
        )
}

pub fn view(s: &App, step: OnboardingStep, k: &Kit, ink: &Ink) -> El {
    let content = match step {
        OnboardingStep::Welcome => welcome(ink),
        OnboardingStep::Privacy => privacy(s, k, ink),
        OnboardingStep::Permissions => permissions(s, ink),
        OnboardingStep::Models => models(s, ink),
        OnboardingStep::Consent => consent_step(ink),
        OnboardingStep::Finish => finish(s, k, ink),
    };
    frame(ink, Some(step), content)
}

pub fn unlock(s: &App, k: &Kit, ink: &Ink) -> El {
    let mut c = col()
        .gap(14.0)
        .items_center()
        .child(seal(56.0, ink))
        .child(text("Waxseal is locked").font(theme::HEADING).color(ink.ink).role("heading").level(1))
        .child(text("Enter your passcode to open your library.").font(theme::UI).color(ink.ink2))
        .child(
            TextInput::new(&s.passcode)
                .label("Passcode")
                .placeholder("Passcode")
                .secure()
                .width(Some(300.0))
                .on_edit(|s: &mut App| &mut s.passcode)
                .on_submit(|s: &mut App, _tx: &mut Tx| unlock_now(s))
                .build(k)
                .key("unlock-passcode"),
        );
    if let Some(e) = &s.unlock_error {
        c = c.child(text(e.clone()).font(theme::UI).color(ink.wax_ink).key("unlock-error").role("alert"));
    }
    frame(ink, None, c.child(wax_button("unlock", "Unlock", Some(&LOCK), ink, !s.passcode.text.is_empty(), |s, _| unlock_now(s)).default_button()))
}

fn unlock_now(s: &mut App) {
    let pass = s.passcode.text.clone();
    if pass.is_empty() {
        return;
    }
    s.unlock_error = None;
    if let Some(b) = &s.backend {
        b.send(Cmd::Unlock(pass));
    }
}

pub fn loading(ink: &Ink) -> El {
    col()
        .key("loading")
        .w_full()
        .h_full()
        .fill(ink.paper)
        .center()
        .gap(14.0)
        .window_drag()
        .child(seal(48.0, ink))
        .child(text("Opening your library…").font(theme::UI).color(ink.ink3))
}

pub fn failed(e: &str, ink: &Ink) -> El {
    frame(
        ink,
        None,
        col()
            .gap(12.0)
            .child(seal(48.0, ink))
            .child(text("Waxseal couldn't open your library").font(theme::HEADING).color(ink.ink).role("heading").level(1))
            .child(text(e.to_owned()).font(theme::UI).color(ink.ink2).wrap().selectable(true))
            .child(text("Nothing has been deleted. Quit and reopen Waxseal to try again.").font(theme::UI).color(ink.ink3).wrap()),
    )
}
