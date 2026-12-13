//! The library on disk. Every file is encrypted with the vault's data key:
//!
//! ```text
//! <vault dir>/
//!   vault.json            protection mode + wrapped key (see `vault`)
//!   library.wxs           templates and private settings (vocabulary, your name)
//!   meetings/<id>.wxs     one meeting: transcript, notes, speakers, bookmarks
//!   audio/<id>.wxa        its audio as a sealed stream (see `crypto`)
//! ```
//!
//! Writes go to a temporary file first and are renamed into place, so a crash leaves either the
//! old or the new version.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{self, CryptoError, DataKey, OpenedStream, RecordKind};
use crate::model::{Meeting, Template};
use crate::vault::{Vault, VaultError};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{0}")]
    Vault(#[from] VaultError),
    #[error("{0}")]
    Crypto(#[from] CryptoError),
    #[error("could not read or write the library: {0}")]
    Io(#[from] std::io::Error),
    #[error("a library file is damaged: {0}")]
    Json(#[from] serde_json::Error),
    #[error("no such meeting")]
    NotFound,
}

/// Private settings kept inside the encrypted library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub version: u32,
    /// Templates the user created or edited (built-ins live in code; an edited built-in is
    /// saved here under its own id and wins).
    pub templates: Vec<Template>,
    pub default_template: String,
    /// Names, jargon and spellings to bias transcription toward.
    pub vocabulary: Vec<String>,
    /// What to call the microphone speaker in transcripts ("Me" by default).
    pub my_name: String,
}

impl Default for Library {
    fn default() -> Self {
        Self { version: 1, templates: Vec::new(), default_template: "general".into(), vocabulary: Vec::new(), my_name: "Me".into() }
    }
}

pub struct Store {
    dir: PathBuf,
    key: DataKey,
}

#[derive(Debug)]
pub struct LoadFailure {
    pub file: PathBuf,
    pub error: String,
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, path)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl Store {
    pub fn new(vault: &Vault) -> Result<Self, StoreError> {
        let store = Self { dir: vault.dir().to_owned(), key: vault.key()?.clone() };
        fs::create_dir_all(store.dir.join("meetings"))?;
        fs::create_dir_all(store.dir.join("audio"))?;
        Ok(store)
    }

    /// A store over `dir` with an explicit key (tests, tools).
    pub fn with_key(dir: &Path, key: DataKey) -> Result<Self, StoreError> {
        fs::create_dir_all(dir.join("meetings"))?;
        fs::create_dir_all(dir.join("audio"))?;
        Ok(Self { dir: dir.to_owned(), key })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn key(&self) -> &DataKey {
        &self.key
    }

    fn meeting_path(&self, id: &str) -> PathBuf {
        self.dir.join("meetings").join(format!("{id}.wxs"))
    }

    pub fn audio_path(&self, id: &str) -> PathBuf {
        self.dir.join("audio").join(format!("{id}.wxa"))
    }

    pub fn save_meeting(&self, m: &Meeting) -> Result<(), StoreError> {
        if !valid_id(&m.id) {
            return Err(StoreError::NotFound);
        }
        let mut json = Zeroizing::new(Vec::with_capacity(4096));
        serde_json::to_writer(&mut *json, m)?;
        let sealed = crypto::seal_record(&self.key, RecordKind::Meeting, &m.id, &json)?;
        write_atomic(&self.meeting_path(&m.id), &sealed)?;
        Ok(())
    }

    fn load_meeting_at(&self, id: &str, path: &Path) -> Result<Meeting, StoreError> {
        let bytes = fs::read(path).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { StoreError::NotFound } else { e.into() })?;
        let json = Zeroizing::new(crypto::open_record(&self.key, RecordKind::Meeting, id, &bytes)?);
        Ok(serde_json::from_slice(&json)?)
    }

    pub fn load_meeting(&self, id: &str) -> Result<Meeting, StoreError> {
        if !valid_id(id) {
            return Err(StoreError::NotFound);
        }
        self.load_meeting_at(id, &self.meeting_path(id))
    }

    /// Every meeting, newest first, plus the files that failed to open.
    /// Parallelizes decryption and JSON decoding across cores for larger libraries.
    pub fn load_all(&self) -> (Vec<Meeting>, Vec<LoadFailure>) {
        let mut failures = Vec::new();
        let Ok(entries) = fs::read_dir(self.dir.join("meetings")) else {
            return (Vec::new(), failures);
        };
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("wxs") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !valid_id(id) {
                failures.push(LoadFailure { file: path, error: StoreError::NotFound.to_string() });
                continue;
            }
            files.push((id.to_owned(), path));
        }
        let mut meetings = Vec::with_capacity(files.len());
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        if files.len() < 16 || workers <= 1 {
            for (id, path) in files {
                match self.load_meeting_at(&id, &path) {
                    Ok(m) => meetings.push(m),
                    Err(e) => failures.push(LoadFailure { file: path, error: e.to_string() }),
                }
            }
        } else {
            let chunk_size = files.len().div_ceil(workers);
            let parts: Vec<(Vec<Meeting>, Vec<LoadFailure>)> = std::thread::scope(|scope| {
                let mut handles = Vec::new();
                for chunk in files.chunks(chunk_size) {
                    handles.push(scope.spawn(move || {
                        let mut ok = Vec::with_capacity(chunk.len());
                        let mut err = Vec::new();
                        for (id, path) in chunk {
                            match self.load_meeting_at(id, path) {
                                Ok(m) => ok.push(m),
                                Err(e) => err.push(LoadFailure { file: path.clone(), error: e.to_string() }),
                            }
                        }
                        (ok, err)
                    }));
                }
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            for (ok, err) in parts {
                meetings.extend(ok);
                failures.extend(err);
            }
        }
        meetings.sort_by_key(|m| std::cmp::Reverse(m.created_at));
        (meetings, failures)
    }

    pub fn delete_meeting(&self, id: &str) -> Result<(), StoreError> {
        if !valid_id(id) {
            return Err(StoreError::NotFound);
        }
        let _ = fs::remove_file(self.audio_path(id));
        match fs::remove_file(self.meeting_path(id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn delete_audio(&self, id: &str) -> Result<(), StoreError> {
        if !valid_id(id) {
            return Err(StoreError::NotFound);
        }
        match fs::remove_file(self.audio_path(id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn read_audio(&self, id: &str) -> Result<OpenedStream, StoreError> {
        if !valid_id(id) {
            return Err(StoreError::NotFound);
        }
        let bytes = fs::read(self.audio_path(id))?;
        Ok(crypto::open_stream(&self.key, id, &bytes)?)
    }

    pub fn audio_bytes_on_disk(&self, id: &str) -> u64 {
        if !valid_id(id) {
            return 0;
        }
        fs::metadata(self.audio_path(id)).map(|m| m.len()).unwrap_or(0)
    }

    pub fn load_library(&self) -> Result<Library, StoreError> {
        let path = self.dir.join("library.wxs");
        match fs::read(&path) {
            Ok(bytes) => {
                let json = Zeroizing::new(crypto::open_record(&self.key, RecordKind::Library, "library", &bytes)?);
                Ok(serde_json::from_slice(&json)?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Library::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save_library(&self, lib: &Library) -> Result<(), StoreError> {
        let mut json = Zeroizing::new(Vec::with_capacity(2048));
        serde_json::to_writer(&mut *json, lib)?;
        let sealed = crypto::seal_record(&self.key, RecordKind::Library, "library", &json)?;
        write_atomic(&self.dir.join("library.wxs"), &sealed)?;
        Ok(())
    }

    /// Total bytes the library occupies (meetings + audio), for Settings.
    pub fn disk_usage(&self) -> u64 {
        let mut total = 0;
        for sub in ["meetings", "audio"] {
            if let Ok(entries) = fs::read_dir(self.dir.join(sub)) {
                total += entries.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>();
            }
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MeetingSource, Segment};
    use crate::vault::MemoryKeyStore;
    use chrono::Utc;

    #[test]
    fn meetings_round_trip_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path(), &MemoryKeyStore::default()).unwrap();
        let store = Store::new(&vault).unwrap();
        let mut m = Meeting::new("Privileged call", MeetingSource::Recorded { app: None, mic: true, system: true }, "legal_memo", Utc::now());
        m.segments.push(Segment {
            id: 0,
            speaker: "them".into(),
            start_ms: 0,
            end_ms: 900,
            text: "The settlement offer is confidential.".into(),
            edited: false,
        });
        store.save_meeting(&m).unwrap();

        // The plaintext never touches the disk.
        let raw = fs::read(dir.path().join("meetings").join(format!("{}.wxs", m.id))).unwrap();
        assert!(!raw.windows(10).any(|w| w == b"settlement"));
        assert!(!raw.windows(10).any(|w| w == b"Privileged"));

        let (all, failures) = store.load_all();
        assert!(failures.is_empty());
        assert_eq!(all, vec![m.clone()]);

        store.delete_meeting(&m.id).unwrap();
        assert!(store.load_all().0.is_empty());
        assert!(matches!(store.load_meeting(&m.id), Err(StoreError::NotFound)));
    }

    #[test]
    fn library_defaults_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path(), &MemoryKeyStore::default()).unwrap();
        let store = Store::new(&vault).unwrap();
        let mut lib = store.load_library().unwrap();
        assert_eq!(lib.my_name, "Me");
        lib.vocabulary.push("Okonkwo".into());
        store.save_library(&lib).unwrap();
        assert_eq!(store.load_library().unwrap().vocabulary, vec!["Okonkwo".to_string()]);
    }

    #[test]
    fn rejects_path_traversal_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::with_key(dir.path(), DataKey::generate().unwrap()).unwrap();
        assert!(matches!(store.load_meeting("../vault"), Err(StoreError::NotFound)));
        assert!(matches!(store.delete_meeting("a/b"), Err(StoreError::NotFound)));
        assert!(matches!(store.delete_audio("../vault"), Err(StoreError::NotFound)));
        assert!(matches!(store.read_audio("../vault"), Err(StoreError::NotFound)));
        assert_eq!(store.audio_bytes_on_disk("../vault"), 0);
    }

    #[test]
    fn parallel_load_all_preserves_newest_first_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::with_key(dir.path(), DataKey::generate().unwrap()).unwrap();
        let base = Utc::now();
        for i in 0..24i64 {
            let m = Meeting::new(
                format!("Call {i}"),
                MeetingSource::Recorded { app: None, mic: true, system: false },
                "general",
                base + chrono::Duration::minutes(i),
            );
            store.save_meeting(&m).unwrap();
        }
        let (all, failures) = store.load_all();
        assert!(failures.is_empty());
        assert_eq!(all.len(), 24);
        assert_eq!(all[0].title, "Call 23");
        assert_eq!(all[23].title, "Call 0");
    }
}
