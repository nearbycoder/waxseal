//! Everything that changes the app's state: events from background work, and what the user
//! asks for. Views call these from handlers; tests call them directly.

use chrono::Utc;
use rune::{ClipboardContent, FileDialogOptions, TextEdit, Tx};
use waxseal_core::engines::ModelKind;
use waxseal_core::license::{self, Entitlement};
use waxseal_core::model::{AudioState, Meeting, MeetingSource, MeetingStatus};
use waxseal_core::notes::{self, Include};
use waxseal_core::transcript;

use crate::services::ExportFormat;
use crate::state::*;

pub const BUY_URL: &str = "https://nearbycoder.github.io/waxseal-site/buy/";
pub const SITE_URL: &str = "https://nearbycoder.github.io/waxseal-site/";

pub fn apply(s: &mut App, ev: Event, tx: &mut Tx) {
    match ev {
        Event::LibraryOpened { meetings, library, protection, failures } => {
            if let Ok(mut idx) = s.index.write() {
                *idx = waxseal_core::search::Index::build(&meetings);
            }
            s.meetings = meetings;
            s.vocabulary = TextEdit::new(library.vocabulary.join("\n"));
            s.my_name = TextEdit::new(&library.my_name);
            s.library = library;
            s.protection = Some(protection);
            s.unlock_error = None;
            s.passcode = TextEdit::new("").secure();
            if !matches!(s.phase, Phase::Onboarding(_)) {
                s.phase = Phase::Ready;
            }
            // Recover meetings a crash left mid-recording (what was captured is kept), and ones
            // the app quit while transcribing or writing notes.
            let stale: Vec<(String, MeetingStatus)> = s.meetings.iter().map(|m| (m.id.clone(), m.status.clone())).collect();
            for (id, status) in stale {
                let next = match status {
                    MeetingStatus::Recording => MeetingStatus::Failed { message: "Recording ended unexpectedly. What was captured is kept.".into() },
                    MeetingStatus::Transcribing | MeetingStatus::Summarizing => MeetingStatus::Ready,
                    _ => continue,
                };
                if let Some(m) = s.meeting_mut(&id) {
                    m.status = next;
                }
                s.persist(&id);
            }
            if s.selected.is_none() {
                s.selected = s.meetings.first().map(|m| m.id.clone());
            }
            if failures > 0 {
                s.toast(format!("{failures} meeting file(s) couldn't be opened and were skipped."), true);
            }
            tx.instant();
        }
        Event::NeedsPasscode => {
            s.phase = Phase::Locked;
            tx.instant();
        }
        Event::FirstRun => {
            s.phase = Phase::Onboarding(OnboardingStep::Welcome);
            tx.instant();
        }
        Event::UnlockFailed(e) => {
            s.unlock_error = Some(e);
            s.passcode = TextEdit::new("").secure();
            s.passcode.focused = true;
        }
        Event::LibraryFailed(e) => s.phase = Phase::Failed(e),
        Event::ProtectionChanged(p) => {
            s.protection = Some(p);
            s.passcode_form = None;
            s.toast("Library protection updated.", false);
        }
        Event::RecordingStarted { meeting_id, mic, system } => {
            if let Some(r) = s.recording.as_mut().filter(|r| r.meeting_id == meeting_id) {
                r.mic = mic;
                r.system = system;
            }
        }
        Event::SourcesChanged { mic, system } => {
            if let Some(r) = s.recording.as_mut() {
                r.mic = mic;
                r.system = system;
            }
        }
        Event::Segments { meeting_id, segments, language } => {
            if let Some(m) = s.meeting_mut(&meeting_id) {
                if m.language.is_none() {
                    m.language = language;
                }
                for seg in segments {
                    transcript::insert_segment(m, seg);
                }
                m.updated_at = Utc::now();
            }
            if let Some(m) = s.meeting(&meeting_id).cloned()
                && let Ok(mut idx) = s.index.write()
            {
                idx.upsert(&m);
            }
            if s.recording.as_ref().is_some_and(|r| r.meeting_id == meeting_id) {
                tx.scroll_to_bottom("live-transcript");
            }
        }
        Event::QueueDepth { meeting_id, pending } => {
            if let Some(r) = s.recording.as_mut().filter(|r| r.meeting_id == meeting_id) {
                r.pending_chunks = pending;
            }
            if pending > 0 && s.recording.as_ref().is_none_or(|r| r.meeting_id != meeting_id) {
                s.jobs.insert(meeting_id, Job::Transcribing { done: 0, total: pending });
            }
        }
        Event::RecordingFinished { meeting_id, duration_ms, audio } => {
            if s.recording.as_ref().is_some_and(|r| r.meeting_id == meeting_id) {
                s.recording = None;
            }
            s.jobs.remove(&meeting_id);
            let delete_audio = s.prefs.delete_audio_after_transcription;
            let auto_notes = s.prefs.auto_notes;
            let llm_ready = s.llm_model == ModelState::Ready;
            if let Some(m) = s.meeting_mut(&meeting_id) {
                m.duration_ms = m.duration_ms.max(duration_ms);
                m.audio = audio;
                m.status = MeetingStatus::Ready;
                m.updated_at = Utc::now();
            }
            s.persist(&meeting_id);
            if delete_audio {
                delete_audio_now(s, &meeting_id);
            }
            let has_text = s.meeting(&meeting_id).is_some_and(|m| !m.segments.is_empty());
            if auto_notes && has_text && llm_ready {
                write_notes(s, &meeting_id, None);
            } else if !has_text {
                s.toast("Nothing was transcribed in that recording.", false);
            }
        }
        Event::RecordingFailed { meeting_id, error } => {
            if s.recording.as_ref().is_some_and(|r| r.meeting_id == meeting_id) {
                s.recording = None;
            }
            if let Some(m) = s.meeting_mut(&meeting_id) {
                m.status = MeetingStatus::Failed { message: error.clone() };
            }
            s.persist(&meeting_id);
            s.toast(error, true);
        }
        Event::JobProgress { meeting_id, job } => {
            s.jobs.insert(meeting_id, job);
        }
        Event::JobFinished { meeting_id } => {
            s.jobs.remove(&meeting_id);
        }
        Event::NotesReady { meeting_id, notes } => {
            s.jobs.remove(&meeting_id);
            if let Some(m) = s.meeting_mut(&meeting_id) {
                m.template_id = notes.template_id.clone();
                m.notes = Some(notes);
                m.notes_markdown = None;
                m.status = MeetingStatus::Ready;
                m.updated_at = Utc::now();
            }
            s.persist(&meeting_id);
            if s.selected.as_deref() == Some(meeting_id.as_str()) {
                s.tab = Tab::Notes;
            }
        }
        Event::NotesFailed { meeting_id, error } => {
            s.jobs.remove(&meeting_id);
            if let Some(m) = s.meeting_mut(&meeting_id)
                && m.status == MeetingStatus::Summarizing
            {
                m.status = MeetingStatus::Ready;
            }
            s.toast(error, true);
        }
        Event::Imported { meeting } => {
            let id = meeting.id.clone();
            s.jobs.remove(&id);
            s.meetings.retain(|m| m.id != id);
            s.meetings.insert(0, meeting);
            s.meetings.sort_by_key(|m| std::cmp::Reverse(m.created_at));
            s.persist(&id);
            s.selected = Some(id.clone());
            s.screen = Screen::Library;
            s.tab = Tab::Transcript;
            // Same rule as recordings: the encrypted copy of the audio goes once it's transcribed.
            if s.prefs.delete_audio_after_transcription && s.meeting(&id).is_some_and(|m| !matches!(m.audio, AudioState::None)) {
                delete_audio_now(s, &id);
            }
            if s.prefs.auto_notes && s.llm_model == ModelState::Ready && s.meeting(&id).is_some_and(|m| !m.segments.is_empty()) {
                write_notes(s, &id, None);
            }
        }
        Event::Model { kind, state } => match kind {
            ModelKind::Speech => s.stt_model = state,
            ModelKind::Notes => s.llm_model = state,
        },
        Event::EngineBackend { kind, backend } => {
            s.backends.insert(if kind == ModelKind::Speech { "speech" } else { "notes" }, backend);
        }
        Event::MeetingDetected(app) => {
            if !s.is_recording() && s.prefs.detect_meetings && s.phase == Phase::Ready {
                s.detected = Some(app);
            }
        }
        Event::UpdateAvailable(m) => {
            if s.prefs.skipped_version.as_deref() != Some(m.version.as_str()) {
                s.update = Some(m);
            }
        }
        Event::AudioDeleted(id) => {
            if let Some(m) = s.meeting_mut(&id) {
                m.audio = AudioState::Deleted { at: Utc::now() };
            }
            s.persist(&id);
            if s.playback.as_ref().is_some_and(|p| p.0 == id) {
                s.playback = None;
            }
        }
        Event::Toast { text, error } => s.toast(text, error),
        Event::PasscodeFailed(message) => {
            // The form stays open with the reason, ready to try again.
            if let Some(f) = s.passcode_form.as_mut() {
                f.busy = false;
                f.error = Some(message.clone());
            }
            s.toast(message, true);
        }
        Event::Playback { meeting_id, playing, position_ms, duration_ms } => {
            s.playback = Some((meeting_id, playing, position_ms, duration_ms));
        }
        Event::SystemAudioTest(r) => s.system_test = Some(r),
        Event::MicPermission(ok) => s.mic_permission = Some(ok),
        Event::LibraryStats { bytes } => s.library_bytes = bytes,
        Event::Trial(t) => {
            let merged = waxseal_core::license::TrialClock::merge(Some(s.trial), Some(t)).unwrap_or(t);
            if merged != s.trial {
                s.trial = merged;
                s.prefs.trial = Some(merged);
                s.refresh_entitlement();
                s.save_prefs();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Recording

/// The Record button and the tray/shortcut/detection offers all come here.
pub fn request_record(s: &mut App, app: Option<String>) {
    if let Some(r) = &s.recording {
        s.selected = Some(r.meeting_id.clone());
        s.screen = Screen::Library;
        return;
    }
    if s.phase != Phase::Ready {
        return;
    }
    if !s.entitlement.can_record() {
        s.license_dialog = Some(LicenseDialog { key: TextEdit::new(""), result: None, from_link: false });
        return;
    }
    let title = match &app {
        Some(a) if !a.starts_with("a ") => format!("{a} call"),
        _ => "Meeting".to_owned(),
    };
    let local = s.now.with_timezone(&chrono::Local);
    let title = format!("{title} — {}", local.format("%-d %b, %H:%M"));
    s.consent = Some(ConsentPrompt {
        title: TextEdit::new(title),
        template_id: s.library.default_template.clone(),
        mode: if s.prefs.capture_system_audio { RecordMode::Call } else { RecordMode::Room },
        confirmed: false,
        app,
        template_open: false,
    });
    s.detected = None;
}

pub fn start_recording(s: &mut App) {
    let Some(c) = s.consent.take() else { return };
    if !c.confirmed || !s.entitlement.can_record() {
        s.consent = Some(c);
        return;
    }
    let title = if c.title.text.trim().is_empty() { "Meeting".to_owned() } else { c.title.text.trim().to_owned() };
    let system = c.mode == RecordMode::Call;
    let mut m = Meeting::new(title, MeetingSource::Recorded { app: c.app.clone(), mic: true, system }, &c.template_id, Utc::now());
    let me = s.library.my_name.trim();
    if !me.is_empty()
        && let Some(sp) = m.speakers.iter_mut().find(|sp| sp.id == "me")
    {
        sp.label = me.to_owned();
    }
    let id = m.id.clone();
    let rec = Recording {
        meeting_id: id.clone(),
        started: Utc::now(),
        elapsed_ms: 0,
        mic: SourceUi::Starting,
        system: if system { SourceUi::Starting } else { SourceUi::Off },
        mic_level: rune::Live::new(meter_offset(0.0)),
        system_level: rune::Live::new(meter_offset(0.0)),
        pending_chunks: 0,
        stopping: false,
    };
    if let Some(b) = &s.backend {
        b.start_recording(
            m.clone(),
            system,
            s.prefs.mic_device.clone(),
            rec.mic_level.clone(),
            rec.system_level.clone(),
            s.prefs.language.clone(),
            s.library.vocabulary.clone(),
        );
    }
    s.meetings.insert(0, m);
    s.persist(&id);
    s.recording = Some(rec);
    s.selected = Some(id);
    s.screen = Screen::Library;
    s.tab = Tab::Transcript;
}

/// ⌘Q or the Dock's Quit: while recording, ask first. A logout or shutdown doesn't wait; it
/// saves and quits like a confirmed quit.
pub fn quit_request(s: &mut App, reason: rune::QuitReason, _tx: &mut Tx) -> rune::QuitResponse {
    if s.recording.is_some() && !reason.is_session_end() {
        s.confirm = Some(Confirm::QuitWhileRecording);
        if let Some(h) = &s.handle {
            h.open();
        }
        return rune::QuitResponse::Defer;
    }
    rune::QuitResponse::Quit
}

/// The app is quitting: save a recording in progress and let the backend finish its queue.
pub fn on_quit(s: &mut App, _tx: &mut Tx) {
    let recording = s.recording.as_ref().map(|r| (r.meeting_id.clone(), r.elapsed_ms));
    if let Some((id, elapsed)) = &recording {
        if let Some(m) = s.meeting_mut(id) {
            m.duration_ms = m.duration_ms.max(*elapsed);
        }
        s.persist(id);
    }
    if let Some(b) = s.backend.take() {
        b.shutdown(std::time::Duration::from_secs(if recording.is_some() { 20 } else { 3 }));
    }
}

pub fn stop_recording(s: &mut App) {
    let Some(r) = s.recording.as_mut() else {
        return;
    };
    if r.stopping {
        return;
    }
    r.stopping = true;
    let id = r.meeting_id.clone();
    if let Some(m) = s.meeting_mut(&id) {
        m.status = MeetingStatus::Transcribing;
    }
    match &s.backend {
        Some(b) => b.stop_recording(),
        None => {
            // Headless: finish at once.
            let duration = s.recording.as_ref().map(|r| r.elapsed_ms).unwrap_or(0);
            let mut tx = Tx::default();
            apply(s, Event::RecordingFinished { meeting_id: id, duration_ms: duration, audio: AudioState::None }, &mut tx);
        }
    }
}

pub fn bookmark(s: &mut App) {
    let Some(r) = &s.recording else { return };
    let (id, at) = (r.meeting_id.clone(), r.elapsed_ms);
    if let Some(m) = s.meeting_mut(&id) {
        let n = m.bookmarks.len() + 1;
        m.bookmarks.push(waxseal_core::model::Bookmark { at_ms: at, label: format!("Moment {n}") });
    }
    s.toast(format!("Marked {}", transcript::fmt_ts(at)), false);
}

// ---------------------------------------------------------------------------------------------
// Notes

/// Writes (or rewrites) notes for a meeting with `template_id` (default: the meeting's).
pub fn write_notes(s: &mut App, id: &str, template_id: Option<&str>) {
    let Some(m) = s.meeting(id).cloned() else {
        return;
    };
    if m.segments.is_empty() {
        s.toast("There's no transcript to write notes from yet.", false);
        return;
    }
    if s.llm_model != ModelState::Ready {
        s.toast("The notes model isn't downloaded yet. See Settings → Notes.", true);
        return;
    }
    let template = s.template(template_id.unwrap_or(&m.template_id));
    if let Some(mm) = s.meeting_mut(id) {
        mm.status = MeetingStatus::Summarizing;
        mm.template_id = template.id.clone();
    }
    s.jobs.insert(id.to_owned(), Job::Summarizing { stage: "Starting".into(), fraction: 0.0 });
    if let Some(b) = &s.backend {
        b.summarize(m, template);
    }
    s.regenerate_open = false;
}

pub fn toggle_action_item(s: &mut App, id: &str, index: usize) {
    if let Some(m) = s.meeting_mut(id)
        && let Some(item) = m.notes.as_mut().and_then(|n| n.action_items.get_mut(index))
    {
        item.done = !item.done;
    }
    s.persist(id);
}

pub fn start_notes_edit(s: &mut App) {
    let Some(m) = s.selected_meeting() else {
        return;
    };
    let md = notes::current_notes_markdown(m).unwrap_or_default();
    let mut edit = TextEdit::new(md);
    edit.focused = true;
    s.notes_edit = Some(edit);
}

pub fn save_notes_edit(s: &mut App) {
    let (Some(edit), Some(id)) = (s.notes_edit.take(), s.selected.clone()) else {
        return;
    };
    if let Some(m) = s.meeting_mut(&id) {
        let text = edit.text.trim_end().to_owned() + "\n";
        let generated = m.notes.as_ref().map(notes::notes_markdown);
        m.notes_markdown = if generated.as_deref() == Some(text.as_str()) { None } else { Some(text) };
        m.updated_at = Utc::now();
    }
    s.persist(&id);
}

// ---------------------------------------------------------------------------------------------
// Library

pub fn select(s: &mut App, id: &str) {
    if s.selected.as_deref() != Some(id) {
        s.selected = Some(id.to_owned());
        s.notes_edit = None;
        s.title_edit = None;
        s.export_menu = false;
        let has_notes = s.meeting(id).is_some_and(|m| m.notes.is_some() || m.notes_markdown.is_some());
        let recording = s.recording.as_ref().is_some_and(|r| r.meeting_id == id);
        s.tab = if recording || !has_notes { Tab::Transcript } else { Tab::Notes };
    }
    s.screen = Screen::Library;
}

pub fn rename(s: &mut App) {
    let (Some(edit), Some(id)) = (s.title_edit.take(), s.selected.clone()) else {
        return;
    };
    let title = edit.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    if let Some(m) = s.meeting_mut(&id) {
        m.title = title;
        m.updated_at = Utc::now();
    }
    s.persist(&id);
}

pub fn rename_speaker(s: &mut App) {
    let (Some((speaker, edit)), Some(id)) = (s.speaker_edit.take(), s.selected.clone()) else {
        return;
    };
    let label = edit.text.trim().to_owned();
    if label.is_empty() {
        return;
    }
    if let Some(m) = s.meeting_mut(&id)
        && let Some(sp) = m.speakers.iter_mut().find(|sp| sp.id == speaker)
    {
        sp.label = label;
    }
    s.persist(&id);
}

pub fn delete_meeting(s: &mut App, id: &str) {
    if s.recording.as_ref().is_some_and(|r| r.meeting_id == id) {
        return;
    }
    s.meetings.retain(|m| m.id != id);
    if let Ok(mut idx) = s.index.write() {
        idx.remove(id);
    }
    if let Some(b) = &s.backend {
        b.delete_meeting(id.to_owned());
    }
    if s.selected.as_deref() == Some(id) {
        s.selected = s.meetings.first().map(|m| m.id.clone());
    }
    s.confirm = None;
    s.toast("Meeting deleted.", false);
}

pub fn delete_audio_now(s: &mut App, id: &str) {
    if let Some(b) = &s.backend {
        b.delete_audio(id.to_owned());
    } else if let Some(m) = s.meeting_mut(id) {
        m.audio = AudioState::Deleted { at: Utc::now() };
    }
    s.confirm = None;
}

pub fn search_changed(s: &mut App) {
    let q = s.search.text.trim().to_owned();
    if q.is_empty() {
        s.hits.clear();
        s.search_results.cancel();
        return;
    }
    let index = s.index.clone();
    s.search_results.request(q, move |q| index.read().map(|i| i.search(&q, 50)).unwrap_or_default());
}

pub fn import_recording(_s: &mut App, tx: &mut Tx) {
    let options = FileDialogOptions { title: "Import a recording".into(), ..Default::default() }.filter("Audio", waxseal_audio::import::EXTENSIONS);
    tx.open_file(options, |s: &mut App, result, _tx| match result {
        Ok(Some(path)) => {
            if s.stt_model != ModelState::Ready {
                s.toast("Download the speech model first (Settings → Transcription).", true);
                return;
            }
            let template = s.library.default_template.clone();
            if let Some(b) = &s.backend {
                b.import(path, template);
                s.toast("Importing…", false);
            }
        }
        Ok(None) => {}
        Err(e) => s.toast(e.to_string(), true),
    });
}

// ---------------------------------------------------------------------------------------------
// Export and copy

pub fn export(s: &mut App, format: ExportFormat, include: Include, tx: &mut Tx) {
    s.export_menu = false;
    let Some(m) = s.selected_meeting().cloned() else {
        return;
    };
    let ext = match format {
        ExportFormat::Markdown => "md",
        ExportFormat::Pdf => "pdf",
        ExportFormat::Docx => "docx",
    };
    let name = format!("{}.{ext}", notes::file_stem(&m));
    let options = FileDialogOptions { title: "Export".into(), file_name: Some(name), ..Default::default() }.filter(ext.to_uppercase().as_str(), &[ext]);
    let header = s.template(&m.template_id).header_note;
    tx.save_file(options, move |s: &mut App, result, _tx| match result {
        Ok(Some(path)) => {
            if let Some(b) = &s.backend {
                b.export(m.clone(), format, include, path, header.clone());
            }
        }
        Ok(None) => {}
        Err(e) => s.toast(e.to_string(), true),
    });
}

pub fn copy(s: &mut App, include: Include, tx: &mut Tx) {
    s.export_menu = false;
    let Some(m) = s.selected_meeting() else {
        return;
    };
    let header = s.template(&m.template_id).header_note;
    let md = notes::standalone_markdown(m, include, &header);
    let meta = notes::doc_meta(m, &header);
    let plain = waxseal_core::export::to_plain_text(&md);
    let html = waxseal_core::export::to_html(&md, &meta);
    tx.copy_rich(ClipboardContent::new(plain).with_html(html));
    s.toast(if include.transcript && !include.notes { "Transcript copied." } else { "Notes copied." }, false);
}

// ---------------------------------------------------------------------------------------------
// Licensing

pub fn verify_license_input(s: &mut App) {
    let public_key = s.license_public_key;
    let Some(d) = s.license_dialog.as_mut() else {
        return;
    };
    let text = d.key.text.trim();
    d.result = if text.is_empty() { None } else { Some(license::verify(text, &public_key).map_err(|e| e.to_string())) };
}

pub fn activate_license(s: &mut App) {
    verify_license_input(s);
    let Some(Some(Ok(lic))) = s.license_dialog.as_ref().map(|d| d.result.clone()) else {
        return;
    };
    s.prefs.license_key = Some(lic.key.clone());
    s.save_prefs();
    s.license = Some(lic.clone());
    s.refresh_entitlement();
    s.license_dialog = None;
    s.toast(format!("Waxseal is activated. Thank you, {}.", if lic.name.is_empty() { &lic.email } else { &lic.name }), false);
}

pub fn deactivate_license(s: &mut App) {
    s.license = None;
    s.prefs.license_key = None;
    s.save_prefs();
    s.refresh_entitlement();
    s.confirm = None;
    s.toast("This computer is deactivated. Your key works on another computer.", false);
}

/// `waxseal://activate?key=…` from the purchase page, the OS, or a script.
pub fn open_url(s: &mut App, url: &str) {
    if let Some(key) = license::key_from_link(url) {
        let mut d = LicenseDialog { key: TextEdit::new(key), result: None, from_link: true };
        d.result = Some(license::verify(&d.key.text, &s.license_public_key).map_err(|e| e.to_string()));
        s.license_dialog = Some(d);
        s.screen = if s.phase == Phase::Ready { s.screen } else { Screen::Library };
    }
}

pub fn license_summary(e: &Entitlement) -> String {
    match e {
        Entitlement::Trial { days_left, .. } => format!("Trial · {days_left} day{} left", if *days_left == 1 { "" } else { "s" }),
        Entitlement::TrialExpired { .. } => "Trial ended".into(),
        Entitlement::Licensed(_) => "Licensed".into(),
    }
}
