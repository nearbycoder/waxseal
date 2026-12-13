//! Resumable, checksum-verified downloads for models.
//!
//! Bytes go to `<file>.partial`; an interrupted download resumes with an HTTP `Range` request.
//! The file is renamed into place only after its SHA-256 matches the registry. The request
//! carries a generic user agent and nothing that identifies the user.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::engines::ModelSpec;

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("download cancelled")]
    Cancelled,
    #[error("couldn't reach the download server: {0}")]
    Network(String),
    #[error("the download server answered {0}")]
    Status(u16),
    #[error("the downloaded file didn't match its checksum, so it was discarded")]
    Checksum,
    #[error("not enough disk space or the folder isn't writable: {0}")]
    Io(#[from] std::io::Error),
}

pub fn user_agent() -> String {
    format!("Waxseal/{}", env!("CARGO_PKG_VERSION"))
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .user_agent(user_agent())
        .max_redirects(10)
        .build()
        .into()
}

/// Where a model lives once downloaded.
pub fn model_path(dir: &Path, spec: &ModelSpec) -> PathBuf {
    dir.join(spec.file)
}

pub fn is_installed(dir: &Path, spec: &ModelSpec) -> bool {
    fs::metadata(model_path(dir, spec)).map(|m| m.len() == spec.bytes).unwrap_or(false)
}

fn hash_file(path: &Path, hasher: &mut Sha256, buf: &mut [u8], cancel: &AtomicBool) -> Result<u64, DownloadError> {
    let mut f = File::open(path)?;
    let mut total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let n = f.read(buf)?;
        if n == 0 {
            return Ok(total);
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
}

/// Verifies an installed file against the registry (used after copying models in by hand).
pub fn verify_file(path: &Path, sha256: &str, cancel: &AtomicBool) -> Result<bool, DownloadError> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    hash_file(path, &mut hasher, &mut buf, cancel)?;
    Ok(hex::encode(hasher.finalize()).eq_ignore_ascii_case(sha256))
}

/// Downloads `spec` into `dir`, reporting `(downloaded, total)` as it goes. Returns the final
/// path. Safe to call again after a failure or cancel: it resumes.
pub fn download(dir: &Path, spec: &ModelSpec, mut progress: impl FnMut(u64, u64), cancel: &AtomicBool) -> Result<PathBuf, DownloadError> {
    download_from(spec.url, dir, spec.file, spec.sha256, spec.bytes, &mut progress, cancel)
}

