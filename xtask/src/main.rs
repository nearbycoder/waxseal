//! Developer tasks. `cargo xtask <command>`:
//!
//! - `keygen <license|update> [--out-dir .dev-keys] [--pub-out <file>]` — new Ed25519 keypair.
//!   The private seed goes to `<out-dir>/<name>-signing.seed` (never commit it); the public key
//!   is printed and optionally written to `--pub-out`.
//! - `mint-license --key <seed file> --email <email> [--name <name>] [--lid <id>] [--iat <unix>]`
//!   — prints a license key (for tests and local end-to-end runs).
//! - `sign-manifest --key <seed file> <manifest.json>` — adds/replaces `"signature"` in an
//!   update manifest (see `waxseal_core::update`).
//! - `sha256 <file>...` — prints `<hex>  <name>` lines.
//! - `icons` — rasterises `assets/brand/*.svg` into packaging icons (see `icons.rs`).
//! - `notices [--out <file>] [--check]` — regenerates `THIRD_PARTY_NOTICES.md` from Cargo.lock,
//!   the packages' own license files and the vendored native code (see `notices.rs`).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

mod icons;
mod notices;

const LICENSE_CONTEXT: &[u8] = b"waxseal-license-v1\n";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        bail!("usage: cargo xtask <keygen|mint-license|sign-manifest|sha256|icons|notices> ...");
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "keygen" => keygen(rest),
        "mint-license" => mint_license(rest),
        "verify-manifest" => verify_manifest(rest),
        "sign-manifest" => sign_manifest(rest),
        "sha256" => sha256(rest),
        "pubkey" => {
            let key = read_seed(flag(rest, "--key").context("--key <seed file> is required")?)?;
            println!("{}", B64.encode(key.verifying_key().to_bytes()));
            Ok(())
        }
        "icons" => icons::run(&workspace_root()),
        "notices" => notices::run(&workspace_root(), rest),
        "fetch-model" => fetch_model(rest),
        "demo-notes" => demo_notes(rest),
        other => bail!("unknown command {other}"),
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask lives in the workspace").to_path_buf()
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn positional(args: &[String]) -> Vec<&str> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if a.starts_with("--") {
            skip = true;
            continue;
        }
        out.push(a.as_str());
    }
    out
}

fn read_seed(path: &str) -> Result<SigningKey> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    let bytes = B64.decode(text.trim()).context("seed is not base64url")?;
    let seed: [u8; 32] = bytes.as_slice().try_into().context("seed must be 32 bytes")?;
    Ok(SigningKey::from_bytes(&seed))
}

fn keygen(args: &[String]) -> Result<()> {
    let name = positional(args).first().copied().unwrap_or("license");
    if !matches!(name, "license" | "update") {
        bail!("keygen name must be `license` or `update`");
    }
    let out_dir = PathBuf::from(flag(args, "--out-dir").unwrap_or(".dev-keys"));
    fs::create_dir_all(&out_dir)?;
    let seed_path = out_dir.join(format!("{name}-signing.seed"));
    if seed_path.exists() {
        bail!("{} exists; refusing to overwrite a key", seed_path.display());
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("getrandom: {e}"))?;
    let key = SigningKey::from_bytes(&seed);
    let public = B64.encode(key.verifying_key().to_bytes());
    write_private(&seed_path, &B64.encode(seed))?;
    if let Some(p) = flag(args, "--pub-out") {
        fs::write(p, format!("{public}\n"))?;
    }
    println!("private seed: {}", seed_path.display());
    println!("public key:   {public}");
    Ok(())
}

#[cfg(unix)]
fn write_private(path: &Path, text: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(text.as_bytes())?;
    f.write_all(b"\n")?;
    Ok(())
}

#[cfg(not(unix))]
fn write_private(path: &Path, text: &str) -> Result<()> {
    fs::write(path, format!("{text}\n"))?;
    Ok(())
}

