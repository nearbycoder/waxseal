//! Preferences that are not confidential and are needed before the library is unlocked:
//! appearance, models, devices, update checks, the trial clock and the license key. Stored as
//! plain JSON in the app's config folder. Anything sensitive (vocabulary, your name, templates)
//! lives in the encrypted library instead (`store::Library`).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::license::TrialClock;

pub const PREFS_FILE: &str = "preferences.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub version: u32,
    pub onboarded: bool,
    pub appearance: Appearance,
    /// Check the website for a signed update manifest once a day.
    pub check_updates: bool,
    pub last_update_check: Option<i64>,
    /// An update the user chose to skip.
    pub skipped_version: Option<String>,
    /// Offer to record when a meeting app starts a call.
    pub detect_meetings: bool,
    /// Delete each meeting's audio as soon as its transcript is final.
    pub delete_audio_after_transcription: bool,
    /// Capture system audio (the other side of calls) in addition to the microphone.
    pub capture_system_audio: bool,
    /// Preferred input device name; `None` follows the system default.
    pub mic_device: Option<String>,
    /// `auto` or an ISO 639-1 code.
    pub language: String,
    /// Speech-to-text model id (see `engines::STT_MODELS`).
    pub stt_model: Option<String>,
    /// Notes model id (see `engines::LLM_MODELS`).
    pub llm_model: Option<String>,
    /// Use the GPU when available.
    pub use_gpu: bool,
    /// Write notes automatically when a recording stops.
    pub auto_notes: bool,
    /// Passcode vaults lock after this many idle minutes (`None` = only on quit).
    pub lock_after_minutes: Option<u32>,
    /// Register the system-wide start/stop shortcut.
    pub global_shortcut: bool,
    pub trial: Option<TrialClock>,
    /// The activated license key; re-verified on every launch.
    pub license_key: Option<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            version: 1,
            onboarded: false,
            appearance: Appearance::System,
            check_updates: true,
            last_update_check: None,
            skipped_version: None,
            detect_meetings: true,
            delete_audio_after_transcription: false,
            capture_system_audio: true,
            mic_device: None,
            language: "auto".into(),
            stt_model: None,
            llm_model: None,
            use_gpu: true,
            auto_notes: true,
            lock_after_minutes: Some(15),
            global_shortcut: false,
            trial: None,
            license_key: None,
        }
    }
}

impl Prefs {
    pub fn load(dir: &Path) -> Prefs {
        fs::read(dir.join(PREFS_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let path = dir.join(PREFS_FILE);
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
        fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = Prefs::load(dir.path());
        assert_eq!(p, Prefs::default());
        let mut q = p.clone();
        q.onboarded = true;
        q.language = "de".into();
        q.save(dir.path()).unwrap();
        assert_eq!(Prefs::load(dir.path()), q);
    }

    #[test]
    fn unknown_and_missing_fields_are_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(PREFS_FILE), br#"{"onboarded":true,"future_field":42}"#).unwrap();
        let p = Prefs::load(dir.path());
        assert!(p.onboarded);
        assert!(p.check_updates);
    }
}
