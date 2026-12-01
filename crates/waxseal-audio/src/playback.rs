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
        let shared = Arc::new(Shared { pos: AtomicU64::new(0f64.to_bits()), playing: AtomicBool::new(false), finished: AtomicBool::new(false) });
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
                let out_rate = config.sample_rate() as f64;
                let out_ch = config.channels() as usize;
                let step = rate as f64 / out_rate;
                let sh2 = sh.clone();
                let samples2 = samples.clone();
                let render = move |out: &mut [f32]| {
                    let playing = sh2.playing.load(Ordering::Relaxed);
                    let mut pos = f64::from_bits(sh2.pos.load(Ordering::Relaxed));
                    for frame in out.chunks_mut(out_ch) {
                        let mut l = 0.0f32;
                        let mut r = 0.0f32;
                        if playing {
                            let i = pos as u64;
                            if i + 1 >= frames {
                                sh2.playing.store(false, Ordering::Relaxed);
                                sh2.finished.store(true, Ordering::Relaxed);
                            } else {
                                let t = (pos - i as f64) as f32;
                                let at = |k: u64, c: usize| samples2[(k as usize) * channels + c.min(channels - 1)] as f32 / 32768.0;
                                l = at(i, 0) * (1.0 - t) + at(i + 1, 0) * t;
                                r = at(i, 1) * (1.0 - t) + at(i + 1, 1) * t;
                                pos += step;
                            }
                        }
                        // Both voices centred: a call reads better mixed than split L/R.
                        let mono = if channels == 2 { (l + r) * 0.5 } else { l };
                        for (c, s) in frame.iter_mut().enumerate() {
                            *s = if out_ch >= 2 && channels == 2 { if c % 2 == 0 { mono * 0.9 + l * 0.1 } else { mono * 0.9 + r * 0.1 } } else { mono };
                        }
                    }
                    sh2.pos.store(pos.to_bits(), Ordering::Relaxed);
                };
                let stream_config: cpal::StreamConfig = config.config();
                let stream = match config.sample_format() {
                    cpal::SampleFormat::F32 => {
                        device.build_output_stream::<f32, _, _>(stream_config, move |out: &mut [f32], _| render(out), |_| {}, Some(Duration::from_secs(5)))
                    }
                    cpal::SampleFormat::I16 => {
                        let mut buf = Vec::new();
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
    }

    pub fn position_ms(&self) -> u64 {
        (f64::from_bits(self.shared.pos.load(Ordering::Relaxed)) * 1000.0 / self.rate as f64) as u64
    }

    pub fn duration_ms(&self) -> u64 {
        self.frames * 1000 / self.rate as u64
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
