//! One meeting: its notes, transcript and details — or the live view while it records.

use std::fmt::Write as _;

use rune::{Cx, El, ScrollSpec, Tx, col, el, icon, row, text, text_input};
use rune_kit::ScrollBar;
use rune_kit::{Kit, Markdown, SegmentedControl, TextArea};
use waxseal_core::model::{AudioState, Channel, Meeting, MeetingSource, MeetingStatus};
use waxseal_core::notes::{self, Include};
use waxseal_core::transcript::{self, fmt_duration, fmt_ts};

use super::widgets::*;
use crate::actions;
use crate::services::{Cmd, ExportFormat};
use crate::state::*;
use crate::theme::{self, Ink};

fn speaker_meta<'a>(m: &'a Meeting, speaker: &'a str, ink: &Ink) -> (&'a str, rune::Color) {
    match m.speakers.iter().find(|s| s.id == speaker) {
        Some(sp) => {
            let color = match sp.channel {
                Channel::Me => ink.wax_ink,
                Channel::Them => ink.them,
                Channel::Room => ink.gilt,
            };
            (sp.label.as_str(), color)
        }
        None => (speaker, ink.gilt),
    }
}

fn header(s: &App, m: &Meeting, ink: &Ink, k: &Kit) -> El {
    let local = m.created_at.with_timezone(&chrono::Local);
    let template_name = &s.template_ref(&m.template_id).name;
    let mut sub = String::with_capacity(64 + template_name.len());
    for (i, sp) in m.speakers.iter().enumerate() {
        if i > 0 {
            sub.push_str(", ");
        }
        sub.push_str(&sp.label);
    }
    sub.push_str(" · ");
    sub.push_str(template_name);
    let dur = fmt_duration(s.recording.as_ref().filter(|r| r.meeting_id == m.id).map(|r| r.elapsed_ms).unwrap_or(m.duration_ms));
    let mut meta_line = String::with_capacity(72);
    let _ = write!(meta_line, "{} · {}", local.format("%A %-d %B %Y, %H:%M"), dur);
    match &m.source {
        MeetingSource::Recorded { app: Some(a), .. } => {
            meta_line.push_str(" · ");
            meta_line.push_str(a);
        }
        MeetingSource::Imported { file_name } => {
            meta_line.push_str(" · imported from ");
            meta_line.push_str(file_name);
        }
        _ => {}
    }
    let title: El = match &s.title_edit {
        Some(edit) => text_input(edit, theme::HEADING)
            .key("title-input")
            .label("Meeting title")
            .color(ink.ink)
            .single_line()
            .on_edit(|s: &mut App| s.title_edit.as_mut().expect("editing"))
            .on_submit(|s: &mut App, _tx: &mut Tx| actions::rename(s))
            .on_focus_change(|s: &mut App, focused: bool, _tx: &mut Tx| {
                if !focused {
                    actions::rename(s);
                }
            })
            .w_full(),
        None => {
            text(m.title.clone()).key("title").role("heading").level(1).font(theme::TITLE).color(ink.ink).wrap().help("Double-click to rename").on_double_press(
                |s: &mut App| {
                    if let Some(m) = s.selected_meeting() {
                        let mut e = rune::TextEdit::new(m.title.clone());
                        e.focused = true;
                        s.title_edit = Some(e);
                    }
                },
            )
        }
    };
    let tabs = SegmentedControl::new(&["Notes", "Transcript", "Details"], Some(s.tab as usize))
        .label("View")
        .as_tabs()
        .on_pick(|s: &mut App, i: usize, _tx: &mut Tx| {
            s.tab = [Tab::Notes, Tab::Transcript, Tab::Details][i.min(2)];
        })
        .build(k)
        .key("tabs");
    col()
        .w_full()
        .gap(8.0)
        .child(section_label(&meta_line, ink))
        .child(title)
        .child(text(sub).font(theme::SMALL).color(ink.ink3))
        .child(row().w_full().justify_between().center_y().mt(6.0).child(tabs).child(actions_row(s, m, ink)))
}

