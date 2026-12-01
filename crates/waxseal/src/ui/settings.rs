//! Settings: recording, transcription, notes, privacy & security, license, updates, about.

use rune::{Cx, El, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::shell::Page;
use rune_kit::{Kit, ScrollBar, Switch, TextArea, TextInput};
use waxseal_core::engines::{self, ModelKind, ModelSpec};
use waxseal_core::license::Entitlement;
use waxseal_core::vault::Protection;

use super::widgets::*;
use crate::actions;
use crate::services::Cmd;
use crate::state::*;
use crate::theme::{self, Ink};

fn section(key: &str, title: &str, ink: &Ink) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .gap(10.0)
        .pt(18.0)
        .child(text(title.to_owned()).font(theme::SUBHEAD).color(ink.ink).role("heading").level(2))
        .child(rule(ink))
}

/// A setting: label over a muted explanation, the switch on the right.
pub fn setting(k: &Kit, ink: &Ink, key: &str, on: bool, label: &str, detail: &str, f: fn(&mut App)) -> El {
    row()
        .w_full()
        .gap(16.0)
        .center_y()
        .py(4.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(label.to_owned()).font(theme::UI_MEDIUM).color(ink.ink))
                .child(text(detail.to_owned()).font(theme::SMALL).color(ink.ink3).wrap()),
        )
        .child(Switch::new(on).label(label).hide_label().on_toggle(f).build(k).key(key.to_owned()))
}

fn model_list(s: &App, kind: ModelKind, ink: &Ink) -> El {
    let current = match kind {
        ModelKind::Speech => s.prefs.stt_model.as_deref().and_then(engines::find).unwrap_or(engines::recommend(&s.hw).0),
        ModelKind::Notes => s.prefs.llm_model.as_deref().and_then(engines::find).unwrap_or(engines::recommend(&s.hw).1),
    };
    let state = if kind == ModelKind::Speech { &s.stt_model } else { &s.llm_model };
    let (rec_stt, rec_llm) = engines::recommend(&s.hw);
    let recommended = if kind == ModelKind::Speech { rec_stt.id } else { rec_llm.id };
    let mut list = col()
        .key(format!("models-{kind:?}").to_lowercase())
        .role("radiogroup")
        .label(if kind == ModelKind::Speech { "Speech model" } else { "Notes model" })
        .w_full()
        .gap(6.0)
        .focus_group();
    for m in engines::offered(kind, &s.hw) {
        let selected = m.id == current.id;
        let spec: &'static ModelSpec = m;
        let status = if selected {
            match state {
                ModelState::Ready => "Downloaded".to_owned(),
                ModelState::Downloading { done, total } => {
                    format!("Downloading {}%", done * 100 / (*total).max(1))
                }
                ModelState::Failed(e) => format!("Download failed: {e}"),
                ModelState::Missing => format!("Not downloaded · {}", m.size_label()),
            }
        } else {
            m.size_label()
        };
        list = list.child(
            row()
                .key(format!("model-{}", m.id))
                .role("radio")
                .label(format!("{} — {}", m.name, m.detail))
                .checked(selected)
                .focusable(true)
                .focus_selected(selected)
                .w_full()
                .padding(10.0)
                .gap(12.0)
                .center_y()
                .radius(6.0)
                .border(1.0, if selected { ink.wax.alpha(0.5) } else { ink.rule })
                .fill(if selected { ink.wax_tint } else { ink.paper })
                .hover_fill(if selected { ink.wax_tint } else { ink.paper2 })
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App| choose_model(s, spec))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(row().gap(8.0).center_y().child(text(m.name).font(theme::UI_MEDIUM).color(ink.ink)).child(if m.id == recommended {
                            pill("Recommended", ink.sage, ink.sage.alpha(0.12))
                        } else {
                            el()
                        }))
                        .child(text(format!("{} {}", m.detail, m.license)).font(theme::SMALL).color(ink.ink3).wrap()),
                )
                .child(text(status).font(theme::SMALL_MEDIUM).color(ink.ink2)),
        );
    }
    let mut c = col().w_full().gap(8.0).child(list);
    if matches!(state, ModelState::Missing | ModelState::Failed(_)) {
        let spec = current;
        c = c.child(row().child(quiet_button(
            &format!("download-{kind:?}").to_lowercase(),
            &format!("Download {}", spec.name),
            Some(&IMPORT),
            ink,
            move |s, _| super::onboarding::download(s, spec),
        )));
    }
    if let ModelState::Downloading { .. } = state {
        c = c.child(row().child(quiet_button(&format!("cancel-{kind:?}").to_lowercase(), "Cancel download", None, ink, move |s, _| {
            if let Some(b) = &s.backend {
                b.send(Cmd::CancelDownload(kind));
            }
        })));
    }
    c
}

