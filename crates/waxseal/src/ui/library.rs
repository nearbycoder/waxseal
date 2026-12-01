//! The main window: the sidebar of meetings (grouped by day, or search results) and the main
//! pane with the selected meeting.

use chrono::{Datelike, Local};
use rune::{Cx, El, Tx, col, el, icon, row, text};
use rune_kit::shell::{Sidebar, SidebarRow, SidebarSection, SplitView, Toolbar};
use rune_kit::{Kit, TextInput};
use waxseal_core::license::Entitlement;
use waxseal_core::model::{Meeting, MeetingStatus};
use waxseal_core::search::Field;
use waxseal_core::transcript::fmt_duration;

use super::widgets::{self as w, *};
use crate::actions;
use crate::state::*;
use crate::theme::{self, Ink};

fn status_detail(s: &App, m: &Meeting) -> String {
    if s.recording.as_ref().is_some_and(|r| r.meeting_id == m.id) {
        return "Recording".into();
    }
    match (&m.status, s.jobs.get(&m.id)) {
        (_, Some(Job::Summarizing { .. })) | (MeetingStatus::Summarizing, _) => "Writing notes".into(),
        (_, Some(Job::Transcribing { .. })) | (MeetingStatus::Transcribing, _) => "Transcribing".into(),
        (_, Some(Job::Importing { .. })) => "Importing".into(),
        (MeetingStatus::Failed { .. }, _) => "Needs attention".into(),
        _ => {
            let t = m.created_at.with_timezone(&Local);
            format!("{} · {}", t.format("%H:%M"), fmt_duration(m.duration_ms))
        }
    }
}

fn meeting_row(s: &App, m: &Meeting, k: &Kit, ink: &Ink) -> El {
    let id = m.id.clone();
    let recording = s.recording.as_ref().is_some_and(|r| r.meeting_id == m.id);
    let mut r = SidebarRow::new(m.title.clone())
        .height(44.0)
        .subtitle(status_detail(s, m))
        .selected(s.selected.as_deref() == Some(m.id.as_str()) && s.screen == Screen::Library)
        .on_select(move |s: &mut App, _tx: &mut Tx| actions::select(s, &id));
    if recording {
        r = r.trailing(el().size(8.0, 8.0).radius(4.0).fill(ink.wax).a11y_hidden());
    }
    r.build(k).key(format!("row-{}", m.id))
}

fn group_label(m: &Meeting, now: chrono::DateTime<chrono::Utc>) -> &'static str {
    let today = now.with_timezone(&Local).date_naive();
    let d = m.created_at.with_timezone(&Local).date_naive();
    let days = (today - d).num_days();
    match days {
        ..=0 => "Today",
        1 => "Yesterday",
        2..=6 if d.iso_week() == today.iso_week() => "Earlier this week",
        2..=30 => "This month",
        _ => "Earlier",
    }
}

