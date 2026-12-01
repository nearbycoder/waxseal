<p align="center">
  <img src="assets/brand/waxseal-mark.svg" width="76" height="76" alt="Waxseal emblem — an oxblood wax seal impressed with a waveform">
</p>

<h1 align="center">Waxseal</h1>

<p align="center"><strong>Meeting notes, sealed.</strong></p>

<p align="center">
  <a href="https://github.com/nearbycoder/waxseal/actions/workflows/ci.yml"><img src="https://github.com/nearbycoder/waxseal/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="https://github.com/nearbycoder/waxseal/releases/latest"><img src="https://img.shields.io/github/v/release/nearbycoder/waxseal?label=release&color=8B2A22" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-4F6B52" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-4A433B" alt="Platforms: macOS, Windows, Linux">
</p>

Waxseal is a **free, open-source (MIT)**, native desktop meeting recorder, transcriber, and structured note-taker for macOS, Windows, and Linux. It records both sides of any call — your microphone and your computer's audio output on separate channels, with no meeting bot — transcribes locally with `whisper.cpp`, and writes structured notes in profession-specific templates with `llama.cpp` and Qwen3. Every recording, transcript, and note is encrypted at rest (`XChaCha20-Poly1305`) on your machine; there is no account, no cloud server, and no telemetry.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/library-dark.png">
    <img src="docs/images/library-light.png" alt="Waxseal main window displaying structured legal memo notes for a fictional intake call alongside the encrypted meeting library sidebar and audio scrubber">
  </picture>
</p>

<details>
<summary>Watch the end-to-end workflow (consent → live recording → transcript → structured notes → export)</summary>
<p align="center">
  <img src="docs/images/workflow.gif" alt="Animated walkthrough of Waxseal moving from the consent dialog to live dual-channel recording, transcript, structured notes, and the export menu">
</p>
</details>

---

## Download

