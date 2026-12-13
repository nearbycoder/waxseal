//! Cutting a live 16 kHz stream into speech chunks for transcription.
//!
//! Energy-based voice activity detection with an adaptive noise floor: a chunk starts when
//! 60 ms of frames rise 10 dB above the floor (with 300 ms of pre-roll so first syllables
//! aren't clipped) and ends after 700 ms of quiet. Chunks longer than 25 s are cut at the
//! quietest moment of their last 4 s, so transcription stays near-live during monologues.

pub const RATE: u32 = 16_000;
const FRAME: usize = 320; // 20 ms

#[derive(Clone, Copy, Debug)]
pub struct VadConfig {
    pub start_frames: usize,
    pub end_silence_ms: u32,
    pub pre_roll_ms: u32,
    pub min_speech_ms: u32,
    pub max_chunk_ms: u32,
    /// dB above the noise floor that counts as speech.
    pub margin_db: f32,
    /// Absolute floor below which nothing is speech.
    pub min_db: f32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self { start_frames: 3, end_silence_ms: 700, pre_roll_ms: 300, min_speech_ms: 300, max_chunk_ms: 25_000, margin_db: 10.0, min_db: -52.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    /// Start of the chunk in the stream, ms.
    pub start_ms: u64,
    pub samples: Vec<f32>,
}

impl Chunk {
    pub fn duration_ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / RATE as u64
    }
}

pub fn db(frame: &[f32]) -> f32 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (chunks, rem) = frame.as_chunks::<4>();
    for &c in chunks {
        s0 += c[0] * c[0];
        s1 += c[1] * c[1];
        s2 += c[2] * c[2];
        s3 += c[3] * c[3];
    }
    let mut tail = 0.0f32;
    for &s in rem {
        tail += s * s;
    }
    let ms = ((s0 + s1) + (s2 + s3) + tail) / frame.len().max(1) as f32;
    10.0 * (ms + 1e-12).log10()
}

