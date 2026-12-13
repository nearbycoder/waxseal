//! The backend thread: owns the vault and store, runs commands in order, and starts the
//! longer jobs (recording, notes, imports, downloads) on threads of their own.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use rune::AppHandle;
use waxseal_audio::playback::Playback;
use waxseal_core::crypto::KdfParams;
use waxseal_core::engines::{self, Hardware, ModelKind, ModelSpec};
use waxseal_core::model::{AudioState, Channel, Meeting, MeetingSource, MeetingStatus, Segment, Speaker};
use waxseal_core::notes;
use waxseal_core::prefs::Prefs;
use waxseal_core::store::Store;
use waxseal_core::summarize::Stage;
use waxseal_core::vault::{Vault, VaultError};
use waxseal_core::{download, export, transcript, update};

use super::engines::Engines;
use super::keystore::SystemKeyStore;
use super::{Cmd, Dirs, ExportFormat, emit, recorder};
use crate::state::{App, Event, Job, ModelState};

pub struct Hub {
    handle: AppHandle<App>,
    prefs: Prefs,
    hw: Hardware,
    dirs: Arc<Dirs>,
    me: Sender<Cmd>,
    vault: Option<Vault>,
    store: Option<Arc<Store>>,
    engines: Arc<Engines>,
    session: Option<recorder::Session>,
    playback: Arc<Mutex<Option<(String, Playback)>>>,
    playback_clock_gen: Arc<AtomicU64>,
    downloads: HashMap<ModelKind, Arc<AtomicBool>>,
    summaries: HashMap<String, Arc<AtomicBool>>,
}

fn chosen(prefs: &Prefs, hw: &Hardware, kind: ModelKind) -> &'static ModelSpec {
    let (stt, llm) = engines::recommend(hw);
    let (id, fallback) = match kind {
        ModelKind::Speech => (prefs.stt_model.as_deref(), stt),
        ModelKind::Notes => (prefs.llm_model.as_deref(), llm),
    };
    id.and_then(engines::find).filter(|m| m.kind == kind).unwrap_or(fallback)
}

impl Hub {
    pub fn new(handle: AppHandle<App>, prefs: Prefs, hw: Hardware, dirs: Arc<Dirs>, me: Sender<Cmd>) -> Hub {
        let engines = Engines::new(handle.clone(), hw, dirs.models.clone(), prefs.use_gpu);
        engines.set_model(chosen(&prefs, &hw, ModelKind::Speech));
        engines.set_model(chosen(&prefs, &hw, ModelKind::Notes));
        Hub {
            handle,
            prefs,
            hw,
            dirs,
            me,
            vault: None,
            store: None,
            engines,
            session: None,
            playback: Arc::new(Mutex::new(None)),
            playback_clock_gen: Arc::new(AtomicU64::new(0)),
            downloads: HashMap::new(),
            summaries: HashMap::new(),
        }
    }

    fn emit(&self, ev: Event) {
        emit(&self.handle, ev);
    }

    fn toast(&self, text: impl Into<String>, error: bool) {
        self.emit(Event::Toast { text: text.into(), error });
    }