Waxseal is **100% free and open source** with every feature unlocked. Download the latest release for your operating system, verify against [`SHA256SUMS`](https://github.com/nearbycoder/waxseal/releases/latest/download/SHA256SUMS), or browse the [project website](https://nearbycoder.github.io/waxseal-site/) and [all GitHub releases](https://github.com/nearbycoder/waxseal/releases).

| Platform | Download | File type | Approx. size | Minimum OS | Checksums |
| --- | --- | --- | --- | --- | --- |
| **macOS** *(Apple silicon & Intel)* | [Waxseal-macos-universal.dmg](https://github.com/nearbycoder/waxseal/releases/latest/download/Waxseal-macos-universal.dmg) | Universal `.dmg` disk image | ~30 MB | macOS 13 Ventura *(14.2+ for system audio)* | [SHA256SUMS](https://github.com/nearbycoder/waxseal/releases/latest/download/SHA256SUMS) |
| **Windows** *(x64 Installer)* | [Waxseal-windows-x64-setup.exe](https://github.com/nearbycoder/waxseal/releases/latest/download/Waxseal-windows-x64-setup.exe) | NSIS `.exe` installer | ~15 MB | Windows 10 / 11 (x64, AVX2) | [SHA256SUMS](https://github.com/nearbycoder/waxseal/releases/latest/download/SHA256SUMS) |
| **Windows** *(x64 Portable)* | [Waxseal-windows-x64-portable.zip](https://github.com/nearbycoder/waxseal/releases/latest/download/Waxseal-windows-x64-portable.zip) | Portable `.zip` archive | ~16 MB | Windows 10 / 11 (x64, AVX2) | [SHA256SUMS](https://github.com/nearbycoder/waxseal/releases/latest/download/SHA256SUMS) |
| **Linux** *(x86-64 AppImage)* | [Waxseal-linux-x86_64.AppImage](https://github.com/nearbycoder/waxseal/releases/latest/download/Waxseal-linux-x86_64.AppImage) | Portable `.AppImage` | ~22 MB | glibc 2.35+ (x86-64, AVX2) | [SHA256SUMS](https://github.com/nearbycoder/waxseal/releases/latest/download/SHA256SUMS) |
| **Linux** *(Debian / Ubuntu)* | [waxseal-linux-amd64.deb](https://github.com/nearbycoder/waxseal/releases/latest/download/waxseal-linux-amd64.deb) | Debian `.deb` package | ~18 MB | Ubuntu 22.04+ / Debian 12+ (amd64, AVX2) | [SHA256SUMS](https://github.com/nearbycoder/waxseal/releases/latest/download/SHA256SUMS) |

> **First launch note:** Releases are currently **unsigned** (no paid Apple Developer ID or Microsoft Authenticode certificate yet). See [First launch of an unsigned build](#first-launch-of-an-unsigned-build) below for the quick one-time macOS Gatekeeper and Windows SmartScreen steps.

---

## Features

### Both sides of every call — with no bot

Waxseal captures your microphone (**Me**) and your computer's audio output (**Them**) on separate channels via Core Audio process taps (macOS 14.2+), WASAPI loopback (Windows), or PipeWire/PulseAudio monitor sources (Linux). It works with Zoom, Teams, Google Meet, Webex, FaceTime, Slack, and browser calls without ever joining as a bot, and suppresses speaker bleed automatically when you aren't wearing headphones.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/recording-dark.png">
  <img src="docs/images/recording-light.png" alt="Waxseal live recording panel displaying the elapsed timer, Mark moment and Stop buttons, separate Me and Them audio meters, and live transcript">
</picture>

### Near-live on-device transcription and synced playback

Speech is split at natural pauses and transcribed locally by `whisper.cpp` in ~99 languages with automatic language detection and custom vocabulary support. Click any timestamp to jump audio playback straight to that moment, or click any speaker label to rename them everywhere.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/transcript-dark.png">
  <img src="docs/images/transcript-light.png" alt="Waxseal transcript view showing colour-coded speaker turns, clickable monospace timestamps, and the encrypted audio playback bar">
</picture>

### Nine profession templates — or write your own

Local Qwen3 models (`llama.cpp` with GBNF JSON grammars) produce structured summaries, action items, decisions, and follow-ups shaped for your work: **General meeting**, **Legal memo**, **Progress note (SOAP)**, **Progress note (DAP)**, **Consulting recap**, **Sales call**, **Interview**, **Client review**, and **Lecture**. Edit any built-in template or create your own, and rewrite any meeting's notes with a different template at any time.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/templates-dark.png">
  <img src="docs/images/templates-light.png" alt="Waxseal Templates editor showing all nine built-in templates and customizable section prompts for Progress note (SOAP)">
</picture>

### Instant full-text search across your entire library

Search titles, structured notes, and transcripts simultaneously (`⌘K` / `Ctrl+K`) with accent-insensitive matching and quoted phrases. The search index lives strictly in RAM while unlocked — never written unencrypted to disk — and clicking a match scrolls directly to that speaker turn.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/search-dark.png">
  <img src="docs/images/search-light.png" alt="Waxseal search results highlighting matches for contract across titles, notes, and transcripts">
</picture>

### Clean exports to PDF, Word, Markdown, and clipboard

Export notes (or notes + full transcript) to typeset **PDF** with embedded fonts and heading bookmarks, **Word (`.docx`)**, or **Markdown (`.md`)**, or copy formatted rich text to paste into email, Notion, or your case/clinical system.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/export-menu-dark.png">
  <img src="docs/images/export-menu-light.png" alt="Waxseal Export menu offering PDF, Word docx, Markdown, Copy notes, and Copy transcript">
</picture>

### Encryption at rest, optional passcode lock, and audio deletion

Every meeting file and every second of recorded audio is encrypted on disk with **XChaCha20-Poly1305** using a key in your OS keychain or wrapped with an **Argon2id** passcode with automatic idle locking (`⌘L` / `Ctrl+L`). Turn on *Delete audio after transcription* when you want to keep only transcripts and notes.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/details-dark.png">
  <img src="docs/images/details-light.png" alt="Waxseal Details view showing encryption status, model metadata, and the Delete audio, keep transcript button">
</picture>

### Built-in consent reminder and optional call detection

Every recording starts with a mandatory consent reminder, a one-click read-aloud consent script, and a plain-language [recording-consent guide](docs/legal/consent-guide.md) *(general information, not legal advice)*. Optional call detection notices Zoom, Teams, Webex, FaceTime, and browser calls locally and asks if you'd like to record — never recording automatically.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/detected-dark.png">
  <img src="docs/images/detected-light.png" alt="Waxseal call-detected banner offering to record a detected Zoom call">
</picture>

---

## How it works

1. **First launch & setup:** Create your encrypted local library (OS keychain or optional passcode), test your microphone and system audio, and download your one-time Whisper and Qwen3 models.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/onboarding-models-dark.png">
     <img src="docs/images/onboarding-models-light.png" alt="Step 1: On-device Whisper and Qwen3 model downloads verified with SHA-256">
   </picture>

2. **Confirm consent and choose your template:** Click **Record** (`⌘R` / `Ctrl+R`), pick **Call** or **In person**, select a notes template, tell everyone you are recording, and tick the confirmation box.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/consent-dark.png">
     <img src="docs/images/consent-light.png" alt="Step 2: Before you record consent dialog with template selector and confirmation checkbox">
   </picture>

3. **Record with live local transcription:** Audio is encrypted to disk second by second while `whisper.cpp` transcribes both channels in near-real time. Click **Mark moment** to bookmark key points.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/recording-dark.png">
     <img src="docs/images/recording-light.png" alt="Step 3: Live recording panel with timer, dual level meters, and live transcript">
   </picture>

4. **Review structured notes:** Stop recording (`⌘R` / `Ctrl+R`) and `llama.cpp` writes structured notes in your chosen template. Tick off action items, edit Markdown, rename speakers, or rewrite with another template.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/therapy-dark.png">
     <img src="docs/images/therapy-light.png" alt="Step 4: Structured SOAP progress notes generated on device">
   </picture>

5. **Export or archive encrypted:** Save a typeset PDF, Word `.docx`, or Markdown file, or copy rich text to your clipboard — while everything in Waxseal remains encrypted on your computer.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/export-menu-dark.png">
     <img src="docs/images/export-menu-light.png" alt="Step 5: Exporting notes and transcript as PDF, Word docx, Markdown, or clipboard copy">
   </picture>

---

## Getting started

### Installing on each OS

- **macOS:** Download [`Waxseal-macos-universal.dmg`](https://github.com/nearbycoder/waxseal/releases/latest/download/Waxseal-macos-universal.dmg), open it, and drag **Waxseal** into **Applications**.
- **Windows:**
  - *Installer:* Download and run [`Waxseal-windows-x64-setup.exe`](https://github.com/nearbycoder/waxseal/releases/latest/download/Waxseal-windows-x64-setup.exe) (installs per-user with Start menu shortcut and uninstaller).
  - *Portable:* Download [`Waxseal-windows-x64-portable.zip`](https://github.com/nearbycoder/waxseal/releases/latest/download/Waxseal-windows-x64-portable.zip), extract it, and run `waxseal.exe`.
- **Linux:**
  - *Debian / Ubuntu (`.deb`):*
    ```sh
    sudo apt install ./waxseal-linux-amd64.deb
    ```
  - *Universal AppImage:*
    ```sh
    chmod +x Waxseal-linux-x86_64.AppImage
    ./Waxseal-linux-x86_64.AppImage
    ```
    *(If your distro does not ship FUSE 2, run `./Waxseal-linux-x86_64.AppImage --appimage-extract-and-run` or install `libfuse2`.)*

### First launch of an unsigned build

Because Waxseal is free, open source, and not yet signed with paid Apple or Microsoft certificates, your OS will warn you once when opening a downloaded build. Always verify your download against [`SHA256SUMS`](https://github.com/nearbycoder/waxseal/releases/latest/download/SHA256SUMS) first.

- **macOS Gatekeeper:**
  1. Try opening **Waxseal** from Applications once; click **Done** (or **OK**) on the *"Apple could not verify Waxseal"* warning.
  2. Open **System Settings → Privacy & Security**, scroll to **Security**, and click **Open Anyway** next to Waxseal.
  3. Confirm **Open Anyway** and enter your Mac password / Touch ID.
  *(If macOS says the app is "damaged", run `xattr -dr com.apple.quarantine /Applications/Waxseal.app` in Terminal after verifying `SHA256SUMS`.)*
- **Windows SmartScreen:**
  1. Run `Waxseal-windows-x64-setup.exe` (or `waxseal.exe`).
  2. In the blue **Windows protected your PC** screen, click **More info**.
  3. Click **Run anyway**.

Once opened, Waxseal launches directly into the native desktop onboarding window (captured on a real macOS desktop below):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-window-dark.png">
  <img src="docs/images/macos-window-light.png" alt="Real native macOS window of Waxseal.app on first launch showing traffic lights and the welcome screen">
</picture>

<details>
<summary>Cross-platform UI verification (Windows &amp; Linux CI renders)</summary>
<p><strong>Windows 11 / Server 2022 CI render (<code>Ctrl+,</code> shortcuts &amp; bundled typography):</strong></p>
<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/windows-library-dark.png">
    <img src="docs/images/windows-library-light.png" alt="Waxseal main library rendered on Windows CI runner showing Ctrl+, shortcut labels and crisp bundled typography">
  </picture>
</p>
<p><strong>Linux (Ubuntu 22.04 CI render):</strong></p>
<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/linux-library-dark.png">
    <img src="docs/images/linux-library-light.png" alt="Waxseal main library rendered on Linux CI runner showing Ctrl+, shortcut labels and crisp bundled typography">
  </picture>
</p>
</details>

### Permissions Waxseal asks for

| Permission | OS | Why Waxseal asks | How to grant or revoke |
| --- | --- | --- | --- |
| **Microphone** | macOS, Windows, Linux | Records your voice (**Me** / **Room**). | macOS: *System Settings → Privacy & Security → Microphone*. Windows: *Settings → Privacy & security → Microphone*. |
| **Screen & System Audio Recording** | macOS 14.2+ | Captures the other side of calls (**Them**) via Core Audio process tap. Waxseal never captures your screen or video. | macOS: *System Settings → Privacy & Security → Screen & System Audio Recording*. *(On unsigned updates, remove the stale entry with `−` and re-add; see [TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md#permissions-that-didnt-take).)* |
| **Notifications** | macOS, Windows, Linux | Optional alert when call detection spots an active meeting. | Turn off *Offer to record when a call starts* in Waxseal *Settings → Recording*, or revoke in OS notification settings. |
| **System Keychain / Credential Store** | macOS, Windows, Linux | Stores your random 256-bit library encryption key (default mode). | Not used if you enable an Argon2id passcode in *Settings → Privacy & security*. |

### First-run guide & finding Waxseal afterwards

- Follow the 6-step onboarding flow to choose keychain vs. passcode encryption, verify mic + system audio, and start the one-time model downloads (see [docs/USER-GUIDE.md](docs/USER-GUIDE.md#1-first-run-setup)).
- **Where to find Waxseal afterwards:**
  - **macOS:** `/Applications/Waxseal.app`, Spotlight, and the **menu bar icon** (turns red while recording; closing the window keeps recording in the background).
  - **Windows:** **Start menu → Waxseal** (installer) and the **system tray icon** in the taskbar notification area.
  - **Linux:** Your desktop **application launcher** (`.deb`), the AppImage file, and the **system tray** *(requires AppIndicator extension on GNOME)*.

---

## System requirements

| Requirement | Minimum | Recommended |
| --- | --- | --- |
| **OS** | macOS 13 Ventura · Windows 10 x64 · Linux x86-64 (glibc 2.35+, e.g. Ubuntu 22.04+) | macOS 14.2+ (required for system-audio tap) · Windows 11 x64 · Ubuntu 24.04 / Fedora 40+ |
| **CPU & architecture** | Apple silicon (`arm64`) or x86-64 with **AVX2, FMA, F16C, BMI2** (2013+ CPUs) | Apple silicon (M1 or newer) or modern 6+ core x86-64 CPU |
| **RAM** | 8 GB (runs Whisper Base/Small + Qwen3 1.7B) | 16 GB+ (runs Whisper Large v3 Turbo + Qwen3 4B Instruct); 48 GB+ unlocks Qwen3 30B-A3B |
| **GPU** | **Optional — CPU always works.** Without a GPU, transcription and notes run on CPU threads and never drop audio. | **macOS:** Metal GPU acceleration included. **Windows & Linux:** official `1.0.0` packages run on CPU; Vulkan/CUDA GPU engines can be built from source. |
| **Disk space** | ~1.5 GB free (app + compact models) | 4–5 GB free (recommended models + encrypted recordings; ~115 MB/hour stereo audio, or near-zero with *Delete audio after transcription*) |
| **Linux desktop & audio** | X11 or Wayland · PipeWire (`pipewire-pulse`) or PulseAudio · Secret Service keyring optional (`vault.key` fallback) | Tested in CI on Ubuntu 22.04 (Xvfb X11 + Mesa lavapipe Vulkan); real-hardware Linux recording is community-tested |

---

## Privacy at a glance

- **Stays 100% on your computer:** microphone audio, call audio, transcripts, notes, speaker names, custom vocabulary, custom templates, full-text search index (RAM only), and encryption keys. Waxseal creates **no account**, sends **zero telemetry/analytics/crash reports**, and writes **no log files**.
- **Every outbound network request Waxseal can make:**
  1. **One-time model downloads** *(only when you initiate them)*: pinned immutable file URLs on `https://huggingface.co/ggerganov/whisper.cpp/...` and `https://huggingface.co/unsloth/Qwen3-...-GGUF/...` (verified against hardcoded SHA-256 checksums before loading).
  2. **Optional update check** *(can be turned off in setup or Settings → About)*: `https://nearbycoder.github.io/waxseal-site/updates/latest.json` (verified against Waxseal's embedded Ed25519 public key; never auto-installs).

See [PRIVACY.md](PRIVACY.md) for the complete, line-by-line privacy statement.

---

## Build from source

Requires Rust `1.99.1` (pinned in `rust-toolchain.toml`, installed automatically by `rustup`), plus CMake + C/C++ + `libclang` for the speech and notes engines:

```sh
git clone https://github.com/nearbycoder/waxseal.git
cd waxseal

# Build and test the pure-Rust app, core, audio, and UI suite (no CMake needed)
cargo build
cargo test

# Build the whisper.cpp & llama.cpp engines (example: macOS Metal; omit --features for CPU)
cargo build --release -p waxseal -p waxseal-stt -p waxseal-llm \
  --features waxseal-stt/metal,waxseal-llm/metal
```

Read **[docs/BUILDING.md](docs/BUILDING.md)** for full macOS, Windows, and Linux prerequisites (`apt`, `dnf`, `pacman`, Visual Studio Build Tools), GPU options, packaging commands, and troubleshooting.

---

## Documentation index

- **[docs/USER-GUIDE.md](docs/USER-GUIDE.md)** — complete user manual: every screen, all 9 profession template examples, call audio & Bluetooth fixes, models & offline mode, security/passcodes, exports, settings reference, shortcuts, and uninstall.
- **[docs/BUILDING.md](docs/BUILDING.md)** — building, running, testing, screenshot regeneration (`cargo xtask screenshots`), and packaging from source on macOS, Windows, and Linux.
- **[docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md)** — FAQ, unsigned warnings, permissions, Bluetooth/audio issues, Linux quirks, GPU fallback, and capturing logs.
- **[ARCHITECTURE.md](ARCHITECTURE.md)** — system Mermaid diagram, crate/module map, threading model, encryption internals, model management, and signed updates.
- **[PRIVACY.md](PRIVACY.md)** — plain-language privacy statement covering local storage, encryption, and every network URL.
- **[docs/legal/consent-guide.md](docs/legal/consent-guide.md)** — draft plain-language overview of one-party and all-party recording-consent rules *(general information, not legal advice)*.
- **[RELEASE.md](RELEASE.md)** — maintainer guide for cutting cross-platform releases from tags on free GitHub-hosted runners.
- **[CONTRIBUTING.md](CONTRIBUTING.md)** — development workflow, lints, adding UI tests/screenshots, and pull request guidelines.
- **[SECURITY.md](SECURITY.md)** — how to report security vulnerabilities privately via GitHub Security Advisories.
- **[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)** — Contributor Covenant v2.1.
- **[CHANGELOG.md](CHANGELOG.md)** — release history.
- **[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)** — complete license notices for every shipped Rust crate, native library, font, and model.

---

## Contributing, license, and acknowledgements

- **Contributing:** Pull requests, bug reports, template improvements, and platform testing (especially real-hardware Windows and Linux audio/GPU testing) are very welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
- **License:** Waxseal is open source under the **[MIT License](LICENSE)** (`Copyright (c) 2026 nearbycoder and contributors`).
- **Acknowledgements:** Built with [Rune](https://github.com/anomalyco/rune), [`whisper.cpp`](https://github.com/ggml-org/whisper.cpp) and OpenAI Whisper weights (MIT), [`llama.cpp`](https://github.com/ggml-org/llama.cpp) and Alibaba Cloud Qwen3 weights (Apache-2.0, GGUF conversions by Unsloth), `cpal`, `symphonia`, `krilla`, and the RustCrypto `chacha20poly1305` and `argon2` crates. Typography uses Newsreader, Inter, and IBM Plex Mono (SIL OFL 1.1). Full attributions live in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
