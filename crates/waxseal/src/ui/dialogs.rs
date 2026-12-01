//! Modal dialogs: the consent reminder, licensing, confirmations, renaming a speaker, choosing a
//! template for notes; plus toasts.

use rune::{El, Tx, col, el, icon, row, text, text_input};
use rune_kit::{Checkbox, Dialog, Kit, SegmentedControl, TextArea, TextInput};
use waxseal_core::license::Entitlement;

use super::widgets::*;
use crate::actions;
use crate::state::*;
use crate::theme::{self, Ink};

pub const CONSENT_SCRIPT: &str = "Before we start: I'd like to record this conversation so I can take accurate notes. The recording stays on my computer — it isn't uploaded anywhere — and I'll only use it for my notes. Is that all right with everyone?";

pub fn all(s: &App, k: &Kit, ink: &Ink, layer: &mut Vec<El>) {
    consent(s, k, ink, layer);
    license_dialog(s, k, ink, layer);
    confirm(s, k, ink, layer);
    speaker(s, k, ink, layer);
    regenerate(s, k, ink, layer);
    passcode(s, k, ink, layer);
    toast(s, ink, layer);
}

fn template_picker(s: &App, current: &str, ink: &Ink, on_pick: fn(&mut App, String)) -> El {
    let mut grid = col().key("template-picker").role("radiogroup").label("Template").w_full().gap(4.0).focus_group();
    for t in s.templates() {
        let selected = t.id == current;
        let id = t.id.clone();
        grid = grid.child(
            row()
                .key(format!("tpl-{}", t.id))
                .role("radio")
                .label(format!("{} — {}", t.name, t.audience))
                .checked(selected)
                .focusable(true)
                .focus_selected(selected)
                .w_full()
                .px(10.0)
                .py(7.0)
                .gap(10.0)
                .center_y()
                .radius(6.0)
                .fill(if selected { ink.wax_tint } else { rune::Color::TRANSPARENT })
                .border(1.0, if selected { ink.wax.alpha(0.5) } else { rune::Color::TRANSPARENT })
                .hover_fill(if selected { ink.wax_tint } else { ink.paper3 })
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App| on_pick(s, id.clone()))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text(t.name.clone()).font(theme::UI_MEDIUM).color(ink.ink))
                        .child(text(t.audience.clone()).font(theme::SMALL).color(ink.ink3)),
                ),
        );
    }
    grid.scroll(rune::ScrollSpec::default()).max_h(230.0)
}

