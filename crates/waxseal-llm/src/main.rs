//! `waxseal-llm` — the notes engine. A child process of the app: it loads one GGUF model with
//! llama.cpp and answers chat completions over stdin/stdout (`waxseal_core::ipc`). Running in
//! its own process keeps model memory and GPU driver faults away from the app and recordings.
//!
//! ```text
//! waxseal-llm --model <file.gguf> [--ctx 8192] [--threads 6] [--no-gpu]
//! ```

use std::fmt::Write as _;
use std::io::{self, BufReader};
use std::num::NonZeroU32;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaChatTemplate, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::data::LlamaTokenData;
use llama_cpp_2::token::data_array::LlamaTokenDataArray;
use waxseal_core::ipc::{self, ChatMessage, Reply, Request};

struct Args {
    model: String,
    ctx: u32,
    threads: i32,
    gpu: bool,
}

fn parse_args() -> Result<Args> {
    let mut args = Args { model: String::new(), ctx: 8192, threads: 4, gpu: true };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--model" => args.model = it.next().context("--model needs a path")?,
            "--ctx" => args.ctx = it.next().context("--ctx needs a number")?.parse()?,
            "--threads" => args.threads = it.next().context("--threads needs a number")?.parse()?,
            "--no-gpu" => args.gpu = false,
            "--version" => {
                println!("waxseal-llm {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other => return Err(anyhow!("unknown argument {other}")),
        }
    }
    if args.model.is_empty() {
        return Err(anyhow!("--model is required"));
    }
    args.threads = args.threads.max(1);
    args.ctx = args.ctx.max(256);
    Ok(args)
}

/// What the notes engine actually runs on: the GPU ggml found, as "Metal", "Vulkan (device)" and
/// so on, or the CPU when the GPU is off or this build or computer has none.
fn backend_name(gpu: bool) -> String {
    use llama_cpp_2::LlamaBackendDeviceType as Kind;
    if !gpu {
        return "CPU".into();
    }
    let devices = llama_cpp_2::list_llama_ggml_backend_devices();
    match devices.iter().find(|d| matches!(d.device_type, Kind::Gpu | Kind::IntegratedGpu)) {
        // ggml calls Metal "MTL"; there's only ever the one Mac GPU, so the name is enough.
        Some(d) if d.backend == "MTL" || d.backend == "Metal" => "Metal".into(),
        Some(d) if d.description.trim().is_empty() => d.backend.clone(),
        Some(d) => format!("{} ({})", d.backend, d.description.trim()),
        None => "CPU".into(),
    }
}

/// ChatML, which every model in the registry (Qwen3) uses, for when the GGUF's template
/// can't be applied.
fn chatml(messages: &[ChatMessage]) -> String {
    let cap: usize = messages.iter().map(|m| m.role.len() + m.content.len() + 28).sum::<usize>() + 24;
    let mut s = String::with_capacity(cap);
    for m in messages {
        let _ = write!(s, "<|im_start|>{}\n{}<|im_end|>\n", m.role, m.content);
    }
    s.push_str("<|im_start|>assistant\n");
    s
}

fn render_prompt(model: &LlamaModel, template: Option<&LlamaChatTemplate>, messages: &[ChatMessage]) -> String {
    if let Some(tmpl) = template
        && let Some(chat) = messages.iter().map(|m| LlamaChatMessage::new(m.role.clone(), m.content.clone()).ok()).collect::<Option<Vec<_>>>()
        && let Ok(rendered) = model.apply_chat_template(tmpl, &chat, true)
    {
        return rendered;
    }
    chatml(messages)
}

const N_BATCH: u32 = 512;

struct Session<'a, 'b> {
    model: &'a LlamaModel,
    template: Option<&'b LlamaChatTemplate>,
    ctx: &'b mut LlamaContext<'a>,
    batch: &'b mut LlamaBatch<'a>,
    n_ctx: u32,
}

