//! Recording audio straight into an encrypted file, and reading it back into memory.
//!
//! Calls are stored as 16 kHz 16-bit stereo — left is the microphone ("Me"), right is system
//! audio ("Them") — or mono for in-room recordings. Each second is sealed and flushed as it
//! arrives (see `waxseal_core::crypto` STREAM), so plaintext audio never touches the disk and a
//! crash loses at most a second.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use waxseal_core::crypto::{self, DataKey, StreamInfo, StreamSealer};
use zeroize::Zeroizing;

use crate::capture::Source;

pub const RATE: u32 = 16_000;

pub struct SealedWriter {
    file: File,
    sealer: StreamSealer,
    channels: u8,
    me: VecDeque<f32>,
    them: VecDeque<f32>,
    /// Reused per-second plaintext PCM scratch buffer, zeroized on drop.
    pcm_buf: Zeroizing<Vec<u8>>,
    /// Reused per-second sealed ciphertext output buffer.
    ct_buf: Vec<u8>,
    frames: u64,
}

const INV_I16: f32 = 1.0 / 32768.0;

#[inline]
fn to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

impl SealedWriter {
    /// `channels` is 2 for calls (me/them) and 1 for room recordings.
    pub fn create(path: &Path, key: &DataKey, context: &str, channels: u8) -> io::Result<Self> {
        let sealer = StreamSealer::new(key, StreamInfo { sample_rate: RATE, channels }, context).map_err(io::Error::other)?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(sealer.header())?;
        file.flush()?;
        let cap = RATE as usize * 2;
        let second_bytes = RATE as usize * 2 * channels.max(1) as usize;
        Ok(Self {
            file,
            sealer,
            channels,
            me: VecDeque::with_capacity(cap),
            them: if channels > 1 { VecDeque::with_capacity(cap) } else { VecDeque::new() },
            pcm_buf: Zeroizing::new(Vec::with_capacity(second_bytes)),
            ct_buf: Vec::with_capacity(second_bytes + 4 + crypto::TAG_LEN),
            frames: 0,
        })
    }

    pub fn duration_ms(&self) -> u64 {
        self.frames * 1000 / RATE as u64
    }

    pub fn push(&mut self, source: Source, samples: &[f32]) -> io::Result<()> {
        match source {
            Source::Mic => self.me.extend(samples.iter().copied()),
            Source::System => self.them.extend(samples.iter().copied()),
        }
        self.drain(false)
    }

    fn drain(&mut self, flush_all: bool) -> io::Result<()> {
        let second = RATE as usize;
        loop {
            let avail = if self.channels == 1 {
                self.me.len()
            } else {
                // Write when both sides have a second, or one side is 2 s ahead (the other
                // source stalled or doesn't exist): pad the quiet side with silence.
                let (a, b) = (self.me.len(), self.them.len());
                if a.min(b) >= second {
                    second
                } else if a.max(b) >= 3 * second || (flush_all && a.max(b) > 0) {
                    a.max(b).min(second)
                } else {
                    0
                }
            };
            if avail == 0 || (avail < second && !flush_all) {
                return Ok(());
            }
            let n = avail.min(second);
            self.pcm_buf.clear();
            if self.channels == 1 {
                let take = n.min(self.me.len());
                for s in self.me.drain(..take) {
                    self.pcm_buf.extend_from_slice(&to_i16(s).to_le_bytes());
                }
                if take < n {
                    self.pcm_buf.resize(n * 2, 0);
                }
            } else {
                let take_l = n.min(self.me.len());
                let take_r = n.min(self.them.len());
                let both = take_l.min(take_r);
                for (l, r) in self.me.drain(..both).zip(self.them.drain(..both)) {
                    let lb = to_i16(l).to_le_bytes();
                    let rb = to_i16(r).to_le_bytes();
                    self.pcm_buf.extend_from_slice(&[lb[0], lb[1], rb[0], rb[1]]);
                }
                if take_l > both {
                    for l in self.me.drain(..(take_l - both)) {
                        let lb = to_i16(l).to_le_bytes();
                        self.pcm_buf.extend_from_slice(&[lb[0], lb[1], 0, 0]);
                    }
                } else if take_r > both {
                    for r in self.them.drain(..(take_r - both)) {
                        let rb = to_i16(r).to_le_bytes();
                        self.pcm_buf.extend_from_slice(&[0, 0, rb[0], rb[1]]);
                    }
                }
                let wrote = take_l.max(take_r);
                if wrote < n {
                    self.pcm_buf.resize(n * 4, 0);
                }
            }
            self.sealer.push_into(&self.pcm_buf, &mut self.ct_buf).map_err(io::Error::other)?;
            self.file.write_all(&self.ct_buf)?;
            self.file.flush()?;
            self.frames += n as u64;
        }
    }

