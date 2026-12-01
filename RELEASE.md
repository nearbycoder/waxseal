# Releasing Waxseal

This is the checklist for building, signing and publishing a Waxseal release. Source lives in
this private repository; the website and the downloads live in the public
[`nearbycoder/waxseal-site`](https://github.com/nearbycoder/waxseal-site) repository, whose
Releases hold the installers and whose GitHub Pages site serves the website and the signed update
manifest.

| Platform | Files | Built by |
|---|---|---|
| macOS 13+ (Apple silicon and Intel) | `Waxseal-<v>-macos-universal.dmg` | locally, `packaging/macos/build-app.sh --universal --dmg` (CI builds an Apple silicon image on tags as a check) |
| Windows 10/11 x64 | `Waxseal-<v>-windows-x64-setup.exe`, `…-portable.zip` | CI, `packaging/windows/build.ps1` |
| Linux x86-64 | `Waxseal-<v>-linux-x86_64.AppImage`, `waxseal_<v>_amd64.deb` | CI, `packaging/linux/build.sh` |

Until the code-signing certificates below exist, releases are published as **pre-releases** and
the website explains the operating systems' warnings.

## 1. Keys (once)

Waxseal trusts two Ed25519 public keys, baked into every build by `crates/waxseal-core/build.rs`:

- the **license key**: the checkout service signs license keys with its private half; the app
  verifies them offline;
- the **update key**: you sign `updates/latest.json` with its private half; the app shows an
  update only if the manifest verifies.

Development builds use the throwaway keys whose public halves are in
`crates/waxseal-core/keys/*-dev.pub` (the private seeds are in the ignored `.dev-keys/` on the
development machine only) and say so in Settings. **Before the first paid release, generate
production keys** on a trusted, offline-capable machine:

```sh
cargo xtask keygen license --out-dir ~/waxseal-keys   # prints the public key
cargo xtask keygen update  --out-dir ~/waxseal-keys
```

- Store both seed files in a password manager or other encrypted secret store, with an offline
  backup. Never commit them, paste them into an issue, or put them in CI for builds.
- The **license seed** goes only into the checkout service's secrets (`LICENSE_SIGNING_KEY`,
  see [PAYMENTS.md](PAYMENTS.md)).
- The **update seed** stays with whoever publishes releases; `packaging/release.sh` reads it
  from `UPDATE_SIGNING_KEY_FILE`.
- Put the two **public** keys in the source repository's Actions *variables* (not secrets) as
  `WAXSEAL_LICENSE_PUBKEY` and `WAXSEAL_UPDATE_PUBKEY`, and export the same variables when
  building macOS locally. Builds made with them stop calling themselves development builds.

Changing a key later invalidates every license (or every update path) signed with the old one,
so treat them as permanent for a major version. Licenses minted with the development key will
not activate production builds.

## 2. Code signing (once certificates exist)

The workflows switch signing on as soon as these repository secrets exist; until then they
build unsigned.

**macOS**: a *Developer ID Application* certificate from the Apple Developer Program.

| Secret | Value |
|---|---|
| `MACOS_CERTIFICATE` | the certificate and key exported as `.p12`, base64-encoded |
| `MACOS_CERTIFICATE_PASSWORD` | the `.p12` password |
| `MACOS_SIGN_IDENTITY` | e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_API_KEY` | an App Store Connect API key (`.p8`), base64-encoded, for notarization |
| `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` | that key's ID and issuer ID |

Locally: `MACOS_SIGN_IDENTITY="Developer ID Application: …" packaging/macos/build-app.sh --universal --dmg`,
then `APPLE_API_KEY_PATH=… APPLE_API_KEY_ID=… APPLE_API_ISSUER=… packaging/macos/notarize.sh dist/Waxseal-<v>-macos-universal.dmg`
(or `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`). The app is signed with the hardened
runtime and `packaging/macos/entitlements.plist` (microphone only).

**Windows**: an OV or EV code-signing certificate as a `.pfx`:

| Secret | Value |
|---|---|
| `WINDOWS_CERTIFICATE` | the `.pfx`, base64-encoded |
| `WINDOWS_CERTIFICATE_PASSWORD` | its password |

`build.ps1` signs every `.exe` and the installer through `WINDOWS_SIGN_COMMAND`, which the
workflow sets to `signtool sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 /f … /p …`.
For **Azure Trusted Signing** instead, set `WINDOWS_SIGN_COMMAND` in the workflow to signtool
with the Trusted Signing dlib, e.g.
`& signtool.exe sign /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 /dlib <path>\Azure.CodeSigning.Dlib.dll /dmdf <path>\metadata.json`
with the Azure credentials (`AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`) in the
environment.

**Linux** packages are not signed; `SHA256SUMS` is published with every release.

## 3. Cutting a release

1. Update the version in `Cargo.toml` (`[workspace.package] version`), the entry in
   `CHANGELOG.md` (`## <version> — <date>`), and `site/src/data/release.json` (`version`).
   Commit.
2. Tag and push: `git tag v<version> && git push origin main v<version>`. The **Build** workflow
   tests and packages Linux, Windows and macOS, and runs the packaged speech and notes engines on
   synthesized speech on each. Wait for it to pass.
3. Build the universal macOS image locally (signed and notarized once set up):
   `packaging/macos/build-app.sh --universal --dmg`.
4. Assemble and publish:
   ```sh
   UPDATE_SIGNING_KEY_FILE=~/waxseal-keys/update-signing.seed packaging/release.sh v<version> --publish
   ```
   It downloads the CI installers, adds the macOS image, writes `SHA256SUMS`, writes and signs
   `site/src/static/updates/latest.json`, fills in sizes and the date in
   `site/src/data/release.json`, and creates (or updates) the release on `waxseal-site` — as a
   pre-release while the version has a suffix such as `-beta.1`.
5. Commit the manifest and `release.json` changes, then publish the website:
   `site/scripts/publish.sh <checkout of waxseal-site>`, review, commit and push in that checkout.
   GitHub Pages deploys it; the app's update check reads
   `https://nearbycoder.github.io/waxseal-site/updates/latest.json`.
6. Check: each download link on the website, `SHA256SUMS`, a fresh install on each OS, and an
   older build offering the update.

## 4. If something goes wrong

- A bad installer: delete the asset or the release on `waxseal-site`, fix, re-run steps 2–5
  with a new version (never reuse a version number that has shipped).
- A bad manifest: publish the previous `latest.json` again. The app ignores manifests that don't
  verify, so a broken signature only means nobody is offered the update.

## What users see before signing

- **macOS**: the app is ad hoc signed, so the first open says Apple could not verify it. Open it
  once from *System Settings → Privacy & Security → Open Anyway* (or Control-click → Open on
  older macOS).
- **Windows**: SmartScreen shows "Windows protected your PC" for an unsigned installer; *More
  info → Run anyway*. Signing with a reputable certificate removes it over time; an EV
  certificate or Trusted Signing removes it immediately.
- **Linux**: mark the AppImage executable (`chmod +x`) or install the `.deb` with
  `sudo apt install ./waxseal_<v>_amd64.deb`. AppImages register `waxseal://` links only when
  integrated by a tool such as AppImageLauncher; the `.deb` registers them itself. Without
  that, paste the license key into *Enter License* instead of using the activation link.
