//! Encryption at rest.
//!
//! - **Records** (meetings, the library, settings): XChaCha20-Poly1305 with a random 24-byte
//!   nonce per write. File layout: `b"WXS1"`, kind byte, 3 reserved bytes, nonce, ciphertext.
//!   The 8-byte header and the record id are authenticated as associated data, so a file can't
//!   be swapped for another record's.
//! - **Audio streams**: the STREAM construction (Hoang, Reyhanitabar, Rogaway, Vizár) over
//!   XChaCha20-Poly1305: the nonce is a random 19-byte prefix, a 4-byte big-endian chunk counter
//!   and a 1-byte last-chunk flag. Each chunk is sealed and flushed on its own, so a crash loses
//!   at most the chunk being written, and chunks can't be reordered, dropped or truncated
//!   without detection (a missing final chunk is reported, not hidden).
//! - **Passcodes**: Argon2id derives a key-encryption key that wraps the vault's data key.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
pub const TAG_LEN: usize = 16;
const RECORD_MAGIC: &[u8; 4] = b"WXS1";
const RECORD_HEADER_LEN: usize = 8;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("the data could not be decrypted (wrong key, or the file was damaged or altered)")]
    Decrypt,
    #[error("not a Waxseal encrypted file")]
    BadFormat,
    #[error("unexpected record kind")]
    WrongKind,
    #[error("key derivation failed: {0}")]
    Kdf(String),
    #[error("the system random number generator failed")]
    Random,
}

/// The vault's data key. Zeroed on drop; never serialised except wrapped.
#[derive(Clone)]
pub struct DataKey(Zeroizing<[u8; KEY_LEN]>);

impl DataKey {
    pub fn generate() -> Result<Self, CryptoError> {
        Ok(Self(Zeroizing::new(random_array()?)))
    }

    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        let arr: [u8; KEY_LEN] = bytes.try_into().ok()?;
        Some(Self::from_bytes(arr))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(&Key::from(*self.0))
    }
}

impl std::fmt::Debug for DataKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DataKey(..)")
    }
}

pub fn random_array<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).map_err(|_| CryptoError::Random)?;
    Ok(out)
}

/// Seals `plaintext` with a fresh random nonce: `nonce || ciphertext`.
pub fn seal(key: &DataKey, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let nonce: [u8; NONCE_LEN] = random_array()?;
    let ct = key
        .cipher()
        .encrypt(&XNonce::from(nonce), Payload { msg: plaintext, aad })
        .map_err(|_| CryptoError::Decrypt)?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Opens `nonce || ciphertext` produced by [`seal`].
pub fn open(key: &DataKey, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if sealed.len() < NONCE_LEN + TAG_LEN {
        return Err(CryptoError::BadFormat);
    }
    let (nonce, ct) = sealed.split_at(NONCE_LEN);
    let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| CryptoError::BadFormat)?;
    key.cipher().decrypt(&XNonce::from(nonce), Payload { msg: ct, aad }).map_err(|_| CryptoError::Decrypt)
}

/// What a record file holds. The byte is part of the authenticated header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RecordKind {
    Meeting = 1,
    Library = 2,
    KeyCheck = 3,
    Export = 4,
}

fn record_header(kind: RecordKind) -> [u8; RECORD_HEADER_LEN] {
    let mut h = [0u8; RECORD_HEADER_LEN];
    h[..4].copy_from_slice(RECORD_MAGIC);
    h[4] = kind as u8;
    h
}

fn record_aad(header: &[u8], id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(header.len() + id.len() + 1);
    aad.extend_from_slice(header);
    aad.push(0);
    aad.extend_from_slice(id.as_bytes());
    aad
}

/// Seals a record file body (header + nonce + ciphertext).
pub fn seal_record(key: &DataKey, kind: RecordKind, id: &str, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let header = record_header(kind);
    let body = seal(key, &record_aad(&header, id), plaintext)?;
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(&body);
    Ok(out)
}

