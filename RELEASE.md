# Releasing Waxseal

Waxseal is built, tested, packaged, and released on standard free GitHub-hosted runners (`macos-15`, `windows-2022`, `ubuntu-22.04`) from [`nearbycoder/waxseal`](https://github.com/nearbycoder/waxseal). Installers are published directly on **GitHub Releases** of `nearbycoder/waxseal` with stable asset filenames so `https://github.com/nearbycoder/waxseal/releases/latest/download/<file>` links never drift, while the website and signed update manifest live on [`nearbycoder/waxseal-site`](https://github.com/nearbycoder/waxseal-site) (GitHub Pages).

| Platform | Stable asset filename | Built by (`.github/workflows/build.yml`) |
| --- | --- | --- |
| macOS 13+ (universal: Apple silicon & Intel) | `Waxseal-macos-universal.dmg` | `macos-15` (`packaging/macos/build-app.sh --universal --dmg`) |
| Windows 10/11 x64 (installer) | `Waxseal-windows-x64-setup.exe` | `windows-2022` (`packaging/windows/build.ps1`) |
| Windows 10/11 x64 (portable) | `Waxseal-windows-x64-portable.zip` | `windows-2022` (`packaging/windows/build.ps1`) |
| Linux x86-64 (AppImage) | `Waxseal-linux-x86_64.AppImage` | `ubuntu-22.04` (`packaging/linux/build.sh`) |
| Linux x86-64 (Debian/Ubuntu) | `waxseal-linux-amd64.deb` | `ubuntu-22.04` (`packaging/linux/build.sh`) |
| Checksums | `SHA256SUMS` | `release` job (`sha256sum`) |

## 1. Update-manifest signing key

Waxseal verifies `https://nearbycoder.github.io/waxseal-site/updates/latest.json` with an Ed25519 public key baked into every binary from [`crates/waxseal-core/keys/update.pub`](crates/waxseal-core/keys/update.pub) (or the `WAXSEAL_UPDATE_PUBKEY` environment variable / repository variable).

- The matching private seed stays **off GitHub** on the maintainer's machine (`.dev-keys/update-signing.seed`, git-ignored, or a path passed via `UPDATE_SIGNING_KEY_FILE`).
- Keep the same key across releases so older installed builds (including `1.0.0-beta.1`) continue verifying update manifests.
- To create a brand-new key for a fork:
  ```sh
  cargo xtask keygen update --out-dir .dev-keys --pub-out crates/waxseal-core/keys/update.pub
  ```

## 2. Optional code-signing secrets

Builds work unsigned out of the box. As soon as you add these repository secrets on `nearbycoder/waxseal`, `.github/workflows/build.yml` enables signing automatically (never on pull requests or forks):

**macOS (Apple Developer ID + Notarization):**

| Secret | Value |
| --- | --- |
| `MACOS_CERTIFICATE` | Developer ID Application certificate + private key exported as `.p12`, base64-encoded |
| `MACOS_CERTIFICATE_PASSWORD` | Password for the `.p12` |
| `MACOS_SIGN_IDENTITY` | e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_API_KEY` | App Store Connect API `.p8` key, base64-encoded |
| `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` | Key ID and Issuer ID for notarization |

**Windows (OV/EV `.pfx` certificate):**

| Secret | Value |
| --- | --- |
| `WINDOWS_CERTIFICATE` | Code-signing `.pfx`, base64-encoded |
| `WINDOWS_CERTIFICATE_PASSWORD` | Password for the `.pfx` |

For **Azure Trusted Signing** instead, update the `Signing certificate` step in `.github/workflows/build.yml` to set `WINDOWS_SIGN_COMMAND` to `signtool.exe` with `Azure.CodeSigning.Dlib.dll`.

**Linux:** Packages are unsigned and verified via `SHA256SUMS`.

## 3. Cutting a release

1. **Bump version and changelog:**
   - Update `version` in `Cargo.toml` (`[workspace.package]`).
   - Add a `## <version> — <YYYY-MM-DD>` section to `CHANGELOG.md`.
   - Run the local checks (`cargo fmt --all -- --check`, `cargo clippy`, `cargo test`, `cargo xtask notices --check`) and commit to `main`.
2. **Tag and push:**
   ```sh
   git tag v<version>
   git push origin main v<version>
   ```
   The **Release & Packages** workflow builds and smoke-tests all three platforms (including real speech + notes engine runs on synthesized audio), verifies all 5 stable-named assets, writes `SHA256SUMS`, and publishes a **normal GitHub Release** (or pre-release if the version contains `-`, e.g. `-rc.1`) at `https://github.com/nearbycoder/waxseal/releases/tag/v<version>`.
3. **Sign the update manifest and sync website metadata:**
   ```sh
   UPDATE_SIGNING_KEY_FILE=.dev-keys/update-signing.seed packaging/release.sh v<version>
   ```
   This downloads the published assets from `nearbycoder/waxseal`, verifies every SHA-256, updates `site/src/data/release.json` with exact byte sizes and date, writes and Ed25519-signs `site/src/static/updates/latest.json`, and self-checks the signature with `cargo xtask verify-manifest`.
4. **Commit updated metadata and publish the website:**
   ```sh
   git add site/src/data/release.json site/src/static/updates/latest.json
   git commit -m "Update website metadata and signed manifest for v<version>"
   git push origin main
   site/scripts/publish.sh /path/to/waxseal-site-checkout
   ```
   Commit and push inside the `waxseal-site` checkout so GitHub Pages deploys the updated download page and `https://nearbycoder.github.io/waxseal-site/updates/latest.json`.
5. **Post-release verification:**
   - Confirm signed-out HTTP 200/302 on every `https://github.com/nearbycoder/waxseal/releases/latest/download/<file>` asset.
   - Verify `https://nearbycoder.github.io/waxseal-site/updates/latest.json` with `cargo xtask verify-manifest`.
   - Download `Waxseal-macos-universal.dmg`, verify its SHA-256 against `SHA256SUMS`, install, and launch.

## 4. Recovery

- **Bad installer:** delete the broken release/tag or cut a patch version (`v<x.y.z+1>`); never reuse a shipped version number once users may have installed it.
- **Bad update manifest:** re-publish the previous `site/src/static/updates/latest.json`. Waxseal rejects any manifest whose signature does not verify.