const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn license_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("getrandom: {e}"))?;
    Ok(format!("lic_{}", bytes.iter().map(|b| CROCKFORD[(*b & 31) as usize] as char).collect::<String>()))
}

fn mint_license(args: &[String]) -> Result<()> {
    let key = read_seed(flag(args, "--key").context("--key <seed file> is required")?)?;
    let email = flag(args, "--email").context("--email is required")?.trim().to_lowercase();
    let name = flag(args, "--name").unwrap_or("");
    let lid = match flag(args, "--lid") {
        Some(l) => l.to_owned(),
        None => license_id()?,
    };
    let iat: u64 = match flag(args, "--iat") {
        Some(t) => t.parse()?,
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs(),
    };
    // Field order is part of the format (docs/spec/license-and-payments.md).
    let payload = format!(
        "{{\"v\":1,\"lid\":{},\"prd\":\"waxseal\",\"maj\":1,\"em\":{},\"nm\":{},\"iat\":{iat},\"ed\":\"standard\"}}",
        serde_json::to_string(&lid)?,
        serde_json::to_string(&email)?,
        serde_json::to_string(name)?,
    );
    let mut msg = LICENSE_CONTEXT.to_vec();
    msg.extend_from_slice(payload.as_bytes());
    let sig = key.sign(&msg);
    let mut blob = payload.into_bytes();
    blob.extend_from_slice(&sig.to_bytes());
    println!("WAX1-{}", B64.encode(blob));
    Ok(())
}

fn sign_manifest(args: &[String]) -> Result<()> {
    let key = read_seed(flag(args, "--key").context("--key <seed file> is required")?)?;
    let path = *positional(args).first().context("manifest path required")?;
    let text = fs::read_to_string(path)?;
    let mut value: serde_json::Value = serde_json::from_str(&text)?;
    let msg = waxseal_core::update::signing_input(&value).context("manifest must be an object")?;
    let sig = B64.encode(key.sign(&msg).to_bytes());
    value.as_object_mut().expect("object").insert("signature".into(), serde_json::Value::String(sig));
    // Verify with the key we just used, through the app's own verifier.
    let public = key.verifying_key().to_bytes();
    waxseal_core::update::verify(&serde_json::to_string(&value)?, &public).map_err(|e| anyhow::anyhow!("self-check failed: {e}"))?;
    fs::write(path, serde_json::to_string_pretty(&value)? + "\n")?;
    println!("signed {path}");
    Ok(())
}

/// `cargo xtask verify-manifest <file> [--files <dir>]`: checks an update manifest the way the
/// app does, against the update key built into this checkout, and that each download matches it
/// when `--files` holds them. (Fetch a published one with curl first.)
fn verify_manifest(args: &[String]) -> Result<()> {
    let src = *positional(args).first().context("manifest path required")?;
    let text = fs::read_to_string(src)?;
    let m = waxseal_core::update::verify(&text, &waxseal_core::update::embedded_public_key()).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("valid signature: Waxseal {} ({}), prerelease={}", m.version, m.date, m.prerelease);
    for (platform, a) in &m.assets {
        println!("  {platform:24} {:>10} bytes  {}", a.size, a.url);
        if let Some(dir) = flag(args, "--files") {
            let name = a.url.rsplit('/').next().unwrap_or_default();
            let bytes = fs::read(Path::new(dir).join(name)).with_context(|| format!("reading {name}"))?;
            anyhow::ensure!(hex::encode(Sha256::digest(&bytes)) == a.sha256 && bytes.len() as u64 == a.size, "{name} doesn't match the manifest");
        }
    }
    Ok(())
}

fn sha256(args: &[String]) -> Result<()> {
    for path in positional(args) {
        let bytes = fs::read(path).with_context(|| format!("reading {path}"))?;
        let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        println!("{}  {name}", hex::encode(Sha256::digest(&bytes)));
    }
    Ok(())
}

