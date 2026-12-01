//! Offline license verification and the trial.
//!
//! Format (docs/spec/license-and-payments.md): `WAX1-` + base64url(payload JSON ‖ Ed25519
//! signature), the signature covering `b"waxseal-license-v1\n" ‖ payload`. Verification uses a
//! public key baked in at build time; nothing is sent anywhere.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use chrono::{DateTime, Duration, TimeZone, Utc};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

pub const PREFIX: &str = "WAX1-";
pub const PRODUCT: &str = "waxseal";
pub const CONTEXT: &[u8] = b"waxseal-license-v1\n";
pub const TRIAL_DAYS: i64 = 14;
const MAX_KEY_LEN: usize = 2048;

/// The major version this build belongs to; a license unlocks it when `maj >= APP_MAJOR`.
pub const APP_MAJOR: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LicenseError {
    #[error("That doesn't look like a Waxseal license key. Keys start with WAX1-.")]
    Format,
    #[error("This license key isn't valid. Check that it was copied completely.")]
    Signature,
    #[error("This key is for a different product.")]
    WrongProduct,
    #[error("This license is for Waxseal {0}; this is Waxseal {APP_MAJOR}.")]
    WrongMajor(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct License {
    /// The key exactly as verified (whitespace removed).
    pub key: String,
    pub id: String,
    pub email: String,
    pub name: String,
    pub major: u32,
    pub edition: String,
    pub issued_at: i64,
}

impl License {
    pub fn issued(&self) -> DateTime<Utc> {
        Utc.timestamp_opt(self.issued_at, 0).single().unwrap_or_default()
    }

    /// "Jane Doe <jane@example.com>" or just the email.
    pub fn holder(&self) -> String {
        if self.name.trim().is_empty() { self.email.clone() } else { format!("{} <{}>", self.name.trim(), self.email) }
    }
}

#[derive(Deserialize)]
struct Payload {
    v: u32,
    lid: String,
    prd: String,
    maj: u32,
    em: String,
    #[serde(default)]
    nm: String,
    iat: i64,
    #[serde(default)]
    ed: String,
}

/// The license public key this build trusts.
pub fn embedded_public_key() -> [u8; 32] {
    decode_key(env!("WAXSEAL_LICENSE_PUBKEY_B64")).expect("WAXSEAL_LICENSE_PUBKEY must be 32 bytes of base64url")
}

/// True when this build trusts the development keys (no production key was supplied).
pub fn dev_keys() -> bool {
    env!("WAXSEAL_DEV_KEYS") == "1"
}

pub fn decode_key(b64: &str) -> Option<[u8; 32]> {
    B64.decode(b64.trim()).ok()?.try_into().ok()
}

/// Removes whitespace and normalizes the prefix's case.
pub fn normalize(input: &str) -> String {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() >= PREFIX.len() && compact[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
        format!("{PREFIX}{}", &compact[PREFIX.len()..])
    } else {
        compact
    }
}

pub fn verify(input: &str, public_key: &[u8; 32]) -> Result<License, LicenseError> {
    let key = normalize(input);
    if key.len() > MAX_KEY_LEN || !key.starts_with(PREFIX) {
        return Err(LicenseError::Format);
    }
    let blob = B64.decode(&key[PREFIX.len()..]).map_err(|_| LicenseError::Format)?;
    if blob.len() <= 64 {
        return Err(LicenseError::Format);
    }
    let (payload, sig) = blob.split_at(blob.len() - 64);
    let sig = Signature::from_bytes(sig.try_into().map_err(|_| LicenseError::Format)?);
    let vk = VerifyingKey::from_bytes(public_key).map_err(|_| LicenseError::Signature)?;
    let mut msg = CONTEXT.to_vec();
    msg.extend_from_slice(payload);
    vk.verify_strict(&msg, &sig).map_err(|_| LicenseError::Signature)?;
    let p: Payload = serde_json::from_slice(payload).map_err(|_| LicenseError::Format)?;
    if p.v != 1 {
        return Err(LicenseError::Format);
    }
    if p.prd != PRODUCT {
        return Err(LicenseError::WrongProduct);
    }
    if p.maj < APP_MAJOR {
        return Err(LicenseError::WrongMajor(p.maj));
    }
    Ok(License { key, id: p.lid, email: p.em, name: p.nm, major: p.maj, edition: p.ed, issued_at: p.iat })
}

/// Pulls the key out of a `waxseal://activate?key=…` link.
pub fn key_from_link(link: &str) -> Option<String> {
    let rest = link.trim().strip_prefix("waxseal://")?;
    let (path, query) = rest.split_once('?')?;
    if path.trim_end_matches('/') != "activate" {
        return None;
    }
    for pair in query.split('&') {
        if let Some(v) = pair.strip_prefix("key=") {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(b) = hex {
                    out.push(b);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------------------------
// Trial and entitlement

/// When the trial started, and the latest time the app has seen (so turning the clock back
/// doesn't extend it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialClock {
    pub started_at: i64,
    pub last_seen_at: i64,
}

impl TrialClock {
    pub fn start(now: DateTime<Utc>) -> Self {
        Self { started_at: now.timestamp(), last_seen_at: now.timestamp() }
    }

    /// Records `now`, never moving backwards; returns the effective time.
    pub fn observe(&mut self, now: DateTime<Utc>) -> DateTime<Utc> {
        self.last_seen_at = self.last_seen_at.max(now.timestamp());
        Utc.timestamp_opt(self.last_seen_at, 0).single().unwrap_or(now)
    }

    /// The earlier of two records (the app keeps one in its preferences and one in the
    /// keychain; deleting either doesn't restart the trial).
    pub fn merge(a: Option<TrialClock>, b: Option<TrialClock>) -> Option<TrialClock> {
        match (a, b) {
            (Some(a), Some(b)) => Some(TrialClock { started_at: a.started_at.min(b.started_at), last_seen_at: a.last_seen_at.max(b.last_seen_at) }),
            (x, None) | (None, x) => x,
        }
    }

    pub fn ends_at(&self) -> DateTime<Utc> {
        Utc.timestamp_opt(self.started_at, 0).single().unwrap_or_default() + Duration::days(TRIAL_DAYS)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entitlement {
    Trial { days_left: u32, ends_at: DateTime<Utc> },
    TrialExpired { ended_at: DateTime<Utc> },
    Licensed(License),
}

impl Entitlement {
    pub fn compute(clock: &TrialClock, license: Option<&License>, now: DateTime<Utc>) -> Self {
        if let Some(l) = license {
            return Entitlement::Licensed(l.clone());
        }
        let now = Utc.timestamp_opt(clock.last_seen_at.max(now.timestamp()), 0).single().unwrap_or(now);
        let ends = clock.ends_at();
        if now >= ends {
            Entitlement::TrialExpired { ended_at: ends }
        } else {
            let secs = (ends - now).num_seconds().max(0);
            // "14 days left" on day one; "1 day left" in the final 24 hours.
            let days_left = ((secs + 86_399) / 86_400) as u32;
            Entitlement::Trial { days_left, ends_at: ends }
        }
    }

    /// Recording is the only thing the trial gates; reading, searching and exporting never are.
    pub fn can_record(&self) -> bool {
        !matches!(self, Entitlement::TrialExpired { .. })
    }

    pub fn is_licensed(&self) -> bool {
        matches!(self, Entitlement::Licensed(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vector() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../docs/spec/license-test-vector.json")).unwrap()
    }

    fn vector_key() -> [u8; 32] {
        decode_key(vector()["public_key_b64url"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn verifies_the_cross_language_vector() {
        let v = vector();
        let lic = verify(v["license_key"].as_str().unwrap(), &vector_key()).unwrap();
        assert_eq!(lic.id, "lic_7Q2M9X4K1B8D3F6H");
        assert_eq!(lic.email, "jane@example.com");
        assert_eq!(lic.name, "Jane Doe");
        assert_eq!(lic.major, 1);
        assert_eq!(lic.issued_at, 1_764_460_800);
        assert_eq!(lic.holder(), "Jane Doe <jane@example.com>");
    }

    #[test]
    fn tolerates_whitespace_and_prefix_case() {
        let v = vector();
        let key = v["license_key"].as_str().unwrap();
        let messy =
            format!("  wax1-{}\n", key[5..].chars().collect::<Vec<_>>().chunks(40).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("\n  "));
        assert!(verify(&messy, &vector_key()).is_ok());
    }

    #[test]
    fn rejects_tampering_and_wrong_keys() {
        let v = vector();
        let key = v["license_key"].as_str().unwrap().to_owned();
        // Flip a character in the payload region.
        let mut chars: Vec<char> = key.chars().collect();
        chars[20] = if chars[20] == 'A' { 'B' } else { 'A' };
        let tampered: String = chars.into_iter().collect();
        assert!(matches!(verify(&tampered, &vector_key()), Err(LicenseError::Signature | LicenseError::Format)));
        assert_eq!(verify(&key, &embedded_public_key()).unwrap_err(), LicenseError::Signature);
        assert_eq!(verify("hello", &vector_key()).unwrap_err(), LicenseError::Format);
        assert_eq!(verify("WAX1-", &vector_key()).unwrap_err(), LicenseError::Format);
        assert_eq!(verify(&"WAX1-A".repeat(500), &vector_key()).unwrap_err(), LicenseError::Format);
    }

    #[test]
    fn parses_deep_links() {
        let v = vector();
        let key = v["license_key"].as_str().unwrap();
        let encoded: String = key.replace('-', "%2D");
        let link = format!("waxseal://activate?key={encoded}");
        assert_eq!(key_from_link(&link).as_deref(), Some(key));
        assert_eq!(key_from_link("waxseal://activate/?x=1&key=abc").as_deref(), Some("abc"));
        assert_eq!(key_from_link("waxseal://other?key=abc"), None);
        assert_eq!(key_from_link("https://example.com/?key=abc"), None);
    }

    #[test]
    fn trial_counts_down_and_resists_clock_rollback() {
        let t0 = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap();
        let mut clock = TrialClock::start(t0);
        match Entitlement::compute(&clock, None, t0) {
            Entitlement::Trial { days_left, .. } => assert_eq!(days_left, 14),
            other => panic!("{other:?}"),
        }
        let day13 = t0 + Duration::days(13) + Duration::hours(1);
        clock.observe(day13);
        match Entitlement::compute(&clock, None, day13) {
            Entitlement::Trial { days_left, .. } => assert_eq!(days_left, 1),
            other => panic!("{other:?}"),
        }
        let after = t0 + Duration::days(14);
        clock.observe(after);
        assert!(!Entitlement::compute(&clock, None, after).can_record());
        // Setting the clock back doesn't help.
        assert!(!Entitlement::compute(&clock, None, t0).can_record());
        // A license always wins.
        let lic = verify(vector()["license_key"].as_str().unwrap(), &vector_key()).unwrap();
        assert!(Entitlement::compute(&clock, Some(&lic), after).can_record());
    }

    #[test]
    fn merged_trial_keeps_earliest_start() {
        let a = TrialClock { started_at: 100, last_seen_at: 500 };
        let b = TrialClock { started_at: 50, last_seen_at: 200 };
        assert_eq!(TrialClock::merge(Some(a), Some(b)), Some(TrialClock { started_at: 50, last_seen_at: 500 }));
        assert_eq!(TrialClock::merge(None, Some(b)), Some(b));
    }
}