fn choose_model(s: &mut App, spec: &'static ModelSpec) {
    match spec.kind {
        ModelKind::Speech => s.prefs.stt_model = Some(spec.id.to_owned()),
        ModelKind::Notes => s.prefs.llm_model = Some(spec.id.to_owned()),
    }
    s.save_prefs();
    if let Some(b) = &s.backend {
        b.send(Cmd::ChooseModel(spec));
    }
}

const LANGUAGES: &[(&str, &str)] = &[
    ("auto", "Detect automatically"),
    ("en", "English"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("ru", "Russian"),
    ("uk", "Ukrainian"),
    ("tr", "Turkish"),
    ("ar", "Arabic"),
    ("hi", "Hindi"),
    ("zh", "Chinese"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
];

fn chips<T: Clone + PartialEq + 'static>(key: &str, label: &str, options: &[(T, &str)], current: &T, ink: &Ink, f: fn(&mut App, T)) -> El {
    let mut r = row().key(key.to_owned()).role("radiogroup").label(label.to_owned()).gap(6.0).flex_wrap().focus_group();
    for (v, name) in options {
        let selected = v == current;
        let v2 = v.clone();
        r = r.child(
            row()
                .key(format!("{key}-{name}"))
                .role("radio")
                .label((*name).to_owned())
                .checked(selected)
                .focusable(true)
                .focus_selected(selected)
                .h(28.0)
                .px(10.0)
                .center()
                .radius(14.0)
                .border(1.0, if selected { ink.wax } else { ink.rule })
                .fill(if selected { ink.wax_tint } else { ink.paper })
                .hover_fill(ink.paper2)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App| f(s, v2.clone()))
                .child(text((*name).to_owned()).font(theme::SMALL_MEDIUM).color(if selected { ink.wax } else { ink.ink2 })),
        );
    }
    r
}

fn recording(s: &App, k: &Kit, ink: &Ink) -> El {
    let devices: Vec<(Option<String>, &str)> =
        std::iter::once((None, "System default")).chain(s.devices.iter().map(|d| (Some(d.clone()), d.as_str()))).collect();
    section("settings-recording", "Recording", ink)
        .child(col().gap(6.0).child(text("Microphone").font(theme::UI_MEDIUM).color(ink.ink)).child(chips(
            "mic",
            "Microphone",
            &devices,
            &s.prefs.mic_device,
            ink,
            |s, v| {
                s.prefs.mic_device = v;
                s.save_prefs();
            },
        )))
        .child(setting(
            k,
            ink,
            "set-system-audio",
            s.prefs.capture_system_audio,
            "Record the other side of calls",
            "Captures system audio as “Them”. Turn off to record only your microphone by default.",
            |s| {
                s.prefs.capture_system_audio = !s.prefs.capture_system_audio;
                s.save_prefs();
            },
        ))
        .child(setting(
            k,
            ink,
            "set-detect",
            s.prefs.detect_meetings,
            "Offer to record when a call starts",
            "Notices Zoom, Teams, Webex, FaceTime and browser calls on this computer. Nothing is recorded until you say so.",
            |s| {
                s.prefs.detect_meetings = !s.prefs.detect_meetings;
                s.save_prefs();
            },
        ))
        .child(setting(
            k,
            ink,
            "set-shortcut",
            s.prefs.global_shortcut,
            "System-wide shortcut",
            if cfg!(target_os = "macos") {
                "⌥⇧⌘R starts and stops recording from any app (after a restart)."
            } else {
                "Ctrl+Alt+Shift+R starts and stops recording from any app (after a restart)."
            },
            |s| {
                s.prefs.global_shortcut = !s.prefs.global_shortcut;
                s.save_prefs();
            },
        ))
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(icon(&INFO, 14.0).color(ink.gilt))
                .child(muted("A consent reminder appears before every recording. It can't be turned off.", ink)),
        )
}

