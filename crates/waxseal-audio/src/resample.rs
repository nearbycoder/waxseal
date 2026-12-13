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

/// 4-way unrolled FIR dot product to break FP accumulation chains and encourage SIMD FMA.
#[inline]
fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (ac, ar) = a.as_chunks::<4>();
    let (bc, br) = b.as_chunks::<4>();
    for (&x, &y) in ac.iter().zip(bc) {
        s0 += x[0] * y[0];
        s1 += x[1] * y[1];
        s2 += x[2] * y[2];
        s3 += x[3] * y[3];
    }
    let mut tail = 0.0f32;
    for (&x, &y) in ar.iter().zip(br) {
        tail += x * y;
    }
    (s0 + s1) + (s2 + s3) + tail
}

/// 4-way unrolled dual-phase FIR dot product for fractional polyphase interpolation.
#[inline]
fn dot_dual_f32(a: &[f32], c0: &[f32], c1: &[f32]) -> (f32, f32) {
    let (mut a0, mut a1, mut a2, mut a3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut b0, mut b1, mut b2, mut b3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (ac, ar) = a.as_chunks::<4>();
    let (c0c, c0r) = c0.as_chunks::<4>();
    let (c1c, c1r) = c1.as_chunks::<4>();
    for ((&x, &w0), &w1) in ac.iter().zip(c0c).zip(c1c) {
        a0 += x[0] * w0[0];
        b0 += x[0] * w1[0];
        a1 += x[1] * w0[1];
        b1 += x[1] * w1[1];
        a2 += x[2] * w0[2];
        b2 += x[2] * w1[2];
        a3 += x[3] * w0[3];
        b3 += x[3] * w1[3];
    }
    let (mut t0, mut t1) = (0.0f32, 0.0f32);
    for ((&x, &w0), &w1) in ar.iter().zip(c0r).zip(c1r) {
        t0 += x * w0;
        t1 += x * w1;
    }
    ((a0 + a1) + (a2 + a3) + t0, (b0 + b1) + (b2 + b3) + t1)
}

pub struct Resampler {
    ratio: f64,
    /// Exact integer stride when `ratio` is a positive integer (e.g. 48 kHz → 16 kHz = 3),
    /// eliminating long-term floating-point drift over multi-hour recordings.
    int_step: Option<u64>,
    /// Half-width of the filter in input samples (`taps = 2 * half`).
    half: usize,
    taps: usize,
    /// Polyphase FIR coefficients: 1 phase of `taps` floats when `int_step.is_some()`, else
    /// `(LUT_PHASES + 1) * taps` floats for linear phase interpolation.
    table: Vec<f32>,
    /// Input samples not yet fully consumed, starting at absolute index `base`.
    buf: Vec<f32>,
    base: u64,
    /// Position of the next output sample, in input samples (absolute).
    pos: f64,
    /// Exact integer position when `int_step.is_some()`.
    int_pos: u64,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        if in_rate == 0 || out_rate == 0 || in_rate == out_rate {
            return Self { ratio: 1.0, int_step: Some(1), half: 0, taps: 0, table: Vec::new(), buf: Vec::new(), base: 0, pos: 0.0, int_pos: 0 };
        }
        let ratio = in_rate as f64 / out_rate as f64;
        // Cutoff relative to the input rate's Nyquist: below the output Nyquist when
        // downsampling, with a little guard band.
        let cutoff = if ratio > 1.0 { 0.92 / ratio } else { 0.92 };
        let half = ((16.0 * ratio.max(1.0)).ceil() as usize).max(8);
        let taps = 2 * half;
        let int_step = in_rate.is_multiple_of(out_rate).then(|| (in_rate / out_rate) as u64);
        let phases = if int_step.is_some() { 1 } else { LUT_PHASES + 1 };
        let mut table = Vec::with_capacity(phases * taps);
        for p in 0..phases {
            let frac = if int_step.is_some() { 0.0 } else { p as f64 / LUT_PHASES as f64 };
            for t in 0..taps {
                let x = frac + (half as i64 - 1 - t as i64) as f64;
                table.push(kernel(x, half, cutoff) as f32);
            }
        }
        Self { ratio, int_step, half, taps, table, buf: Vec::with_capacity(taps * 4), base: 0, pos: 0.0, int_pos: 0 }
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
        if let Some(step) = self.int_step {
            let coeffs = &self.table[..taps];
            loop {
                let center = self.int_pos as i64;
                if (center + half_i64) as u64 >= end {
                    break;
                }
                let lo = center - half_i64 + 1;
                let acc = if lo >= self.base as i64 {
                    let start = (lo as u64 - self.base) as usize;
                    dot_f32(&self.buf[start..start + taps], coeffs)
                } else {
                    let skip = (self.base as i64 - lo) as usize;
                    dot_f32(&self.buf[..taps - skip], &coeffs[skip..])
                };
                out.push(acc);
                self.int_pos += step;
            }
            let keep_from = (self.int_pos as i64 - half_i64).max(self.base as i64) as u64;
            let drop = (keep_from - self.base) as usize;
            if drop > 0 {
                self.buf.drain(..drop.min(self.buf.len()));
                self.base += drop as u64;
            }
            return;
        }
        loop {
            let center = self.pos.floor() as i64;
            // Need input up to center + half.
            if (center + half_i64) as u64 >= end {
                break;
            }
            let lo = center - half_i64 + 1;
            let frac = self.pos - center as f64;
            let scaled = frac * LUT_PHASES as f64;
            let p0 = (scaled as usize).min(LUT_PHASES - 1);
            let alpha = (scaled - p0 as f64) as f32;
            let c0 = &self.table[p0 * taps..(p0 + 1) * taps];
            let c1 = &self.table[(p0 + 1) * taps..(p0 + 2) * taps];
            let (a0, a1) = if lo >= self.base as i64 {
                let start = (lo as u64 - self.base) as usize;
                dot_dual_f32(&self.buf[start..start + taps], c0, c1)
            } else {
                let skip = (self.base as i64 - lo) as usize;
                dot_dual_f32(&self.buf[..taps - skip], &c0[skip..], &c1[skip..])
            };
            out.push(a0 + (a1 - a0) * alpha);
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
        let ch = channels.max(1) as usize;
        Self { channels: ch, resampler: Resampler::new(in_rate, 16_000), mono: if ch > 1 { Vec::with_capacity(2048) } else { Vec::new() } }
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
