//! Update checks against a signed manifest published with the website.
//!
//! The manifest is static JSON (`updates/latest.json` on the site). Its `signature` is an
//! Ed25519 signature over `b"waxseal-update-v1\n"` + the manifest's canonical JSON without
//! the `signature` field (object keys sorted, no whitespace). The app only shows an update when
//! the signature verifies against the update key baked into this build. Checking can be turned
//! off; the request sends nothing but a generic user agent.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

pub const MANIFEST_URL: &str = "https://nearbycoder.github.io/waxseal-site/updates/latest.json";
pub const CONTEXT: &[u8] = b"waxseal-update-v1\n";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub date: String,
    pub notes: String,
    /// The page that explains and links the downloads.
    pub page: String,
    /// Keyed by platform: `macos-universal`, `windows-x64`, `windows-x64-portable`,
    /// `linux-x86_64-appimage`, `linux-amd64-deb`.
    pub assets: BTreeMap<String, Asset>,
    #[serde(default)]
    pub prerelease: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("couldn't check for updates: {0}")]
    Network(String),
    #[error("the update information isn't valid")]
    Invalid,
    #[error("the update information isn't signed by Waxseal")]
    Signature,
}

/// Maximum accepted manifest response size (256 KiB) to guard against hostile/corrupt responses.
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;

fn write_json_str(s: &str, out: &mut String) {
    out.push('"');
    let mut last = 0usize;
    for (i, b) in s.bytes().enumerate() {
        let esc = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            0x08 => "\\b",
            0x0c => "\\f",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0x00..=0x1f => {
                out.push_str(&s[last..i]);
                let _ = write!(out, "\\u{b:04x}");
                last = i + 1;
                continue;
            }
            _ => continue,
        };
        out.push_str(&s[last..i]);
        out.push_str(esc);
        last = i + 1;
    }
    out.push_str(&s[last..]);
    out.push('"');
}

fn write_canonical(v: &serde_json::Value, out: &mut String, skip_top_key: Option<&str>) {
    match v {
        serde_json::Value::Object(map) => {
            out.push('{');
            let mut keys: Vec<&str> = map.keys().map(String::as_str).filter(|&k| Some(k) != skip_top_key).collect();
            keys.sort_unstable();
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_str(k, out);
                out.push(':');
                write_canonical(&map[k], out, None);
            }
            out.push('}');
        }
        serde_json::Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out, None);
            }
            out.push(']');
        }
        serde_json::Value::String(s) => write_json_str(s, out),
        serde_json::Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        serde_json::Value::Null => out.push_str("null"),
        serde_json::Value::Number(n) => {
            let _ = write!(out, "{n}");
        }
    }
}

/// Canonical JSON: object keys sorted at every level, no insignificant whitespace.
pub fn canonical_json(v: &serde_json::Value) -> String {
    let mut out = String::with_capacity(256);
    write_canonical(v, &mut out, None);
    out
}

pub fn decode_key(b64: &str) -> Option<[u8; 32]> {
    B64.decode(b64.trim()).ok()?.try_into().ok()
}

pub fn embedded_public_key() -> [u8; 32] {
    decode_key(env!("WAXSEAL_UPDATE_PUBKEY_B64")).expect("WAXSEAL_UPDATE_PUBKEY must be 32 bytes of base64url")
}

/// The bytes that are signed: the context line plus canonical JSON without `signature`.
pub fn signing_input(manifest: &serde_json::Value) -> Option<Vec<u8>> {
    if !manifest.is_object() {
        return None;
    }
    let mut out = String::with_capacity(CONTEXT.len() + 256);
    out.push_str(std::str::from_utf8(CONTEXT).expect("utf-8 context"));
    write_canonical(manifest, &mut out, Some("signature"));
    Some(out.into_bytes())
}

pub fn verify(json: &str, public_key: &[u8; 32]) -> Result<Manifest, UpdateError> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|_| UpdateError::Invalid)?;
    let sig_b64 = value.get("signature").and_then(|s| s.as_str()).ok_or(UpdateError::Signature)?;
    let sig_bytes: [u8; 64] = B64.decode(sig_b64).ok().and_then(|b| b.try_into().ok()).ok_or(UpdateError::Signature)?;
    let msg = signing_input(&value).ok_or(UpdateError::Invalid)?;
    let vk = VerifyingKey::from_bytes(public_key).map_err(|_| UpdateError::Signature)?;
    vk.verify_strict(&msg, &Signature::from_bytes(&sig_bytes)).map_err(|_| UpdateError::Signature)?;
    serde_json::from_value(value).map_err(|_| UpdateError::Invalid)
}

