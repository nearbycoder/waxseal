//! Development-only end-to-end driver (`--features autopilot`, never in release packages).
//!
//! `WAXSEAL_AUTOPILOT="record=30;export=/some/dir;quit"` walks the real app — real window, audio
//! devices, models and encrypted library — through the core workflow by calling the same
//! action functions the buttons call: finish onboarding, open the consent reminder, confirm it,
//! record for N seconds, stop, wait for the transcript and notes, export PDF/DOCX/Markdown, and
//! report what it saw on stderr. Used for the real-machine smoke test, where synthetic clicks
//! aren't possible while another app is in front.
//!
//! Other steps: `abort` quits while still recording (as ⌘Q after confirming, or a logout), to
//! check the recording is saved on the way out; `report` lists the library and the license
//! state and records nothing; `activate` confirms the Activate dialog that a
//! `waxseal://activate?key=…` link opened (deliver the link with `open`), then reports.

use std::time::{Duration, Instant};

use rune::AppHandle;
use waxseal_core::model::MeetingStatus;
use waxseal_core::notes::Include;

use crate::services::{Cmd, ExportFormat};
use crate::state::{App, Phase};

fn ask<T: Send + 'static>(h: &AppHandle<App>, f: impl FnOnce(&mut App) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    h.update(move |s, _| {
        let _ = tx.send(f(s));
    });
    rx.recv_timeout(Duration::from_secs(10)).ok()
}