    /// Writes what's buffered and the final chunk. Returns the duration in ms.
    pub fn finish(mut self) -> io::Result<u64> {
        self.drain(true)?;
        let fin = self.sealer.finish(&[]).map_err(io::Error::other)?;
        self.file.write_all(&fin)?;
        self.file.sync_all()?;
        Ok(self.frames * 1000 / RATE as u64)
    }
}

/// Decrypted audio in memory: interleaved 16-bit samples.
#[derive(Clone, Debug)]
pub struct Decoded {
    pub sample_rate: u32,
    pub channels: u8,
    pub samples: Vec<i16>,
    pub complete: bool,
}

impl Decoded {
    pub fn duration_ms(&self) -> u64 {
        let denom = self.sample_rate as u64 * self.channels.max(1) as u64;
        (self.samples.len() as u64 * 1000).checked_div(denom).unwrap_or(0)
    }

    /// One channel (0 = me/room, 1 = them) as f32, for re-transcription.
    pub fn channel_f32(&self, ch: usize) -> Vec<f32> {
        let n = self.channels.max(1) as usize;
        let idx = ch.min(n - 1);
        let mut out = Vec::with_capacity(self.samples.len() / n);
        if n == 1 {
            out.extend(self.samples.iter().map(|&s| s as f32 * INV_I16));
        } else {
            out.extend(self.samples.chunks_exact(n).map(|frame| frame[idx] as f32 * INV_I16));
        }
        out
    }
}

pub fn read(path: &Path, key: &DataKey, context: &str) -> io::Result<Decoded> {
    let opened = {
        let bytes = std::fs::read(path)?;
        crypto::open_stream(key, context, &bytes).map_err(io::Error::other)?
    };
    let data = Zeroizing::new(opened.data);
    let samples = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    Ok(Decoded { sample_rate: opened.info.sample_rate, channels: opened.info.channels, samples, complete: opened.complete })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_aligned_stereo_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wxa");
        let key = DataKey::generate().unwrap();
        let mut w = SealedWriter::create(&path, &key, "m_1", 2).unwrap();
        // Mic arrives in small packets, system audio in big ones.
        for _ in 0..250 {
            w.push(Source::Mic, &[0.5; 160]).unwrap();
        }
        w.push(Source::System, &vec![-0.25; 40_000]).unwrap();
        let ms = w.finish().unwrap();
        assert_eq!(ms, 2500);
        let d = read(&path, &key, "m_1").unwrap();
        assert!(d.complete);
        assert_eq!(d.channels, 2);
        assert_eq!(d.duration_ms(), 2500);
        assert_eq!(d.samples[0], to_i16(0.5));
        assert_eq!(d.samples[1], to_i16(-0.25));
        let me = d.channel_f32(0);
        assert_eq!(me.len(), 40_000);
        // The plaintext isn't in the file.
        let raw = std::fs::read(&path).unwrap();
        let needle = to_i16(0.5).to_le_bytes();
        assert!(raw.windows(8).filter(|w| w == &[needle[0], needle[1], 0xE0, 0xDF, needle[0], needle[1], 0xE0, 0xDF]).count() == 0);
    }

    #[test]
    fn pads_a_silent_side() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.wxa");
        let key = DataKey::generate().unwrap();
        let mut w = SealedWriter::create(&path, &key, "m_2", 2).unwrap();
        // System audio never arrives (e.g. permission denied): mic is still written.
        w.push(Source::Mic, &vec![0.1; 16_000 * 5]).unwrap();
        assert!(w.duration_ms() >= 2000, "wrote while the other side was missing");
        let ms = w.finish().unwrap();
        assert_eq!(ms, 5000);
        let d = read(&path, &key, "m_2").unwrap();
        assert_eq!(d.channel_f32(1).iter().filter(|s| **s != 0.0).count(), 0);
    }

    #[test]
    fn crash_keeps_written_seconds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.wxa");
        let key = DataKey::generate().unwrap();
        let mut w = SealedWriter::create(&path, &key, "m_3", 1).unwrap();
        w.push(Source::Mic, &vec![0.2; 16_000 * 3 + 500]).unwrap();
        drop(w); // no finish(): the app died
        let d = read(&path, &key, "m_3").unwrap();
        assert!(!d.complete);
        assert_eq!(d.duration_ms(), 3000);
    }
}