    pub fn run(mut self, rx: Receiver<Cmd>) {
        self.report_models();
        // Enumerate audio input devices off the UI thread so window startup never blocks on OS audio APIs.
        {
            let handle = self.handle.clone();
            std::thread::Builder::new()
                .name("waxseal-devices".into())
                .spawn(move || emit(&handle, Event::Devices(waxseal_audio::capture::input_devices())))
                .ok();
        }
        super::keystore::remove_legacy_trial();
        // The window asks for the first update check at launch; after that, once a day for as
        // long as the app keeps running (in the menu bar for days, say).
        let mut last_auto_check: Option<std::time::Instant> = None;
        loop {
            match rx.recv_timeout(Duration::from_secs(3600)) {
                Ok(Cmd::Shutdown) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(cmd) => {
                    if matches!(cmd, Cmd::CheckUpdates { manual: false }) {
                        last_auto_check = Some(std::time::Instant::now());
                    }
                    self.handle_cmd(cmd);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            if self.prefs.check_updates && last_auto_check.is_none_or(|t| t.elapsed() >= Duration::from_secs(86_400)) {
                last_auto_check = Some(std::time::Instant::now());
                self.handle_cmd(Cmd::CheckUpdates { manual: false });
            }
        }
        // Quitting mid-recording: stop, let the audio seal and the transcript catch up, and save
        // the meeting here, since the window won't see `RecordingFinished`.
        for (_, cancel) in self.summaries.drain() {
            cancel.store(true, Ordering::Relaxed);
        }
        for (_, cancel) in self.downloads.drain() {
            cancel.store(true, Ordering::Relaxed);
        }
        if let Some(mut s) = self.session.take() {
            let was_recording = !s.is_finished();
            s.stop();
            for i in 0..215 {
                if s.is_finished() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(if i < 20 { 25 } else { 100 }));
            }
            if was_recording
                && s.is_finished()
                && let Some(f) = s.join()
            {
                self.save_interrupted(f);
            }
        }
        self.engines.shutdown();
    }

    /// Saves a recording the app quit during: the meeting as the window last saved it, plus the
    /// rest of the transcript and the sealed audio.
    fn save_interrupted(&self, f: recorder::Finished) {
        let Some(store) = &self.store else { return };
        let Ok(mut m) = store.load_meeting(&f.meeting_id) else { return };
        if m.status != MeetingStatus::Recording {
            return;
        }
        for seg in f.segments {
            if !m.segments.iter().any(|x| x.speaker == seg.speaker && x.start_ms == seg.start_ms) {
                transcript::insert_segment(&mut m, seg);
            }
        }
        if m.language.is_none() {
            m.language = f.language;
        }
        m.duration_ms = m.duration_ms.max(f.duration_ms);
        m.audio = f.audio;
        if self.prefs.delete_audio_after_transcription && store.delete_audio(&m.id).is_ok() {
            m.audio = AudioState::None;
        }
        m.status = MeetingStatus::Ready;
        m.updated_at = Utc::now();
        let _ = store.save_meeting(&m);
    }

    fn report_models(&self) {
        for kind in [ModelKind::Speech, ModelKind::Notes] {
            let spec = chosen(&self.prefs, &self.hw, kind);
            let state = if download::is_installed(&self.dirs.models, spec) { ModelState::Ready } else { ModelState::Missing };
            self.emit(Event::Model { kind, state });
        }
    }

    fn opened(&mut self, vault: Vault) {
        let protection = vault.protection().clone();
        match Store::new(&vault) {
            Ok(store) => {
                let (meetings, failures) = store.load_all();
                let library = store.load_library().unwrap_or_default();
                let bytes = store.disk_usage();
                self.store = Some(Arc::new(store));
                self.vault = Some(vault);
                self.emit(Event::LibraryOpened { meetings, library, protection, failures: failures.len() });
                self.emit(Event::LibraryStats { bytes });
            }
            Err(e) => self.emit(Event::LibraryFailed(e.to_string())),
        }
    }

    fn handle_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Open => {
                if !Vault::exists(&self.dirs.library) {
                    self.emit(Event::FirstRun);
                    return;
                }
                match Vault::open(&self.dirs.library) {
                    Ok(v) if v.needs_passcode() => {
                        self.vault = Some(v);
                        let _ = &mut self.vault;
                        self.emit(Event::NeedsPasscode);
                    }
                    Ok(mut v) => match v.unlock(&SystemKeyStore) {
                        Ok(()) => self.opened(v),
                        Err(VaultError::KeyMissing) => self.emit(Event::LibraryFailed(
                            "The key for your library is missing from the system keychain. If you restored this folder from another computer, restore its keychain too.".into(),
                        )),
                        Err(e) => self.emit(Event::LibraryFailed(e.to_string())),
                    },
                    Err(e) => self.emit(Event::LibraryFailed(e.to_string())),
                }
            }
            Cmd::CreateVault { passcode } => match Vault::create(&self.dirs.library, &SystemKeyStore) {
                Ok(mut v) => {
                    if let Some(p) = passcode
                        && let Err(e) = v.set_passcode(&p, KdfParams::DEFAULT, &SystemKeyStore)
                    {
                        self.toast(format!("Couldn't set the passcode: {e}"), true);
                    }
                    self.opened(v);
                }
                Err(e) => self.emit(Event::LibraryFailed(e.to_string())),
            },
            Cmd::Unlock(pass) => {
                let Some(mut v) = self.vault.take() else {
                    return;
                };
                match v.unlock_with_passcode(&pass) {
                    Ok(()) => self.opened(v),
                    Err(e) => {
                        self.vault = Some(v);
                        self.emit(Event::UnlockFailed(e.to_string()));
                    }
                }
            }
            Cmd::SetPasscode(p) => {
                let result = self.vault.as_mut().map(|v| v.set_passcode(&p, KdfParams::DEFAULT, &SystemKeyStore).map(|()| v.protection().clone()));
                match result {
                    Some(Ok(p)) => self.emit(Event::ProtectionChanged(p)),
                    Some(Err(e)) => self.emit(Event::PasscodeFailed(format!("The passcode wasn't set: {e}"))),
                    None => self.emit(Event::PasscodeFailed("The library isn't open.".into())),
                }
            }
            Cmd::RemovePasscode => {
                let result = self.vault.as_mut().map(|v| v.remove_passcode(&SystemKeyStore).map(|()| v.protection().clone()));
                match result {
                    Some(Ok(p)) => self.emit(Event::ProtectionChanged(p)),
                    Some(Err(e)) => self.emit(Event::PasscodeFailed(format!("The passcode wasn't removed: {e}"))),
                    None => self.emit(Event::PasscodeFailed("The library isn't open.".into())),
                }
            }
            Cmd::Lock => {
                if self.session.as_ref().is_some_and(|s| !s.is_finished()) {
                    return;
                }
                if let Some(v) = self.vault.as_mut().filter(|v| v.needs_passcode()) {
                    for (_, cancel) in self.summaries.drain() {
                        cancel.store(true, Ordering::Relaxed);
                    }
                    v.lock();
                    self.store = None;
                    *self.playback.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    self.emit(Event::NeedsPasscode);
                }
            }
            Cmd::SaveMeeting(m) => {
                if let Some(store) = &self.store
                    && let Err(e) = store.save_meeting(&m)
                {
                    self.toast(format!("Couldn't save “{}”: {e}", m.title), true);
                }
            }
            Cmd::DeleteMeeting(id) => {
                if let Some(cancel) = self.summaries.remove(&id) {
                    cancel.store(true, Ordering::Relaxed);
                }
                {
                    let mut pb = self.playback.lock().unwrap_or_else(|e| e.into_inner());
                    if pb.as_ref().is_some_and(|(pid, _)| *pid == id) {
                        *pb = None;
                    }
                }
                if let Some(store) = &self.store {
                    let _ = store.delete_meeting(&id);
                    self.emit(Event::LibraryStats { bytes: store.disk_usage() });
                }
            }
            Cmd::DeleteAudio(id) => {
                {
                    let mut pb = self.playback.lock().unwrap_or_else(|e| e.into_inner());
                    if pb.as_ref().is_some_and(|(pid, _)| *pid == id) {
                        *pb = None;
                    }
                }
                if let Some(store) = &self.store {
                    match store.delete_audio(&id) {
                        Ok(()) => {
                            self.emit(Event::AudioDeleted(id));
                            self.emit(Event::LibraryStats { bytes: store.disk_usage() });
                        }
                        Err(e) => self.toast(e.to_string(), true),
                    }
                }
            }
            Cmd::SaveLibrary(lib) => {
                if let Some(store) = &self.store
                    && let Err(e) = store.save_library(&lib)
                {
                    self.toast(format!("Couldn't save settings: {e}"), true);
                }
            }
            Cmd::SavePrefs(p) => {
                if p.use_gpu != self.prefs.use_gpu {
                    self.engines.set_gpu(p.use_gpu);
                }
                self.prefs = *p;
                let _ = self.prefs.save(&self.dirs.config);
                self.engines.set_model(chosen(&self.prefs, &self.hw, ModelKind::Speech));
                self.engines.set_model(chosen(&self.prefs, &self.hw, ModelKind::Notes));
                self.report_models();
            }
            Cmd::StartRecording(req) => {
                let Some(store) = self.store.clone() else {
                    return;
                };
                if self.session.as_ref().is_some_and(|s| !s.is_finished()) {
                    return;
                }
                *self.playback.lock().unwrap_or_else(|e| e.into_inner()) = None;
                self.session = Some(recorder::start(*req, store, self.engines.clone(), self.handle.clone()));
            }
            Cmd::StopRecording => {
                if let Some(s) = self.session.as_mut() {
                    s.stop();
                }
            }
            Cmd::Summarize(m, t) => {
                let cancel = Arc::new(AtomicBool::new(false));
                if let Some(old) = self.summaries.insert(m.id.clone(), cancel.clone()) {
                    old.store(true, Ordering::Relaxed);
                }
                let (engines, handle) = (self.engines.clone(), self.handle.clone());
                std::thread::Builder::new()
                    .name("waxseal-notes".into())
                    .spawn(move || {
                        let id = m.id.clone();
                        let mut progress = |p: waxseal_core::summarize::Progress| {
                            let (stage, fraction) = match p.stage {
                                Stage::Reading => {
                                    (format!("Reading part {} of {}", (p.done + 1).min(p.total), p.total), 0.1 + 0.6 * p.done as f32 / p.total.max(1) as f32)
                                }
                                Stage::Combining => ("Combining sections".to_owned(), 0.75),
                                Stage::Writing => ("Writing notes".to_owned(), if p.done == 0 { 0.8 } else { 1.0 }),
                            };
                            emit(&handle, Event::JobProgress { meeting_id: id.clone(), job: Job::Summarizing { stage, fraction } });
                        };
                        match engines.summarize(&m, &t, &cancel, &mut progress) {
                            Ok(notes) => emit(&handle, Event::NotesReady { meeting_id: id, notes }),
                            Err(e) if cancel.load(Ordering::Relaxed) => {
                                let _ = e;
                                emit(&handle, Event::JobFinished { meeting_id: id });
                            }
                            Err(e) => emit(&handle, Event::NotesFailed { meeting_id: id, error: format!("Couldn't write notes: {e}") }),
                        }
                    })
                    .ok();
            }
            Cmd::Import(path, template) => self.import(path, template),
            Cmd::Export(m, format, include, path, header) => {
                // Run PDF/DOCX/Markdown export off the hub thread so large meetings never stall
                // saving, playback, or recording commands.
                let handle = self.handle.clone();
                std::thread::Builder::new()
                    .name("waxseal-export".into())
                    .spawn(move || {
                        let result = match format {
                            ExportFormat::Markdown => Ok(notes::standalone_markdown(&m, include, &header).into_bytes()),
                            ExportFormat::Pdf => {
                                let md = notes::document_markdown(&m, include);
                                let meta = notes::doc_meta(&m, &header);
                                export::to_pdf(&md, &meta).map_err(|e| e.to_string())
                            }
                            ExportFormat::Docx => {
                                let md = notes::document_markdown(&m, include);
                                let meta = notes::doc_meta(&m, &header);
                                export::to_docx(&md, &meta).map_err(|e| e.to_string())
                            }
                        };
                        match result.and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string())) {
                            Ok(()) => emit(
                                &handle,
                                Event::Toast {
                                    text: format!("Exported {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                                    error: false,
                                },
                            ),
                            Err(e) => emit(&handle, Event::Toast { text: format!("Export failed: {e}"), error: true }),
                        }
                    })
                    .ok();
            }
            Cmd::Download(spec) => self.download(spec),
            Cmd::CancelDownload(kind) => {
                if let Some(c) = self.downloads.remove(&kind) {
                    c.store(true, Ordering::Relaxed);
                }
            }
            Cmd::ChooseModel(spec) => {
                self.engines.set_model(spec);
                let state = if download::is_installed(&self.dirs.models, spec) { ModelState::Ready } else { ModelState::Missing };
                self.emit(Event::Model { kind: spec.kind, state });
            }
            Cmd::Play(id) => self.play(id),
            Cmd::Pause => {
                if let Some((id, p)) = self.playback.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    p.pause();
                    self.emit(Event::Playback { meeting_id: id.clone(), playing: false, position_ms: p.position_ms(), duration_ms: p.duration_ms() });
                }
            }
            Cmd::Seek(id, ms) => {
                let loaded = self.playback.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(pid, _)| *pid == id);
                if !loaded {
                    self.play(id.clone());
                }
                let sought = {
                    let guard = self.playback.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some((pid, p)) = guard.as_ref().filter(|(pid, _)| *pid == id) {
                        p.seek_ms(ms);
                        p.play();
                        self.emit(Event::Playback { meeting_id: pid.clone(), playing: true, position_ms: ms, duration_ms: p.duration_ms() });
                        true
                    } else {
                        false
                    }
                };
                if sought {
                    self.spawn_playback_clock(id);
                }
            }
            Cmd::TestSystemAudio => {
                let handle = self.handle.clone();
                std::thread::Builder::new().name("waxseal-audio-test".into()).spawn(move || emit(&handle, Event::SystemAudioTest(system_audio_test()))).ok();
            }
            Cmd::CheckMic => {
                let handle = self.handle.clone();
                std::thread::Builder::new().name("waxseal-mic-check".into()).spawn(move || emit(&handle, Event::MicPermission(mic_check()))).ok();
            }
            Cmd::CheckUpdates { manual } => {
                let handle = self.handle.clone();
                std::thread::Builder::new()
                    .name("waxseal-updates".into())
                    .spawn(move || match update::check(env!("CARGO_PKG_VERSION")) {
                        Ok(Some(m)) => emit(&handle, Event::UpdateAvailable(m)),
                        Ok(None) if manual => emit(&handle, Event::Toast { text: "Waxseal is up to date.".into(), error: false }),
                        Err(e) if manual => emit(&handle, Event::Toast { text: e.to_string(), error: true }),
                        _ => {}
                    })
                    .ok();
            }
            Cmd::Shutdown => {}
        }
        let _ = &self.me;
    }

    fn download(&mut self, spec: &'static ModelSpec) {
        if self.downloads.contains_key(&spec.kind) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.downloads.insert(spec.kind, cancel.clone());
        let (handle, dir, me) = (self.handle.clone(), self.dirs.models.clone(), self.me.clone());
        std::thread::Builder::new()
            .name("waxseal-download".into())
            .spawn(move || {
                let mut last = 0u64;
                let kind = spec.kind;
                let result = download::download(
                    &dir,
                    spec,
                    |done, total| {
                        if done == total || done.saturating_sub(last) >= total / 200 {
                            last = done;
                            emit(&handle, Event::Model { kind, state: ModelState::Downloading { done, total } });
                        }
                    },
                    &cancel,
                );
                let state = match result {
                    Ok(_) => ModelState::Ready,
                    Err(download::DownloadError::Cancelled) => ModelState::Missing,
                    Err(e) => ModelState::Failed(e.to_string()),
                };
                emit(&handle, Event::Model { kind, state });
                let _ = me.send(Cmd::CancelDownload(kind));
            })
            .ok();
    }

    fn spawn_playback_clock(&self, id: String) {
        let generation = self.playback_clock_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let (handle, pb, clock_gen) = (self.handle.clone(), self.playback.clone(), self.playback_clock_gen.clone());
        std::thread::Builder::new()
            .name("waxseal-playback-clock".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    if clock_gen.load(Ordering::Relaxed) != generation {
                        return;
                    }
                    let guard = pb.lock().unwrap_or_else(|e| e.into_inner());
                    let Some((pid, p)) = guard.as_ref().filter(|(pid, _)| *pid == id) else {
                        return;
                    };
                    let playing = p.is_playing();
                    emit(&handle, Event::Playback { meeting_id: pid.clone(), playing, position_ms: p.position_ms(), duration_ms: p.duration_ms() });
                    if !playing {
                        return;
                    }
                }
            })
            .ok();
    }

    fn play(&mut self, id: String) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let mut slot = self.playback.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((pid, p)) = slot.as_ref()
            && *pid == id
        {
            p.play();
            self.emit(Event::Playback { meeting_id: id.clone(), playing: true, position_ms: p.position_ms(), duration_ms: p.duration_ms() });
            drop(slot);
            self.spawn_playback_clock(id);
            return;
        }
        *slot = None;
        match waxseal_audio::sealed::read(&store.audio_path(&id), store.key(), &id).map_err(|e| e.to_string()).and_then(Playback::new) {
            Ok(p) => {
                p.play();
                self.emit(Event::Playback { meeting_id: id.clone(), playing: true, position_ms: 0, duration_ms: p.duration_ms() });
                *slot = Some((id.clone(), p));
                drop(slot);
                self.spawn_playback_clock(id);
            }
            Err(e) => self.toast(format!("Couldn't play the recording: {e}"), true),
        }
    }

    fn import(&mut self, path: PathBuf, template: String) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let (engines, handle) = (self.engines.clone(), self.handle.clone());
        std::thread::Builder::new()
            .name("waxseal-import".into())
            .spawn(move || {
                let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Recording".into());
                let title = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Imported recording".into());
                let mut m = Meeting::new(title, MeetingSource::Imported { file_name }, template, Utc::now());
                m.speakers = vec![Speaker { id: "room".into(), label: "Speaker".into(), channel: Channel::Room }];
                m.status = MeetingStatus::Transcribing;
                let id = m.id.clone();
                emit(&handle, Event::JobProgress { meeting_id: id.clone(), job: Job::Importing { fraction: 0.0 } });
                let pcm = match waxseal_audio::import::decode_to_speech(&path, &mut |f| {
                    emit(&handle, Event::JobProgress { meeting_id: id.clone(), job: Job::Importing { fraction: f * 0.3 } });
                }) {
                    Ok(p) => p,
                    Err(e) => {
                        emit(&handle, Event::JobFinished { meeting_id: id });
                        emit(&handle, Event::Toast { text: format!("Couldn't import: {e}"), error: true });
                        return;
                    }
                };
                // Keep an encrypted copy of the audio.
                let duration_ms = pcm.len() as u64 * 1000 / 16_000;
                if let Ok(mut w) = waxseal_audio::sealed::SealedWriter::create(&store.audio_path(&id), store.key(), &id, 1) {
                    let ok = w.push(waxseal_audio::Source::Mic, &pcm).is_ok();
                    if ok && w.finish().is_ok() {
                        m.audio = AudioState::Stored { sample_rate: 16_000, channels: 1, duration_ms };
                    }
                }
                let mut seg = waxseal_audio::vad::Segmenter::new(waxseal_audio::vad::VadConfig::default());
                let mut chunks = seg.push(&pcm);
                chunks.extend(seg.flush());
                let total = chunks.len().max(1);
                let mut lang = "auto".to_owned();
                let mut i16s: Vec<i16> = Vec::new();
                for (i, chunk) in chunks.into_iter().enumerate() {
                    emit(&handle, Event::JobProgress { meeting_id: id.clone(), job: Job::Importing { fraction: 0.3 + 0.7 * i as f32 / total as f32 } });
                    i16s.clear();
                    i16s.extend(chunk.samples.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
                    let tail = transcript::tail_for(&m, "room", 200);
                    match engines.transcribe(&i16s, chunk.start_ms, &lang, &tail) {
                        Ok((detected, segs)) => {
                            if lang == "auto" && !segs.is_empty() {
                                lang = detected.clone();
                                m.language = Some(detected);
                            }
                            for s in segs {
                                if let Some(text) = transcript::clean_text(&s.text, s.no_speech) {
                                    transcript::insert_segment(
                                        &mut m,
                                        Segment { id: 0, speaker: "room".into(), start_ms: s.start_ms, end_ms: s.end_ms, text, edited: false },
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            emit(&handle, Event::Toast { text: format!("Transcription failed: {e}"), error: true });
                            break;
                        }
                    }
                }
                m.duration_ms = m.duration_ms.max(duration_ms);
                m.status = MeetingStatus::Ready;
                emit(&handle, Event::Imported { meeting: m });
            })
            .ok();
    }
}

/// Plays a quiet tone and checks that system-audio capture hears it. Returns the level heard.
fn system_audio_test() -> Result<f32, String> {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let cap = waxseal_audio::Capture::start(waxseal_audio::CaptureOptions { mic_device: None, mic: false, system: true }, tx).map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(300));
    waxseal_audio::capture::play_test_tone(1.2)?;
    // A live tap never goes quiet, so collect for a fixed time rather than until silence.
    let mut heard = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_millis(400);
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        if let Ok(p) = rx.recv_timeout(left) {
            heard.extend(p.samples);
        }
    }
    cap.stop();
    while let Ok(p) = rx.try_recv() {
        heard.extend(p.samples);
    }
    let peak = heard.chunks(1600).map(waxseal_audio::vad::db).fold(f32::NEG_INFINITY, f32::max);
    if heard.is_empty() {
        Err("No system audio arrived. On macOS, allow Waxseal under System Settings → Privacy & Security → Screen & System Audio Recording.".into())
    } else if peak < -55.0 {
        Err("System audio is silent — permission may be missing, or the output is muted.".into())
    } else {
        Ok(peak)
    }
}

/// Opens the microphone briefly; true when it delivers non-silent audio (permission granted).
fn mic_check() -> bool {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let Ok(cap) = waxseal_audio::Capture::start(waxseal_audio::CaptureOptions { mic_device: None, mic: true, system: false }, tx) else {
        return false;
    };
    let mut heard = Vec::new();
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(1200) {
        if let Ok(p) = rx.recv_timeout(Duration::from_millis(100)) {
            heard.extend(p.samples);
        }
    }
    cap.stop();
    // A denied mic on macOS delivers exact zeros.
    heard.iter().any(|s| *s != 0.0)
}
