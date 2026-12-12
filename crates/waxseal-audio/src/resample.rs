//! Downmixing and streaming sample-rate conversion to 16 kHz.
//!
//! A precomputed polyphase windowed-sinc (Blackman) FIR interpolator with a cutoff just below
//! the output Nyquist frequency: exact zero-trig FIR for integer ratios (48 kHz → 16 kHz,
//! 32 kHz → 16 kHz) and 256-phase linearly interpolated LUT for fractional ratios (44.1 kHz →
//! 16 kHz, etc.).

use std::f64::consts::PI;

const LUT_PHASES: usize = 256;

/// Averages interleaved `channels` into mono.
pub fn downmix(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    match channels {
        0 | 1 => out.extend_from_slice(interleaved),
        2 => {
            out.reserve(interleaved.len() / 2);
            for &[l, r] in interleaved.as_chunks::<2>().0 {
                out.push((l + r) * 0.5);
            }
        }
        ch => {
            out.reserve(interleaved.len() / ch);
            let inv = 1.0 / ch as f32;
            for frame in interleaved.chunks_exact(ch) {
                out.push(frame.iter().sum::<f32>() * inv);
            }
        }
    }
}

fn kernel(x: f64, half: usize, cutoff: f64) -> f64 {
    // sinc(cutoff * x) * cutoff, Blackman window over [-half, half].
    let w = half as f64;
    if x.abs() >= w {
        return 0.0;
    }
    let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * cutoff * x).sin() / (PI * cutoff * x) };
    let n = (x + w) / (2.0 * w);
    let window = 0.42 - 0.5 * (2.0 * PI * n).cos() + 0.08 * (4.0 * PI * n).cos();
    cutoff * sinc * window
}

pub struct Resampler {
    ratio: f64,
    /// Half-width of the filter in input samples (`taps = 2 * half`).
    half: usize,
    taps: usize,
    /// True when `ratio` is an exact integer (e.g. 48 kHz → 16 kHz = 3): phase is always 0.
    integer_ratio: bool,
    /// Polyphase FIR coefficients: 1 phase of `taps` floats when `integer_ratio`, else
    /// `(LUT_PHASES + 1) * taps` floats for linear phase interpolation.
    table: Vec<f32>,
    /// Input samples not yet fully consumed, starting at absolute index `base`.
    buf: Vec<f32>,
    base: u64,
    /// Position of the next output sample, in input samples (absolute).
    pos: f64,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        if in_rate == 0 || out_rate == 0 || in_rate == out_rate {
            return Self { ratio: 1.0, half: 0, taps: 0, integer_ratio: true, table: Vec::new(), buf: Vec::new(), base: 0, pos: 0.0 };
        }
        let ratio = in_rate as f64 / out_rate as f64;
        // Cutoff relative to the input rate's Nyquist: below the output Nyquist when
        // downsampling, with a little guard band.
        let cutoff = if ratio > 1.0 { 0.92 / ratio } else { 0.92 };
        let half = ((16.0 * ratio.max(1.0)).ceil() as usize).max(8);
        let taps = 2 * half;
        let integer_ratio = (ratio - ratio.round()).abs() < 1e-9;
        let phases = if integer_ratio { 1 } else { LUT_PHASES + 1 };
        let mut table = Vec::with_capacity(phases * taps);
        for p in 0..phases {
            let frac = if integer_ratio { 0.0 } else { p as f64 / LUT_PHASES as f64 };
            for t in 0..taps {
                let x = frac + (half as i64 - 1 - t as i64) as f64;
                table.push(kernel(x, half, cutoff) as f32);
            }
        }
        Self { ratio, half, taps, integer_ratio, table, buf: Vec::new(), base: 0, pos: 0.0 }
    }

    pub fn is_passthrough(&self) -> bool {
        (self.ratio - 1.0).abs() < 1e-9
    }

    /// Feeds mono input and appends every output sample that can now be computed.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let end = self.base + self.buf.len() as u64;
        let est_out = ((input.len() as f64) / self.ratio).ceil() as usize + 2;
        out.reserve(est_out);
        let half = self.half;
        let taps = self.taps;
        let half_i64 = half as i64;
        loop {
            let center = self.pos.floor() as i64;
            // Need input up to center + half.
            if (center + half_i64) as u64 >= end {
                break;
            }
            let lo = center - half_i64 + 1;
            let acc = if self.integer_ratio {
                let coeffs = &self.table[..taps];
                if lo >= self.base as i64 {
                    let start = (lo as u64 - self.base) as usize;
                    let slice = &self.buf[start..start + taps];
                    slice.iter().zip(coeffs).map(|(&s, &w)| s * w).sum::<f32>()
                } else {
                    let skip = (self.base as i64 - lo) as usize;
                    let slice = &self.buf[..taps - skip];
                    slice.iter().zip(&coeffs[skip..]).map(|(&s, &w)| s * w).sum::<f32>()
                }
            } else {
                let frac = self.pos - center as f64;
                let scaled = frac * LUT_PHASES as f64;
                let p0 = (scaled as usize).min(LUT_PHASES - 1);
                let alpha = (scaled - p0 as f64) as f32;
                let c0 = &self.table[p0 * taps..(p0 + 1) * taps];
                let c1 = &self.table[(p0 + 1) * taps..(p0 + 2) * taps];
                if lo >= self.base as i64 {
                    let start = (lo as u64 - self.base) as usize;
                    let slice = &self.buf[start..start + taps];
                    let (mut a0, mut a1) = (0.0f32, 0.0f32);
                    for i in 0..taps {
                        let s = slice[i];
                        a0 += s * c0[i];
                        a1 += s * c1[i];
                    }
                    a0 + (a1 - a0) * alpha
                } else {
                    let skip = (self.base as i64 - lo) as usize;
                    let slice = &self.buf[..taps - skip];
                    let (mut a0, mut a1) = (0.0f32, 0.0f32);
                    for (i, &s) in slice.iter().enumerate() {
                        a0 += s * c0[skip + i];
                        a1 += s * c1[skip + i];
                    }
                    a0 + (a1 - a0) * alpha
                }
            };
            out.push(acc);
            self.pos += self.ratio;
        }
        // Drop input no longer needed.
        let keep_from = (self.pos.floor() as i64 - half_i64).max(self.base as i64) as u64;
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
        if self.channels == 1 {
            self.resampler.process(interleaved, out);
            return;
        }
        self.mono.clear();
        downmix(interleaved, self.channels, &mut self.mono);
        self.resampler.process(&self.mono, out);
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
