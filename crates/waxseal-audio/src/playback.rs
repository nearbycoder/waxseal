//! Playing a recording back from memory. The audio is decrypted into memory and streamed to
//! the default output with cpal, so a decrypted copy never touches the disk.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::sealed::Decoded;

struct Shared {
    /// Playback position in source frames, as f64 bits.
    pos: AtomicU64,
    /// Incremented by `seek_ms` so an in-flight audio callback never overwrites a concurrent seek.
    seek_gen: AtomicU64,
    playing: AtomicBool,
    finished: AtomicBool,
}

pub struct Playback {
    shared: Arc<Shared>,
    stop: Sender<()>,
    thread: Option<JoinHandle<()>>,
    rate: u32,
    frames: u64,
}

impl Playback {
    /// Opens the default output for `audio` (paused at the start).
    pub fn new(audio: Decoded) -> Result<Playback, String> {
        if audio.sample_rate == 0 {
            return Err("invalid audio sample rate".into());
        }
        let shared = Arc::new(Shared {
            pos: AtomicU64::new(0f64.to_bits()),
            seek_gen: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        });
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let rate = audio.sample_rate;
        let channels = audio.channels.max(1) as usize;
        let frames = (audio.samples.len() / channels) as u64;
        let sh = shared.clone();
        let samples = Arc::new(audio.samples);
        let thread = std::thread::Builder::new()
            .name("waxseal-playback".into())
            .spawn(move || {
                let host = cpal::default_host();
                let Some(device) = host.default_output_device() else {
                    let _ = ready_tx.send(Err("no output device".into()));
                    return;
                };
                let Ok(config) = device.default_output_config() else {
                    let _ = ready_tx.send(Err("couldn't read the output format".into()));
                    return;
                };
                let out_rate = config.sample_rate().max(1) as f64;
                let out_ch = config.channels().max(1) as usize;
                let step = rate as f64 / out_rate;
                let ramp_step = (1.0 / (out_rate * 0.004).max(1.0)) as f32;
                let sh2 = sh.clone();
                let samples2 = samples.clone();
                let mut gain = 0.0f32;
                let mut last_gen = 0u64;
                let mut render = move |out: &mut [f32]| {
                    let playing = sh2.playing.load(Ordering::Relaxed);
                    if !playing && gain <= 0.0 {
                        out.fill(0.0);
                        return;
                    }
                    let gen_before = sh2.seek_gen.load(Ordering::Acquire);
                    if gen_before != last_gen {
                        last_gen = gen_before;
                        gain = 0.0;
                    }
                    let start_bits = sh2.pos.load(Ordering::Relaxed);
                    let mut pos = f64::from_bits(start_bits);
                    let mut ended = false;
                    let scale = 1.0f32 / 32768.0;
                    for frame in out.chunks_mut(out_ch) {
                        if playing && !ended {
                            gain = (gain + ramp_step).min(1.0);
                        } else {
                            gain = (gain - ramp_step).max(0.0);
                            if gain <= 0.0 {
                                frame.fill(0.0);
                                continue;
                            }
                        }
                        let i = pos as u64;
                        if i + 1 >= frames {
                            sh2.playing.store(false, Ordering::Relaxed);
                            sh2.finished.store(true, Ordering::Relaxed);
                            ended = true;
                            gain = 0.0;
                            frame.fill(0.0);
                            continue;
                        }
                        let t = (pos - i as f64) as f32;
                        let one_minus_t = 1.0 - t;
                        let idx0 = (i as usize) * channels;
                        let idx1 = idx0 + channels;
                        let gscale = scale * gain;
                        if channels == 2 {
                            let l = (samples2[idx0] as f32 * one_minus_t + samples2[idx1] as f32 * t) * gscale;
                            let r = (samples2[idx0 + 1] as f32 * one_minus_t + samples2[idx1 + 1] as f32 * t) * gscale;
                            // Both voices centred (0.55*L + 0.45*R / 0.45*L + 0.55*R): natural stereo width without hard L/R split.
                            if out_ch >= 2 {
                                let out_l = l * 0.55 + r * 0.45;
                                let out_r = l * 0.45 + r * 0.55;
                                for (c, s) in frame.iter_mut().enumerate() {
                                    *s = if c % 2 == 0 { out_l } else { out_r };
                                }
                            } else {
                                frame[0] = (l + r) * 0.5;
                            }
                        } else {
                            let mono = (samples2[idx0] as f32 * one_minus_t + samples2[idx1] as f32 * t) * gscale;
                            frame.fill(mono);
                        }
                        pos += step;
                    }
                    // Only commit the advanced position if no concurrent seek intervened.
                    if sh2.seek_gen.load(Ordering::Acquire) == gen_before {
                        let _ = sh2.pos.compare_exchange(start_bits, pos.to_bits(), Ordering::Relaxed, Ordering::Relaxed);
                    }
                };
                let stream_config: cpal::StreamConfig = config.config();
                let stream = match config.sample_format() {
                    cpal::SampleFormat::F32 => {
                        device.build_output_stream::<f32, _, _>(stream_config, move |out: &mut [f32], _| render(out), |_| {}, Some(Duration::from_secs(5)))
                    }
                    cpal::SampleFormat::I16 => {
                        let mut buf = Vec::with_capacity(4096);
                        device.build_output_stream::<i16, _, _>(
                            stream_config,
                            move |out: &mut [i16], _| {
                                buf.resize(out.len(), 0.0);
                                render(&mut buf);
                                for (o, s) in out.iter_mut().zip(&buf) {
                                    *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                                }
                            },
                            |_| {},
                            Some(Duration::from_secs(5)),
                        )
                    }
                    other => {
                        let _ = ready_tx.send(Err(format!("unsupported output format {other:?}")));
                        return;
                    }
                };
                let stream = match stream {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e.to_string()));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
                let _ = ready_tx.send(Ok(()));
                let _ = stop_rx.recv();
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "timed out opening the output".to_string())??;
        Ok(Playback { shared, stop: stop_tx, thread: Some(thread), rate, frames })
    }

    pub fn play(&self) {
        if self.shared.finished.swap(false, Ordering::Relaxed) {
            self.seek_ms(0);
        }
        self.shared.playing.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.shared.playing.store(false, Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    pub fn seek_ms(&self, ms: u64) {
        let frame = (ms * self.rate as u64 / 1000).min(self.frames.saturating_sub(1));
        self.shared.finished.store(false, Ordering::Relaxed);
        self.shared.pos.store((frame as f64).to_bits(), Ordering::Relaxed);
        self.shared.seek_gen.fetch_add(1, Ordering::Release);
    }

    pub fn position_ms(&self) -> u64 {
        if self.rate == 0 {
            return 0;
        }
        (f64::from_bits(self.shared.pos.load(Ordering::Relaxed)) * 1000.0 / self.rate as f64) as u64
    }

    pub fn duration_ms(&self) -> u64 {
        (self.frames * 1000).checked_div(self.rate as u64).unwrap_or(0)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
