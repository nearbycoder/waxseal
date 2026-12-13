//! `waxseal-stt` — the speech-to-text engine. A child process of the app: it loads one Whisper
//! model with whisper.cpp and transcribes 16 kHz mono PCM chunks sent over stdin
//! (`waxseal_core::ipc`), replying with timed segments. A crash here never loses a recording:
//! the app keeps the audio and restarts the engine.
//!
//! ```text
//! waxseal-stt --model <ggml-*.bin> [--threads 6] [--no-gpu]
//! waxseal-stt --model <ggml-*.bin> --file <16 kHz mono .wav>   # one-shot, for testing
//! ```

use std::io::{self, BufReader};
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use waxseal_core::ipc::{self, Reply, Request, TranscribedSegment};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

struct Args {
    model: String,
    threads: i32,
    gpu: bool,
    file: Option<String>,
    language: String,
}

fn parse_args() -> Result<Args> {
    let mut args = Args { model: String::new(), threads: 4, gpu: true, file: None, language: "auto".into() };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--model" => args.model = it.next().context("--model needs a path")?,
            "--threads" => args.threads = it.next().context("--threads needs a number")?.parse()?,
            "--no-gpu" => args.gpu = false,
            "--file" => args.file = Some(it.next().context("--file needs a path")?),
            "--language" => args.language = it.next().context("--language needs a code")?,
            "--version" => {
                println!("waxseal-stt {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other => return Err(anyhow!("unknown argument {other}")),
        }
    }
    if args.model.is_empty() {
        return Err(anyhow!("--model is required"));
    }
    args.threads = args.threads.max(1);
    Ok(args)
}

fn backend_name(gpu: bool) -> &'static str {
    if !gpu {
        "CPU"
    } else if cfg!(feature = "metal") {
        "Metal"
    } else if cfg!(feature = "vulkan") {
        "Vulkan"
    } else if cfg!(feature = "cuda") {
        "CUDA"
    } else {
        "CPU"
    }
}

const INV_I16: f32 = 1.0 / 32768.0;

/// Transcribes `pcm` (16 kHz mono) and returns segments with times relative to its start.
/// Reuses `samples` across chunks to avoid repeated allocations.
fn transcribe(
    state: &mut WhisperState,
    pcm: &[i16],
    samples: &mut Vec<f32>,
    language: &str,
    prompt: &str,
    threads: i32,
) -> Result<(String, Vec<TranscribedSegment>)> {
    samples.clear();
    let target_len = pcm.len().max(17_600);
    samples.reserve(target_len.saturating_sub(samples.capacity()));
    samples.extend(pcm.iter().map(|&s| s as f32 * INV_I16));
    // whisper.cpp wants at least a second of audio; pad short chunks with silence.
    if samples.len() < 17_600 {
        samples.resize(17_600, 0.0);
    }
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(threads);
    params.set_language(Some(language));
    params.set_translate(false);
    params.set_no_context(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_no_speech_thold(0.6);
    if !prompt.trim().is_empty() {
        params.set_initial_prompt(prompt);
    }
    state.full(params, samples).context("transcribing")?;
    let lang = whisper_rs::get_lang_str(state.full_lang_id_from_state()).unwrap_or(if language == "auto" { "en" } else { language }).to_owned();
    let mut segments = Vec::with_capacity(8);
    for seg in state.as_iter() {
        let Ok(raw) = seg.to_str_lossy() else {
            continue;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        // whisper.cpp timestamps are in hundredths of a second.
        let start = (seg.start_timestamp().max(0) as u64) * 10;
        let end = (seg.end_timestamp().max(0) as u64) * 10;
        segments.push(TranscribedSegment { start_ms: start, end_ms: end.max(start), text: trimmed.to_owned(), no_speech: seg.no_speech_probability() });
    }
    Ok((lang, segments))
}

fn main() {
    if let Err(e) = run() {
        let _ = ipc::write_reply(&mut io::stdout().lock(), &Reply::Error { id: None, message: format!("{e:#}") });
        eprintln!("waxseal-stt: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args = parse_args()?;
    if std::env::var_os("WAXSEAL_ENGINE_LOG").is_none() {
        whisper_rs::install_logging_hooks();
    }
    let started = Instant::now();
    let ctx_params = WhisperContextParameters { use_gpu: args.gpu, flash_attn: args.gpu, ..Default::default() };
    let ctx = WhisperContext::new_with_params(&args.model, ctx_params).with_context(|| format!("loading {}", args.model))?;
    let mut state = ctx.create_state().context("creating the whisper state")?;
    let name = std::path::Path::new(&args.model).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

    let mut sample_buf = Vec::with_capacity(16_000 * 30);
    if let Some(file) = &args.file {
        let reader = hound::WavReader::open(file)?;
        let spec = reader.spec();
        if spec.sample_rate != 16_000 || spec.channels != 1 {
            return Err(anyhow!("--file must be 16 kHz mono"));
        }
        let pcm: Vec<i16> = reader.into_samples::<i16>().collect::<Result<_, _>>()?;
        let t = Instant::now();
        let (lang, segs) = transcribe(&mut state, &pcm, &mut sample_buf, &args.language, "", args.threads)?;
        for s in &segs {
            println!("[{:>6} → {:>6}] {}", s.start_ms, s.end_ms, s.text);
        }
        eprintln!("language {lang}, {:.1}s audio in {:.2}s on {}", pcm.len() as f32 / 16_000.0, t.elapsed().as_secs_f32(), backend_name(args.gpu));
        return Ok(());
    }

    let mut stdout = io::stdout().lock();
    ipc::write_reply(&mut stdout, &Reply::Ready { model: name, backend: backend_name(args.gpu).into(), n_ctx: 0, load_secs: started.elapsed().as_secs_f32() })?;
    let mut stdin = BufReader::new(io::stdin().lock());
    while let Some((req, pcm)) = ipc::read_request(&mut stdin)? {
        match req {
            Request::Transcribe { id, offset_ms, language, prompt, .. } => {
                let t = Instant::now();
                let reply = match transcribe(&mut state, &pcm, &mut sample_buf, &language, &prompt, args.threads) {
                    Ok((lang, mut segments)) => {
                        let len_ms = pcm.len() as u64 * 1000 / ipc::SAMPLE_RATE as u64;
                        for s in &mut segments {
                            s.start_ms = offset_ms + s.start_ms.min(len_ms);
                            s.end_ms = offset_ms + s.end_ms.min(len_ms);
                        }
                        Reply::Transcribed { id, language: lang, segments, secs: t.elapsed().as_secs_f32() }
                    }
                    Err(e) => Reply::Error { id: Some(id), message: format!("{e:#}") },
                };
                ipc::write_reply(&mut stdout, &reply)?;
            }
            Request::Shutdown => break,
            Request::Complete { id, .. } => {
                ipc::write_reply(&mut stdout, &Reply::Error { id: Some(id), message: "this is the speech engine".into() })?;
            }
        }
    }
    Ok(())
}
