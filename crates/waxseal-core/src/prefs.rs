//! Preferences that are not confidential and are needed before the library is unlocked:
//! appearance, models, devices and update checks. Stored as plain JSON in the app's config
//! folder. Anything sensitive (vocabulary, your name, templates) lives in the encrypted library
//! instead (`store::Library`).

use std::fs;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const PREFS_FILE: &str = "preferences.json";

/// Leftover files from earlier beta versions that stored trial or license data.
const LEGACY_FILES: &[&str] = &["license.key", "license.json", "license.txt", "trial.json"];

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
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let res = (|| -> std::io::Result<()> {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(e) = res {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        fs::rename(&tmp, &path)
    }

    /// Loads preferences and strips any legacy beta trial/license fields and files in a single
    /// read/parse pass (used at startup).
    pub fn load_and_cleanup(dir: &Path) -> Prefs {
        let path = dir.join(PREFS_FILE);
        let prefs = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(val) => {
                    let has_legacy = val.as_object().is_some_and(|o| o.contains_key("trial") || o.contains_key("license_key"));
                    let prefs = serde_json::from_value::<Prefs>(val).unwrap_or_default();
                    if has_legacy {
                        let _ = prefs.save(dir);
                    }
                    prefs
                }
                Err(_) => Prefs::default(),
            },
            Err(_) => Prefs::default(),
        };
        for name in LEGACY_FILES {
            let p = dir.join(name);
            if p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
        prefs
    }

    /// Quietly strips legacy trial and license fields from an existing `preferences.json` and
    /// removes any leftover legacy license or trial files in `dir`. Returns `true` if anything
    /// was cleaned up.
    pub fn cleanup_legacy(dir: &Path) -> bool {
        let mut cleaned = false;
        let path = dir.join(PREFS_FILE);
        if let Ok(bytes) = fs::read(&path)
            && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
            && val.as_object().is_some_and(|o| o.contains_key("trial") || o.contains_key("license_key"))
        {
            let prefs = serde_json::from_value::<Prefs>(val).unwrap_or_default();
            if prefs.save(dir).is_ok() {
                cleaned = true;
            }
        }
        for name in LEGACY_FILES {
            let p = dir.join(name);
            if p.is_file() && fs::remove_file(&p).is_ok() {
                cleaned = true;
            }
        }
        cleaned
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

    #[test]
    fn legacy_beta_trial_and_license_data_is_cleaned_up_on_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        // Day 15+ of an expired beta.1 trial plus a leftover license key and license file.
        let legacy = serde_json::json!({
            "version": 1,
            "onboarded": true,
            "appearance": "dark",
            "language": "fr",
            "trial": { "started_at": 1_700_000_000i64, "last_seen_at": 1_701_300_000i64 },
            "license_key": "WAX1-leftover-beta-key"
        });
        fs::write(dir.path().join(PREFS_FILE), serde_json::to_vec_pretty(&legacy).unwrap()).unwrap();
        fs::write(dir.path().join("license.key"), b"WAX1-leftover-beta-key").unwrap();

        assert!(Prefs::cleanup_legacy(dir.path()));
        assert!(!dir.path().join("license.key").exists());

        let raw: serde_json::Value = serde_json::from_slice(&fs::read(dir.path().join(PREFS_FILE)).unwrap()).unwrap();
        assert!(raw.get("trial").is_none());
        assert!(raw.get("license_key").is_none());

        let loaded = Prefs::load(dir.path());
        assert!(loaded.onboarded);
        assert_eq!(loaded.appearance, Appearance::Dark);
        assert_eq!(loaded.language, "fr");
        // Second run is a no-op.
        assert!(!Prefs::cleanup_legacy(dir.path()));

        // Combined single-pass load_and_cleanup also strips legacy fields and files.
        fs::write(dir.path().join(PREFS_FILE), serde_json::to_vec_pretty(&legacy).unwrap()).unwrap();
        fs::write(dir.path().join("trial.json"), b"{}").unwrap();
        let single = Prefs::load_and_cleanup(dir.path());
        assert!(single.onboarded);
        assert_eq!(single.appearance, Appearance::Dark);
        assert_eq!(single.language, "fr");
        assert!(!dir.path().join("trial.json").exists());
        let raw2: serde_json::Value = serde_json::from_slice(&fs::read(dir.path().join(PREFS_FILE)).unwrap()).unwrap();
        assert!(raw2.get("trial").is_none());
        assert!(raw2.get("license_key").is_none());
    }
}
