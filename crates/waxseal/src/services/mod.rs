//! Background work. The UI thread never touches the disk, audio devices, models or the network;
//! it sends a [`Cmd`] to the backend thread, which reports back with [`Event`]s through the app
//! handle.

mod engines;
mod hub;
pub mod keystore;
mod recorder;
pub mod watch;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};

use rune::{AppHandle, Live};
use waxseal_core::engines::{Hardware, ModelKind, ModelSpec};
use waxseal_core::model::{Meeting, Template};
use waxseal_core::notes::Include;
use waxseal_core::prefs::Prefs;
use waxseal_core::store::Library;

use crate::state::{App, Event};

pub use engines::Engines;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Pdf,
    Docx,
}

/// Where Waxseal keeps things.
#[derive(Clone, Debug)]
pub struct Dirs {
    /// The encrypted library (vault).
    pub library: PathBuf,
    /// Preferences.
    pub config: PathBuf,
    /// Downloaded models (large; not backed up by default on macOS).
    pub models: PathBuf,
    pub logs: PathBuf,
}

impl Dirs {
    pub fn resolve() -> Dirs {
        let id = if cfg!(target_os = "linux") { "waxseal" } else { "Waxseal" };
        let d = rune::dirs::AppDirs::new(id).expect("a home folder");
        Dirs { library: d.data().join("Library"), config: d.config().to_owned(), models: d.cache().join("Models"), logs: d.logs().to_owned() }
    }
}

pub struct RecordRequest {
    pub meeting: Meeting,
    pub system: bool,
    pub mic_device: Option<String>,
    pub mic_level: Live<[f32; 2]>,
    pub system_level: Live<[f32; 2]>,
    pub language: String,
    pub vocabulary: Vec<String>,
}

pub enum Cmd {
    Open,
    CreateVault { passcode: Option<String> },
    Unlock(String),
    SetPasscode(String),
    RemovePasscode,
    Lock,
    SaveMeeting(Box<Meeting>),
    DeleteMeeting(String),
    DeleteAudio(String),
    SaveLibrary(Box<Library>),
    SavePrefs(Box<Prefs>),
    StartRecording(Box<RecordRequest>),
    StopRecording,
    Summarize(Box<Meeting>, Box<Template>),
    Import(PathBuf, String),
    Export(Box<Meeting>, ExportFormat, Include, PathBuf, String),
    Download(&'static ModelSpec),
    CancelDownload(ModelKind),
    ChooseModel(&'static ModelSpec),
    Play(String),
    Pause,
    Seek(String, u64),
    TestSystemAudio,
    CheckMic,
    CheckUpdates { manual: bool },
    Shutdown,
}

#[derive(Clone)]
pub struct Backend {
    tx: Sender<Cmd>,
    pub dirs: Arc<Dirs>,
}

impl Backend {
    pub fn start(handle: AppHandle<App>, prefs: Prefs, hw: Hardware, dirs: Dirs) -> Backend {
        let (tx, rx) = mpsc::channel();
        let dirs = Arc::new(dirs);
        let backend = Backend { tx: tx.clone(), dirs: dirs.clone() };
        let h = handle.clone();
        std::thread::Builder::new()
            .name("waxseal-backend".into())
            .spawn(move || hub::Hub::new(h, prefs, hw, dirs, tx).run(rx))
            .expect("backend thread");
        backend
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn save_meeting(&self, m: Meeting) {
        self.send(Cmd::SaveMeeting(Box::new(m)));
    }
    pub fn delete_meeting(&self, id: String) {
        self.send(Cmd::DeleteMeeting(id));
    }
    pub fn delete_audio(&self, id: String) {
        self.send(Cmd::DeleteAudio(id));
    }
    pub fn save_library(&self, lib: Library) {
        self.send(Cmd::SaveLibrary(Box::new(lib)));
    }
    pub fn save_prefs(&self, p: Prefs) {
        self.send(Cmd::SavePrefs(Box::new(p)));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn start_recording(&self, meeting: Meeting, system: bool, mic_device: Option<String>, mic_level: Live<[f32; 2]>, system_level: Live<[f32; 2]>, language: String, vocabulary: Vec<String>) {
        self.send(Cmd::StartRecording(Box::new(RecordRequest { meeting, system, mic_device, mic_level, system_level, language, vocabulary })));
    }
    pub fn stop_recording(&self) {
        self.send(Cmd::StopRecording);
    }
    pub fn summarize(&self, m: Meeting, t: Template) {
        self.send(Cmd::Summarize(Box::new(m), Box::new(t)));
    }
    pub fn import(&self, path: PathBuf, template: String) {
        self.send(Cmd::Import(path, template));
    }
    pub fn export(&self, m: Meeting, f: ExportFormat, include: Include, path: PathBuf, header: String) {
        self.send(Cmd::Export(Box::new(m), f, include, path, header));
    }
}

/// Sends an event to the UI thread.
pub fn emit(handle: &AppHandle<App>, ev: Event) {
    handle.update(move |s, tx| s.apply(ev, tx));
}
