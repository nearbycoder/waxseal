//! The OS credential store (Keychain, Credential Manager, Secret Service) as the vault's
//! `KeyStore`, plus a second copy of the trial clock there so deleting preferences doesn't
//! restart the trial.

use rune::credentials::Credentials;
use waxseal_core::license::TrialClock;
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
        Credentials::system().delete(KEYCHAIN_SERVICE).map_err(|e| e.to_string())
    }
}

const TRIAL_SERVICE: &str = "io.github.nearbycoder.waxseal.trial";

pub fn read_trial() -> Option<TrialClock> {
    let c = Credentials::system().read(TRIAL_SERVICE).ok()??;
    serde_json::from_slice(c.secret()).ok()
}

pub fn write_trial(t: &TrialClock) {
    if let Ok(bytes) = serde_json::to_vec(t) {
        let _ = Credentials::system().write(TRIAL_SERVICE, "trial", &bytes);
    }
}