fn sidebar(s: &App, k: &Kit, ink: &Ink) -> El {
    let recording = s.recording.as_ref();
    let record = match recording {
        Some(r) => wax_button("record", &format!("Recording · {}", waxseal_core::transcript::fmt_ts(r.elapsed_ms)), Some(&STOP), ink, true, |s, _| {
            actions::stop_recording(s)
        }),
        None => {
            let can = s.entitlement.can_record();
            wax_button("record", if can { "Record" } else { "Record (activate)" }, Some(if can { &RECORD } else { &LOCK }), ink, true, |s, _| {
                actions::request_record(s, None)
            })
        }
    }
    .w_full()
    .help(if recording.is_some() { "Stop recording (⌘R)" } else { "Start recording (⌘R)" });

    let search = TextInput::new(&s.search)
        .label("Search meetings")
        .placeholder("Search everything")
        .leading_icon(&SEARCH)
        .width(None)
        .on_edit(|s: &mut App| &mut s.search)
        .on_change(|s: &mut App, _tx: &mut Tx| actions::search_changed(s))
        .build(k)
        .key("search");

    let mut sb = Sidebar::new()
        .label("Meetings")
        .inset(0.0)
        .header_gap(10.0)
        .header_padding(2.0, 14.0)
        .row_gap(2.0)
        .header(row().w_full().justify_between().center_y().child(wordmark(ink)).key("wordmark"))
        .header(record)
        .header(search);

    let query = s.search.text.trim();
    if !query.is_empty() {
        // While the first results for a query are on their way, say so rather than "no matches".
        let searching = s.hits.is_empty() && s.search_results.is_pending();
        let heading = if searching { "Searching…".to_owned() } else { format!("{} result{}", s.hits.len(), if s.hits.len() == 1 { "" } else { "s" }) };
        let mut section = SidebarSection::new(heading).key("results");
        for (i, h) in s.hits.iter().enumerate() {
            let Some(m) = s.meeting(&h.meeting_id) else {
                continue;
            };
            let id = h.meeting_id.clone();
            let at = h.at_ms;
            let in_notes = h.field == Field::Notes;
            let field = match h.field {
                Field::Title => "Title".to_owned(),
                Field::Notes => "Notes".to_owned(),
                Field::Transcript => h.speaker.clone().unwrap_or_else(|| "Transcript".into()),
            };
            let subtitle = format!("{field}: {}", h.snippet);
            section = section.row(
                SidebarRow::new(m.title.clone())
                    .height(52.0)
                    .subtitle(subtitle)
                    .selected(s.selected.as_deref() == Some(h.meeting_id.as_str()))
                    .on_select(move |s: &mut App, tx: &mut Tx| {
                        actions::select(s, &id);
                        // Open the match where it is: the line in the transcript, or the notes.
                        if let Some(at) = at {
                            s.tab = Tab::Transcript;
                            // Rows are speaker turns, keyed by where the turn starts; a match can
                            // be any line in one.
                            let row = s
                                .meeting(&id)
                                .and_then(|m| {
                                    waxseal_core::transcript::blocks(m).into_iter().find(|b| b.segments.iter().any(|&i| m.segments[i].start_ms == at))
                                })
                                .map_or(at, |b| b.start_ms);
                            tx.scroll_into_view(format!("seg-{row}"));
                        } else if in_notes {
                            s.tab = Tab::Notes;
                            tx.scroll_into_view("tabs");
                        }
                    })
                    .build(k)
                    .key(format!("hit-{i}")),
            );
        }
        if s.hits.is_empty() && !searching {
            section = section.row(col().px(12.0).py(8.0).child(muted("No meetings match.", ink)).key("no-hits"));
        }
        sb = sb.section(section);
    } else {
        let mut current: Option<&'static str> = None;
        let mut section: Option<SidebarSection> = None;
        for m in &s.meetings {
            let g = group_label(m, s.now);
            if current != Some(g) {
                if let Some(sec) = section.take() {
                    sb = sb.section(sec);
                }
                section = Some(SidebarSection::new(g).key(format!("group-{g}")));
                current = Some(g);
            }
            section = section.map(|sec| sec.row(meeting_row(s, m, k, ink)));
        }
        if let Some(sec) = section {
            sb = sb.section(sec);
        }
    }

    let footer = col()
        .w_full()
        .gap(2.0)
        .child(
            SidebarRow::new("Import a recording…")
                .icon(&IMPORT)
                .height(30.0)
                .on_select(|s: &mut App, tx: &mut Tx| actions::import_recording(s, tx))
                .build(k)
                .key("import"),
        )
        .child(
            SidebarRow::new("Templates")
                .icon(&TEMPLATE)
                .height(30.0)
                .selected(s.screen == Screen::Templates)
                .on_select(|s: &mut App, _tx: &mut Tx| s.screen = Screen::Templates)
                .build(k)
                .key("nav-templates"),
        )
        .child(
            SidebarRow::new("Settings")
                .icon(&SLIDERS)
                .height(30.0)
                .detail("⌘,")
                .selected(s.screen == Screen::Settings)
                .on_select(|s: &mut App, _tx: &mut Tx| s.screen = Screen::Settings)
                .build(k)
                .key("nav-settings"),
        )
        .child(license_chip(s, ink));
    sb.footer(footer).build(k)
}

fn license_chip(s: &App, ink: &Ink) -> El {
    let (label, tone) = match &s.entitlement {
        Entitlement::Trial { days_left, .. } => (format!("Trial · {days_left} day{} left", if *days_left == 1 { "" } else { "s" }), ink.gilt),
        Entitlement::TrialExpired { .. } => ("Trial ended — activate to record".to_owned(), ink.wax),
        Entitlement::Licensed(_) => ("Licensed".to_owned(), ink.sage),
    };
    row()
        .key("license-chip")
        .role("button")
        .label(format!("{label}. Open license settings"))
        .focusable(true)
        .w_full()
        .mt(6.0)
        .px(10.0)
        .h(30.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .hover_fill(ink.paper3)
        .cursor(rune::Cursor::Pointer)
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            s.screen = Screen::Settings;
            tx.scroll_into_view("settings-license");
        })
        .child(el().size(7.0, 7.0).radius(3.5).fill(tone).a11y_hidden())
        .child(text(label).font(theme::SMALL_MEDIUM).color(ink.ink2).truncate())
}

fn banner(key: &str, ink: &Ink, tone: rune::Color, ic: &'static rune::Icon, message: El, actions: Vec<El>) -> El {
    let mut r = row()
        .key(key.to_owned())
        .role("status")
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .fill(tone.alpha(if ink.dark { 0.16 } else { 0.09 }))
        .border(1.0, tone.alpha(0.35))
        .child(icon(ic, 15.0).color(tone))
        .child(col().grow(1.0).min_w(0.0).child(message));
    for a in actions {
        r = r.child(a);
    }
    r
}