/// Semantic-version comparison with pre-release ordering (`1.0.0-beta.2 < 1.0.0`), ignoring
/// build metadata (`+...`) per SemVer 2.0.0.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn split_ver(v: &str) -> (&str, Option<&str>) {
        let v = v.trim().trim_start_matches('v');
        let v = v.split_once('+').map_or(v, |(before, _)| before);
        match v.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (v, None),
        }
    }
    let (ac, ap) = split_ver(candidate);
    let (bc, bp) = split_ver(current);
    let mut ai = ac.split('.');
    let mut bi = bc.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => break,
            (a, b) => {
                let x: u64 = a.and_then(|s| s.parse().ok()).unwrap_or(0);
                let y: u64 = b.and_then(|s| s.parse().ok()).unwrap_or(0);
                if x != y {
                    return x > y;
                }
            }
        }
    }
    match (ap, bp) {
        (None, None) => false,
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(x), Some(y)) => {
            let mut xi = x.split('.');
            let mut yi = y.split('.');
            loop {
                match (xi.next(), yi.next()) {
                    (Some(p), Some(q)) => {
                        let ord = match (p.parse::<u64>(), q.parse::<u64>()) {
                            (Ok(m), Ok(n)) => m.cmp(&n),
                            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                            (Err(_), Err(_)) => p.cmp(q),
                        };
                        if ord != std::cmp::Ordering::Equal {
                            return ord == std::cmp::Ordering::Greater;
                        }
                    }
                    (Some(_), None) => return true,
                    (None, _) => return false,
                }
            }
        }
    }
}

/// Fetches and verifies the manifest; `Ok(Some)` when it names a newer version.
pub fn check(current: &str) -> Result<Option<Manifest>, UpdateError> {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).user_agent(crate::download::user_agent()).build().into();
    let body = agent
        .get(MANIFEST_URL)
        .call()
        .map_err(|e| UpdateError::Network(e.to_string()))?
        .body_mut()
        .with_config()
        .limit(MAX_MANIFEST_BYTES)
        .read_to_string()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let manifest = verify(&body, &embedded_public_key())?;
    Ok(is_newer(&manifest.version, current).then_some(manifest))
}

/// The asset key for the platform this build runs on.
pub fn platform_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos-universal"
    } else if cfg!(target_os = "windows") {
        "windows-x64"
    } else {
        "linux-x86_64-appimage"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn signed(key: &SigningKey, version: &str) -> String {
        let mut v = serde_json::json!({
            "version": version,
            "date": "2026-12-15",
            "notes": "Fixes.",
            "page": "https://nearbycoder.github.io/waxseal-site/#download",
            "prerelease": true,
            "assets": {"macos-universal": {"url": "https://example.invalid/a.dmg", "sha256": "00", "size": 1}}
        });
        let sig = key.sign(&signing_input(&v).unwrap());
        v["signature"] = serde_json::Value::String(B64.encode(sig.to_bytes()));
        serde_json::to_string_pretty(&v).unwrap()
    }

    #[test]
    fn verifies_signed_manifests_only() {
        let key = SigningKey::from_bytes(&[9u8; 32]);
        let pk = key.verifying_key().to_bytes();
        let json = signed(&key, "1.0.1");
        let m = verify(&json, &pk).unwrap();
        assert_eq!(m.version, "1.0.1");
        // Tampered version.
        let bad = json.replace("1.0.1", "9.9.9");
        assert!(matches!(verify(&bad, &pk), Err(UpdateError::Signature)));
        // Wrong key.
        let other = SigningKey::from_bytes(&[8u8; 32]).verifying_key().to_bytes();
        assert!(matches!(verify(&json, &other), Err(UpdateError::Signature)));
        // Unsigned.
        assert!(matches!(verify("{\"version\":\"2.0.0\"}", &pk), Err(UpdateError::Signature)));
    }

    #[test]
    fn canonical_json_sorts_keys() {
        let v: serde_json::Value = serde_json::from_str(r#"{"b":1,"a":{"d":[1,{"z":0,"y":"x"}],"c":null}}"#).unwrap();
        assert_eq!(canonical_json(&v), r#"{"a":{"c":null,"d":[1,{"y":"x","z":0}]},"b":1}"#);
    }

    #[test]
    fn version_ordering() {
        assert!(is_newer("1.0.1", "1.0.0"));
        assert!(is_newer("1.0.0", "1.0.0-beta.1"));
        assert!(is_newer("1.0.0-beta.2", "1.0.0-beta.1"));
        assert!(is_newer("1.0.0-beta.10", "1.0.0-beta.9"));
        assert!(is_newer("v1.1.0", "1.0.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.0+build.2", "1.0.0+build.1"));
        assert!(is_newer("1.0.1+20261212", "1.0.0+20261201"));
        assert!(!is_newer("1.0.0-beta.1", "1.0.0"));
        assert!(!is_newer("0.9.0", "1.0.0-beta.1"));
    }
}