fn actions_row(s: &App, m: &Meeting, ink: &Ink) -> El {
    let has_text = !m.segments.is_empty();
    let busy = s.jobs.contains_key(&m.id) || s.recording.as_ref().is_some_and(|r| r.meeting_id == m.id);
    let mut r = row().gap(6.0);
    if has_text && !busy {
        r = r.child(
            quiet_button("export", "Export", Some(&EXPORT), ink, |s, _| s.export_menu = !s.export_menu).expanded(s.export_menu).has_popup(rune::HasPopup::Menu),
        );
    }
    if !busy {
        let id = m.id.clone();
        r = r.child(
            row()
                .key("delete")
                .role("button")
                .label("Delete meeting")
                .focusable(true)
                .size(30.0, 30.0)
                .center()
                .radius(6.0)
                .hover_fill(ink.paper3)
                .cursor(rune::Cursor::Pointer)
                .help("Delete meeting")
                .on_press(move |s: &mut App| s.confirm = Some(Confirm::DeleteMeeting(id.clone())))
                .child(icon(&TRASH, 15.0).color(ink.ink3)),
        );
    }
    r
}

fn export_menu(s: &App, ink: &Ink, layer: &mut Vec<El>) {
    if !s.export_menu {
        return;
    }
    let item = |key: &str, label: &str, f: fn(&mut App, &mut Tx)| {
        row()
            .key(key.to_owned())
            .role("menuitem")
            .label(label.to_owned())
            .focusable(true)
            .w_full()
            .h(30.0)
            .px(12.0)
            .center_y()
            .radius(5.0)
            .hover_fill(ink.paper3)
            .focus_highlight(ink.paper3)
            .cursor(rune::Cursor::Pointer)
            .on_press(f)
            .child(text(label.to_owned()).font(theme::UI).color(ink.ink))
    };
    let menu = col()
        .key("export-menu")
        .role("menu")
        .label("Export")
        .focus_group()
        .w(284.0)
        .padding(6.0)
        .gap(1.0)
        .radius(8.0)
        .fill(if ink.dark { ink.paper2 } else { ink.paper })
        .border(1.0, ink.rule)
        .shadow(8.0, 24.0, rune::Color::BLACK.alpha(if ink.dark { 0.42 } else { 0.18 }))
        .anchored("export", rune::Side::Bottom, rune::Align::End, 6.0)
        .modal(true, |s: &mut App| s.export_menu = false)
        .child(section_label("Save as", ink).px(12.0).py(4.0))
        .child(item("export-pdf", "PDF — notes", |s, tx| actions::export(s, ExportFormat::Pdf, Include { notes: true, transcript: false }, tx)))
        .child(item("export-pdf-all", "PDF — notes and transcript", |s, tx| {
            actions::export(s, ExportFormat::Pdf, Include { notes: true, transcript: true }, tx)
        }))
        .child(item("export-docx", "Word (.docx) — notes and transcript", |s, tx| {
            actions::export(s, ExportFormat::Docx, Include { notes: true, transcript: true }, tx)
        }))
        .child(item("export-md", "Markdown — notes and transcript", |s, tx| {
            actions::export(s, ExportFormat::Markdown, Include { notes: true, transcript: true }, tx)
        }))
        .child(el().w_full().h(1.0).fill(ink.rule).my(4.0))
        .child(section_label("Copy", ink).px(12.0).py(4.0))
        .child(item("copy-notes", "Copy notes", |s, tx| actions::copy(s, Include { notes: true, transcript: false }, tx)))
        .child(item("copy-transcript", "Copy transcript", |s, tx| actions::copy(s, Include { notes: false, transcript: true }, tx)));
    layer.push(menu);
}

fn job_status(s: &App, m: &Meeting, k: &Kit, ink: &Ink) -> Option<El> {
    let (label, fraction) = match s.jobs.get(&m.id) {
        Some(Job::Summarizing { stage, fraction }) => (format!("{stage}…"), Some(*fraction)),
        Some(Job::Transcribing { total, .. }) => (format!("Transcribing… {total} part{} left", if *total == 1 { "" } else { "s" }), None),
        Some(Job::Importing { fraction }) => ("Importing and transcribing…".to_owned(), Some(*fraction)),
        None => match &m.status {
            MeetingStatus::Transcribing => ("Finishing the transcript…".to_owned(), None),
            MeetingStatus::Summarizing => ("Writing notes…".to_owned(), None),
            _ => return None,
        },
    };
    let bar = match fraction {
        Some(f) => progress("job-progress", f, &label, 120.0, ink),
        None => rune_kit::Spinner::new().build(k),
    };
    Some(
        row()
            .key("job")
            .gap(10.0)
            .center_y()
            .py(6.0)
            .child(bar)
            .child(text(label).font(theme::UI_MEDIUM).color(ink.ink2))
            .live_region(rune::LiveRegion::Polite),
    )
}