pub fn open_record(key: &DataKey, kind: RecordKind, id: &str, file: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if file.len() < RECORD_HEADER_LEN || &file[..4] != RECORD_MAGIC {
        return Err(CryptoError::BadFormat);
    }
    if file[4] != kind as u8 {
        return Err(CryptoError::WrongKind);
    }
    let (header, body) = file.split_at(RECORD_HEADER_LEN);
    open(key, &record_aad(header, id), body)
}

// ---------------------------------------------------------------------------------------------
// Passcode key derivation

/// Argon2id cost parameters, stored beside the wrapped key so they can be raised later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    /// Memory in KiB.
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl KdfParams {
    /// 64 MiB, 3 passes, 1 lane: about 0.3–0.6 s on a laptop, OWASP's Argon2id floor ×3.
    pub const DEFAULT: KdfParams = KdfParams { m_cost: 64 * 1024, t_cost: 3, p_cost: 1 };
    /// For tests only.
    pub const FAST_INSECURE: KdfParams = KdfParams { m_cost: 256, t_cost: 1, p_cost: 1 };
}

pub fn derive_key(passcode: &str, salt: &[u8], params: KdfParams) -> Result<DataKey, CryptoError> {
    let p = Params::new(params.m_cost, params.t_cost, params.p_cost, Some(KEY_LEN)).map_err(|e| CryptoError::Kdf(e.to_string()))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, p);
    let mut out = [0u8; KEY_LEN];
    let mut pass = passcode.as_bytes().to_vec();
    let result = argon.hash_password_into(&pass, salt, &mut out).map_err(|e| CryptoError::Kdf(e.to_string()));
    pass.zeroize();
    result?;
    let key = DataKey::from_bytes(out);
    out.zeroize();
    Ok(key)
}

// ---------------------------------------------------------------------------------------------
// Audio streams

pub const STREAM_MAGIC: &[u8; 4] = b"WXA1";
pub const STREAM_PREFIX_LEN: usize = 19;
/// Magic, version, sample rate (u32 LE), channels, 2 reserved, nonce prefix.
pub const STREAM_HEADER_LEN: usize = 4 + 1 + 4 + 1 + 2 + STREAM_PREFIX_LEN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    pub sample_rate: u32,
    pub channels: u8,
}

fn stream_nonce(prefix: &[u8; STREAM_PREFIX_LEN], counter: u32, last: bool) -> XNonce {
    let mut n = [0u8; NONCE_LEN];
    n[..STREAM_PREFIX_LEN].copy_from_slice(prefix);
    n[STREAM_PREFIX_LEN..STREAM_PREFIX_LEN + 4].copy_from_slice(&counter.to_be_bytes());
    n[NONCE_LEN - 1] = u8::from(last);
    XNonce::from(n)
}

/// Writes a sealed stream into any `Write`. Call [`StreamSealer::push`] per chunk and
/// [`StreamSealer::finish`] once.
pub struct StreamSealer {
    key: DataKey,
    prefix: [u8; STREAM_PREFIX_LEN],
    header: [u8; STREAM_HEADER_LEN],
    aad: Vec<u8>,
    counter: u32,
}

impl StreamSealer {
    /// `context` (e.g. the meeting id) is authenticated with every chunk.
    pub fn new(key: &DataKey, info: StreamInfo, context: &str) -> Result<Self, CryptoError> {
        let prefix: [u8; STREAM_PREFIX_LEN] = random_array()?;
        let mut header = [0u8; STREAM_HEADER_LEN];
        header[..4].copy_from_slice(STREAM_MAGIC);
        header[4] = 1;
        header[5..9].copy_from_slice(&info.sample_rate.to_le_bytes());
        header[9] = info.channels;
        header[12..].copy_from_slice(&prefix);
        let mut aad = header.to_vec();
        aad.push(0);
        aad.extend_from_slice(context.as_bytes());
        Ok(Self { key: key.clone(), prefix, header, aad, counter: 0 })
    }

    pub fn header(&self) -> &[u8] {
        &self.header
    }