/// Downloads registry models (verified) into `--dir` (default `.models/`), for development.
fn fetch_model(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(flag(args, "--dir").unwrap_or(".models"));
    let ids = positional(args);
    if ids.is_empty() {
        for m in waxseal_core::engines::STT_MODELS.iter().chain(waxseal_core::engines::LLM_MODELS.iter()) {
            println!("{:40} {:>9}  {}", m.id, m.size_label(), m.name);
        }
        return Ok(());
    }
    for id in ids {
        let spec = waxseal_core::engines::find(id).with_context(|| format!("unknown model {id}"))?;
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut last = 0u64;
        let path = waxseal_core::download::download(
            &dir,
            spec,
            |done, total| {
                if done - last >= 50 << 20 || done == total {
                    last = done;
                    eprintln!("{id}: {} / {}", waxseal_core::engines::human_bytes(done), waxseal_core::engines::human_bytes(total));
                }
            },
            &cancel,
        )?;
        println!("{id}: {}", path.display());
    }
    Ok(())
}

/// End-to-end check of the AI pipeline on real models: transcribe a 16 kHz mono WAV with the
/// speech worker (as the "Them" channel, in ~20 s chunks like a live recording), then write
/// notes with the notes worker, and print them.
///
/// `cargo xtask demo-notes --wav call.wav [--stt ggml-base-q5_1.bin] [--llm Qwen3-1.7B-Q4_K_M.gguf] [--template legal_memo] [--ctx 8192] [--bin-dir dir] [--models dir] [--no-gpu] [--expect word,word]`
///
/// `--bin-dir` runs the engines from a package's staging directory instead of `target/release`;
/// `--expect` fails unless the transcript contains each word and the notes have a summary (the
/// CI smoke test).
fn demo_notes(args: &[String]) -> Result<()> {
    use waxseal_core::{model, notes, summarize, templates, transcript, worker};
    let root = workspace_root();
    let wav = flag(args, "--wav").context("--wav is required")?;
    let models = flag(args, "--models").map(PathBuf::from).unwrap_or_else(|| root.join(".models"));
    let stt_model = models.join(flag(args, "--stt").unwrap_or("ggml-large-v3-turbo-q5_0.bin"));
    let llm_model = models.join(flag(args, "--llm").unwrap_or("Qwen3-4B-Instruct-2507-Q4_K_M.gguf"));
    let template_id = flag(args, "--template").unwrap_or("general");
    let ctx: u32 = flag(args, "--ctx").unwrap_or("8192").parse()?;
    let bin = flag(args, "--bin-dir").map(PathBuf::from).unwrap_or_else(|| root.join("target/release"));
    let exe = |name: &str| bin.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let gpu_args: Vec<String> = if args.iter().any(|a| a == "--no-gpu") { vec!["--no-gpu".into()] } else { vec![] };

    let reader = hound::WavReader::open(wav)?;
    let spec = reader.spec();
    anyhow::ensure!(spec.bits_per_sample == 16 && spec.sample_format == hound::SampleFormat::Int, "WAV must be 16-bit PCM");
    let raw: Vec<i16> = reader.into_samples::<i16>().collect::<Result<_, _>>()?;
    let pcm = to_16k_mono(&raw, spec.channels as usize, spec.sample_rate);

    let t = std::time::Instant::now();
    let mut stt_args = vec!["--model".into(), stt_model.display().to_string()];
    stt_args.extend(gpu_args.iter().cloned());
    let mut stt = worker::Worker::spawn(&exe("waxseal-stt"), &stt_args, std::time::Duration::from_secs(120))?;
    eprintln!("speech engine ready: {} on {} in {:.1}s", stt.ready.model, stt.ready.backend, stt.ready.load_secs);
    let mut m = model::Meeting::new("Demo call", model::MeetingSource::Imported { file_name: wav.into() }, template_id, chrono::Utc::now());
    m.speakers = vec![model::Speaker { id: "them".into(), label: "Them".into(), channel: model::Channel::Them }];
    for (i, chunk) in pcm.chunks(16_000 * 20).enumerate() {
        let offset = i as u64 * 20_000;
        let prompt = transcript::tail_for(&m, "them", 200);
        let (lang, segs) = stt.transcribe(chunk, offset, "auto", &prompt)?;
        m.language.get_or_insert(lang);
        for s in segs {
            if let Some(text) = transcript::clean_text(&s.text, s.no_speech) {
                transcript::insert_segment(
                    &mut m,
                    model::Segment { id: 0, speaker: "them".into(), start_ms: s.start_ms, end_ms: s.end_ms, text, edited: false },
                );
            }
        }
    }
    stt.shutdown();
    eprintln!("transcribed {:.0}s of audio into {} segments in {:.1}s", pcm.len() as f32 / 16_000.0, m.segments.len(), t.elapsed().as_secs_f32());

    let t = std::time::Instant::now();
    let mut llm_args = vec!["--model".into(), llm_model.display().to_string(), "--ctx".into(), ctx.to_string()];
    llm_args.extend(gpu_args.iter().cloned());
    let mut llm = worker::Worker::spawn(&exe("waxseal-llm"), &llm_args, std::time::Duration::from_secs(300))?;
    eprintln!("notes engine ready: {} on {} ({} ctx) in {:.1}s", llm.ready.model, llm.ready.backend, llm.ready.n_ctx, llm.ready.load_secs);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut tokens = 0u32;
    let mut on_tokens = |n: u32| tokens = n;
    let template = templates::find(&[], &templates::builtin(), template_id).context("template")?.clone();
    let model_name = llm.ready.model.clone();
    let mut client = worker::LlmWorker { worker: &mut llm, cancel: &cancel, temperature: 0.3, on_tokens: &mut on_tokens };
    let result = summarize::summarize(&mut client, &m, &template, &model_name, &mut |p| eprintln!("  {:?} {}/{}", p.stage, p.done, p.total), &cancel)?;
    llm.shutdown();
    eprintln!("notes written in {:.1}s", t.elapsed().as_secs_f32());
    let summary_ok = !result.summary.trim().is_empty();
    m.notes = Some(result);
    println!("{}", notes::standalone_markdown(&m, notes::Include { notes: true, transcript: true }, &template.header_note));
    if let Some(words) = flag(args, "--expect") {
        let said = m.segments.iter().map(|s| s.text.to_lowercase()).collect::<Vec<_>>().join(" ");
        let missing: Vec<&str> = words.split(',').map(str::trim).filter(|w| !w.is_empty() && !said.contains(&w.to_lowercase())).collect();
        anyhow::ensure!(missing.is_empty(), "the transcript is missing {missing:?}: {said}");
        anyhow::ensure!(summary_ok, "the notes have no summary");
        eprintln!("smoke test passed: the transcript has {words}, and the notes have a summary");
    }
    Ok(())
}

/// Downmixes interleaved 16-bit PCM to mono and resamples it to 16 kHz (linear; enough for a
/// smoke test of synthesized speech).
fn to_16k_mono(samples: &[i16], channels: usize, rate: u32) -> Vec<i16> {
    let channels = channels.max(1);
    let mono: Vec<f32> = samples.chunks(channels).map(|f| f.iter().map(|&s| s as f32).sum::<f32>() / f.len() as f32).collect();
    if rate == 16_000 || mono.is_empty() {
        return mono.into_iter().map(|s| s as i16).collect();
    }
    let step = rate as f64 / 16_000.0;
    let n = (mono.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let j = x as usize;
            let t = (x - j as f64) as f32;
            let a = mono[j];
            let b = mono.get(j + 1).copied().unwrap_or(a);
            (a + (b - a) * t) as i16
        })
        .collect()
}