fn notes_tab(s: &App, m: &Meeting, k: &Kit, ink: &Ink) -> El {
    if let Some(edit) = &s.notes_edit {
        return col()
            .key("notes-editor")
            .w_full()
            .gap(10.0)
            .child(muted("Markdown. Your edits replace the generated notes for this meeting.", ink))
            .child(TextArea::new(edit).label("Notes").width(None).on_edit(|s: &mut App| s.notes_edit.as_mut().expect("editing")).build(k).min_h(360.0))
            .child(row().gap(8.0).child(wax_button("notes-save", "Save notes", None, ink, true, |s, _| actions::save_notes_edit(s))).child(quiet_button(
                "notes-cancel",
                "Cancel",
                None,
                ink,
                |s, _| s.notes_edit = None,
            )));
    }
    let mut c = col().key("notes").w_full().gap(14.0);
    if let Some(j) = job_status(s, m, k, ink) {
        c = c.child(j);
    }
    let has_notes = m.notes_markdown.is_some() || m.notes.is_some();
    if has_notes {
        let header = s.template_ref(&m.template_id).header_note.as_str();
        if !header.is_empty() {
            c = c.child(text(header.to_uppercase()).font(theme::LABEL).color(ink.wax_ink).key("header-note"));
        }
        let md_style = theme::markdown(k, ink);
        let md_el = |md: &str, key: &str| Markdown::new(md).selectable(true).tasks_read_only().style(md_style.clone()).build(k).key(key);
        match (&m.notes_markdown, &m.notes) {
            (Some(edited), _) => c = c.child(md_el(edited, "notes-body")),
            // Generated notes show their action items as a checklist you can tick off, in
            // the place the Markdown would list them.
            (None, Some(n)) if !n.action_items.is_empty() => {
                let (head, tail) = notes::notes_markdown_split(n);
                c = c.child(md_el(&head, "notes-body"));
                c = c.child(md_el("## Action items", "action-items-heading"));
                c = c.child(action_items(m, n, ink));
                if !tail.trim().is_empty() {
                    c = c.child(md_el(&tail, "notes-tail"));
                }
            }
            (None, Some(n)) => {
                let md = notes::notes_markdown(n);
                c = c.child(md_el(&md, "notes-body"));
            }
            (None, None) => {}
        }
        let model = m.notes.as_ref().and_then(|n| n.model.as_deref()).map(|x| format!("Written on this computer by {x}. ")).unwrap_or_default();
        c = c.child(
            row()
                .gap(8.0)
                .mt(8.0)
                .center_y()
                .child(quiet_button("notes-edit", "Edit", Some(&EDIT), ink, |s, _| actions::start_notes_edit(s)))
                .child(quiet_button("notes-redo", "Rewrite with a template…", Some(&SPARK), ink, |s, _| s.regenerate_open = true))
                .child(muted(format!("{model}Check important details against the transcript."), ink).grow(1.0)),
        );
    } else if m.segments.is_empty() {
        c = c.child(empty_hint("No transcript yet", "Notes are written from the transcript once there is one.", ink));
    } else {
        let ready = s.llm_model == ModelState::Ready;
        c = c.child(
            card(ink)
                .key("no-notes")
                .child(text("No notes yet").font(theme::SUBHEAD).color(ink.ink))
                .child(body(
                    if ready {
                        "Write structured notes from the transcript with the local model. It takes a few seconds to a few minutes, depending on length."
                    } else {
                        "Download the notes model to write notes on this computer (Settings → Notes)."
                    },
                    ink,
                ))
                .child(
                    row()
                        .gap(8.0)
                        .child(wax_button("write-notes", "Write notes", Some(&SPARK), ink, ready && !s.jobs.contains_key(&m.id), |s, _| {
                            if let Some(id) = s.selected.clone() {
                                actions::write_notes(s, &id, None);
                            }
                        }))
                        .child(quiet_button("choose-template", "Choose template…", None, ink, |s, _| s.regenerate_open = true)),
                ),
        );
    }
    c
}

