//! The app's state: what the window shows, and the events background work sends back.
//!
//! Everything that takes time (disk, audio, models, network) runs on background threads in
//! `services`; they report through [`Event`]s applied on the UI thread by [`App::apply`].
//! Headless scenes and tests build state directly and drive the same `apply`.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use rune::{AppHandle, Live, TextEdit, Tx};
use waxseal_core::engines::{Hardware, ModelKind};
use waxseal_core::model::{AudioState, Meeting, Notes, Segment, Template};
use waxseal_core::prefs::Prefs;
use waxseal_core::search::{Hit, Index};
use waxseal_core::store::Library;
use waxseal_core::update::Manifest;
use waxseal_core::vault::Protection;

use crate::services::Backend;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingStep {
    Welcome,
    Privacy,
    Permissions,
    Models,
    Consent,
    Finish,
}

impl OnboardingStep {
    pub const ALL: [OnboardingStep; 6] = [Self::Welcome, Self::Privacy, Self::Permissions, Self::Models, Self::Consent, Self::Finish];
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
    pub fn next(self) -> Self {
        Self::ALL.get(self.index() + 1).copied().unwrap_or(self)
    }
    pub fn prev(self) -> Self {
        Self::ALL.get(self.index().saturating_sub(1)).copied().unwrap_or(self)
    }
}

/// Where the app is in its lifecycle.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// Opening the library.
    Loading,
    Onboarding(OnboardingStep),
    /// A passcode vault waiting for its passcode.
    Locked,
    Ready,
    /// The library couldn't be opened.
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Notes,
    Transcript,
    Details,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Library,
    Templates,
    Settings,
    ConsentGuide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordMode {
    /// Microphone and system audio.
    Call,
    /// Microphone only, for a meeting in the room.
    Room,
}

/// The consent reminder shown before every recording.
#[derive(Clone, Debug)]
pub struct ConsentPrompt {
    pub title: TextEdit,
    pub template_id: String,
    pub mode: RecordMode,
    pub confirmed: bool,
    /// The meeting app that triggered the offer, if any.
    pub app: Option<String>,
    pub template_open: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SourceUi {
    Off,
    Starting,
    Live(String),
    Failed(String),
}

/// Width of the level meters, in points.
pub const METER_W: f32 = 220.0;

/// The live offset that shows `level` (0..1) on a meter.
pub fn meter_offset(level: f32) -> [f32; 2] {
    [(level.clamp(0.0, 1.0) - 1.0) * METER_W, 0.0]
}

/// A recording in progress.
#[derive(Clone)]
pub struct Recording {
    pub meeting_id: String,
    pub started: DateTime<Utc>,
    pub elapsed_ms: u64,
    pub mic: SourceUi,
    pub system: SourceUi,
    pub mic_level: Live<[f32; 2]>,
    pub system_level: Live<[f32; 2]>,
    /// Speech chunks waiting for transcription.
    pub pending_chunks: usize,
    pub stopping: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModelState {
    Missing,
    Downloading { done: u64, total: u64 },
    Ready,
    Failed(String),
}

/// Background work on a meeting, for progress display.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Transcribing { done: usize, total: usize },
    Summarizing { stage: String, fraction: f32 },
    Importing { fraction: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    DeleteMeeting(String),
    DeleteAudio(String),
    RemovePasscode,
    /// ⌘Q or the Dock's Quit while recording.
    QuitWhileRecording,
}

#[derive(Clone, Debug)]
pub struct PasscodeForm {
    pub first: TextEdit,
    pub second: TextEdit,
    pub error: Option<String>,
    pub busy: bool,
}

impl PasscodeForm {
    pub fn new() -> Self {
        Self { first: TextEdit::new("").secure(), second: TextEdit::new("").secure(), error: None, busy: false }
    }
}

#[derive(Clone, Debug)]
pub struct TemplateEditor {
    pub template: Template,
    pub name: TextEdit,
    pub audience: TextEdit,
    pub description: TextEdit,
    pub style: TextEdit,
    /// `(section_id, title, instruction)` so reordering or removing sections preserves IDs.
    pub sections: Vec<(String, TextEdit, TextEdit)>,
    pub dirty: bool,
}

impl TemplateEditor {
    pub fn new(t: &Template) -> Self {
        Self {
            template: t.clone(),
            name: TextEdit::new(&t.name),
            audience: TextEdit::new(&t.audience),
            description: TextEdit::new(&t.description),
            style: TextEdit::new(&t.style),
            sections: t.sections.iter().map(|s| (s.id.clone(), TextEdit::new(&s.title), TextEdit::new(&s.instruction))).collect(),
            dirty: false,
        }
    }

