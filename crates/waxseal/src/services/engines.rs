//! Supervisors for the two engine processes. Each starts its worker on first use with the
//! chosen model, restarts it if it dies (falling back to the CPU if the GPU path crashed), and
//! shuts it down after a while idle to give the memory back.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::AppHandle;
use waxseal_core::engines::{self, Hardware, ModelKind, ModelSpec};
use waxseal_core::ipc::TranscribedSegment;
use waxseal_core::model::{Meeting, Notes, Template};
use waxseal_core::summarize::{self, Progress};
use waxseal_core::worker::{self, LlmWorker, Worker, WorkerError};

use super::emit;
use crate::state::{App, Event};

struct Slot {
    worker: Option<Worker>,
    model: Option<&'static ModelSpec>,
    last_used: Instant,
    /// The GPU build crashed once: use the CPU from now on.
    cpu_only: bool,
}

pub struct Engines {
    handle: AppHandle<App>,
    hw: Hardware,
    models_dir: PathBuf,
    gpu: Mutex<bool>,
    stt: Mutex<Slot>,
    llm: Mutex<Slot>,
}

fn exe(name: &str) -> Result<PathBuf, String> {
    worker::sibling_exe(name).ok_or_else(|| format!("{name} is missing from the installation"))
}

impl Engines {
    pub fn new(handle: AppHandle<App>, hw: Hardware, models_dir: PathBuf, gpu: bool) -> Arc<Engines> {
        let slot = || Mutex::new(Slot { worker: None, model: None, last_used: Instant::now(), cpu_only: false });
        let e = Arc::new(Engines { handle, hw, models_dir, gpu: Mutex::new(gpu), stt: slot(), llm: slot() });
        // Reaper: give memory back after idling (speech 2 min, notes 5 min).
        let weak = Arc::downgrade(&e);
        std::thread::Builder::new()
            .name("waxseal-engine-reaper".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(20));
                    let Some(e) = weak.upgrade() else { return };
                    for (slot, idle) in [(&e.stt, 120), (&e.llm, 300)] {
                        let expired = slot
                            .try_lock()
                            .ok()
                            .and_then(|mut s| if s.worker.is_some() && s.last_used.elapsed() > Duration::from_secs(idle) { s.worker.take() } else { None });
                        if let Some(w) = expired {
                            w.shutdown();
                        }
                    }
                }
            })
            .ok();
        e
    }

    pub fn set_gpu(&self, on: bool) {
        if let Ok(mut g) = self.gpu.lock() {
            *g = on;
        }
        for slot in [&self.stt, &self.llm] {
            let old = slot.lock().ok().and_then(|mut s| s.worker.take());
            if let Some(w) = old {
                w.shutdown();
            }
        }
    }

    pub fn set_model(&self, spec: &'static ModelSpec) {
        let slot = if spec.kind == ModelKind::Speech { &self.stt } else { &self.llm };
        let old = slot.lock().ok().and_then(|mut s| {
            if s.model.map(|m| m.id) != Some(spec.id) {
                s.model = Some(spec);
                s.worker.take()
            } else {
                None
            }
        });
        if let Some(w) = old {
            w.shutdown();
        }
    }

    fn ensure(&self, slot: &mut Slot, kind: ModelKind) -> Result<(), String> {
        if slot.worker.as_mut().is_some_and(|w| w.is_alive()) {
            return Ok(());
        }
        let spec = slot.model.ok_or("no model chosen")?;
        // The engines are built for an AVX2 baseline on x86-64 (packaging/engine-cpu.sh); say so
        // rather than let an older processor crash them.
        #[cfg(target_arch = "x86_64")]
        if !(std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")) {
            return Err("This computer's processor is too old for Waxseal's speech and notes engines, which need AVX2 \
                        (Intel processors from 2013 and AMD from 2015 onward)."
                .into());
        }
        let path = waxseal_core::download::model_path(&self.models_dir, spec);
        if !path.is_file() {
            return Err(format!("{} isn't downloaded yet", spec.name));
        }
        let gpu = *self.gpu.lock().map_err(|e| e.to_string())? && !slot.cpu_only;
        let threads = self.hw.threads().to_string();
        let (name, mut args) = match kind {
            ModelKind::Speech => ("waxseal-stt", vec!["--model".into(), path.display().to_string(), "--threads".into(), threads]),
            ModelKind::Notes => {
                let ctx = engines::llm_context(&self.hw, spec).to_string();
                ("waxseal-llm", vec!["--model".into(), path.display().to_string(), "--threads".into(), threads, "--ctx".into(), ctx])
            }
        };
        let cpu_exe = exe(name)?;
        // Windows and Linux ship a GPU (Vulkan) build of each engine, `<name>-gpu`, beside the
        // CPU one: it needs the graphics driver's loader just to start, so the CPU build is the
        // fallback. macOS has one build, whose Metal backend falls back with `--no-gpu`.
        let gpu_exe = if gpu { worker::sibling_exe(&format!("{name}-gpu")) } else { None };
        let first = gpu_exe.unwrap_or_else(|| cpu_exe.clone());
        if !gpu {
            args.push("--no-gpu".into());
        }
        let started = Worker::spawn(&first, &args, Duration::from_secs(240));
        let w = match started {
            Ok(w) => w,
            Err(e) if gpu => {
                // GPU drivers vary; the CPU always works.
                eprintln!("waxseal: {name} on the GPU failed ({e}); using the CPU");
                slot.cpu_only = true;
                args.push("--no-gpu".into());
                Worker::spawn(&cpu_exe, &args, Duration::from_secs(240)).map_err(|e2| format!("{e}; on the CPU: {e2}"))?
            }
            Err(e) => return Err(e.to_string()),
        };
        emit(&self.handle, Event::EngineBackend { kind, backend: w.ready.backend.clone() });
        slot.worker = Some(w);
        Ok(())
    }

    /// Whether the slot's engine runs on the GPU (or would, once started).
    fn on_gpu(&self, slot: &Slot) -> bool {
        !slot.cpu_only && self.gpu.lock().map(|g| *g).unwrap_or(false)
    }

    /// Transcribes 16 kHz mono PCM. Retries once, on the CPU, if the engine died, or if it hung
    /// on the GPU (a driver that can't keep up shouldn't stall a recording's transcript).
    pub fn transcribe(&self, pcm: &[i16], offset_ms: u64, language: &str, prompt: &str) -> Result<(String, Vec<TranscribedSegment>), String> {
        let mut slot = self.stt.lock().map_err(|e| e.to_string())?;
        for attempt in 0..2 {
            self.ensure(&mut slot, ModelKind::Speech)?;
            slot.last_used = Instant::now();
            let on_gpu = self.on_gpu(&slot);
            let w = slot.worker.as_mut().expect("ensured");
            match w.transcribe(pcm, offset_ms, language, prompt) {
                Ok(r) => return Ok(r),
                Err(e @ (WorkerError::Exited(_) | WorkerError::Timeout)) if attempt == 0 && (on_gpu || matches!(e, WorkerError::Exited(_))) => {
                    eprintln!("waxseal: speech engine failed ({e}); restarting on the CPU");
                    slot.worker = None;
                    slot.cpu_only = true;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("the speech engine keeps stopping".into())
    }

    pub fn summarize(&self, meeting: &Meeting, template: &Template, cancel: &AtomicBool, progress: &mut dyn FnMut(Progress)) -> Result<Notes, String> {
        let mut slot = self.llm.lock().map_err(|e| e.to_string())?;
        self.ensure(&mut slot, ModelKind::Notes)?;
        slot.last_used = Instant::now();
        let model_name = slot.model.map(|m| m.name.to_owned()).unwrap_or_default();
        let on_gpu = self.on_gpu(&slot);
        let w = slot.worker.as_mut().expect("ensured");
        let mut tokens = |_n: u32| {};
        let mut llm = LlmWorker { worker: w, cancel, temperature: 0.3, on_tokens: &mut tokens };
        let result = summarize::summarize(&mut llm, meeting, template, &model_name, progress, cancel);
        slot.last_used = Instant::now();
        match &result {
            Err(summarize::SummarizeError::Cancelled) | Ok(_) => {}
            // The engine failed on the GPU (stalled, crashed or errored): the next try uses the
            // CPU. A model answer that can't be read isn't the GPU's fault and changes nothing.
            Err(summarize::SummarizeError::Model(_)) if on_gpu => {
                eprintln!("waxseal: notes on the GPU failed; using the CPU from now on");
                slot.worker = None;
                slot.cpu_only = true;
            }
            Err(_) if !slot.worker.as_mut().is_some_and(|w| w.is_alive()) => slot.worker = None,
            Err(_) => {}
        }
        result.map_err(|e| e.to_string())
    }

    pub fn shutdown(&self) {
        for slot in [&self.stt, &self.llm] {
            if let Ok(mut s) = slot.lock()
                && let Some(w) = s.worker.take()
            {
                w.shutdown();
            }
        }
    }
}