fn consent(s: &App, k: &Kit, ink: &Ink, layer: &mut Vec<El>) {
    let Some(c) = &s.consent else { return };
    let mode = SegmentedControl::new(&["Call", "In person"], Some(if c.mode == RecordMode::Call { 0 } else { 1 }))
        .label("What are you recording?")
        .on_pick(|s: &mut App, i: usize, _tx: &mut Tx| {
            if let Some(c) = s.consent.as_mut() {
                c.mode = if i == 0 { RecordMode::Call } else { RecordMode::Room };
            }
        })
        .build(k)
        .key("consent-mode");
    let mode_hint = if c.mode == RecordMode::Call { "Your microphone and the call's audio, kept as two speakers." } else { "One microphone in the room." };
    let templates = s.templates();
    let names: Vec<String> = templates.iter().map(|t| format!("{} — {}", t.name, t.audience)).collect();
    let current = templates.iter().find(|t| t.id == c.template_id).map(|t| format!("{} — {}", t.name, t.audience)).unwrap_or_default();
    let mut popups = Vec::new();
    let select = rune_kit::Select::new("consent-template", &names)
        .current(Some(&current))
        .label("Notes template")
        .fill()
        .open(c.template_open)
        .on_toggle(|s: &mut App| {
            if let Some(c) = s.consent.as_mut() {
                c.template_open = !c.template_open;
            }
        })
        .on_close(|s: &mut App| {
            if let Some(c) = s.consent.as_mut() {
                c.template_open = false;
            }
        })
        .on_choose(|s: &mut App, picked: &str, _tx: &mut Tx| {
            let id = s.templates().into_iter().find(|t| format!("{} — {}", t.name, t.audience) == picked).map(|t| t.id);
            if let Some(c) = s.consent.as_mut() {
                if let Some(id) = id {
                    c.template_id = id;
                }
                c.template_open = false;
            }
        })
        .build(k, &mut popups);
    let confirmed = c.confirmed;
    let body = col()
        .w_full()
        .px(20.0)
        .pb(20.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .padding(12.0)
                .radius(8.0)
                .fill(ink.paper2)
                .child(icon(&INFO, 16.0).color(ink.gilt))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(text("Tell everyone you're recording, and get their agreement first. Some places require every participant's consent; professional rules often require it too.").font(theme::UI).color(ink.ink2).wrap())
                        .child(
                            row()
                                .gap(14.0)
                                .child(link("copy-script", "Copy a consent script", ink, |s, tx| {
                                    tx.copy(CONSENT_SCRIPT);
                                    s.toast("Consent script copied.", false);
                                }))
                                .child(link("open-guide", "Read the consent guide", ink, |s, _| {
                                    s.consent = None;
                                    s.screen = Screen::ConsentGuide;
                                })),
                        ),
                ),
        )
        .child(col().w_full().gap(6.0).child(section_label("Title", ink)).child(
            TextInput::new(&c.title)
                .label("Title")
                .placeholder("Meeting title")
                .width(None)
                .on_edit(|s: &mut App| &mut s.consent.as_mut().expect("consent").title)
                .on_submit(|s: &mut App, _tx: &mut Tx| actions::start_recording(s))
                .build(k)
                .key("consent-title"),
        ))
        .child(col().w_full().gap(6.0).child(section_label("Recording", ink)).child(row().gap(12.0).center_y().child(mode).child(muted(mode_hint, ink).grow(1.0))))
        .child(col().w_full().gap(6.0).child(section_label("Notes template", ink)).child(select))
        .child(
            Checkbox::new(confirmed)
                .label("Everyone in this conversation has agreed to be recorded.")
                .on_toggle(|s: &mut App| {
                    if let Some(c) = s.consent.as_mut() {
                        c.confirmed = !c.confirmed;
                    }
                })
                .build(k)
                .key("consent-check"),
        )
        .child(
            row()
                .w_full()
                .justify_end()
                .gap(8.0)
                .child(quiet_button("consent-cancel", "Cancel", None, ink, |s, _| s.consent = None))
                .child(wax_button("consent-start", "Start recording", Some(&RECORD), ink, confirmed, |s, _| actions::start_recording(s)).default_button()),
        );
    Dialog::new("consent", "Before you record").open(true).fit().width(540.0).child(body).on_close(|s: &mut App| s.consent = None).build(k, layer);
    layer.extend(popups);
}

fn license_dialog(s: &App, k: &Kit, ink: &Ink, layer: &mut Vec<El>) {
    let Some(d) = &s.license_dialog else { return };
    let expired = matches!(s.entitlement, Entitlement::TrialExpired { .. });
    let intro = if d.from_link {
        "Confirm to activate Waxseal on this computer."
    } else if expired {
        "Your trial has ended. Your meetings are still here — open, search and export them any time. To record new meetings, activate Waxseal."
    } else {
        "Paste the license key from your purchase email or the purchase page."
    };
    // The verdict changes as the key is pasted or typed; a screen reader hears it.
    let status = match &d.result {
        Some(Ok(l)) => row()
            .key("license-ok")
            .live_region(rune::LiveRegion::Polite)
            .gap(8.0)
            .center_y()
            .child(icon(&CHECK, 14.0).color(ink.sage))
            .child(text(format!("Valid license for {}", l.holder())).font(theme::UI_MEDIUM).color(ink.sage).wrap()),
        Some(Err(e)) => row()
            .key("license-error")
            .live_region(rune::LiveRegion::Polite)
            .gap(8.0)
            .center_y()
            .child(icon(&WARNING, 14.0).color(ink.wax))
            .child(text(e.clone()).font(theme::UI).color(ink.wax).wrap()),
        None => el(),
    };
    let valid = matches!(d.result, Some(Ok(_)));
    let body = col()
        .w_full()
        .px(20.0)
        .pb(20.0)
        .gap(12.0)
        .child(text(intro).font(theme::UI).color(ink.ink2).wrap())
        .child(
            TextArea::new(&d.key)
                .label("License key")
                .width(None)
                .on_edit(|s: &mut App| &mut s.license_dialog.as_mut().expect("dialog").key)
                .on_change(|s: &mut App, _tx: &mut Tx| actions::verify_license_input(s))
                .build(k)
                .key("license-key")
                .min_h(88.0),
        )
        .child(status)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    row()
                        .gap(14.0)
                        .child(link("license-buy", "Buy Waxseal — $79", ink, |_, tx| {
                            let _ = tx.open_url(actions::BUY_URL);
                        }))
                        .child(link("license-recover", "Lost your key?", ink, |_, tx| {
                            let _ = tx.open_url(&format!("{}recover/", actions::SITE_URL));
                        })),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(quiet_button("license-cancel", "Cancel", None, ink, |s, _| s.license_dialog = None))
                        .child(wax_button("license-activate", "Activate", Some(&KEY), ink, valid, |s, _| actions::activate_license(s)).default_button()),
                ),
        );
    let title = if expired && !d.from_link { "Activate Waxseal to record" } else { "Activate Waxseal" };
    Dialog::new("license", title).open(true).fit().width(540.0).child(body).on_close(|s: &mut App| s.license_dialog = None).build(k, layer);
}

