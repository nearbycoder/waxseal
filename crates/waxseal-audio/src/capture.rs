//! Live capture of the microphone ("Me") and system audio ("Them"), converted to 16 kHz mono.
//!
//! All three platforms go through cpal:
//!
//! - **macOS**: Core Audio. System audio is a *process tap* on the default output device
//!   (macOS 14.2+; the system asks once for "System Audio Recording" permission). The tap
//!   doesn't mute anything — you keep hearing the call.
//! - **Windows**: WASAPI. System audio is a loopback capture of the default output device.
//! - **Linux**: PulseAudio's protocol (served natively by PulseAudio and by PipeWire's
//!   `pipewire-pulse`). System audio is the default sink's `.monitor` source.
//!
//! Streams live on a capture thread for the length of a recording; audio callbacks only
//! convert and forward packets.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::resample::ToSpeech;
use crate::vad;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Mic,
    System,
}

/// 16 kHz mono samples from one source.
#[derive(Debug)]
pub struct Packet {
    pub source: Source,
    pub samples: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceState {
    Off,
    Running { device: String, rate: u32, channels: u16 },
    Failed(String),
}

/// Input levels (0..1 meter values), readable from any thread without locking.
#[derive(Default, Debug)]
pub struct Levels {
    mic: AtomicU32,
    system: AtomicU32,
}

impl Levels {
    pub fn get(&self, s: Source) -> f32 {
        f32::from_bits(match s {
            Source::Mic => self.mic.load(Ordering::Relaxed),
            Source::System => self.system.load(Ordering::Relaxed),
        })
    }

