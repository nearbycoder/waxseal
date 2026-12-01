//! Waxseal's audio: live capture of the microphone and system audio, voice-activity
//! segmentation for near-live transcription, sealed (encrypted) recording files, playback from
//! memory, and importing existing recordings.

pub mod capture;
pub mod import;
pub mod playback;
pub mod resample;
pub mod sealed;
pub mod vad;

pub use capture::{Capture, CaptureOptions, Levels, Packet, Source, SourceState};
