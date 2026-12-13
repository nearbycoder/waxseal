//! A recording session: capture → sealed audio file + speech chunks → transcription → the UI.
//!
//! Audio is written (encrypted) second by second as it arrives, independent of transcription,
//! so a slow or crashed speech engine never loses audio. Speech chunks queue for the engine in
//! order; when the user stops, capture ends at once and the remaining chunks finish in the
//! background ("Transcribing…").

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rune::AppHandle;
use waxseal_audio::capture::{Capture, CaptureOptions, Source, SourceState};
use waxseal_audio::sealed::{self, SealedWriter};
use waxseal_audio::vad::{Segmenter, VadConfig};
use waxseal_core::model::{AudioState, Segment};
use waxseal_core::store::Store;
use waxseal_core::transcript;

use super::engines::Engines;
use super::{RecordRequest, emit};
use crate::state::{App, Event, SourceUi};

/// What a recording produced, so the backend can save it itself when the app quits before the
/// window has seen `RecordingFinished`.
pub struct Finished {
    pub meeting_id: String,
    pub duration_ms: u64,
    pub audio: AudioState,
    pub segments: Vec<Segment>,
    pub language: Option<String>,
}

pub struct Session {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Finished>>>,
}

impl Session {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }

    /// The recording's result once its thread is done; `None` if it never started recording.
    pub fn join(mut self) -> Option<Finished> {
        self.thread.take().and_then(|t| t.join().ok()).flatten()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn ui(state: &SourceState) -> SourceUi {
    match state {
        SourceState::Off => SourceUi::Off,
        SourceState::Running { device, .. } => SourceUi::Live(device.clone()),
        SourceState::Failed(e) => SourceUi::Failed(e.clone()),
    }
}

struct Job {
    speaker: &'static str,
    offset_ms: u64,
    samples: Vec<f32>,
}

/// Builds the glossary prefix once per recording session.
fn vocab_prefix(vocabulary: &[String]) -> String {
    let mut out = String::new();
    for v in vocabulary {
        let v = v.trim();
        if v.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push_str("Glossary: ");
        } else {
            out.push_str(", ");
        }
        out.push_str(v);
    }
    if !out.is_empty() {
        out.push('.');
    }
    out
}

/// Builds the prompt that biases the speech engine from a pre-formatted glossary prefix and
/// the speaker's most recent words.
fn prompt_with_prefix(prefix: &str, tail: &str) -> String {
    match (prefix.is_empty(), tail.is_empty()) {
        (true, true) => String::new(),
        (false, true) => prefix.to_owned(),
        (true, false) => tail.to_owned(),
        (false, false) => {
            let mut out = String::with_capacity(prefix.len() + 1 + tail.len());
            out.push_str(prefix);
            out.push(' ');
            out.push_str(tail);
            out
        }
    }
}

#[cfg(test)]
fn prompt(vocabulary: &[String], tail: &str) -> String {
    prompt_with_prefix(&vocab_prefix(vocabulary), tail)
}

pub fn start(req: RecordRequest, store: Arc<Store>, engines: Arc<Engines>, handle: AppHandle<App>) -> Session {
    let stop = Arc::new(AtomicBool::new(false));
    let st = stop.clone();
    let thread = std::thread::Builder::new().name("waxseal-recorder".into()).spawn(move || run(req, store, engines, handle, st)).ok();
    Session { stop, thread }
}