    fn set(&self, s: Source, v: f32) {
        let a = match s {
            Source::Mic => &self.mic,
            Source::System => &self.system,
        };
        // Fast attack, slow release, like a VU meter.
        let old = f32::from_bits(a.load(Ordering::Relaxed));
        let next = if v > old { v } else { old * 0.85 + v * 0.15 };
        a.store(next.to_bits(), Ordering::Relaxed);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaptureOptions {
    /// Input device by name; `None` uses the system default.
    pub mic_device: Option<String>,
    pub mic: bool,
    pub system: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no microphone was found")]
    NoMicrophone,
    #[error("couldn't start audio capture: {0}")]
    Start(String),
}

pub struct Capture {
    stop: Sender<()>,
    thread: Option<JoinHandle<()>>,
    pub levels: Arc<Levels>,
    pub mic: Arc<Mutex<SourceState>>,
    pub system: Arc<Mutex<SourceState>>,
    /// Incremented whenever `mic` or `system` changes, so callers don't lock mutexes on every tick.
    pub state_version: Arc<AtomicU64>,
}

fn host() -> cpal::Host {
    #[cfg(target_os = "linux")]
    {
        if let Ok(h) = cpal::host_from_id(cpal::HostId::PulseAudio) {
            return h;
        }
    }
    cpal::default_host()
}

fn device_name(d: &cpal::Device) -> String {
    d.description().map(|d| d.name().to_owned()).unwrap_or_else(|_| "Unknown device".into())
}

fn device_key(d: &cpal::Device) -> String {
    d.id().map(|id| id.to_string()).unwrap_or_default()
}

/// Microphones the user can choose from (display names).
pub fn input_devices() -> Vec<String> {
    let host = host();
    let mut out: Vec<String> =
        host.input_devices().map(|it| it.filter(|d| !device_key(d).ends_with(".monitor")).map(|d| device_name(&d)).collect()).unwrap_or_default();
    out.dedup();
    out
}

pub fn default_input_name() -> Option<String> {
    host().default_input_device().map(|d| device_name(&d))
}

fn find_mic(host: &cpal::Host, name: Option<&str>) -> Option<cpal::Device> {
    if let Some(name) = name
        && let Ok(mut it) = host.input_devices()
        && let Some(d) = it.find(|d| device_name(d) == name)
    {
        return Some(d);
    }
    host.default_input_device()
}

/// The device whose input stream carries system audio.
fn find_system(host: &cpal::Host) -> Result<cpal::Device, String> {
    let out = host.default_output_device().ok_or("no output device")?;
    if cfg!(target_os = "linux") {
        // PulseAudio/PipeWire: the default sink's monitor source.
        let sink = device_key(&out);
        let sink_name = sink.split_once(':').map(|(_, n)| n).unwrap_or(&sink).to_owned();
        let monitor = format!("{sink_name}.monitor");
        let it = host.input_devices().map_err(|e| e.to_string())?;
        let mut fallback = None;
        for d in it {
            let key = device_key(&d);
            if key.ends_with(&monitor) {
                return Ok(d);
            }
            if key.ends_with(".monitor") && fallback.is_none() {
                fallback = Some(d);
            }
        }
        return fallback.ok_or_else(|| "no monitor source (is PulseAudio or PipeWire running?)".into());
    }
    // macOS (process tap) and Windows (loopback) record an output device directly.
    Ok(out)
}

struct Converter {
    source: Source,
    to_speech: ToSpeech,
    scratch: Vec<f32>,
    out: Vec<f32>,
    tx: Sender<Packet>,
    levels: Arc<Levels>,
}

const INV_I16: f32 = 1.0 / 32768.0;
const INV_I32: f32 = 1.0 / 2_147_483_648.0;

impl Converter {
    fn push(&mut self, data: &[f32]) {
        self.out.clear();
        self.to_speech.process(data, &mut self.out);
        if self.out.is_empty() {
            return;
        }
        self.levels.set(self.source, vad::meter(vad::db(&self.out)));
        // Clone exact packet length instead of replacing a 16 KiB capacity buffer on every callback.
        let _ = self.tx.send(Packet { source: self.source, samples: self.out.clone() });
    }
}

fn build(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    mut conv: Converter,
    state: Arc<Mutex<SourceState>>,
    state_version: Arc<AtomicU64>,
) -> Result<cpal::Stream, String> {
    let stream_config: cpal::StreamConfig = config.config();
    let err = move |e: cpal::Error| {
        *state.lock().unwrap_or_else(|e| e.into_inner()) = SourceState::Failed(e.to_string());
        state_version.fetch_add(1, Ordering::Release);
    };
    macro_rules! stream {
        ($t:ty, $conv:expr) => {{
            device
                .build_input_stream::<$t, _, _>(
                    stream_config,
                    move |data: &[$t], _| {
                        conv.scratch.clear();
                        conv.scratch.extend(data.iter().map($conv));
                        let scratch = std::mem::take(&mut conv.scratch);
                        conv.push(&scratch);
                        conv.scratch = scratch;
                    },
                    err,
                    Some(Duration::from_secs(5)),
                )
                .map_err(|e| e.to_string())
        }};
    }
    match config.sample_format() {
        // Zero-copy fast path for the native F32 format on macOS Core Audio and Windows WASAPI.
        cpal::SampleFormat::F32 => device
            .build_input_stream::<f32, _, _>(
                stream_config,
                move |data: &[f32], _| {
                    conv.push(data);
                },
                err,
                Some(Duration::from_secs(5)),
            )
            .map_err(|e| e.to_string()),
        cpal::SampleFormat::I16 => stream!(i16, |s: &i16| *s as f32 * INV_I16),
        cpal::SampleFormat::I32 => stream!(i32, |s: &i32| *s as f32 * INV_I32),
        cpal::SampleFormat::U16 => stream!(u16, |s: &u16| (*s as f32 - 32768.0) * INV_I16),
        cpal::SampleFormat::F64 => stream!(f64, |s: &f64| *s as f32),
        other => Err(format!("unsupported sample format {other:?}")),
    }
}

fn start_source(
    host: &cpal::Host,
    source: Source,
    opts: &CaptureOptions,
    tx: &Sender<Packet>,
    levels: &Arc<Levels>,
    state: Arc<Mutex<SourceState>>,
    state_version: Arc<AtomicU64>,
) -> Result<(cpal::Stream, SourceState), String> {
    let device = match source {
        Source::Mic => find_mic(host, opts.mic_device.as_deref()).ok_or("no microphone found")?,
        Source::System => find_system(host)?,
    };
    let config = match source {
        Source::Mic => device.default_input_config().map_err(|e| e.to_string())?,
        Source::System => {
            if cfg!(target_os = "linux") {
                device.default_input_config().map_err(|e| e.to_string())?
            } else {
                device.default_output_config().map_err(|e| e.to_string())?
            }
        }
    };
    let rate = config.sample_rate();
    let channels = config.channels();
    let conv = Converter {
        source,
        to_speech: ToSpeech::new(rate, channels),
        scratch: if config.sample_format() == cpal::SampleFormat::F32 { Vec::new() } else { Vec::with_capacity(8192) },
        out: Vec::with_capacity(4096),
        tx: tx.clone(),
        levels: levels.clone(),
    };
    let stream = build(&device, &config, conv, state, state_version)?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, SourceState::Running { device: device_name(&device), rate, channels }))
}

impl Capture {
    /// Starts capturing. Packets arrive on `tx` until [`Capture::stop`]. A source that fails
    /// to start is reported in its state; the other keeps running. Each source gets its own
    /// thread: on macOS, creating a process tap's aggregate device on the thread that already
    /// runs the microphone's audio unit can stall.
    pub fn start(opts: CaptureOptions, tx: Sender<Packet>) -> Result<Capture, CaptureError> {
        let (stop_tx, stop_rx): (Sender<()>, Receiver<()>) = mpsc::channel();
        let levels = Arc::new(Levels::default());
        let mic_state = Arc::new(Mutex::new(SourceState::Off));
        let system_state = Arc::new(Mutex::new(SourceState::Off));
        let state_version = Arc::new(AtomicU64::new(0));
        let mut threads = Vec::new();
        let mut source_stops: Vec<Sender<()>> = Vec::new();
        let mut ready = Vec::new();
        for (source, wanted, state) in [(Source::Mic, opts.mic, mic_state.clone()), (Source::System, opts.system, system_state.clone())] {
            if !wanted {
                continue;
            }
            let (ready_tx, ready_rx) = mpsc::channel::<bool>();
            let (src_stop_tx, src_stop_rx) = mpsc::channel::<()>();
            source_stops.push(src_stop_tx);
            ready.push((source, ready_rx));
            let (lv, tx, opts, ver) = (levels.clone(), tx.clone(), opts.clone(), state_version.clone());
            let handle = std::thread::Builder::new()
                .name(format!("waxseal-capture-{source:?}").to_lowercase())
                .spawn(move || {
                    let host = host();
                    let stream = match start_source(&host, source, &opts, &tx, &lv, state.clone(), ver.clone()) {
                        Ok((stream, st)) => {
                            *state.lock().unwrap_or_else(|e| e.into_inner()) = st;
                            ver.fetch_add(1, Ordering::Release);
                            let _ = ready_tx.send(true);
                            stream
                        }
                        Err(e) => {
                            *state.lock().unwrap_or_else(|e| e.into_inner()) = SourceState::Failed(e);
                            ver.fetch_add(1, Ordering::Release);
                            let _ = ready_tx.send(false);
                            return;
                        }
                    };
                    // Block with zero polling wakeups until stop is requested.
                    let _ = src_stop_rx.recv();
                    drop(stream);
                })
                .map_err(|e| CaptureError::Start(e.to_string()))?;
            threads.push(handle);
        }
        let mut any = false;
        for (source, rx) in ready {
            match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(ok) => any |= ok,
                Err(_) => {
                    let state = if source == Source::Mic { &mic_state } else { &system_state };
                    *state.lock().unwrap_or_else(|e| e.into_inner()) = SourceState::Failed("timed out opening the device".into());
                    state_version.fetch_add(1, Ordering::Release);
                }
            }
        }
        // The stop channel wakes the watcher, which signals every source thread immediately.
        let watcher = std::thread::Builder::new()
            .name("waxseal-capture".into())
            .spawn(move || {
                let _ = stop_rx.recv();
                for s in source_stops {
                    let _ = s.send(());
                }
                for t in threads {
                    let _ = t.join();
                }
            })
            .map_err(|e| CaptureError::Start(e.to_string()))?;
        if !any {
            let _ = stop_tx.send(());
            let _ = watcher.join();
            let mic_err = match &*mic_state.lock().unwrap_or_else(|e| e.into_inner()) {
                SourceState::Failed(e) => e.clone(),
                _ => "no audio source enabled".into(),
            };
            return Err(if mic_err.contains("no microphone") { CaptureError::NoMicrophone } else { CaptureError::Start(mic_err) });
        }
        Ok(Capture { stop: stop_tx, thread: Some(watcher), levels, mic: mic_state, system: system_state, state_version })
    }