fn action_items(m: &Meeting, n: &waxseal_core::model::Notes, ink: &Ink) -> El {
    let mut c = col().key("action-items").role("group").label("Action items").w_full().gap(4.0).mt(-6.0);
    for (i, a) in n.action_items.iter().enumerate() {
        let id = m.id.clone();
        let label = notes::action_item_line(a);
        c = c.child(
            row()
                .key(format!("ai-{i}"))
                .role("checkbox")
                .label(label.clone())
                .checked(a.done)
                .focusable(true)
                .gap(10.0)
                .py(3.0)
                .center_y()
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App| actions::toggle_action_item(s, &id, i))
                .child(
                    row()
                        .size(16.0, 16.0)
                        .radius(4.0)
                        .center()
                        .border(1.5, if a.done { ink.sage } else { ink.ink3 })
                        .fill(if a.done { ink.sage } else { rune::Color::TRANSPARENT })
                        .child(if a.done { icon(&CHECK, 12.0).color(ink.paper) } else { el() }),
                )
                .child(text(label).font(theme::UI).color(if a.done { ink.ink3 } else { ink.ink2 }).wrap().grow(1.0)),
        );
    }
    c
}

fn empty_hint(title: &str, detail: &str, ink: &Ink) -> El {
    col()
        .key("hint")
        .w_full()
        .gap(6.0)
        .py(30.0)
        .center()
        .child(text(title.to_owned()).font(theme::SUBHEAD).color(ink.ink2))
        .child(muted(detail.to_owned(), ink))
}

fn transcript_tab(s: &App, m: &Meeting, k: &Kit, ink: &Ink) -> El {
    let mut c = col().key("transcript").w_full().gap(2.0);
    if let Some(j) = job_status(s, m, k, ink) {
        c = c.child(j);
    }
    if m.segments.is_empty() {
        let live = s.recording.as_ref().is_some_and(|r| r.meeting_id == m.id);
        return c.child(empty_hint(
            if live { "Listening…" } else { "No transcript" },
            if live { "Words appear here a moment after each pause." } else { "Nothing was transcribed for this meeting." },
            ink,
        ));
    }
    let playing_here = s.playback.as_ref().filter(|p| p.0 == m.id);
    let can_play = m.has_audio();
    for b in transcript::blocks(m) {
        let speaker = b.speaker.clone();
        let (label_ref, color) = speaker_meta(m, &b.speaker, ink);
        let label = label_ref.to_owned();
        let words_cap: usize = b.segments.iter().map(|&i| m.segments[i].text.len() + 1).sum();
        let mut words = String::with_capacity(words_cap);
        for (idx, &i) in b.segments.iter().enumerate() {
            if idx > 0 {
                words.push(' ');
            }
            words.push_str(&m.segments[i].text);
        }
        let start = b.start_ms;
        let ts = fmt_ts(start);
        let current = playing_here.is_some_and(|p| p.2 >= b.start_ms && p.2 <= b.end_ms + 500);
        let stamp_label = format!("Play from {ts}");
        let mut stamp = text(ts)
            .font(theme::MONO)
            .color(if current { ink.wax_ink } else { ink.ink3 })
            .key(format!("ts-{start}"))
            .role(if can_play { "button" } else { "text" })
            .label(stamp_label)
            .focusable(can_play)
            .cursor(if can_play { rune::Cursor::Pointer } else { rune::Cursor::Default });
        if can_play {
            let id = m.id.clone();
            stamp = stamp.on_press(move |s: &mut App| {
                if let Some(b) = &s.backend {
                    b.send(Cmd::Seek(id.clone(), start));
                }
            });
        }
        let name = text(label.clone())
            .font(theme::SMALL_MEDIUM)
            .color(color)
            .key(format!("spk-{start}"))
            .role("button")
            .label(format!("Rename speaker {label}"))
            .focusable(true)
            .cursor(rune::Cursor::Pointer)
            .help("Rename this speaker")
            .on_press(move |s: &mut App| {
                let mut e = rune::TextEdit::new(label.clone());
                e.focused = true;
                s.speaker_edit = Some((speaker.clone(), e));
            });
        c = c.child(
            row()
                .key(format!("seg-{start}"))
                .w_full()
                .gap(14.0)
                .py(8.0)
                .px(10.0)
                .radius(6.0)
                .fill(if current { ink.wax_tint } else { rune::Color::TRANSPARENT })
                .child(col().w(124.0).gap(2.0).child(name.wrap()).child(stamp))
                .child(text(words).font(theme::READING).color(ink.ink).wrap().selectable(true).grow(1.0).min_w(0.0)),
        );
    }
    c
}