fn transcription(s: &App, k: &Kit, ink: &Ink) -> El {
    let langs: Vec<(String, &str)> = LANGUAGES.iter().map(|(c, n)| ((*c).to_owned(), *n)).collect();
    section("settings-transcription", "Transcription", ink)
        .child(model_list(s, ModelKind::Speech, ink))
        .child(col().gap(6.0).child(text("Language").font(theme::UI_MEDIUM).color(ink.ink)).child(chips(
            "lang",
            "Language",
            &langs,
            &s.prefs.language,
            ink,
            |s, v| {
                s.prefs.language = v;
                s.save_prefs();
            },
        )))
        .child(
            col()
                .gap(6.0)
                .child(text("Custom vocabulary").font(theme::UI_MEDIUM).color(ink.ink))
                .child(muted("Names, terms and spellings to listen for, one per line — clients, colleagues, drug names, case names.", ink))
                .child(
                    TextArea::new(&s.vocabulary)
                        .label("Custom vocabulary")
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.vocabulary)
                        .on_change(|s: &mut App, _tx: &mut Tx| {
                            s.library.vocabulary = s.vocabulary.text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
                            s.save_library();
                        })
                        .build(k)
                        .key("vocabulary")
                        .min_h(90.0),
                ),
        )
        .child(
            col().gap(6.0).child(text("Your name in transcripts").font(theme::UI_MEDIUM).color(ink.ink)).child(
                TextInput::new(&s.my_name)
                    .label("Your name")
                    .placeholder("Me")
                    .width(Some(260.0))
                    .on_edit(|s: &mut App| &mut s.my_name)
                    .on_change(|s: &mut App, _tx: &mut Tx| {
                        s.library.my_name = s.my_name.text.trim().to_owned();
                        s.save_library();
                    })
                    .build(k)
                    .key("my-name"),
            ),
        )
}

fn notes_section(s: &App, k: &Kit, ink: &Ink) -> El {
    let templates: Vec<(String, String)> = s.templates().into_iter().map(|t| (t.id, t.name)).collect();
    let opts: Vec<(String, &str)> = templates.iter().map(|(id, n)| (id.clone(), n.as_str())).collect();
    section("settings-notes", "Notes", ink)
        .child(model_list(s, ModelKind::Notes, ink))
        .child(col().gap(6.0).child(text("Default template").font(theme::UI_MEDIUM).color(ink.ink)).child(chips(
            "default-template",
            "Default template",
            &opts,
            &s.library.default_template,
            ink,
            |s, v| {
                s.library.default_template = v;
                s.save_library();
            },
        )))
        .child(setting(
            k,
            ink,
            "set-auto-notes",
            s.prefs.auto_notes,
            "Write notes when a recording ends",
            "Uses the meeting's template. You can rewrite them with another template any time.",
            |s| {
                s.prefs.auto_notes = !s.prefs.auto_notes;
                s.save_prefs();
            },
        ))
        .child(setting(
            k,
            ink,
            "set-gpu",
            s.prefs.use_gpu,
            "Use the GPU",
            "Metal on Mac, Vulkan on Windows and Linux. Turn off if the graphics driver misbehaves; the CPU always works.",
            |s| {
                s.prefs.use_gpu = !s.prefs.use_gpu;
                s.save_prefs();
            },
        ))
        .child(muted(
            format!(
                "Engines: speech on {}, notes on {}.",
                s.backends.get("speech").map(String::as_str).unwrap_or("— (not started)"),
                s.backends.get("notes").map(String::as_str).unwrap_or("— (not started)")
            ),
            ink,
        ))
}