fn banners(s: &App, ink: &Ink) -> Vec<El> {
    let mut out = Vec::new();
    if let Some(app) = &s.detected {
        let app = app.clone();
        out.push(banner(
            "detected",
            ink,
            ink.wax,
            &RECORD,
            text(format!("{} looks like it's in a call. Record it?", if app.starts_with("a ") { "Your browser".to_owned() } else { app.clone() }))
                .font(theme::UI_MEDIUM)
                .color(ink.ink)
                .wrap(),
            vec![
                wax_button("detected-record", "Record…", None, ink, true, move |s, _| actions::request_record(s, Some(app.clone()))),
                quiet_button("detected-dismiss", "Not now", None, ink, |s, _| s.detected = None),
            ],
        ));
    }
    if let Some(u) = &s.update {
        let version = u.version.clone();
        let page = u.page.clone();
        out.push(banner(
            "update",
            ink,
            ink.link,
            &INFO,
            text(format!("Waxseal {} is available.", u.version)).font(theme::UI_MEDIUM).color(ink.ink).wrap(),
            vec![
                quiet_button("update-get", "Download", None, ink, move |_, tx| {
                    let _ = tx.open_url(&page);
                }),
                quiet_button("update-skip", "Skip this version", None, ink, move |s, _| {
                    s.prefs.skipped_version = Some(version.clone());
                    s.update = None;
                    s.save_prefs();
                }),
            ],
        ));
    }
    match &s.entitlement {
        Entitlement::TrialExpired { .. } => out.push(banner(
            "trial-ended",
            ink,
            ink.gilt,
            &LOCK,
            text("Your trial has ended. Your meetings are still here — open, search and export them any time. Recording needs a license.")
                .font(theme::UI)
                .color(ink.ink)
                .wrap(),
            vec![wax_button("trial-buy", "Buy — $79", None, ink, true, |_, tx| {
                let _ = tx.open_url(actions::BUY_URL);
            })],
        )),
        Entitlement::Trial { days_left, .. } if *days_left <= 3 => out.push(banner(
            "trial-ending",
            ink,
            ink.gilt,
            &INFO,
            text(format!("{days_left} day{} left in your trial.", if *days_left == 1 { "" } else { "s" })).font(theme::UI).color(ink.ink).wrap(),
            vec![quiet_button("trial-buy", "Buy Waxseal", None, ink, |_, tx| {
                let _ = tx.open_url(actions::BUY_URL);
            })],
        )),
        _ => {}
    }
    out
}

fn empty_state(s: &App, ink: &Ink) -> El {
    col()
        .key("empty")
        .w_full()
        .h_full()
        .center()
        .gap(14.0)
        .padding(40.0)
        .child(seal(64.0, ink))
        .child(text("Your meetings, sealed.").font(theme::TITLE).color(ink.ink).align(rune::Align::Center))
        .child(
            text("Record a call or a meeting in the room. Waxseal transcribes it and writes your notes on this computer — nothing is uploaded, ever.")
                .font(theme::READING)
                .color(ink.ink2)
                .wrap()
                .max_w(460.0)
                .align(rune::Align::Center),
        )
        .child(
            row()
                .gap(10.0)
                .mt(6.0)
                .child(wax_button("empty-record", "Record a meeting", Some(&RECORD), ink, true, |s, _| actions::request_record(s, None)))
                .child(quiet_button("empty-import", "Import a recording…", Some(&IMPORT), ink, actions::import_recording)),
        )
        .child(
            muted(
                if s.stt_model == ModelState::Ready {
                    "Tip: ⌘R starts and stops recording from anywhere in the app.".to_owned()
                } else {
                    "The speech model is still downloading; recordings made now are transcribed when it's ready.".to_owned()
                },
                ink,
            )
            .mt(8.0),
        )
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, ink: &Ink, layer: &mut Vec<El>) -> El {
    let mut main = col().key("main").w_full().h_full().min_h(0.0).fill(ink.paper);
    let bs = banners(s, ink);
    if !bs.is_empty() {
        let mut b = col().w_full().gap(8.0).px(24.0).pt(14.0);
        for x in bs {
            b = b.child(x);
        }
        main = main.child(b);
    }
    let (title, content) = match s.selected_meeting() {
        Some(m) if !s.meetings.is_empty() => (m.title.clone(), super::meeting::view(s, m, cx, k, ink, layer)),
        _ => (String::new(), empty_state(s, ink)),
    };
    main = main.child(col().w_full().grow(1.0).min_h(0.0).child(content));
    let toolbar = Toolbar::new().title(title);
    SplitView::new(main)
        .sidebar(&s.sidebar_pane, |s: &mut App| &mut s.sidebar_pane, sidebar(s, k, ink))
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .flat_main(true)
        .sidebar_padding(14.0, 10.0)
        .reduced_motion(cx.is_reduced_motion())
        .build(k)
}

#[allow(dead_code)]
fn _keep(_: &Tx) {
    let _ = w::rule;
}