    /// The template as edited.
    pub fn build(&self) -> Template {
        let mut t = self.template.clone();
        t.name = self.name.text.trim().to_owned();
        t.audience = self.audience.text.trim().to_owned();
        t.description = self.description.text.trim().to_owned();
        t.style = self.style.text.trim().to_owned();
        t.sections = self
            .sections
            .iter()
            .filter(|(_, title, _)| !title.text.trim().is_empty())
            .map(|(id, title, instr)| waxseal_core::model::TemplateSection {
                id: id.clone(),
                title: title.text.trim().to_owned(),
                instruction: instr.text.trim().to_owned(),
            })
            .collect();
        t.normalize();
        t
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub until: f64,
}

/// What background work reports.
#[allow(clippy::large_enum_variant)]
pub enum Event {
    /// The library opened (or was created) and unlocked.
    LibraryOpened {
        meetings: Vec<Meeting>,
        library: Library,
        protection: Protection,
        failures: usize,
    },
    /// A passcode is needed.
    NeedsPasscode,
    /// No library yet: onboarding creates one.
    FirstRun,
    UnlockFailed(String),
    LibraryFailed(String),
    ProtectionChanged(Protection),
    /// Setting or removing the passcode failed; the library stays as it was.
    PasscodeFailed(String),
    RecordingStarted {
        meeting_id: String,
        mic: SourceUi,
        system: SourceUi,
    },
    SourcesChanged {
        mic: SourceUi,
        system: SourceUi,
    },
    Segments {
        meeting_id: String,
        segments: Vec<Segment>,
        language: Option<String>,
    },
    QueueDepth {
        meeting_id: String,
        pending: usize,
    },
    /// Capture stopped and every chunk is transcribed.
    RecordingFinished {
        meeting_id: String,
        duration_ms: u64,
        audio: AudioState,
    },
    RecordingFailed {
        meeting_id: String,
        error: String,
    },
    JobProgress {
        meeting_id: String,
        job: Job,
    },
    JobFinished {
        meeting_id: String,
    },
    NotesReady {
        meeting_id: String,
        notes: Notes,
    },
    NotesFailed {
        meeting_id: String,
        error: String,
    },
    Imported {
        meeting: Meeting,
    },
    Model {
        kind: ModelKind,
        state: ModelState,
    },
    EngineBackend {
        kind: ModelKind,
        backend: String,
    },
    MeetingDetected(String),
    UpdateAvailable(Manifest),
    AudioDeleted(String),
    Toast {
        text: String,
        error: bool,
    },
    Playback {
        meeting_id: String,
        playing: bool,
        position_ms: u64,
        duration_ms: u64,
    },
    SystemAudioTest(Result<f32, String>),
    MicPermission(bool),
    Devices(Vec<String>),
    LibraryStats {
        bytes: u64,
    },
}

pub struct App {
    pub handle: Option<AppHandle<App>>,
    pub backend: Option<Backend>,
    pub hw: Hardware,
    pub prefs: Prefs,
    pub phase: Phase,
    pub protection: Option<Protection>,
    pub now: DateTime<Utc>,
    pub clock: f64,

    pub meetings: Vec<Meeting>,
    pub library: Library,
    pub index: Arc<std::sync::RwLock<Index>>,
    pub selected: Option<String>,
    pub screen: Screen,
    pub tab: Tab,
    pub search: TextEdit,
    pub hits: Vec<Hit>,
    pub search_results: rune::Latest<Vec<Hit>>,