fn security(s: &App, k: &Kit, ink: &Ink) -> El {
    let (status, detail) = match &s.protection {
        Some(Protection::Keychain) => ("Encrypted · key in your system keychain", "Opens without a prompt while you're logged in to this computer."),
        Some(Protection::KeyFile) => (
            "Encrypted · key in a local file",
            "No system keychain was available, so the key is in a file only your account can read. Add a passcode for stronger protection.",
        ),
        Some(Protection::Passcode { .. }) => ("Encrypted · passcode required", "Waxseal asks for your passcode when it opens and after it locks."),
        None => ("Encrypted", ""),
    };
    let passcode = matches!(s.protection, Some(Protection::Passcode { .. }));
    let lock_opts: Vec<(Option<u32>, &str)> = vec![(Some(5), "5 minutes"), (Some(15), "15 minutes"), (Some(60), "1 hour"), (None, "Only when I quit")];
    let mut c = section("settings-security", "Privacy & security", ink).child(
        card(ink)
            .child(row().gap(10.0).center_y().child(icon(&LOCK, 15.0).color(ink.sage)).child(text(status).font(theme::UI_MEDIUM).color(ink.ink)))
            .child(muted(detail, ink))
            .child(
                row()
                    .gap(8.0)
                    .child(quiet_button("set-passcode", if passcode { "Change passcode" } else { "Add a passcode" }, Some(&KEY), ink, |s, _| {
                        s.passcode_form = Some(PasscodeForm::new())
                    }))
                    .child(if passcode {
                        quiet_button("remove-passcode", "Remove passcode", None, ink, |s, _| s.confirm = Some(Confirm::RemovePasscode))
                    } else {
                        el()
                    }),
            ),
    );
    if passcode {
        c = c.child(col().gap(6.0).child(text("Lock when idle").font(theme::UI_MEDIUM).color(ink.ink)).child(chips(
            "lock-after",
            "Lock when idle",
            &lock_opts,
            &s.prefs.lock_after_minutes,
            ink,
            |s, v| {
                s.prefs.lock_after_minutes = v;
                s.save_prefs();
            },
        )));
    }
    c.child(setting(
        k,
        ink,
        "set-delete-audio",
        s.prefs.delete_audio_after_transcription,
        "Delete audio after transcription",
        "Keeps only the transcript and notes. Audio is otherwise stored encrypted so you can play it back.",
        |s| {
            s.prefs.delete_audio_after_transcription = !s.prefs.delete_audio_after_transcription;
            s.save_prefs();
        },
    ))
    .child(row().gap(10.0).center_y().child(muted(format!("Library: {} on this computer.", engines::human_bytes(s.library_bytes)), ink)).child(link(
        "reveal-library",
        "Show in folder",
        ink,
        |s, tx| {
            if let Some(b) = &s.backend {
                let _ = tx.reveal_path(&b.dirs.library);
            }
        },
    )))
    .child(muted("Waxseal has no account, collects no telemetry and sends nothing about you or your meetings anywhere.", ink))
}

