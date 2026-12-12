//! The OS credential store (Keychain, Credential Manager, Secret Service) as the vault's
//! `KeyStore`.

use rune::credentials::Credentials;
use waxseal_core::vault::{KEYCHAIN_SERVICE, KeyStore};

pub struct SystemKeyStore;

impl KeyStore for SystemKeyStore {
    fn get(&self, account: &str) -> Result<Option<Vec<u8>>, String> {
        match Credentials::system().read(KEYCHAIN_SERVICE) {
            Ok(Some(c)) if c.account() == account => Ok(Some(c.secret().to_vec())),
            Ok(_) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, account: &str, secret: &[u8]) -> Result<(), String> {
        let creds = Credentials::system();
        if !creds.is_persistent() {
            return Err("no persistent credential store".into());
        }
        creds.write(KEYCHAIN_SERVICE, account, secret).map_err(|e| e.to_string())
    }

    fn delete(&self, _account: &str) -> Result<(), String> {
        Credentials::system().delete(KEYCHAIN_SERVICE).map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Legacy keychain service written by earlier beta versions for the trial clock.
const LEGACY_TRIAL_SERVICE: &str = "io.github.nearbycoder.waxseal.trial";

/// Quietly removes any leftover trial entry from an earlier beta install.
pub fn remove_legacy_trial() {
    let _ = Credentials::system().delete(LEGACY_TRIAL_SERVICE);
}
