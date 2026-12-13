//! The vault: where the data key lives and how it is unlocked.
//!
//! A random 256-bit data key encrypts everything. It is kept in one of three places:
//!
//! - **System keychain** (default): macOS Keychain, Windows Credential Manager, or the Secret
//!   Service on Linux. Unlocks without a prompt while the user is logged in.
//! - **Key file** (fallback when no keychain is available): `vault.key` with owner-only
//!   permissions. Encryption still protects copies of the library (backups, synced folders),
//!   but not against someone who can read the user's files. The app says so and suggests a
//!   passcode.
//! - **Passcode**: the data key is wrapped with a key derived from the passcode by Argon2id.
//!   Nothing that can unlock the library is stored; forgetting the passcode loses the library.
//!
//! `vault.json` holds only the protection mode, KDF parameters, the wrapped key (passcode
//! mode) and a sealed check value that proves a key is the right one.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{self, CryptoError, DataKey, KdfParams, RecordKind};

pub const VAULT_FILE: &str = "vault.json";
pub const KEY_FILE: &str = "vault.key";
const KEY_CHECK: &[u8] = b"waxseal-key-check-v1";
/// The service name under which the keychain entry is stored.
pub const KEYCHAIN_SERVICE: &str = "io.github.nearbycoder.waxseal.vault";

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("{0}")]
    Crypto(#[from] CryptoError),
    #[error("could not read or write the library: {0}")]
    Io(#[from] std::io::Error),
    #[error("the library's settings file is damaged: {0}")]
    Json(#[from] serde_json::Error),
    #[error("that passcode isn't right")]
    WrongPasscode,
    #[error("the library is locked")]
    Locked,
    #[error("the system keychain is unavailable: {0}")]
    Keychain(String),
    #[error("the key for this library is missing from the system keychain")]
    KeyMissing,
    #[error("this library is protected by a passcode")]
    NeedsPasscode,
    #[error("no library exists here yet")]
    NotFound,
}

/// Where secrets live outside the vault folder. The app implements it with the OS credential
/// store; tests use [`MemoryKeyStore`].
pub trait KeyStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<Vec<u8>>, String>;
    fn set(&self, account: &str, secret: &[u8]) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// An in-memory key store for tests and headless runs.
#[derive(Default)]
pub struct MemoryKeyStore {
    inner: std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>,
    pub fail: bool,
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, account: &str) -> Result<Option<Vec<u8>>, String> {
        if self.fail {
            return Err("unavailable".into());
        }
        Ok(self.inner.lock().map_err(|e| e.to_string())?.get(account).cloned())
    }
    fn set(&self, account: &str, secret: &[u8]) -> Result<(), String> {
        if self.fail {
            return Err("unavailable".into());
        }
        self.inner.lock().map_err(|e| e.to_string())?.insert(account.to_owned(), secret.to_vec());
        Ok(())
    }
    fn delete(&self, account: &str) -> Result<(), String> {
        if self.fail {
            return Err("unavailable".into());
        }
        self.inner.lock().map_err(|e| e.to_string())?.remove(account);
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Protection {
    Keychain,
    KeyFile,
    Passcode { kdf: KdfParams, salt: String, wrapped_key: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VaultMeta {
    pub version: u32,
    /// Random id; the keychain account name.
    pub vault_id: String,
    pub created_at: chrono::DateTime<Utc>,
    pub protection: Protection,
    /// `KEY_CHECK` sealed with the data key (base64).
    pub key_check: String,
}

pub struct Vault {
    dir: PathBuf,
    meta: VaultMeta,
    key: Option<DataKey>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault").field("dir", &self.dir).field("protection", &self.meta.protection).field("unlocked", &self.key.is_some()).finish()
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, path)
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension("tmp");
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, path)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // %APPDATA% is per-user and not readable by other standard users.
    write_atomic(path, bytes)
}

impl Vault {
    pub fn exists(dir: &Path) -> bool {
        dir.join(VAULT_FILE).is_file()
    }

    /// Creates a new vault with a fresh data key, stored in `keys` (falling back to a key file
    /// when the keychain refuses). The vault is returned unlocked.
    pub fn create(dir: &Path, keys: &dyn KeyStore) -> Result<Vault, VaultError> {
        fs::create_dir_all(dir)?;
        let key = DataKey::generate()?;
        let vault_id = crate::model::new_id("v");
        let protection = match keys.set(&vault_id, key.as_bytes()) {
            Ok(()) => Protection::Keychain,
            Err(_) => {
                let encoded = Zeroizing::new(B64.encode(key.as_bytes()));
                write_private(&dir.join(KEY_FILE), encoded.as_bytes())?;
                Protection::KeyFile
            }
        };
        let key_check = B64.encode(crypto::seal_record(&key, RecordKind::KeyCheck, &vault_id, KEY_CHECK)?);
        let meta = VaultMeta { version: 1, vault_id, created_at: Utc::now(), protection, key_check };
        write_atomic(&dir.join(VAULT_FILE), serde_json::to_string_pretty(&meta)?.as_bytes())?;
        Ok(Vault { dir: dir.to_owned(), meta, key: Some(key) })
    }

    /// Opens an existing vault, locked.
    pub fn open(dir: &Path) -> Result<Vault, VaultError> {
        let bytes = fs::read(dir.join(VAULT_FILE)).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { VaultError::NotFound } else { e.into() })?;
        let meta: VaultMeta = serde_json::from_slice(&bytes)?;
        Ok(Vault { dir: dir.to_owned(), meta, key: None })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn meta(&self) -> &VaultMeta {
        &self.meta
    }

    pub fn protection(&self) -> &Protection {
        &self.meta.protection
    }

    pub fn needs_passcode(&self) -> bool {
        matches!(self.meta.protection, Protection::Passcode { .. })
    }

    pub fn is_unlocked(&self) -> bool {
        self.key.is_some()
    }

    pub fn key(&self) -> Result<&DataKey, VaultError> {
        self.key.as_ref().ok_or(VaultError::Locked)
    }

    fn check(&self, key: &DataKey) -> bool {
        B64.decode(&self.meta.key_check)
            .ok()
            .and_then(|sealed| crypto::open_record(key, RecordKind::KeyCheck, &self.meta.vault_id, &sealed).ok())
            .is_some_and(|pt| pt == KEY_CHECK)
    }

    /// Unlocks a keychain- or key-file-protected vault.
    pub fn unlock(&mut self, keys: &dyn KeyStore) -> Result<(), VaultError> {
        let key = match &self.meta.protection {
            Protection::Keychain => {
                let bytes = Zeroizing::new(keys.get(&self.meta.vault_id).map_err(VaultError::Keychain)?.ok_or(VaultError::KeyMissing)?);
                DataKey::from_slice(&bytes).ok_or(VaultError::KeyMissing)?
            }
            Protection::KeyFile => {
                let text = Zeroizing::new(fs::read_to_string(self.dir.join(KEY_FILE))?);
                let bytes = Zeroizing::new(B64.decode(text.trim()).map_err(|_| VaultError::KeyMissing)?);
                DataKey::from_slice(&bytes).ok_or(VaultError::KeyMissing)?
            }
            Protection::Passcode { .. } => return Err(VaultError::NeedsPasscode),
        };
        if !self.check(&key) {
            return Err(VaultError::Crypto(CryptoError::Decrypt));
        }
        self.key = Some(key);
        Ok(())
    }

    pub fn unlock_with_passcode(&mut self, passcode: &str) -> Result<(), VaultError> {
        let Protection::Passcode { kdf, salt, wrapped_key } = &self.meta.protection else {
            return Err(VaultError::Locked);
        };
        let salt = B64.decode(salt).map_err(|_| CryptoError::BadFormat)?;
        let kek = crypto::derive_key(passcode, &salt, *kdf)?;
        let wrapped = B64.decode(wrapped_key).map_err(|_| CryptoError::BadFormat)?;
        let raw = Zeroizing::new(crypto::open(&kek, self.meta.vault_id.as_bytes(), &wrapped).map_err(|_| VaultError::WrongPasscode)?);
        let key = DataKey::from_slice(&raw).ok_or(VaultError::WrongPasscode)?;
        if !self.check(&key) {
            return Err(VaultError::WrongPasscode);
        }
        self.key = Some(key);
        Ok(())
    }

    pub fn lock(&mut self) {
        self.key = None;
    }

    fn save_meta(&self) -> Result<(), VaultError> {
        write_atomic(&self.dir.join(VAULT_FILE), serde_json::to_string_pretty(&self.meta)?.as_bytes())?;
        Ok(())
    }

    /// Protects the (unlocked) vault with a passcode and removes the key from the keychain and
    /// key file.
    pub fn set_passcode(&mut self, passcode: &str, kdf: KdfParams, keys: &dyn KeyStore) -> Result<(), VaultError> {
        let key = self.key()?.clone();
        let salt: [u8; 16] = crypto::random_array()?;
        let kek = crypto::derive_key(passcode, &salt, kdf)?;
        let wrapped = crypto::seal(&kek, self.meta.vault_id.as_bytes(), key.as_bytes())?;
        let previous = std::mem::replace(&mut self.meta.protection, Protection::Passcode { kdf, salt: B64.encode(salt), wrapped_key: B64.encode(wrapped) });
        if let Err(e) = self.save_meta() {
            self.meta.protection = previous;
            return Err(e);
        }
        match previous {
            Protection::Keychain => {
                let _ = keys.delete(&self.meta.vault_id);
            }
            Protection::KeyFile => {
                let _ = fs::remove_file(self.dir.join(KEY_FILE));
            }
            Protection::Passcode { .. } => {}
        }
        Ok(())
    }

    /// Removes the passcode; the key goes back to the keychain (or a key file).
    pub fn remove_passcode(&mut self, keys: &dyn KeyStore) -> Result<(), VaultError> {
        let key = self.key()?.clone();
        let next = match keys.set(&self.meta.vault_id, key.as_bytes()) {
            Ok(()) => Protection::Keychain,
            Err(_) => {
                let encoded = Zeroizing::new(B64.encode(key.as_bytes()));
                write_private(&self.dir.join(KEY_FILE), encoded.as_bytes())?;
                Protection::KeyFile
            }
        };
        let previous = std::mem::replace(&mut self.meta.protection, next);
        if let Err(e) = self.save_meta() {
            if self.meta.protection == Protection::KeyFile && previous != Protection::KeyFile {
                let _ = fs::remove_file(self.dir.join(KEY_FILE));
            }
            self.meta.protection = previous;
            return Err(e);
        }
        Ok(())
    }

    /// Moves a key-file vault into the keychain once one becomes available.
    pub fn move_key_to_keychain(&mut self, keys: &dyn KeyStore) -> Result<(), VaultError> {
        if self.meta.protection != Protection::KeyFile {
            return Ok(());
        }
        let key = self.key()?.clone();
        keys.set(&self.meta.vault_id, key.as_bytes()).map_err(VaultError::Keychain)?;
        self.meta.protection = Protection::Keychain;
        if let Err(e) = self.save_meta() {
            self.meta.protection = Protection::KeyFile;
            return Err(e);
        }
        let _ = fs::remove_file(self.dir.join(KEY_FILE));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keychain_vault_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let keys = MemoryKeyStore::default();
        let v = Vault::create(dir.path(), &keys).unwrap();
        assert_eq!(v.protection(), &Protection::Keychain);
        let mut again = Vault::open(dir.path()).unwrap();
        assert!(!again.is_unlocked());
        again.unlock(&keys).unwrap();
        assert_eq!(again.key().unwrap().as_bytes(), v.key().unwrap().as_bytes());
    }

    #[test]
    fn falls_back_to_key_file() {
        let dir = tempfile::tempdir().unwrap();
        let keys = MemoryKeyStore { fail: true, ..Default::default() };
        let v = Vault::create(dir.path(), &keys).unwrap();
        assert_eq!(v.protection(), &Protection::KeyFile);
        assert!(dir.path().join(KEY_FILE).is_file());
        let mut again = Vault::open(dir.path()).unwrap();
        again.unlock(&keys).unwrap();
        // Later the keychain works: move the key there.
        let ok = MemoryKeyStore::default();
        again.move_key_to_keychain(&ok).unwrap();
        assert!(!dir.path().join(KEY_FILE).exists());
        let mut third = Vault::open(dir.path()).unwrap();
        third.unlock(&ok).unwrap();
    }

    #[test]
    fn passcode_set_unlock_wrong_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let keys = MemoryKeyStore::default();
        let mut v = Vault::create(dir.path(), &keys).unwrap();
        let original = *v.key().unwrap().as_bytes();
        v.set_passcode("hunter22", KdfParams::FAST_INSECURE, &keys).unwrap();
        assert!(keys.get(&v.meta().vault_id).unwrap().is_none(), "keychain entry removed");

        let mut locked = Vault::open(dir.path()).unwrap();
        assert!(matches!(locked.unlock(&keys), Err(VaultError::NeedsPasscode)));
        assert!(matches!(locked.unlock_with_passcode("nope"), Err(VaultError::WrongPasscode)));
        locked.unlock_with_passcode("hunter22").unwrap();
        assert_eq!(locked.key().unwrap().as_bytes(), &original);

        locked.remove_passcode(&keys).unwrap();
        let mut plain = Vault::open(dir.path()).unwrap();
        plain.unlock(&keys).unwrap();
        assert_eq!(plain.key().unwrap().as_bytes(), &original);
    }

    #[test]
    fn missing_keychain_entry_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let keys = MemoryKeyStore::default();
        let _ = Vault::create(dir.path(), &keys).unwrap();
        let mut v = Vault::open(dir.path()).unwrap();
        assert!(matches!(v.unlock(&MemoryKeyStore::default()), Err(VaultError::KeyMissing)));
    }
}