fn details_tab(s: &App, m: &Meeting, ink: &Ink) -> El {
    let line = |label: &str, value: String| {
        row()
            .w_full()
            .py(7.0)
            .gap(14.0)
            .child(text(label.to_owned()).font(theme::SMALL_MEDIUM).color(ink.ink3).w(160.0))
            .child(text(value).font(theme::UI).color(ink.ink).wrap().grow(1.0))
    };
    let local = m.created_at.with_timezone(&chrono::Local);
    let audio = match &m.audio {
        AudioState::Stored { duration_ms, channels, .. } => format!(
            "{} encrypted, {} ({})",
            fmt_duration(*duration_ms),
            if *channels == 2 { "two channels: you and them" } else { "one channel" },
            waxseal_core::engines::human_bytes(duration_ms.saturating_mul(32).saturating_mul(*channels as u64))
        ),
        AudioState::Deleted { at } => format!("Deleted {}", at.with_timezone(&chrono::Local).format("%-d %b %Y")),
        AudioState::None => "Not kept".into(),
    };
    let mut c = col()
        .key("details")
        .w_full()
        .gap(0.0)
        .child(line("Started", local.format("%A %-d %B %Y at %H:%M").to_string()))
        .child(line("Length", fmt_duration(m.duration_ms)))
        .child(line("Speakers", m.speakers.iter().map(|s| s.label.as_str()).collect::<Vec<_>>().join(", ")))
        .child(line(
            "Language",
            m.language.as_deref().and_then(|l| waxseal_core::summarize::language_name(Some(l))).unwrap_or("Detected automatically").to_owned(),
        ))
        .child(line("Words", m.word_count().to_string()))
        .child(line("Template", s.template_ref(&m.template_id).name.clone()))
        .child(line("Notes written by", m.notes.as_ref().and_then(|n| n.model.clone()).unwrap_or_else(|| "—".into())))
        .child(line("Audio", audio))
        .child(line("Stored", "Encrypted on this computer (XChaCha20-Poly1305). Never uploaded.".into()));
    if let MeetingStatus::Failed { message } = &m.status {
        c = c.child(line("Problem", message.clone()));
    }
    if m.has_audio() {
        let id = m.id.clone();
        c = c.child(row().gap(8.0).mt(14.0).child(quiet_button("delete-audio", "Delete audio, keep transcript", Some(&TRASH), ink, move |s, _| {
            s.confirm = Some(Confirm::DeleteAudio(id.clone()))
        })));
    }
    c
}

fn player(s: &App, m: &Meeting, ink: &Ink) -> Option<El> {
    if !m.has_audio() || s.recording.as_ref().is_some_and(|r| r.meeting_id == m.id) {
        return None;
    }
    let (playing, pos, dur) = match &s.playback {
        Some((id, playing, pos, dur)) if *id == m.id => (*playing, *pos, *dur),
        _ => (false, 0, m.duration_ms),
    };
    let id = m.id.clone();
    let fraction = if dur > 0 { pos as f32 / dur as f32 } else { 0.0 };
    Some(
        row()
            .key("player")
            .w_full()
            .h(48.0)
            .px(24.0)
            .gap(12.0)
            .center_y()
            .fill(ink.paper2)
            .border_sides([1.0, 0.0, 0.0, 0.0], ink.rule)
            .child(
                row()
                    .key("play")
                    .role("button")
                    .label(if playing { "Pause" } else { "Play recording" })
                    .focusable(true)
                    .size(30.0, 30.0)
                    .radius(15.0)
                    .center()
                    .fill(ink.ink)
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut App| {
                        if let Some(b) = &s.backend {
                            b.send(if playing { Cmd::Pause } else { Cmd::Play(id.clone()) });
                        }
                    })
                    .child(icon(if playing { &PAUSE } else { &PLAY }, 13.0).color(ink.paper)),
            )
            .child(text(fmt_ts(pos)).font(theme::MONO).color(ink.ink2))
            .child(
                row()
                    .key("scrub")
                    .role("slider")
                    .label("Position")
                    .range_value(fraction as f64 * 100.0, 0.0, 100.0)
                    .grow(1.0)
                    .h(4.0)
                    .radius(2.0)
                    .fill(ink.paper3)
                    .child(el().w_frac(fraction.clamp(0.0, 1.0)).h_full().radius(2.0).fill(ink.wax)),
            )
            .child(text(fmt_ts(dur)).font(theme::MONO).color(ink.ink3)),
    )
}