fn wait(h: &AppHandle<App>, what: &str, secs: u64, f: fn(&App) -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        if ask(h, move |s| f(s)).unwrap_or(false) {
            eprintln!("autopilot: {what} after {:.1}s", start.elapsed().as_secs_f32());
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    eprintln!("autopilot: timed out waiting for {what}");
    false
}

pub fn start(h: AppHandle<App>, plan: String) {
    std::thread::Builder::new().name("waxseal-autopilot".into()).spawn(move || run(h, plan)).ok();
}

fn run(h: AppHandle<App>, plan: String) {
    let mut record_secs = 30u64;
    let mut export_dir: Option<String> = None;
    let mut quit = false;
    let mut abort = false;
    let mut report = false;
    let mut activate = false;
    for part in plan.split(';') {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        match k.trim() {
            "record" => record_secs = v.trim().parse().unwrap_or(30),
            "export" => export_dir = Some(v.trim().to_owned()),
            "quit" => quit = true,
            "abort" => abort = true,
            "report" => report = true,
            "activate" => activate = true,
            _ => {}
        }
    }
    std::thread::sleep(Duration::from_secs(2));
    // First run: finish onboarding the way the Finish button does.
    if ask(&h, |s| matches!(s.phase, Phase::Onboarding(_))).unwrap_or(false) {
        eprintln!("autopilot: completing onboarding");
        h.update(|s, _| {
            s.prefs.onboarded = true;
            s.save_prefs();
            s.phase = Phase::Loading;
            if let Some(b) = &s.backend {
                b.send(Cmd::CreateVault { passcode: None });
            }
        });
    }
    if !wait(&h, "library ready", 30, |s| s.phase == Phase::Ready) {
        return;
    }
    if activate {
        let linked = wait(&h, "activation link verified", 30, |s| s.license_dialog.as_ref().is_some_and(|d| d.from_link && matches!(d.result, Some(Ok(_)))));
        if linked {
            h.update(|s, _| crate::actions::activate_license(s));
            std::thread::sleep(Duration::from_secs(1));
        } else {
            let why = ask(&h, |s| format!("{:?}", s.license_dialog.as_ref().map(|d| d.result.clone()))).unwrap_or_default();
            eprintln!("autopilot: ACTIVATION_FAILED {why}");
        }
    }
    if report || activate {
        let license = ask(&h, |s| {
            let who = s.license.as_ref().map(|l| format!(" ({}, {})", l.id, l.email)).unwrap_or_default();
            format!("{}{who}; saved key: {}", crate::actions::license_summary(&s.entitlement), s.prefs.license_key.is_some())
        })
        .unwrap_or_default();
        eprintln!("autopilot: LICENSE {license}");
        if !report {
            if quit {
                h.quit();
            }
            return;
        }
    }
    if report {
        let lines = ask(&h, |s| {
            s.meetings
                .iter()
                .map(|m| {
                    format!("{} '{}' status={:?} audio={:?} segments={} duration_ms={}", m.id, m.title, m.status, m.audio, m.segments.len(), m.duration_ms)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
        eprintln!("autopilot: LIBRARY {} meeting(s)", lines.len());
        for l in lines {
            eprintln!("autopilot: MEETING {l}");
        }
        if quit {
            h.quit();
        }
        return;
    }
    wait(&h, "speech model ready", 30, |s| s.stt_model == crate::state::ModelState::Ready);
    // The Record button, then the consent reminder's checkbox and Start button.
    h.update(|s, _| crate::actions::request_record(s, Some("Autopilot".into())));
    wait(&h, "consent reminder open", 5, |s| s.consent.is_some());
    std::thread::sleep(Duration::from_secs(2));
    h.update(|s, _| {
        if let Some(c) = s.consent.as_mut() {
            c.confirmed = true;
            c.template_id = "legal_memo".into();
        }
        crate::actions::start_recording(s);
    });
    wait(&h, "recording", 10, |s| s.recording.is_some());
    eprintln!("autopilot: RECORDING_STARTED");
    std::thread::sleep(Duration::from_secs(record_secs));
    if abort {
        eprintln!("autopilot: QUITTING_WHILE_RECORDING");
        h.quit();
        return;
    }
    h.update(|s, _| crate::actions::stop_recording(s));
    eprintln!("autopilot: RECORDING_STOPPED");
    wait(&h, "recording finished", 300, |s| s.recording.is_none());
    wait(&h, "notes written", 600, |s| {
        s.selected_meeting().is_some_and(|m| m.notes.is_some() && m.status == MeetingStatus::Ready && !s.jobs.contains_key(&m.id))
    });
    let summary = ask(&h, |s| {
        s.selected_meeting().map(|m| {
            let speakers: Vec<String> = m.segments.iter().map(|x| x.speaker.clone()).collect();
            let me = speakers.iter().filter(|x| *x == "me").count();
            let them = speakers.iter().filter(|x| *x == "them").count();
            format!(
                "meeting {} '{}': {} segments ({} me, {} them), {} ms, language {:?}, audio {:?}\nTRANSCRIPT: {}\nNOTES SUMMARY: {}",
                m.id,
                m.title,
                m.segments.len(),
                me,
                them,
                m.duration_ms,
                m.language,
                m.audio,
                m.segments.iter().map(|x| format!("[{}] {}", x.speaker, x.text)).collect::<Vec<_>>().join(" | "),
                m.notes.as_ref().map(|n| n.summary.clone()).unwrap_or_default()
            )
        })
    })
    .flatten();
    eprintln!("autopilot: {}", summary.unwrap_or_else(|| "no meeting".into()));
    // Hold on each tab long enough for an external screenshot.
    eprintln!("autopilot: VIEW_NOTES");
    std::thread::sleep(Duration::from_secs(3));
    h.update(|s, _| s.tab = crate::state::Tab::Transcript);
    eprintln!("autopilot: VIEW_TRANSCRIPT");
    std::thread::sleep(Duration::from_secs(3));
    h.update(|s, _| s.tab = crate::state::Tab::Details);
    eprintln!("autopilot: VIEW_DETAILS");
    std::thread::sleep(Duration::from_secs(3));
    h.update(|s, _| s.tab = crate::state::Tab::Notes);
    if let Some(dir) = export_dir {
        h.update(move |s, _| {
            let Some(m) = s.selected_meeting().cloned() else {
                return;
            };
            let header = s.template(&m.template_id).header_note;
            let stem = waxseal_core::notes::file_stem(&m);
            if let Some(b) = &s.backend {
                for (f, ext) in [(ExportFormat::Pdf, "pdf"), (ExportFormat::Docx, "docx"), (ExportFormat::Markdown, "md")] {
                    b.export(m.clone(), f, Include { notes: true, transcript: true }, std::path::Path::new(&dir).join(format!("{stem}.{ext}")), header.clone());
                }
            }
        });
        std::thread::sleep(Duration::from_secs(5));
        eprintln!("autopilot: EXPORTED");
    }
    eprintln!("autopilot: DONE");
    if quit {
        std::thread::sleep(Duration::from_secs(2));
        h.quit();
    }
}
