//! Importing an existing recording (WAV, MP3, M4A/AAC/ALAC, FLAC, Ogg Vorbis) as 16 kHz mono.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::resample::ToSpeech;

pub const EXTENSIONS: &[&str] = &["wav", "mp3", "m4a", "aac", "mp4", "flac", "ogg", "oga", "caf", "aif", "aiff"];

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("couldn't open the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("this audio format isn't supported ({0})")]
    Unsupported(String),
    #[error("the file has no audio track")]
    NoTrack,
    #[error("the file is damaged: {0}")]
    Decode(String),
}

/// Decodes `path` to 16 kHz mono. `progress` gets the fraction done when the length is known.
pub fn decode_to_speech(path: &Path, progress: &mut dyn FnMut(f32)) -> Result<Vec<f32>, ImportError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| ImportError::Unsupported(e.to_string()))?;
    let track = format.default_track(TrackType::Audio).ok_or(ImportError::NoTrack)?;
    let track_id = track.id;
    let total_frames = track.num_frames;
    let audio_params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(ImportError::NoTrack)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
        .map_err(|e| ImportError::Unsupported(e.to_string()))?;
    let mut out = Vec::new();
    let mut buf: Vec<f32> = Vec::new();
    let mut conv: Option<ToSpeech> = None;
    let mut frames_done = 0u64;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(ImportError::Decode(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(_)) => continue, // skip a corrupt packet
            Err(e) => return Err(ImportError::Decode(e.to_string())),
        };
        let spec = decoded.spec().clone();
        let frames = decoded.frames();
        buf.clear();
        decoded.copy_to_vec_interleaved(&mut buf);
        let c = conv.get_or_insert_with(|| ToSpeech::new(spec.rate(), spec.channels().count() as u16));
        c.process(&buf, &mut out);
        frames_done += frames as u64;
        if let Some(total) = total_frames.filter(|t| *t > 0) {
            progress((frames_done as f32 / total as f32).min(1.0));
        }
    }
    progress(1.0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_resamples_wav() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..44_100 * 2 {
            let v = ((i as f32 * 440.0 * 2.0 * std::f32::consts::PI / 44_100.0).sin() * 8000.0) as i16;
            w.write_sample(v).unwrap();
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let mut last = 0.0;
        let pcm = decode_to_speech(&path, &mut |p| last = p).unwrap();
        assert!((pcm.len() as i64 - 32_000).abs() < 200, "{}", pcm.len());
        assert_eq!(last, 1.0);
        let rms = (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32).sqrt();
        assert!((rms - 0.1727).abs() < 0.02, "{rms}");
    }

    #[test]
    fn rejects_non_audio() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.mp3");
        std::fs::write(&path, b"this is not audio at all").unwrap();
        assert!(decode_to_speech(&path, &mut |_| {}).is_err());
    }
}