fn complete(
    s: &mut Session<'_, '_>,
    stdout: &mut io::StdoutLock<'_>,
    id: u64,
    messages: &[ChatMessage],
    max_tokens: u32,
    temperature: f32,
    grammar: Option<&str>,
) -> Result<Reply> {
    let started = Instant::now();
    let prompt = render_prompt(s.model, s.template, messages);
    let vocab = s.model.vocab();
    let tokens = vocab.tokenize(prompt.as_bytes(), true, true);
    if tokens.is_empty() {
        return Err(anyhow!("prompt tokenized to zero tokens"));
    }
    if tokens.len() as u32 + max_tokens > s.n_ctx {
        return Err(anyhow!("prompt of {} tokens plus {max_tokens} to generate exceeds the {}-token context", tokens.len(), s.n_ctx));
    }
    // Reuse the allocated KV cache across consecutive map-reduce calls, clearing it cleanly.
    s.ctx.clear_kv_cache();

    let last = tokens.len() - 1;
    for (start, chunk) in tokens.chunks(N_BATCH as usize).enumerate().map(|(i, c)| (i * N_BATCH as usize, c)) {
        s.batch.clear();
        for (j, t) in chunk.iter().enumerate() {
            let pos = start + j;
            s.batch.add(*t, pos as i32, &[0], pos == last)?;
        }
        s.ctx.decode(s.batch).context("reading the prompt")?;
    }

    // The grammar is checked lazily, as llama.cpp's own sampler does: sample as usual, test
    // only the chosen token against the grammar, and run the grammar over the whole
    // vocabulary (~150k tokens) only when that token is rejected. Running it over every
    // token at every step made notes take minutes on modest CPUs.
    let mut grammar_sampler = match grammar {
        Some(g) => Some(LlamaSampler::grammar(s.model, g, "root").map_err(|e| anyhow!("invalid grammar: {e:?}"))?),
        None => None,
    };
    let mut sampler = if temperature <= 0.01 {
        LlamaSampler::chain_simple([LlamaSampler::greedy()])
    } else {
        LlamaSampler::chain_simple([LlamaSampler::top_k(40), LlamaSampler::top_p(0.9, 1), LlamaSampler::temp(temperature), LlamaSampler::dist(0x5eed)])
    };

    let mut out: Vec<u8> = Vec::with_capacity(max_tokens as usize * 4);
    let mut one = LlamaTokenDataArray::new(vec![LlamaTokenData::new(tokens[0], 1.0, 0.0)], false);
    let mut n_cur = tokens.len() as i32;
    let mut generated = 0u32;
    while generated < max_tokens {
        let idx = s.batch.n_tokens() - 1;
        let mut candidates = s.ctx.token_data_array_ith(idx);
        sampler.apply(&mut candidates);
        let mut token = candidates.selected_token().context("the sampler chose no token")?;
        if let Some(g) = grammar_sampler.as_mut() {
            one.data[0] = LlamaTokenData::new(token, 1.0, 0.0);
            one.selected = None;
            one.sorted = false;
            g.apply(&mut one);
            if !one.data[0].logit().is_finite() {
                let mut all = s.ctx.token_data_array_ith(idx);
                g.apply(&mut all);
                sampler.apply(&mut all);
                token = all.selected_token().context("the grammar allows no token here")?;
            }
            g.accept(token);
        }
        sampler.accept(token);
        if vocab.is_eog(token) {
            break;
        }
        out.extend_from_slice(&vocab.token_to_piece(token, false, None));
        generated += 1;
        if generated.is_multiple_of(32) {
            ipc::write_reply(stdout, &Reply::Progress { id, tokens: generated })?;
        }
        s.batch.clear();
        s.batch.add(token, n_cur, &[0], true)?;
        n_cur += 1;
        s.ctx.decode(s.batch).context("generating")?;
    }
    let text = String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    Ok(Reply::Completed { id, text, prompt_tokens: tokens.len() as u32, completion_tokens: generated, secs: started.elapsed().as_secs_f32() })
}

fn main() {
    if let Err(e) = run() {
        let _ = ipc::write_reply(&mut io::stdout().lock(), &Reply::Error { id: None, message: format!("{e:#}") });
        eprintln!("waxseal-llm: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args = parse_args()?;
    let started = Instant::now();
    let mut backend = LlamaBackend::init()?;
    if std::env::var_os("WAXSEAL_ENGINE_LOG").is_none() {
        backend.void_logs();
    }
    let gpu_layers = if args.gpu { 999 } else { 0 };
    let params = LlamaModelParams::default().with_n_gpu_layers(gpu_layers);
    let model = LlamaModel::load_from_file(&backend, &args.model, &params).with_context(|| format!("loading {}", args.model))?;
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(args.ctx))
        .with_n_batch(N_BATCH)
        .with_n_ubatch(N_BATCH)
        .with_n_threads(args.threads)
        .with_n_threads_batch(args.threads);
    let mut ctx = model.new_context(&backend, ctx_params).context("creating the model context")?;
    let mut batch = LlamaBatch::new(N_BATCH as usize, 1);
    let template = model.chat_template(None).ok();
    let name = std::path::Path::new(&args.model).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut stdout = io::stdout().lock();
    ipc::write_reply(
        &mut stdout,
        &Reply::Ready { model: name, backend: backend_name(args.gpu), n_ctx: args.ctx, load_secs: started.elapsed().as_secs_f32() },
    )?;
    let mut stdin = BufReader::new(io::stdin().lock());
    while let Some((req, _)) = ipc::read_request(&mut stdin)? {
        match req {
            Request::Complete { id, messages, max_tokens, temperature, grammar } => {
                let mut session = Session { model: &model, template: template.as_ref(), ctx: &mut ctx, batch: &mut batch, n_ctx: args.ctx };
                let reply = complete(&mut session, &mut stdout, id, &messages, max_tokens, temperature, grammar.as_deref())
                    .unwrap_or_else(|e| Reply::Error { id: Some(id), message: format!("{e:#}") });
                ipc::write_reply(&mut stdout, &reply)?;
            }
            Request::Shutdown => break,
            Request::Transcribe { id, .. } => {
                ipc::write_reply(&mut stdout, &Reply::Error { id: Some(id), message: "this is the notes engine".into() })?;
            }
        }
    }
    Ok(())
}