    pub fn stop(mut self) {
        let _ = self.stop.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Plays a short, quiet tone on the default output, for the system-audio self-test: if the
/// tap hears it, system audio capture works (and on macOS, permission was granted).
pub fn play_test_tone(secs: f32) -> Result<(), String> {
    let host = host();
    let device = host.default_output_device().ok_or("no output device")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let rate = config.sample_rate() as f32;
    let channels = config.channels() as usize;
    let total = (rate * secs) as usize;
    let mut n = 0usize;
    let inv_rate = 1.0 / rate;
    let inv_secs = 1.0 / secs.max(1e-6);
    let stream_config: cpal::StreamConfig = config.config();
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device
            .build_output_stream::<f32, _, _>(
                stream_config,
                move |out: &mut [f32], _| {
                    for frame in out.chunks_mut(channels) {
                        let t = n as f32 * inv_rate;
                        let env = if n < total { (std::f32::consts::PI * t * inv_secs).sin() } else { 0.0 };
                        let v = (2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.08 * env;
                        frame.fill(v);
                        n += 1;
                    }
                },
                |_| {},
                Some(Duration::from_secs(5)),
            )
            .map_err(|e| e.to_string())?,
        cpal::SampleFormat::I16 => device
            .build_output_stream::<i16, _, _>(
                stream_config,
                move |out: &mut [i16], _| {
                    for frame in out.chunks_mut(channels) {
                        let t = n as f32 * inv_rate;
                        let env = if n < total { (std::f32::consts::PI * t * inv_secs).sin() } else { 0.0 };
                        let v = ((2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.08 * env * 32767.0) as i16;
                        frame.fill(v);
                        n += 1;
                    }
                },
                |_| {},
                Some(Duration::from_secs(5)),
            )
            .map_err(|e| e.to_string())?,
        other => return Err(format!("unsupported output format {other:?}")),
    };
    stream.play().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_secs_f32(secs + 0.2));
    Ok(())
}