fn confirm(s: &App, k: &Kit, ink: &Ink, layer: &mut Vec<El>) {
    let Some(c) = &s.confirm else { return };
    let (title, detail, action) = match c {
        Confirm::DeleteMeeting(_) => {
            ("Delete this meeting?", "Its notes, transcript and audio are removed from this computer. This can't be undone.", "Delete meeting")
        }
        Confirm::DeleteAudio(_) => {
            ("Delete the audio?", "The transcript and notes stay. You won't be able to play the recording or transcribe it again.", "Delete audio")
        }
        Confirm::Deactivate => (
            "Deactivate this computer?",
            "Recording stops working here until you activate again. Your meetings stay. Use your key on another computer.",
            "Deactivate",
        ),
        Confirm::RemovePasscode => {
            ("Remove the passcode?", "Your library stays encrypted with a key kept in your system keychain, and opens without a passcode.", "Remove passcode")
        }
        Confirm::QuitWhileRecording => {
            ("Stop recording and quit?", "Waxseal is recording. Quitting stops the recording and saves what was captured so far.", "Stop and quit")
        }
    };
    let c2 = c.clone();
    let body = col().w_full().px(20.0).pb(20.0).gap(16.0).child(text(detail).font(theme::UI).color(ink.ink2).wrap()).child(
        // Return presses Cancel: every one of these is destructive, and on Windows and Linux
        // people expect Return to press the focused button, so the safe one is the default.
        row().w_full().justify_end().gap(8.0).child(quiet_button("confirm-cancel", "Cancel", None, ink, |s, _| s.confirm = None).default_button()).child(
            wax_button("confirm-ok", action, None, ink, true, move |s, tx| match &c2 {
                Confirm::DeleteMeeting(id) => actions::delete_meeting(s, id),
                Confirm::DeleteAudio(id) => actions::delete_audio_now(s, id),
                Confirm::Deactivate => actions::deactivate_license(s),
                Confirm::RemovePasscode => {
                    s.confirm = None;
                    if let Some(b) = &s.backend {
                        b.send(crate::services::Cmd::RemovePasscode);
                    }
                }
                Confirm::QuitWhileRecording => {
                    s.confirm = None;
                    tx.quit();
                }
            }),
        ),
    );
    Dialog::new("confirm", title).open(true).fit().width(440.0).child(body).on_close(|s: &mut App| s.confirm = None).build(k, layer);
}

fn speaker(s: &App, k: &Kit, ink: &Ink, layer: &mut Vec<El>) {
    let Some((_, edit)) = &s.speaker_edit else {
        return;
    };
    let body =
        col()
            .w_full()
            .px(20.0)
            .pb(20.0)
            .gap(12.0)
            .child(text("This changes the name everywhere in this meeting's transcript, notes and exports.").font(theme::UI).color(ink.ink2).wrap())
            .child(
                text_input(edit, theme::UI)
                    .key("speaker-input")
                    .label("Speaker name")
                    .single_line()
                    .color(ink.ink)
                    .on_edit(|s: &mut App| &mut s.speaker_edit.as_mut().expect("editing").1)
                    .on_submit(|s: &mut App, _tx: &mut Tx| actions::rename_speaker(s))
                    .w_full()
                    .h(32.0)
                    .px(10.0)
                    .radius(6.0)
                    .border(1.0, ink.rule)
                    .fill(ink.paper),
            )
            .child(
                row()
                    .w_full()
                    .justify_end()
                    .gap(8.0)
                    .child(quiet_button("speaker-cancel", "Cancel", None, ink, |s, _| s.speaker_edit = None))
                    .child(wax_button("speaker-save", "Rename", None, ink, true, |s, _| actions::rename_speaker(s))),
            );
    Dialog::new("speaker", "Rename speaker").open(true).fit().width(400.0).child(body).on_close(|s: &mut App| s.speaker_edit = None).build(k, layer);
}