pub fn download_from(
    url: &str,
    dir: &Path,
    file: &str,
    sha256: &str,
    expected: u64,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, DownloadError> {
    fs::create_dir_all(dir)?;
    let dest = dir.join(file);
    if fs::metadata(&dest).map(|m| m.len() == expected).unwrap_or(false) {
        progress(expected, expected);
        return Ok(dest);
    }
    let partial = dir.join(format!("{file}.partial"));
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut have = match hash_file(&partial, &mut hasher, &mut buf, cancel) {
        Ok(n) => n,
        Err(DownloadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e),
    };
    if have > expected {
        fs::remove_file(&partial)?;
        hasher = Sha256::new();
        have = 0;
    }
    if have < expected {
        let agent = agent();
        let mut req = agent.get(url);
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let resp = req.call().map_err(|e| DownloadError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let content_len = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|s| s.trim().parse::<u64>().ok());
        let mut out = match status {
            206 if have > 0 => {
                // Verify the server honoured the exact starting offset and total length before appending.
                if let Some(cr) = resp.headers().get("content-range").and_then(|v| v.to_str().ok()) {
                    let cr = cr.trim();
                    let want = format!("bytes {have}-");
                    let total_ok = cr.rsplit_once('/').and_then(|(_, tot)| tot.parse::<u64>().ok()).is_none_or(|tot| tot == expected);
                    if !cr.starts_with(&want) || !total_ok {
                        let _ = fs::remove_file(&partial);
                        return Err(DownloadError::Network(format!("unexpected Content-Range: {cr}")));
                    }
                }
                if let Some(cl) = content_len
                    && cl != expected - have
                {
                    let _ = fs::remove_file(&partial);
                    return Err(DownloadError::Checksum);
                }
                OpenOptions::new().append(true).open(&partial)?
            }
            200 => {
                if let Some(cl) = content_len
                    && cl != expected
                {
                    let _ = fs::remove_file(&partial);
                    return Err(DownloadError::Checksum);
                }
                // The server ignored the range: start over.
                hasher = Sha256::new();
                have = 0;
                File::create(&partial)?
            }
            416 if have > 0 => {
                // Nothing left to fetch, or a stale partial: start over next time.
                fs::remove_file(&partial)?;
                return Err(DownloadError::Status(416));
            }
            s => return Err(DownloadError::Status(s)),
        };
        let mut reader = resp.into_body().into_reader();
        let mut last_report = 0u64;
        progress(have, expected);
        loop {
            if cancel.load(Ordering::Relaxed) {
                out.flush()?;
                return Err(DownloadError::Cancelled);
            }
            let n = reader.read(&mut buf).map_err(|e| DownloadError::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            have += n as u64;
            if have > expected {
                drop(out);
                fs::remove_file(&partial)?;
                return Err(DownloadError::Checksum);
            }
            if have - last_report >= 1 << 20 || have == expected {
                last_report = have;
                progress(have, expected);
            }
        }
        out.sync_all()?;
    }
    if have != expected {
        return Err(DownloadError::Network(format!("connection closed after {have} of {expected} bytes")));
    }
    if !hex::encode(hasher.finalize()).eq_ignore_ascii_case(sha256) {
        fs::remove_file(&partial)?;
        return Err(DownloadError::Checksum);
    }
    fs::rename(&partial, &dest)?;
    progress(expected, expected);
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// A one-file HTTP server that honours `Range`, for testing resume and verification.
    fn serve(body: Vec<u8>, requests: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(requests) {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut start = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        start = r.trim().trim_end_matches('-').parse().unwrap();
                    }
                }
                let part = &body[start..];
                let head = if start > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                        part.len(),
                        start,
                        body.len() - 1,
                        body.len()
                    )
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", part.len())
                };
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(part);
            }
        });
        format!("http://{addr}/model.bin")
    }

    #[test]
    fn downloads_verifies_and_resumes() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let sha = hex::encode(Sha256::digest(&body));
        let dir = tempfile::tempdir().unwrap();
        // A partial file from an earlier, interrupted attempt.
        fs::write(dir.path().join("model.bin.partial"), &body[..100_000]).unwrap();
        let url = serve(body.clone(), 1);
        let mut seen = Vec::new();
        let path = download_from(&url, dir.path(), "model.bin", &sha, body.len() as u64, &mut |a, b| seen.push((a, b)), &AtomicBool::new(false)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), body);
        assert_eq!(seen.first().unwrap().0, 100_000, "resumed from the partial file");
        assert_eq!(*seen.last().unwrap(), (300_000, 300_000));
        assert!(!dir.path().join("model.bin.partial").exists());
    }

    #[test]
    fn rejects_a_bad_checksum() {
        let body = vec![7u8; 50_000];
        let dir = tempfile::tempdir().unwrap();
        let url = serve(body.clone(), 1);
        let err = download_from(&url, dir.path(), "m.bin", &"0".repeat(64), body.len() as u64, &mut |_, _| {}, &AtomicBool::new(false)).unwrap_err();
        assert!(matches!(err, DownloadError::Checksum));
        assert!(!dir.path().join("m.bin").exists());
        assert!(!dir.path().join("m.bin.partial").exists());
    }

    #[test]
    fn honours_cancel() {
        let body = vec![1u8; 2_000_000];
        let sha = hex::encode(Sha256::digest(&body));
        let dir = tempfile::tempdir().unwrap();
        let url = serve(body.clone(), 1);
        let cancel = AtomicBool::new(true);
        let err = download_from(&url, dir.path(), "m.bin", &sha, body.len() as u64, &mut |_, _| {}, &cancel).unwrap_err();
        assert!(matches!(err, DownloadError::Cancelled));
    }

    #[test]
    fn rejects_mismatched_content_length_immediately() {
        let body = vec![3u8; 4096];
        let sha = hex::encode(Sha256::digest(&body));
        let dir = tempfile::tempdir().unwrap();
        let url = serve(body, 1);
        let err = download_from(&url, dir.path(), "m.bin", &sha, 8192, &mut |_, _| {}, &AtomicBool::new(false)).unwrap_err();
        assert!(matches!(err, DownloadError::Checksum));
        assert!(!dir.path().join("m.bin.partial").exists());
    }
}