fn license(s: &App, ink: &Ink) -> El {
    let mut c = section("settings-license", "License", ink);
    match &s.entitlement {
        Entitlement::Licensed(l) => {
            c = c.child(
                card(ink)
                    .key("license-card")
                    .child(
                        row()
                            .gap(10.0)
                            .center_y()
                            .child(icon(&CHECK, 15.0).color(ink.sage))
                            .child(text("Waxseal is activated").font(theme::UI_MEDIUM).color(ink.ink)),
                    )
                    .child(muted(format!("Licensed to {} · issued {} · all 1.x updates included.", l.holder(), l.issued().format("%-d %B %Y")), ink))
                    .child(
                        row()
                            .gap(8.0)
                            .child(quiet_button("license-copy", "Copy key (to move to another computer)", Some(&COPY), ink, |s, tx| {
                                if let Some(l) = &s.license {
                                    tx.copy_secret(&l.key, std::time::Duration::from_secs(120));
                                    s.toast("License key copied. Activate it on the other computer, then deactivate here.", false);
                                }
                            }))
                            .child(quiet_button("license-deactivate", "Deactivate this computer", None, ink, |s, _| s.confirm = Some(Confirm::Deactivate))),
                    ),
            );
        }
        e => {
            c = c.child(
                card(ink)
                    .key("license-card")
                    .child(text(actions::license_summary(e)).font(theme::UI_MEDIUM).color(ink.ink))
                    .child(muted("One-time purchase: US$79 at launch (regular US$99). Unlocks recording forever on up to three of your computers, with all 1.x updates. Your meetings are always readable and exportable, trial or not.", ink))
                    .child(
                        row()
                            .gap(8.0)
                            .child(wax_button("license-buy", "Buy Waxseal", None, ink, true, |_, tx| {
                                let _ = tx.open_url(actions::BUY_URL);
                            }))
                            .child(quiet_button("license-enter", "Enter license key", Some(&KEY), ink, |s, _| s.license_dialog = Some(LicenseDialog { key: rune::TextEdit::new(""), result: None, from_link: false }))),
                    ),
            );
        }
    }
    if waxseal_core::license::dev_keys() {
        c = c.child(muted("Development build: accepts development license keys only.", ink));
    }
    c
}

fn updates(s: &App, k: &Kit, ink: &Ink) -> El {
    section("settings-updates", "Updates", ink)
        .child(setting(
            k,
            ink,
            "set-updates",
            s.prefs.check_updates,
            "Check for updates once a day",
            "Fetches a small, signed file from the Waxseal website. Nothing about you is sent.",
            |s| {
                s.prefs.check_updates = !s.prefs.check_updates;
                s.save_prefs();
            },
        ))
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(quiet_button("check-updates", "Check now", None, ink, |s, _| {
                    if let Some(b) = &s.backend {
                        b.send(Cmd::CheckUpdates { manual: true });
                    }
                }))
                .child(muted(format!("You have Waxseal {}.", env!("CARGO_PKG_VERSION")), ink)),
        )
}

fn about(ink: &Ink) -> El {
    section("settings-about", "About", ink)
        .child(muted(format!("Waxseal {} · speech recognition by whisper.cpp with OpenAI Whisper models (MIT) · notes by llama.cpp with Qwen3 models (Apache-2.0) · built with Rune.", env!("CARGO_PKG_VERSION")), ink))
        .child(
            row()
                .gap(16.0)
                .flex_wrap()
                .child(link("about-guide", "Recording-consent guide", ink, |s, _| s.screen = Screen::ConsentGuide))
                .child(link("about-site", "Website", ink, |_, tx| {
                    let _ = tx.open_url(actions::SITE_URL);
                }))
                .child(link("about-privacy", "Privacy policy", ink, |_, tx| {
                    let _ = tx.open_url(&format!("{}privacy/", actions::SITE_URL));
                }))
                .child(link("about-notices", "Third-party notices", ink, |_, tx| {
                    let _ = tx.open_url(&format!("{}notices/", actions::SITE_URL));
                })),
        )
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, ink: &Ink) -> El {
    let content = col()
        .key("settings")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col().w_full().items_center().child(
                col()
                    .w_full()
                    .max_w(720.0)
                    .px(32.0)
                    .pb(60.0)
                    .gap(14.0)
                    .child(recording(s, k, ink))
                    .child(transcription(s, k, ink))
                    .child(notes_section(s, k, ink))
                    .child(security(s, k, ink))
                    .child(license(s, ink))
                    .child(updates(s, k, ink))
                    .child(about(ink)),
            ),
        )
        .scroll_bar(k);
    let back = quiet_button("settings-back", "Library", Some(&BACK), ink, |s, _| s.screen = Screen::Library);
    Page::new(content.fill(ink.paper)).title("Settings").leading(back).titlebar_inset(cx.titlebar_inset()).flat_main(true).build(k)
}
