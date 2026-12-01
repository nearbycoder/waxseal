//! Bakes the license and update-manifest public keys into the binary.
//!
//! Release builds set `WAXSEAL_LICENSE_PUBKEY` and `WAXSEAL_UPDATE_PUBKEY` (base64url, 32
//! bytes). Without them the development keys in `keys/*-dev.pub` are used and
//! `WAXSEAL_DEV_KEYS` is set so the app can label itself a development build.

use std::path::Path;

fn key(env: &str, file: &str) -> (String, bool) {
    println!("cargo:rerun-if-env-changed={env}");
    println!("cargo:rerun-if-changed={file}");
    if let Ok(v) = std::env::var(env) {
        let v = v.trim().to_owned();
        if !v.is_empty() {
            return (v, false);
        }
    }
    let text = std::fs::read_to_string(Path::new(file)).unwrap_or_else(|e| panic!("reading {file}: {e}"));
    (text.trim().to_owned(), true)
}

fn main() {
    let (license, dev_l) = key("WAXSEAL_LICENSE_PUBKEY", "keys/license-dev.pub");
    let (update, dev_u) = key("WAXSEAL_UPDATE_PUBKEY", "keys/update-dev.pub");
    println!("cargo:rustc-env=WAXSEAL_LICENSE_PUBKEY_B64={license}");
    println!("cargo:rustc-env=WAXSEAL_UPDATE_PUBKEY_B64={update}");
    println!("cargo:rustc-env=WAXSEAL_DEV_KEYS={}", if dev_l || dev_u { "1" } else { "0" });
}
