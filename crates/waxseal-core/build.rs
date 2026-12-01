//! Bakes the update-manifest public key into the binary.
//!
//! Release builds may override `WAXSEAL_UPDATE_PUBKEY` (base64url, 32 bytes);
//! otherwise `keys/update.pub` is embedded so installed releases verify signed
//! update manifests consistently.

use std::path::Path;

fn main() {
    let env = "WAXSEAL_UPDATE_PUBKEY";
    let file = "keys/update.pub";
    println!("cargo:rerun-if-env-changed={env}");
    println!("cargo:rerun-if-changed={file}");
    let update = std::env::var(env)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| std::fs::read_to_string(Path::new(file)).unwrap_or_else(|e| panic!("reading {file}: {e}")).trim().to_owned());
    println!("cargo:rustc-env=WAXSEAL_UPDATE_PUBKEY_B64={update}");
}