/// Maps dBFS to a 0..1 meter value over −60..0 dB.
pub fn meter(db: f32) -> f32 {
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

pub struct Segmenter {
    cfg: VadConfig,
    end_frames: usize,
    max_frames: usize,
    cut_window: usize,
    min_frames: usize,
    keep_frames: usize,
    floor: f32,
    partial: Vec<f32>,
    /// Samples processed so far (absolute position of the next frame).
    pos: u64,
    /// Recent audio for pre-roll (exact multiple of `FRAME` samples).
    history: std::collections::VecDeque<f32>,
    /// Per-frame dB values matching `history`, so speech onset avoids recomputing `db`.
    history_energies: std::collections::VecDeque<f32>,
    loud_run: usize,
    active: Option<Active>,
}

struct Active {
    start: u64,
    samples: Vec<f32>,
    /// Per-frame energies, for cutting long chunks at a quiet point.
    energies: Vec<f32>,
    quiet_run: usize,
    speech_frames: usize,
}

fn ms_to_frames(ms: u32) -> usize {
    (ms as usize * RATE as usize / 1000).div_ceil(FRAME)
}

impl Segmenter {
    pub fn new(cfg: VadConfig) -> Self {
        let keep_frames = ms_to_frames(cfg.pre_roll_ms) + cfg.start_frames;
        Self {
            cfg,
            end_frames: ms_to_frames(cfg.end_silence_ms),
            max_frames: ms_to_frames(cfg.max_chunk_ms),
            cut_window: ms_to_frames(4_000),
            min_frames: ms_to_frames(cfg.min_speech_ms),
            keep_frames,
            floor: -60.0,
            partial: Vec::with_capacity(FRAME),
            pos: 0,
            history: std::collections::VecDeque::with_capacity((keep_frames + 1) * FRAME),
            history_energies: std::collections::VecDeque::with_capacity(keep_frames + 1),
            loud_run: 0,
            active: None,
        }
    }

    pub fn noise_floor_db(&self) -> f32 {
        self.floor
    }

    pub fn in_speech(&self) -> bool {
        self.active.is_some()
    }

    pub fn push(&mut self, mut samples: &[f32]) -> Vec<Chunk> {
        let mut out = Vec::new();
        if !self.partial.is_empty() {
            let need = FRAME - self.partial.len();
            if samples.len() < need {
                self.partial.extend_from_slice(samples);
                return out;
            }
            let mut frame = [0.0f32; FRAME];
            let have = self.partial.len();
            frame[..have].copy_from_slice(&self.partial);
            frame[have..].copy_from_slice(&samples[..need]);
            self.partial.clear();
            self.frame(&frame, &mut out);
            samples = &samples[need..];
        }
        let (frames, remainder) = samples.as_chunks::<FRAME>();
        for frame in frames {
            self.frame(frame, &mut out);
        }
        self.partial.extend_from_slice(remainder);
        out
    }

    /// Ends the stream, returning the chunk in progress (if it has enough speech).
    pub fn flush(&mut self) -> Option<Chunk> {
        let a = self.active.take()?;
        self.finish(a)
    }

    fn finish(&self, a: Active) -> Option<Chunk> {
        (a.speech_frames >= self.min_frames).then(|| Chunk { start_ms: a.start * 1000 / RATE as u64, samples: a.samples })
    }

    fn frame(&mut self, frame: &[f32], out: &mut Vec<Chunk>) {
        let e = db(frame);
        let threshold = (self.floor + self.cfg.margin_db).max(self.cfg.min_db);
        let loud = e > threshold;
        let frame_start = self.pos;
        self.pos += FRAME as u64;

        match &mut self.active {
            None => {
                // Track the noise floor only outside speech: fall fast, rise slowly.
                if e < self.floor {
                    self.floor = self.floor * 0.7 + e * 0.3;
                } else if e < self.floor + self.cfg.margin_db {
                    self.floor = self.floor * 0.995 + e * 0.005;
                } else {
                    self.floor += 0.002;
                }
                self.loud_run = if loud { self.loud_run + 1 } else { 0 };
                self.history.extend(frame.iter().copied());
                self.history_energies.push_back(e);
                let excess_frames = self.history_energies.len().saturating_sub(self.keep_frames);
                if excess_frames > 0 {
                    self.history_energies.drain(..excess_frames);
                    let excess_samples = excess_frames * FRAME;
                    let drop = excess_samples.min(self.history.len());
                    self.history.drain(..drop);
                }
                if self.loud_run >= self.cfg.start_frames {
                    let mut samples = Vec::with_capacity(self.history.len() + FRAME * 64);
                    let (a, b) = self.history.as_slices();
                    samples.extend_from_slice(a);
                    samples.extend_from_slice(b);
                    self.history.clear();
                    let mut energies = Vec::with_capacity(self.history_energies.len() + 64);
                    let (ea, eb) = self.history_energies.as_slices();
                    energies.extend_from_slice(ea);
                    energies.extend_from_slice(eb);
                    self.history_energies.clear();
                    let start = (frame_start + FRAME as u64).saturating_sub(samples.len() as u64);
                    let frames = energies.len();
                    self.active = Some(Active { start, samples, energies, quiet_run: 0, speech_frames: frames.min(self.cfg.start_frames) });
                    self.loud_run = 0;
                }
            }
            Some(a) => {
                a.samples.extend_from_slice(frame);
                a.energies.push(e);
                if loud {
                    a.quiet_run = 0;
                    a.speech_frames += 1;
                } else {
                    a.quiet_run += 1;
                }
                if a.quiet_run >= self.end_frames {
                    // Keep 200 ms of the trailing quiet.
                    let mut done = self.active.take().expect("active");
                    let trim = (done.quiet_run.saturating_sub(10)) * FRAME;
                    let len = done.samples.len().saturating_sub(trim);
                    done.samples.truncate(len);
                    if let Some(c) = self.finish(done) {
                        out.push(c);
                    }
                    self.history.clear();
                    self.history_energies.clear();
                } else if a.energies.len() >= self.max_frames {
                    // Cut at the quietest frame in the last 4 s.
                    let window = self.cut_window.min(a.energies.len() - 1);
                    let from = a.energies.len() - window;
                    let (cut, _) = a.energies[from..].iter().enumerate().fold((0, f32::MAX), |best, (i, &v)| if v < best.1 { (i, v) } else { best });
                    let cut_frame = from + cut;
                    let cut_sample = cut_frame * FRAME;
                    let rest_samples = a.samples.split_off(cut_sample.min(a.samples.len()));
                    let rest_energies = a.energies.split_off(cut_frame.min(a.energies.len()));
                    let head =
                        Active { start: a.start, samples: std::mem::take(&mut a.samples), energies: Vec::new(), quiet_run: 0, speech_frames: a.speech_frames };
                    a.start += cut_sample as u64;
                    a.samples = rest_samples;
                    a.energies = rest_energies;
                    a.speech_frames = a.energies.iter().filter(|&&v| v > threshold).count();
                    if let Some(c) = self.finish(head) {
                        out.push(c);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(n: usize, amp: f32, seed: &mut u32) -> Vec<f32> {
        (0..n)
            .map(|_| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 2.0 * amp
            })
            .collect()
    }

    fn voice(n: usize, amp: f32) -> Vec<f32> {
        (0..n).map(|i| ((i as f32 * 0.07).sin() + 0.5 * (i as f32 * 0.19).sin()) * amp).collect()
    }

    fn secs(s: f32) -> usize {
        (s * RATE as f32) as usize
    }

    #[test]
    fn finds_utterances_between_pauses() {
        let mut seed = 1;
        let mut stream = noise(secs(2.0), 0.002, &mut seed);
        stream.extend(voice(secs(1.5), 0.3));
        stream.extend(noise(secs(1.2), 0.002, &mut seed));
        stream.extend(voice(secs(2.0), 0.2));
        stream.extend(noise(secs(1.5), 0.002, &mut seed));
        let mut seg = Segmenter::new(VadConfig::default());
        let mut chunks = Vec::new();
        for c in stream.chunks(1000) {
            chunks.extend(seg.push(c));
        }
        chunks.extend(seg.flush());
        assert_eq!(chunks.len(), 2, "{:?}", chunks.iter().map(|c| (c.start_ms, c.duration_ms())).collect::<Vec<_>>());
        // First utterance starts at 2.0 s; pre-roll may begin a little earlier.
        assert!((1600..=2100).contains(&chunks[0].start_ms), "{}", chunks[0].start_ms);
        assert!((1400..=2400).contains(&chunks[0].duration_ms()), "{}", chunks[0].duration_ms());
        assert!((4300..=4800).contains(&chunks[1].start_ms), "{}", chunks[1].start_ms);
    }

    #[test]
    fn ignores_clicks_and_silence() {
        let mut seed = 7;
        let mut stream = noise(secs(3.0), 0.002, &mut seed);
        stream.extend(voice(secs(0.08), 0.5)); // a click
        stream.extend(noise(secs(2.0), 0.002, &mut seed));
        let mut seg = Segmenter::new(VadConfig::default());
        let mut chunks = seg.push(&stream);
        chunks.extend(seg.flush());
        assert!(chunks.is_empty(), "{chunks:?}");
    }

    #[test]
    fn splits_monologues() {
        let mut seg = Segmenter::new(VadConfig::default());
        let mut stream = voice(secs(40.0), 0.3);
        // A slightly quieter moment around 23 s to cut at.
        for s in &mut stream[secs(23.0)..secs(23.1)] {
            *s *= 0.05;
        }
        let mut chunks = seg.push(&stream);
        chunks.extend(seg.flush());
        assert!(chunks.len() >= 2);
        assert!(chunks.iter().all(|c| c.duration_ms() <= 25_100), "{:?}", chunks.iter().map(Chunk::duration_ms).collect::<Vec<_>>());
        let total: u64 = chunks.iter().map(Chunk::duration_ms).sum();
        assert!(total >= 39_000, "no audio lost: {total}");
        assert!((chunks[1].start_ms as i64 - chunks[0].duration_ms() as i64).abs() <= 40);
    }

    #[test]
    fn meter_maps_db() {
        assert_eq!(meter(-80.0), 0.0);
        assert_eq!(meter(0.0), 1.0);
        assert!((meter(-30.0) - 0.5).abs() < 1e-6);
    }
}
