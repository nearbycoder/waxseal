//! Running an engine worker (`waxseal-stt` / `waxseal-llm`) as a child process.
//!
//! The client writes framed requests to the child's stdin and a reader thread turns its stdout
//! into [`Reply`] values. If the child exits or crashes, calls fail with
//! [`WorkerError::Exited`] carrying the tail of its stderr, and the owner starts a new one —
//! the app never shares an address space with whisper.cpp or llama.cpp.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::ipc::{self, ChatMessage, Reply, Request, TranscribedSegment};
use crate::summarize::Llm;

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error("couldn't start the engine ({0}): {1}")]
    Spawn(String, String),
    #[error("the engine stopped unexpectedly{0}")]
    Exited(String),
    #[error("the engine took too long to respond")]
    Timeout,
    #[error("{0}")]
    Engine(String),
    #[error("cancelled")]
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadyInfo {
    pub model: String,
    pub backend: String,
    pub n_ctx: u32,
    pub load_secs: f32,
}

pub struct Worker {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    replies: Receiver<Reply>,
    stderr: Arc<Mutex<VecDeque<String>>>,
    pub ready: ReadyInfo,
    next_id: u64,
}

/// The directory holding the app's executables, where the workers live beside it
/// (`Waxseal.app/Contents/MacOS`, the install folder on Windows, `/usr/lib/waxseal` or the
/// AppImage's `usr/bin` on Linux).
pub fn sibling_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    let candidates = [dir.join(&file), dir.join("../lib/waxseal").join(&file), dir.join("..").join(&file)];
    candidates.into_iter().find(|p| p.is_file())
}

fn tail(stderr: &Arc<Mutex<VecDeque<String>>>) -> String {
    let Ok(q) = stderr.lock() else {
        return String::new();
    };
    let cap: usize = q.iter().map(|l| l.len() + 1).sum();
    let mut out = String::with_capacity(cap + 2);
    for l in q.iter() {
        let trimmed = l.trim();
        if trimmed.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push_str(": ");
        } else {
            out.push('\n');
        }
        out.push_str(trimmed);
    }
    out
}