fn run(req: RecordRequest, store: Arc<Store>, engines: Arc<Engines>, handle: AppHandle<App>, stop: Arc<AtomicBool>) -> Option<Finished> {
    let id = req.meeting.id.clone();
    let channels = if req.system { 2 } else { 1 };
    let path = store.audio_path(&id);
    let mut writer = match SealedWriter::create(&path, store.key(), &id, channels) {
        Ok(w) => Some(w),
        Err(e) => {
            emit(&handle, Event::RecordingFailed { meeting_id: id, error: format!("Couldn't create the recording file: {e}") });
            return None;
        }
    };
    let (tx, rx) = mpsc::channel();
    let capture = match Capture::start(CaptureOptions { mic_device: req.mic_device.clone(), mic: true, system: req.system }, tx) {
        Ok(c) => c,
        Err(e) => {
            drop(writer.take());
            let _ = std::fs::remove_file(&path);
            emit(
                &handle,
                Event::RecordingFailed { meeting_id: id, error: format!("{e}. Check that Waxseal may use the microphone in your system's privacy settings.") },
            );
            return None;
        }
    };
    let mic_state = capture.mic.lock().map(|s| s.clone()).unwrap_or(SourceState::Off);
    let sys_state = capture.system.lock().map(|s| s.clone()).unwrap_or(SourceState::Off);
    emit(&handle, Event::RecordingStarted { meeting_id: id.clone(), mic: ui(&mic_state), system: ui(&sys_state) });

    // Transcriber: one chunk at a time, in order.
    let (job_tx, job_rx) = mpsc::channel::<Job>();
    let pending = Arc::new(AtomicUsize::new(0));
    let transcriber = spawn_transcriber(job_rx, id.clone(), engines, handle.clone(), pending.clone(), req.language.clone(), req.vocabulary.clone());

    let mut pipe = Pipeline {
        id: id.clone(),
        handle: handle.clone(),
        started: Instant::now(),
        system: req.system,
        writer,
        segmenters: [None, None],
        first_packet: [None, None],
        job_tx: Some(job_tx),
        pending,
        write_error: None,
    };
    let mut last_meter = Instant::now();
    let mut last_state_ver = capture.state_version.load(Ordering::Acquire);
    let mut last_states = (mic_state, sys_state);
    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(p) => pipe.packet(p),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if last_meter.elapsed() >= Duration::from_millis(40) {
            last_meter = Instant::now();
            req.mic_level.set(crate::state::meter_offset(capture.levels.get(Source::Mic)));
            req.system_level.set(crate::state::meter_offset(capture.levels.get(Source::System)));
            let ver = capture.state_version.load(Ordering::Acquire);
            if ver != last_state_ver {
                last_state_ver = ver;
                let states =
                    (capture.mic.lock().map(|s| s.clone()).unwrap_or(SourceState::Off), capture.system.lock().map(|s| s.clone()).unwrap_or(SourceState::Off));
                if states != last_states {
                    emit(&handle, Event::SourcesChanged { mic: ui(&states.0), system: ui(&states.1) });
                    last_states = states;
                }
            }
        }
    }

    // Stop capture, keep what's buffered, seal the file, then let transcription catch up.
    capture.stop();
    while let Ok(p) = rx.try_recv() {
        pipe.packet(p);
    }
    pipe.flush();
    req.mic_level.set(crate::state::meter_offset(0.0));
    req.system_level.set(crate::state::meter_offset(0.0));
    let duration_ms = match pipe.writer.take().map(SealedWriter::finish) {
        Some(Ok(ms)) => ms,
        Some(Err(e)) => {
            pipe.write_error.get_or_insert(e.to_string());
            pipe.started.elapsed().as_millis() as u64
        }
        None => pipe.started.elapsed().as_millis() as u64,
    };
    pipe.job_tx = None;
    let (segments, language) = transcriber.join().unwrap_or_default();
    let audio =
        if pipe.write_error.is_none() && path.is_file() { AudioState::Stored { sample_rate: sealed::RATE, channels, duration_ms } } else { AudioState::None };
    if let Some(e) = pipe.write_error.take() {
        emit(&handle, Event::Toast { text: format!("Part of the audio couldn't be saved: {e}"), error: true });
    }
    emit(&handle, Event::RecordingFinished { meeting_id: id.clone(), duration_ms, audio: audio.clone() });
    Some(Finished { meeting_id: id, duration_ms, audio, segments, language })
}

#[inline]
fn source_slot(s: Source) -> usize {
    match s {
        Source::Mic => 0,
        Source::System => 1,
    }
}

#[inline]
fn speaker_slot(speaker: &str) -> usize {
    match speaker {
        "me" => 0,
        "them" => 1,
        _ => 2,
    }
}

/// Routes captured audio to the sealed file and the speech segmenters.
struct Pipeline {
    id: String,
    handle: AppHandle<App>,
    started: Instant,
    system: bool,
    writer: Option<SealedWriter>,
    segmenters: [Option<Segmenter>; 2],
    /// When each source's first packet arrived, relative to the start (they start at slightly
    /// different times), so chunk times from both sources line up.
    first_packet: [Option<u64>; 2],
    job_tx: Option<mpsc::Sender<Job>>,
    pending: Arc<AtomicUsize>,
    write_error: Option<String>,
}