fn recording_view(_s: &App, m: &Meeting, r: &Recording, ink: &Ink) -> El {
    let source_line = |label: &str, st: &SourceUi| -> String {
        match st {
            SourceUi::Off => format!("{label}: off"),
            SourceUi::Starting => format!("{label}: starting…"),
            SourceUi::Live(d) => format!("{label} · {d}"),
            SourceUi::Failed(e) => format!("{label}: {e}"),
        }
    };
    let me_label = m.speaker_for_channel(Channel::Me).or_else(|| m.speaker_for_channel(Channel::Room)).map(|s| s.label.clone()).unwrap_or_else(|| "Me".into());
    let mic_block = col()
        .gap(5.0)
        .min_w(0.0)
        .child(text(source_line(&format!("{me_label} (microphone)"), &r.mic)).font(theme::SMALL).color(ink.ink2).truncate())
        .child(meter("meter-mic", &r.mic_level, ink.wax_ink, ink));
    let sys_block = if r.system == SourceUi::Off {
        col().gap(5.0).justify_center().child(muted("In-person mode: microphone only.", ink))
    } else {
        col().gap(5.0).min_w(0.0).child(text(source_line("Them (system audio)", &r.system)).font(theme::SMALL).color(ink.ink2).truncate()).child(meter(
            "meter-system",
            &r.system_level,
            ink.them,
            ink,
        ))
    };
    let meters = row().w_full().gap(20.0).flex_wrap().center_y().child(mic_block).child(sys_block);
    let status = if r.stopping {
        format!("Finishing… {} part{} to transcribe", r.pending_chunks, if r.pending_chunks == 1 { "" } else { "s" })
    } else if r.pending_chunks > 2 {
        format!("Transcription is {} parts behind and will catch up.", r.pending_chunks)
    } else {
        "Transcribing as you go. Nothing leaves this computer.".to_owned()
    };
    let elapsed = fmt_ts(r.elapsed_ms);
    let elapsed_label = format!("Elapsed {elapsed}");
    col()
        .key("recording-panel")
        .w_full()
        .padding(18.0)
        .gap(14.0)
        .radius(10.0)
        .fill(ink.wax_tint)
        .border(1.0, ink.wax_ink.alpha(0.32))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(16.0)
                .child(
                    col()
                        .gap(4.0)
                        .child(
                            row()
                                .gap(8.0)
                                .center_y()
                                .child(el().size(9.0, 9.0).radius(4.5).fill(ink.wax_ink).cycle(rune_motion_pulse()))
                                .child(section_label("Recording", ink)),
                        )
                        .child(text(elapsed).key("timer").font(theme::TIMER).color(ink.ink).role("timer").label(elapsed_label)),
                )
                .child(
                    row().gap(8.0).center_y().child(quiet_button("bookmark", "Mark moment", Some(&BOOKMARK), ink, |s, _| actions::bookmark(s))).child(
                        wax_button("stop", if r.stopping { "Stopping…" } else { "Stop" }, Some(&STOP), ink, !r.stopping, |s, _| actions::stop_recording(s))
                            .shortcut_hint(if cfg!(target_os = "macos") { "⌘R" } else { "Ctrl+R" }),
                    ),
                ),
        )
        .child(el().w_full().h(1.0).fill(ink.wax_ink.alpha(0.18)))
        .child(meters)
        .child(muted(status, ink))
}

fn rune_motion_pulse() -> rune::Cycle {
    rune::Cycle { period: 1.6, phase: 0.0, stops: &[(0.0, 1.0), (0.5, 0.35), (1.0, 1.0)], still: 1.0, fps: 20.0 }
}

pub fn view(s: &App, m: &Meeting, _cx: &mut Cx<App>, k: &Kit, ink: &Ink, layer: &mut Vec<El>) -> El {
    let recording = s.recording.as_ref().filter(|r| r.meeting_id == m.id);
    export_menu(s, ink, layer);
    let mut page = col().w_full().max_w(860.0).px(36.0).pt(10.0).pb(60.0).gap(18.0).child(header(s, m, ink, k));
    if let Some(r) = recording {
        page = page.child(recording_view(s, m, r, ink));
    }
    page = page.child(rule(ink));
    page = page.child(match s.tab {
        Tab::Notes => notes_tab(s, m, k, ink),
        Tab::Transcript => transcript_tab(s, m, k, ink),
        Tab::Details => details_tab(s, m, ink),
    });
    let scroll_spec = ScrollSpec::default();
    let mut c =
        col().key("meeting").w_full().h_full().min_h(0.0).child(
            col().key("live-transcript").w_full().grow(1.0).min_h(0.0).scroll(scroll_spec).child(col().w_full().items_center().child(page)).scroll_bar(k),
        );
    if let Some(p) = player(s, m, ink) {
        c = c.child(p);
    }
    c
}