impl Worker {
    /// Starts `exe` with `args` and waits up to `load_timeout` for it to report it's ready.
    pub fn spawn(exe: &Path, args: &[String], load_timeout: Duration) -> Result<Worker, WorkerError> {
        let mut cmd = Command::new(exe);
        cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }
        let mut child = cmd.spawn().map_err(|e| WorkerError::Spawn(exe.display().to_string(), e.to_string()))?;
        let stdin = BufWriter::with_capacity(32 * 1024, child.stdin.take().expect("piped stdin"));
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr_pipe = child.stderr.take().expect("piped stderr");
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("waxseal-worker-out".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if let Some(reply) = ipc::parse_reply(&line)
                                && tx.send(reply).is_err()
                            {
                                break;
                            }
                        }
                    }
                }
            })
            .map_err(|e| WorkerError::Spawn("reader".into(), e.to_string()))?;
        let stderr = Arc::new(Mutex::new(VecDeque::with_capacity(12)));
        let sink = stderr.clone();
        std::thread::Builder::new()
            .name("waxseal-worker-err".into())
            .spawn(move || {
                let mut reader = BufReader::new(stderr_pipe);
                let mut buf = Vec::new();
                loop {
                    buf.clear();
                    match reader.by_ref().take(4096).read_until(b'\n', &mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if let Ok(mut q) = sink.lock() {
                                q.push_back(String::from_utf8_lossy(&buf).trim_end().to_owned());
                                while q.len() > 12 {
                                    q.pop_front();
                                }
                            }
                        }
                    }
                }
            })
            .map_err(|e| WorkerError::Spawn("stderr".into(), e.to_string()))?;

        let ready = match rx.recv_timeout(load_timeout) {
            Ok(Reply::Ready { model, backend, n_ctx, load_secs }) => ReadyInfo { model, backend, n_ctx, load_secs },
            Ok(Reply::Error { message, .. }) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(WorkerError::Engine(message));
            }
            Ok(other) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(WorkerError::Engine(format!("unexpected first message {other:?}")));
            }
            Err(RecvTimeoutError::Timeout) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(WorkerError::Timeout);
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = child.wait();
                return Err(WorkerError::Exited(tail(&stderr)));
            }
        };
        Ok(Worker { child, stdin, replies: rx, stderr, ready, next_id: 1 })
    }

    fn id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn send(&mut self, req: &Request, pcm: Option<&[i16]>) -> Result<(), WorkerError> {
        ipc::write_request(&mut self.stdin, req, pcm).map_err(|_| WorkerError::Exited(tail(&self.stderr)))
    }

    fn wait(&mut self, id: u64, timeout: Duration, cancel: Option<&AtomicBool>, progress: &mut dyn FnMut(u32)) -> Result<Reply, WorkerError> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                // The only way to stop llama.cpp mid-generation is to stop the process.
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(WorkerError::Cancelled);
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(WorkerError::Timeout);
            }
            match self.replies.recv_timeout(left.min(Duration::from_millis(200))) {
                Ok(Reply::Progress { id: pid, tokens }) if pid == id => progress(tokens),
                Ok(Reply::Error { id: Some(eid), message }) if eid == id => return Err(WorkerError::Engine(message)),
                Ok(Reply::Error { id: None, message }) => return Err(WorkerError::Engine(message)),
                Ok(r @ (Reply::Transcribed { .. } | Reply::Completed { .. })) => match &r {
                    Reply::Transcribed { id: rid, .. } | Reply::Completed { id: rid, .. } if *rid == id => {
                        return Ok(r);
                    }
                    _ => {}
                },
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    let _ = self.child.wait();
                    return Err(WorkerError::Exited(tail(&self.stderr)));
                }
            }
        }
    }

    /// Transcribes 16 kHz mono PCM; times in the result are offset by `offset_ms`.
    pub fn transcribe(&mut self, pcm: &[i16], offset_ms: u64, language: &str, prompt: &str) -> Result<(String, Vec<TranscribedSegment>), WorkerError> {
        let id = self.id();
        self.send(&Request::Transcribe { id, offset_ms, language: language.into(), prompt: prompt.into(), pcm_bytes: pcm.len() * 2 }, Some(pcm))?;
        // Generous: even a slow CPU transcribes 30 s of audio in well under two minutes.
        match self.wait(id, Duration::from_secs(180), None, &mut |_| {})? {
            Reply::Transcribed { language, segments, .. } => Ok((language, segments)),
            _ => Err(WorkerError::Engine("unexpected reply".into())),
        }
    }

    pub fn complete(
        &mut self,
        messages: &[ChatMessage],
        grammar: Option<&str>,
        max_tokens: u32,
        temperature: f32,
        cancel: Option<&AtomicBool>,
        progress: &mut dyn FnMut(u32),
    ) -> Result<String, WorkerError> {
        let id = self.id();
        self.send(&Request::Complete { id, messages: messages.to_vec(), max_tokens, temperature, grammar: grammar.map(str::to_owned) }, None)?;
        match self.wait(id, Duration::from_secs(1800), cancel, progress)? {
            Reply::Completed { text, .. } => Ok(text),
            _ => Err(WorkerError::Engine("unexpected reply".into())),
        }
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn shutdown(mut self) {
        let _ = ipc::write_request(&mut self.stdin, &Request::Shutdown, None);
        // Check quickly at first so well-behaved workers exit without waiting a full 50 ms tick.
        for i in 0..28 {
            if !self.is_alive() {
                return;
            }
            std::thread::sleep(Duration::from_millis(if i < 10 { 10 } else { 50 }));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.is_alive() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The notes worker as a [`Llm`] for the summarizer.
pub struct LlmWorker<'a> {
    pub worker: &'a mut Worker,
    pub cancel: &'a AtomicBool,
    pub temperature: f32,
    pub on_tokens: &'a mut dyn FnMut(u32),
}

impl Llm for LlmWorker<'_> {
    fn complete(&mut self, messages: &[ChatMessage], grammar: Option<&str>, max_tokens: u32) -> Result<String, String> {
        self.worker.complete(messages, grammar, max_tokens, self.temperature, Some(self.cancel), self.on_tokens).map_err(|e| e.to_string())
    }
    fn n_ctx(&self) -> u32 {
        self.worker.ready.n_ctx
    }
}