    fn chunk(&mut self, plaintext: &[u8], last: bool) -> Result<Vec<u8>, CryptoError> {
        let nonce = stream_nonce(&self.prefix, self.counter, last);
        let ct = self.key.cipher().encrypt(&nonce, Payload { msg: plaintext, aad: &self.aad }).map_err(|_| CryptoError::Decrypt)?;
        self.counter = self.counter.checked_add(1).ok_or(CryptoError::BadFormat)?;
        let mut out = Vec::with_capacity(4 + ct.len());
        out.extend_from_slice(&(ct.len() as u32).to_le_bytes());
        out.extend_from_slice(&ct);
        Ok(out)
    }

    /// Seals one non-final chunk; returns the bytes to append (length prefix + ciphertext).
    pub fn push(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        self.chunk(plaintext, false)
    }

    /// Seals the final chunk (may be empty).
    pub fn finish(mut self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        self.chunk(plaintext, true)
    }
}

/// The result of reading a sealed stream.
#[derive(Debug)]
pub struct OpenedStream {
    pub info: StreamInfo,
    pub data: Vec<u8>,
    /// False when the stream ended without its final chunk (the app quit or crashed while
    /// recording). Everything before that point is intact and authenticated.
    pub complete: bool,
}

pub fn open_stream(key: &DataKey, context: &str, file: &[u8]) -> Result<OpenedStream, CryptoError> {
    if file.len() < STREAM_HEADER_LEN || &file[..4] != STREAM_MAGIC || file[4] != 1 {
        return Err(CryptoError::BadFormat);
    }
    let header = &file[..STREAM_HEADER_LEN];
    let info = StreamInfo { sample_rate: u32::from_le_bytes(header[5..9].try_into().expect("4 bytes")), channels: header[9] };
    let prefix: [u8; STREAM_PREFIX_LEN] = header[12..].try_into().expect("prefix");
    let mut aad = header.to_vec();
    aad.push(0);
    aad.extend_from_slice(context.as_bytes());
    let cipher = key.cipher();
    let mut pos = STREAM_HEADER_LEN;
    let mut counter = 0u32;
    let mut data = Vec::new();
    loop {
        if pos + 4 > file.len() {
            return Ok(OpenedStream { info, data, complete: false });
        }
        let len = u32::from_le_bytes(file[pos..pos + 4].try_into().expect("4 bytes")) as usize;
        if len < TAG_LEN || pos + 4 + len > file.len() {
            // A torn write at the end of the file.
            return Ok(OpenedStream { info, data, complete: false });
        }
        let ct = &file[pos + 4..pos + 4 + len];
        pos += 4 + len;
        let at_end = pos == file.len();
        // Try as a final chunk first when it is the last one in the file.
        if at_end {
            if let Ok(pt) = cipher.decrypt(&stream_nonce(&prefix, counter, true), Payload { msg: ct, aad: &aad }) {
                data.extend_from_slice(&pt);
                return Ok(OpenedStream { info, data, complete: true });
            }
        }
        match cipher.decrypt(&stream_nonce(&prefix, counter, false), Payload { msg: ct, aad: &aad }) {
            Ok(pt) => data.extend_from_slice(&pt),
            Err(_) => {
                if at_end && counter > 0 {
                    // A chunk that fails to authenticate at the tail, after good ones, is a
                    // torn write. A first chunk that fails is the wrong key or context.
                    return Ok(OpenedStream { info, data, complete: false });
                }
                return Err(CryptoError::Decrypt);
            }
        }
        counter = counter.checked_add(1).ok_or(CryptoError::BadFormat)?;
        if at_end {
            return Ok(OpenedStream { info, data, complete: false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_round_trip_and_tamper() {
        let key = DataKey::generate().unwrap();
        let sealed = seal(&key, b"aad", b"hello").unwrap();
        assert_eq!(open(&key, b"aad", &sealed).unwrap(), b"hello");
        assert_eq!(open(&key, b"other", &sealed), Err(CryptoError::Decrypt));
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert_eq!(open(&key, b"aad", &bad), Err(CryptoError::Decrypt));
        let other = DataKey::generate().unwrap();
        assert_eq!(open(&other, b"aad", &sealed), Err(CryptoError::Decrypt));
    }

    #[test]
    fn records_bind_kind_and_id() {
        let key = DataKey::generate().unwrap();
        let file = seal_record(&key, RecordKind::Meeting, "m_1", b"{}").unwrap();
        assert_eq!(open_record(&key, RecordKind::Meeting, "m_1", &file).unwrap(), b"{}");
        assert_eq!(open_record(&key, RecordKind::Meeting, "m_2", &file), Err(CryptoError::Decrypt));
        assert_eq!(open_record(&key, RecordKind::Library, "m_1", &file), Err(CryptoError::WrongKind));
        assert_eq!(open_record(&key, RecordKind::Meeting, "m_1", b"nope"), Err(CryptoError::BadFormat));
    }

    #[test]
    fn passcode_derivation_is_deterministic_per_salt() {
        let a = derive_key("correct horse", b"0123456789abcdef", KdfParams::FAST_INSECURE).unwrap();
        let b = derive_key("correct horse", b"0123456789abcdef", KdfParams::FAST_INSECURE).unwrap();
        let c = derive_key("correct horse", b"fedcba9876543210", KdfParams::FAST_INSECURE).unwrap();
        assert_eq!(a.as_bytes(), b.as_bytes());
        assert_ne!(a.as_bytes(), c.as_bytes());
    }

    fn stream(key: &DataKey, chunks: &[&[u8]], finish: Option<&[u8]>) -> Vec<u8> {
        let mut s = StreamSealer::new(key, StreamInfo { sample_rate: 16_000, channels: 2 }, "m_1").unwrap();
        let mut file = s.header().to_vec();
        for c in chunks {
            file.extend(s.push(c).unwrap());
        }
        if let Some(f) = finish {
            file.extend(s.finish(f).unwrap());
        }
        file
    }

    #[test]
    fn stream_round_trip_and_truncation() {
        let key = DataKey::generate().unwrap();
        let file = stream(&key, &[b"aaaa", b"bbbb"], Some(b"cc"));
        let opened = open_stream(&key, "m_1", &file).unwrap();
        assert!(opened.complete);
        assert_eq!(opened.data, b"aaaabbbbcc");
        assert_eq!(opened.info, StreamInfo { sample_rate: 16_000, channels: 2 });

        // Crash before finish: data kept, marked incomplete.
        let file = stream(&key, &[b"aaaa", b"bbbb"], None);
        let opened = open_stream(&key, "m_1", &file).unwrap();
        assert!(!opened.complete);
        assert_eq!(opened.data, b"aaaabbbb");

        // Torn last write.
        let mut torn = stream(&key, &[b"aaaa", b"bbbb"], Some(b"cc"));
        torn.truncate(torn.len() - 3);
        let opened = open_stream(&key, "m_1", &torn).unwrap();
        assert!(!opened.complete);
        assert_eq!(opened.data, b"aaaabbbb");

        // Wrong context or key fails outright.
        let file = stream(&key, &[b"aaaa"], Some(b""));
        assert_eq!(open_stream(&key, "m_2", &file).unwrap_err(), CryptoError::Decrypt);
        let other = DataKey::generate().unwrap();
        assert_eq!(open_stream(&other, "m_1", &file).unwrap_err(), CryptoError::Decrypt);

        // Swapping two middle chunks is detected.
        let mut s = StreamSealer::new(&key, StreamInfo { sample_rate: 16_000, channels: 1 }, "x").unwrap();
        let header = s.header().to_vec();
        let c0 = s.push(b"0000").unwrap();
        let c1 = s.push(b"1111").unwrap();
        let c2 = s.finish(b"2222").unwrap();
        let mut swapped = header.clone();
        swapped.extend(&c1);
        swapped.extend(&c0);
        swapped.extend(&c2);
        assert_eq!(open_stream(&key, "x", &swapped).unwrap_err(), CryptoError::Decrypt);
    }
}
