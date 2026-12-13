//! The protocol between the app and its engine workers (`waxseal-stt`, `waxseal-llm`).
//!
//! The workers are child processes so that whisper.cpp and llama.cpp (and their GPU drivers)
//! can crash or run out of memory without taking the app — or a recording — down with them,
//! and so their two copies of ggml never share a binary.
//!
//! Framing on stdin: one line of JSON (a [`Request`]), followed, when the request says so, by
//! exactly `pcm_bytes` bytes of little-endian `i16` mono samples at 16 kHz. Replies on stdout
//! are one JSON [`Reply`] per line. Logs go to stderr.

use std::io::{self, BufRead, Read, Write};

use serde::{Deserialize, Serialize};

pub const SAMPLE_RATE: u32 = 16_000;
/// Cap on a single JSON request line (8 MiB) so malformed input cannot exhaust memory.
const MAX_REQUEST_LINE: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// STT: transcribe the PCM that follows.
    Transcribe {
        id: u64,
        /// Where these samples start in the meeting, so returned times are absolute.
        offset_ms: u64,
        /// `auto` or an ISO 639-1 code.
        language: String,
        /// Vocabulary and the end of the previous text, to bias spelling and continuity.
        prompt: String,
        pcm_bytes: usize,
    },
    /// LLM: one chat completion.
    Complete {
        id: u64,
        messages: Vec<ChatMessage>,
        max_tokens: u32,
        temperature: f32,
        /// A GBNF grammar the output must match (see `gbnf`), or `None` for free text.
        grammar: Option<String>,
    },
    /// Both: exit after finishing the current request.
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(c: impl Into<String>) -> Self {
        Self { role: "system".into(), content: c.into() }
    }
    pub fn user(c: impl Into<String>) -> Self {
        Self { role: "user".into(), content: c.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TranscribedSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// Whisper's probability that the segment is not speech.
    pub no_speech: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    /// Sent once the model is loaded.
    Ready {
        model: String,
        /// The accelerator in use, e.g. `Metal`, `Vulkan (NVIDIA GeForce RTX 4070)`, `CPU`.
        backend: String,
        /// LLM only: the context window in tokens.
        #[serde(default)]
        n_ctx: u32,
        /// Seconds the model took to load.
        load_secs: f32,
    },
    Transcribed {
        id: u64,
        language: String,
        segments: Vec<TranscribedSegment>,
        secs: f32,
    },
    /// LLM progress: tokens generated so far.
    Progress {
        id: u64,
        tokens: u32,
    },
    Completed {
        id: u64,
        text: String,
        prompt_tokens: u32,
        completion_tokens: u32,
        secs: f32,
    },
    Error {
        id: Option<u64>,
        message: String,
    },
}

pub fn write_request(w: &mut impl Write, req: &Request, pcm: Option<&[i16]>) -> io::Result<()> {
    let mut line = Vec::with_capacity(256);
    serde_json::to_writer(&mut line, req).map_err(io::Error::other)?;
    line.push(b'\n');
    w.write_all(&line)?;
    if let Some(pcm) = pcm {
        // Stream PCM bytes through a fixed stack buffer to avoid allocating a full byte copy.
        let mut buf = [0u8; 16 * 1024];
        for chunk in pcm.chunks(buf.len() / 2) {
            for (dst, &sample) in buf.as_chunks_mut::<2>().0.iter_mut().zip(chunk) {
                *dst = sample.to_le_bytes();
            }
            w.write_all(&buf[..chunk.len() * 2])?;
        }
    }
    w.flush()
}

/// Reads one request (and its PCM payload, if any). `Ok(None)` at end of input.
pub fn read_request(r: &mut impl BufRead) -> io::Result<Option<(Request, Vec<i16>)>> {
    let mut raw = Vec::new();
    loop {
        raw.clear();
        let n = r.by_ref().take(MAX_REQUEST_LINE + 1).read_until(b'\n', &mut raw)?;
        if n == 0 {
            return Ok(None);
        }
        if raw.len() as u64 > MAX_REQUEST_LINE {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "request line too long"));
        }
        if raw.iter().any(|b| !b.is_ascii_whitespace()) {
            break;
        }
    }
    let line = std::str::from_utf8(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let req: Request = serde_json::from_str(line.trim()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let pcm = match &req {
        Request::Transcribe { pcm_bytes, .. } => {
            if *pcm_bytes > 64 * 1024 * 1024 || pcm_bytes % 2 != 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "bad pcm length"));
            }
            let total_samples = *pcm_bytes / 2;
            let mut samples = Vec::with_capacity(total_samples);
            let mut buf = [0u8; 16 * 1024];
            let mut rem = *pcm_bytes;
            while rem > 0 {
                let take = rem.min(buf.len());
                r.read_exact(&mut buf[..take])?;
                for pair in buf[..take].as_chunks::<2>().0 {
                    samples.push(i16::from_le_bytes(*pair));
                }
                rem -= take;
            }
            samples
        }
        _ => Vec::new(),
    };
    Ok(Some((req, pcm)))
}

pub fn write_reply(w: &mut impl Write, reply: &Reply) -> io::Result<()> {
    let mut line = Vec::with_capacity(256);
    serde_json::to_writer(&mut line, reply).map_err(io::Error::other)?;
    line.push(b'\n');
    w.write_all(&line)?;
    w.flush()
}

pub fn parse_reply(line: &str) -> Option<Reply> {
    serde_json::from_str(line.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip_with_pcm() {
        let mut buf = Vec::new();
        let pcm: Vec<i16> = vec![0, 1, -1, i16::MAX, i16::MIN];
        write_request(
            &mut buf,
            &Request::Transcribe { id: 7, offset_ms: 1000, language: "auto".into(), prompt: "Okonkwo".into(), pcm_bytes: pcm.len() * 2 },
            Some(&pcm),
        )
        .unwrap();
        write_request(&mut buf, &Request::Shutdown, None).unwrap();
        let mut r = io::BufReader::new(&buf[..]);
        let (req, got) = read_request(&mut r).unwrap().unwrap();
        assert!(matches!(req, Request::Transcribe { id: 7, .. }));
        assert_eq!(got, pcm);
        let (req, got) = read_request(&mut r).unwrap().unwrap();
        assert_eq!(req, Request::Shutdown);
        assert!(got.is_empty());
        assert!(read_request(&mut r).unwrap().is_none());
    }

    #[test]
    fn replies_parse() {
        let mut buf = Vec::new();
        write_reply(&mut buf, &Reply::Progress { id: 1, tokens: 12 }).unwrap();
        assert_eq!(parse_reply(std::str::from_utf8(&buf).unwrap()), Some(Reply::Progress { id: 1, tokens: 12 }));
        assert_eq!(parse_reply("garbage"), None);
    }
}