impl Pipeline {
    fn speaker(&self, s: Source) -> &'static str {
        match s {
            Source::Mic if self.system => "me",
            Source::Mic => "room",
            Source::System => "them",
        }
    }

    fn packet(&mut self, p: waxseal_audio::Packet) {
        let slot = source_slot(p.source);
        let started = self.started;
        let first = *self.first_packet[slot].get_or_insert_with(|| started.elapsed().as_millis() as u64);
        if let Some(w) = self.writer.as_mut()
            && let Err(e) = w.push(p.source, &p.samples)
        {
            self.write_error = Some(e.to_string());
        }
        let chunks = self.segmenters[slot].get_or_insert_with(|| Segmenter::new(VadConfig::default())).push(&p.samples);
        for chunk in chunks {
            self.send(p.source, chunk, first);
        }
    }

    fn send(&mut self, source: Source, chunk: waxseal_audio::vad::Chunk, first: u64) {
        let Some(tx) = &self.job_tx else { return };
        self.pending.fetch_add(1, Ordering::Relaxed);
        let _ = tx.send(Job { speaker: self.speaker(source), offset_ms: first + chunk.start_ms, samples: chunk.samples });
        emit(&self.handle, Event::QueueDepth { meeting_id: self.id.clone(), pending: self.pending.load(Ordering::Relaxed) });
    }

    fn flush(&mut self) {
        for source in [Source::Mic, Source::System] {
            let slot = source_slot(source);
            let chunk = self.segmenters[slot].as_mut().and_then(Segmenter::flush);
            if let Some(chunk) = chunk {
                let first = self.first_packet[slot].unwrap_or(0);
                self.send(source, chunk, first);
            }
        }
    }
}

fn spawn_transcriber(
    rx: Receiver<Job>,
    id: String,
    engines: Arc<Engines>,
    handle: AppHandle<App>,
    pending: Arc<AtomicUsize>,
    language: String,
    vocabulary: Vec<String>,
) -> JoinHandle<(Vec<Segment>, Option<String>)> {
    std::thread::Builder::new()
        .name("waxseal-transcriber".into())
        .spawn(move || {
            let mut tails = [String::new(), String::new(), String::new()];
            let prefix = vocab_prefix(&vocabulary);
            let mut pcm: Vec<i16> = Vec::with_capacity(16_000 * 10);
            let mut lang = language;
            let mut reported_error = false;
            let mut all: Vec<Segment> = Vec::new();
            for job in rx {
                pcm.clear();
                pcm.extend(job.samples.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
                let slot = speaker_slot(job.speaker);
                let prompt = prompt_with_prefix(&prefix, &tails[slot]);
                match engines.transcribe(&pcm, job.offset_ms, &lang, &prompt) {
                    Ok((detected, segs)) => {
                        // Lock the language after the first confident detection.
                        let language = (lang == "auto" && !segs.is_empty()).then(|| detected.clone());
                        if let Some(l) = &language {
                            lang = l.clone();
                        }
                        let mut out = Vec::with_capacity(segs.len());
                        for s in segs {
                            if let Some(text) = transcript::clean_text(&s.text, s.no_speech) {
                                out.push(Segment { id: 0, speaker: job.speaker.into(), start_ms: s.start_ms, end_ms: s.end_ms, text, edited: false });
                            }
                        }
                        if !out.is_empty() {
                            let entry = &mut tails[slot];
                            for seg in &out {
                                if !entry.is_empty() {
                                    entry.push(' ');
                                }
                                entry.push_str(&seg.text);
                            }
                            if entry.len() > 400 {
                                let mut cut = entry.len() - 300;
                                while !entry.is_char_boundary(cut) {
                                    cut += 1;
                                }
                                entry.drain(..cut);
                            }
                            all.extend(out.iter().cloned());
                            emit(&handle, Event::Segments { meeting_id: id.clone(), segments: out, language });
                        }
                    }
                    Err(e) => {
                        if !reported_error {
                            reported_error = true;
                            emit(&handle, Event::Toast { text: format!("Transcription paused: {e}. The audio is still being recorded."), error: true });
                        }
                    }
                }
                let left = pending.fetch_sub(1, Ordering::Relaxed).saturating_sub(1);
                emit(&handle, Event::QueueDepth { meeting_id: id.clone(), pending: left });
            }
            (all, (lang != "auto").then_some(lang))
        })
        .expect("transcriber thread")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_combine_vocabulary_and_context() {
        assert_eq!(prompt(&[], ""), "");
        assert_eq!(prompt(&["Okonkwo".into(), " ".into(), "HIPAA".into()], ""), "Glossary: Okonkwo, HIPAA.");
        assert_eq!(prompt(&["Okonkwo".into()], "as I said"), "Glossary: Okonkwo. as I said");
    }
}