    pub recording: Option<Recording>,
    pub consent: Option<ConsentPrompt>,
    pub jobs: HashMap<String, Job>,
    pub stt_model: ModelState,
    pub llm_model: ModelState,
    pub backends: HashMap<&'static str, String>,

    pub toast: Option<Toast>,
    pub confirm: Option<Confirm>,
    pub update: Option<Manifest>,
    pub notes_edit: Option<TextEdit>,
    pub title_edit: Option<TextEdit>,
    pub speaker_edit: Option<(String, TextEdit)>,
    pub template_edit: Option<TemplateEditor>,
    pub passcode: TextEdit,
    pub unlock_error: Option<String>,
    pub passcode_form: Option<PasscodeForm>,
    pub onboarding_passcode: bool,
    pub vocabulary: TextEdit,
    pub my_name: TextEdit,
    pub detected: Option<String>,
    pub playback: Option<(String, bool, u64, u64)>,
    pub system_test: Option<Result<f32, String>>,
    pub mic_permission: Option<bool>,
    pub library_bytes: u64,
    pub export_menu: bool,
    pub regenerate_open: bool,
    pub idle_since: f64,
    pub sidebar_pane: rune_kit::shell::PaneState,
    /// Microphones to choose from in Settings.
    pub devices: Vec<String>,
    /// Headless scenes keep a fixed clock so snapshots don't change.
    pub frozen_now: bool,
    pub watch: crate::services::watch::Watch,
    pub tray_recording: bool,
}

impl App {
    /// Borrows all templates (user overrides + built-ins) without cloning on UI frames.
    pub fn template_refs(&self) -> Vec<&Template> {
        waxseal_core::templates::all_refs(&self.library.templates)
    }

    /// Borrows the template with `id` (user override first, then cached built-ins), avoiding
    /// cloning all templates on every UI frame.
    pub fn template_ref(&self, id: &str) -> &Template {
        let builtins = waxseal_core::templates::builtins();
        waxseal_core::templates::find(&self.library.templates, builtins, id).unwrap_or(&builtins[0])
    }

    pub fn template(&self, id: &str) -> Template {
        self.template_ref(id).clone()
    }

    pub fn meeting(&self, id: &str) -> Option<&Meeting> {
        self.meetings.iter().find(|m| m.id == id)
    }

    pub fn meeting_mut(&mut self, id: &str) -> Option<&mut Meeting> {
        self.meetings.iter_mut().find(|m| m.id == id)
    }

    pub fn selected_meeting(&self) -> Option<&Meeting> {
        self.selected.as_deref().and_then(|id| self.meeting(id))
    }

    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn dark(&self, system_dark: bool) -> bool {
        match self.prefs.appearance {
            waxseal_core::prefs::Appearance::System => system_dark,
            waxseal_core::prefs::Appearance::Light => false,
            waxseal_core::prefs::Appearance::Dark => true,
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast { text: text.into(), error, until: self.clock + if error { 6.0 } else { 3.5 } });
    }

    /// Saves a meeting in the background and re-indexes it for search.
    pub fn persist(&mut self, id: &str) {
        let Some(m) = self.meeting(id) else {
            return;
        };
        if let Ok(mut idx) = self.index.write() {
            idx.upsert(m);
        }
        if let Some(b) = &self.backend {
            b.save_meeting(m.clone());
        }
    }

    pub fn save_prefs(&self) {
        if let Some(b) = &self.backend {
            b.save_prefs(self.prefs.clone());
        }
    }

    pub fn save_library(&self) {
        if let Some(b) = &self.backend {
            b.save_library(self.library.clone());
        }
    }

    pub fn apply(&mut self, ev: Event, tx: &mut Tx) {
        crate::actions::apply(self, ev, tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_editor_preserves_section_ids_when_reordered_or_removed() {
        let base = waxseal_core::templates::builtins().iter().find(|t| t.id == "soap").unwrap();
        let mut ed = TemplateEditor::new(base);
        // Move "objective" above "subjective" and remove "assessment".
        ed.sections.swap(0, 1);
        ed.sections.remove(2);
        let built = ed.build();
        let ids: Vec<&str> = built.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["objective", "subjective", "plan"]);
    }
}