fn regenerate(s: &App, k: &Kit, ink: &Ink, layer: &mut Vec<El>) {
    if !s.regenerate_open {
        return;
    }
    let Some(m) = s.selected_meeting() else {
        return;
    };
    let current = m.template_id.clone();
    let body = col()
        .w_full()
        .px(20.0)
        .pb(20.0)
        .gap(12.0)
        .child(
            text("Notes are rewritten from the transcript with the template you pick. Edits you made to the notes are replaced.")
                .font(theme::UI)
                .color(ink.ink2)
                .wrap(),
        )
        .child(template_picker(s, &current, ink, |s, id| {
            if let Some(mid) = s.selected.clone() {
                actions::write_notes(s, &mid, Some(&id));
            }
        }))
        .child(row().w_full().justify_end().child(quiet_button("regen-cancel", "Cancel", None, ink, |s, _| s.regenerate_open = false)));
    Dialog::new("regenerate", "Write notes with a template")
        .open(true)
        .fit()
        .width(480.0)
        .child(body)
        .on_close(|s: &mut App| s.regenerate_open = false)
        .build(k, layer);
}

fn passcode(s: &App, k: &Kit, ink: &Ink, layer: &mut Vec<El>) {
    // Onboarding asks for its passcode inline (there's no library to change yet), on the same form.
    if matches!(s.phase, Phase::Onboarding(_)) {
        return;
    }
    let Some(f) = &s.passcode_form else { return };
    let body = col()
        .w_full()
        .px(20.0)
        .pb(20.0)
        .gap(12.0)
        .child(text("You'll enter this passcode each time Waxseal opens, and after it locks when idle. It can't be recovered: if you forget it, the library can't be opened.").font(theme::UI).color(ink.ink2).wrap())
        .child(TextInput::new(&f.first).label("New passcode").placeholder("At least 8 characters").secure().width(None).on_edit(|s: &mut App| &mut s.passcode_form.as_mut().expect("form").first).build(k).key("pass-1"))
        .child(TextInput::new(&f.second).label("Repeat passcode").placeholder("Repeat passcode").secure().width(None).on_edit(|s: &mut App| &mut s.passcode_form.as_mut().expect("form").second).build(k).key("pass-2"))
        .child(match &f.error {
            Some(e) => text(e.clone()).font(theme::UI).color(ink.wax).key("pass-error").role("alert"),
            None => el(),
        })
        .child(
            row().w_full().justify_end().gap(8.0).child(quiet_button("pass-cancel", "Cancel", None, ink, |s, _| s.passcode_form = None)).child(
                wax_button("pass-save", "Set passcode", Some(&LOCK), ink, !f.busy, |s, _| {
                    let Some(f) = s.passcode_form.as_mut() else { return };
                    let (a, b) = (f.first.text.clone(), f.second.text.clone());
                    if a.chars().count() < 8 {
                        f.error = Some("Use at least 8 characters.".into());
                    } else if a != b {
                        f.error = Some("The passcodes don't match.".into());
                    } else {
                        f.error = None;
                        f.busy = true;
                        if let Some(b) = &s.backend {
                            b.send(crate::services::Cmd::SetPasscode(a));
                        }
                    }
                })
                .default_button(),
            ),
        );
    Dialog::new("passcode", "Protect with a passcode").open(true).fit().width(440.0).child(body).on_close(|s: &mut App| s.passcode_form = None).build(k, layer);
}

fn toast(s: &App, ink: &Ink, layer: &mut Vec<El>) {
    let Some(t) = &s.toast else { return };
    layer.push(
        row()
            .key("toast")
            .role("status")
            .live_region(rune::LiveRegion::Polite)
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .justify_center()
            .items_end()
            .pb(26.0)
            .child(
                row()
                    .max_w(560.0)
                    .px(16.0)
                    .py(10.0)
                    .gap(10.0)
                    .center_y()
                    .radius(8.0)
                    .fill(if ink.dark { ink.paper3 } else { ink.ink })
                    .shadow(6.0, 20.0, rune::Color::BLACK.alpha(0.2))
                    .child(icon(if t.error { &WARNING } else { &CHECK }, 14.0).color(if t.error { ink.wax2 } else { ink.sage }))
                    .child(text(t.text.clone()).font(theme::UI_MEDIUM).color(if ink.dark { ink.ink } else { ink.paper }).wrap()),
            ),
    );
}
