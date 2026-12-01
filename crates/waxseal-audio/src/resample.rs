//! Downmixing and streaming sample-rate conversion to 16 kHz.
//!
//! A windowed-sinc (Blackman) interpolator with a cutoff just below the output Nyquist
//! frequency: plenty for speech recognition, cheap (a few million multiply-adds per second),
//! and it works for any input rate, integer ratio or not.

use std::f64::consts::PI;

/// Averages interleaved `channels` into mono.
pub fn downmix(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    if channels <= 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let inv = 1.0 / channels as f32;
    for frame in interleaved.chunks_exact(channels) {
        out.push(frame.iter().sum::<f32>() * inv);
    }
}

pub struct Resampler {
    ratio: f64,
    /// Half-width of the filter in input samples.
    half: usize,
    cutoff: f64,
    /// Input samples not yet fully consumed, starting at absolute index `base`.
    buf: Vec<f32>,
    base: u64,
    /// Position of the next output sample, in input samples (absolute).
    pos: f64,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let ratio = in_rate as f64 / out_rate as f64;
        // Cutoff relative to the input rate's Nyquist: below the output Nyquist when
        // downsampling, with a little guard band.
        let cutoff = if ratio > 1.0 { 0.92 / ratio } else { 0.92 };
        let half = ((16.0 * ratio.max(1.0)).ceil() as usize).max(8);
        Self { ratio, half, cutoff, buf: Vec::new(), base: 0, pos: 0.0 }
    }

    pub fn is_passthrough(&self) -> bool {
        (self.ratio - 1.0).abs() < 1e-9
    }

    fn kernel(&self, x: f64) -> f64 {
        // sinc(cutoff * x) * cutoff, Blackman window over [-half, half].
        let w = self.half as f64;
        if x.abs() >= w {
            return 0.0;
        }
        let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * self.cutoff * x).sin() / (PI * self.cutoff * x) };
        let n = (x + w) / (2.0 * w);
        let window = 0.42 - 0.5 * (2.0 * PI * n).cos() + 0.08 * (4.0 * PI * n).cos();
        self.cutoff * sinc * window
    }

    /// Feeds mono input and appends every output sample that can now be computed.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let end = self.base + self.buf.len() as u64;
        loop {
            let center = self.pos.floor() as i64;
            // Need input up to center + half.
            if (center + self.half as i64) as u64 >= end {
                break;
            }
            let lo = center - self.half as i64 + 1;
            let hi = center + self.half as i64;
            let mut acc = 0.0f64;
            for k in lo..=hi {
                if k < self.base as i64 {
                    continue; // before the stream started: silence
                }
                let s = self.buf[(k as u64 - self.base) as usize] as f64;
                acc += s * self.kernel(self.pos - k as f64);
            }
            out.push(acc as f32);
            self.pos += self.ratio;
        }
        // Drop input no longer needed.
        let keep_from = (self.pos.floor() as i64 - self.half as i64).max(self.base as i64) as u64;
        let drop = (keep_from - self.base) as usize;
        if drop > 0 {
            self.buf.drain(..drop.min(self.buf.len()));
            self.base += drop as u64;
        }
    }
}

/// Converts any-format interleaved input to 16 kHz mono, keeping state between calls.
pub struct ToSpeech {
    channels: usize,
    resampler: Resampler,
    mono: Vec<f32>,
}

impl ToSpeech {
    pub fn new(in_rate: u32, channels: u16) -> Self {
        Self { channels: channels.max(1) as usize, resampler: Resampler::new(in_rate, 16_000), mono: Vec::new() }
    }

    pub fn process(&mut self, interleaved: &[f32], out: &mut Vec<f32>) {
        self.mono.clear();
        downmix(interleaved, self.channels, &mut self.mono);
        let mono = std::mem::take(&mut self.mono);
        self.resampler.process(&mono, out);
        self.mono = mono;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize).map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin() * 0.5).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn keeps_speech_band_and_removes_aliases() {
        for in_rate in [48_000u32, 44_100, 32_000, 22_050, 8_000] {
            // A 1 kHz tone survives at the right length and level.
            let input = tone(in_rate, 1000.0, 1.0);
            let mut r = Resampler::new(in_rate, 16_000);
            let mut out = Vec::new();
            for chunk in input.chunks(733) {
                r.process(chunk, &mut out);
            }
            let expected = 16_000.0;
            assert!((out.len() as f32 - expected).abs() < 80.0, "{in_rate}: {} samples", out.len());
            let steady = &out[400..out.len() - 400];
            assert!((rms(steady) - 0.3535).abs() < 0.03, "{in_rate}: rms {}", rms(steady));
        }
        // A 12 kHz tone at 48 kHz is above the 8 kHz output Nyquist: it must be filtered out.
        let input = tone(48_000, 12_000.0, 0.5);
        let mut r = Resampler::new(48_000, 16_000);
        let mut out = Vec::new();
        r.process(&input, &mut out);
        assert!(rms(&out[200..]) < 0.02, "alias leaked: {}", rms(&out[200..]));
    }

    #[test]
    fn downmixes_and_passes_through() {
        let mut out = Vec::new();
        downmix(&[1.0, 0.0, 0.5, 0.5], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
        let mut t = ToSpeech::new(16_000, 1);
        let mut o = Vec::new();
        t.process(&[0.1, 0.2, 0.3], &mut o);
        assert_eq!(o, vec![0.1, 0.2, 0.3]);
    }
}
