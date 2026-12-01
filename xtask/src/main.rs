//! Developer tasks. `cargo xtask <command>`:
//!
//! - `keygen <license|update> [--out-dir .dev-keys] [--pub-out <file>]` — new Ed25519 keypair.
//!   The private seed goes to `<out-dir>/<name>-signing.seed` (never commit it); the public key
//!   is printed and optionally written to `--pub-out`.
//! - `mint-license --key <seed file> --email <email> [--name <name>] [--lid <id>] [--iat <unix>]`
//!   — prints a license key (for tests and local end-to-end runs).
//! - `sign-manifest --key <seed file> <manifest.json>` — adds/replaces `"signature"` in an
//!   update manifest (see `waxseal_core::update`).
//! - `sha256 <file>...` — prints `<hex>  <name>` lines.
//! - `icons` — rasterises `assets/brand/*.svg` into packaging icons (see `icons.rs`).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

mod icons;

const LICENSE_CONTEXT: &[u8] = b"waxseal-license-v1\n";
const UPDATE_CONTEXT: &[u8] = b"waxseal-update-v1\n";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        bail!("usage: cargo xtask <keygen|mint-license|sign-manifest|sha256|icons> ...");
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "keygen" => keygen(rest),
        "mint-license" => mint_license(rest),
        "sign-manifest" => sign_manifest(rest),
        "sha256" => sha256(rest),
        "pubkey" => {
            let key = read_seed(flag(rest, "--key").context("--key <seed file> is required")?)?;
            println!("{}", B64.encode(key.verifying_key().to_bytes()));
            Ok(())
        }
        "icons" => icons::run(&workspace_root()),
        other => bail!("unknown command {other}"),
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask lives in the workspace").to_path_buf()
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn positional(args: &[String]) -> Vec<&str> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if a.starts_with("--") {
            skip = true;
            continue;
        }
        out.push(a.as_str());
    }
    out
}

fn read_seed(path: &str) -> Result<SigningKey> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    let bytes = B64.decode(text.trim()).context("seed is not base64url")?;
    let seed: [u8; 32] = bytes.as_slice().try_into().context("seed must be 32 bytes")?;
    Ok(SigningKey::from_bytes(&seed))
}

fn keygen(args: &[String]) -> Result<()> {
    let name = positional(args).first().copied().unwrap_or("license");
    if !matches!(name, "license" | "update") {
        bail!("keygen name must be `license` or `update`");
    }
    let out_dir = PathBuf::from(flag(args, "--out-dir").unwrap_or(".dev-keys"));
    fs::create_dir_all(&out_dir)?;
    let seed_path = out_dir.join(format!("{name}-signing.seed"));
    if seed_path.exists() {
        bail!("{} exists; refusing to overwrite a key", seed_path.display());
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("getrandom: {e}"))?;
    let key = SigningKey::from_bytes(&seed);
    let public = B64.encode(key.verifying_key().to_bytes());
    write_private(&seed_path, &B64.encode(seed))?;
    if let Some(p) = flag(args, "--pub-out") {
        fs::write(p, format!("{public}\n"))?;
    }
    println!("private seed: {}", seed_path.display());
    println!("public key:   {public}");
    Ok(())
}

#[cfg(unix)]
fn write_private(path: &Path, text: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(text.as_bytes())?;
    f.write_all(b"\n")?;
    Ok(())
}

#[cfg(not(unix))]
fn write_private(path: &Path, text: &str) -> Result<()> {
    fs::write(path, format!("{text}\n"))?;
    Ok(())
}

const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn license_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("getrandom: {e}"))?;
    Ok(format!("lic_{}", bytes.iter().map(|b| CROCKFORD[(*b & 31) as usize] as char).collect::<String>()))
}

fn mint_license(args: &[String]) -> Result<()> {
    let key = read_seed(flag(args, "--key").context("--key <seed file> is required")?)?;
    let email = flag(args, "--email").context("--email is required")?.trim().to_lowercase();
    let name = flag(args, "--name").unwrap_or("");
    let lid = match flag(args, "--lid") {
        Some(l) => l.to_owned(),
        None => license_id()?,
    };
    let iat: u64 = match flag(args, "--iat") {
        Some(t) => t.parse()?,
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs(),
    };
    // Field order is part of the format (docs/spec/license-and-payments.md).
    let payload = format!(
        "{{\"v\":1,\"lid\":{},\"prd\":\"waxseal\",\"maj\":1,\"em\":{},\"nm\":{},\"iat\":{iat},\"ed\":\"standard\"}}",
        serde_json::to_string(&lid)?,
        serde_json::to_string(&email)?,
        serde_json::to_string(name)?,
    );
    let mut msg = LICENSE_CONTEXT.to_vec();
    msg.extend_from_slice(payload.as_bytes());
    let sig = key.sign(&msg);
    let mut blob = payload.into_bytes();
    blob.extend_from_slice(&sig.to_bytes());
    println!("WAX1-{}", B64.encode(blob));
    Ok(())
}

fn sign_manifest(args: &[String]) -> Result<()> {
    let key = read_seed(flag(args, "--key").context("--key <seed file> is required")?)?;
    let path = *positional(args).first().context("manifest path required")?;
    let text = fs::read_to_string(path)?;
    let mut value: serde_json::Value = serde_json::from_str(&text)?;
    let obj = value.as_object_mut().context("manifest must be an object")?;
    obj.remove("signature");
    // serde_json's map is ordered by key (no `preserve_order`), so this is canonical.
    let canonical = serde_json::to_string(&value)?;
    let mut msg = UPDATE_CONTEXT.to_vec();
    msg.extend_from_slice(canonical.as_bytes());
    let sig = B64.encode(key.sign(&msg).to_bytes());
    value.as_object_mut().expect("object").insert("signature".into(), serde_json::Value::String(sig));
    fs::write(path, serde_json::to_string_pretty(&value)? + "\n")?;
    println!("signed {path}");
    Ok(())
}

fn sha256(args: &[String]) -> Result<()> {
    for path in positional(args) {
        let bytes = fs::read(path).with_context(|| format!("reading {path}"))?;
        let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        println!("{}  {name}", hex::encode(Sha256::digest(&bytes)));
    }
    Ok(())
}
