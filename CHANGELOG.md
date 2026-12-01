# Changelog

All notable changes to Waxseal. Versions follow [Semantic Versioning](https://semver.org).

## 1.0.0 — 2026-12-01

First stable release — **100% free and open source under the MIT License**.

### Changed & removed
- **Open-sourced under MIT:** removed the 14-day trial, offline license activation, `waxseal://` license URL scheme, checkout service, and all paywalls. Every feature is unlocked for everyone with no account.
- **Seamless upgrade from `1.0.0-beta.1`:** launching `1.0.0` automatically cleans up legacy `trial` and `license_key` fields from `preferences.json`, deletes any leftover `license.key` file, and removes the old `io.github.nearbycoder.waxseal.trial` keychain item.
- **Unified About & Updates section** in Settings showing version, MIT license badge, source repository link, consent guide, privacy policy, third-party notices, and update checks.
- **Free cross-platform releases on GitHub:** macOS universal `.dmg`, Windows x64 installer and portable `.zip`, and Linux x86-64 `.AppImage` and `.deb` with stable asset filenames and `SHA256SUMS`.

### Added & polished
- **Appearance switcher in Settings:** choose *System*, *Light (Paper)*, or *Dark (Lamplight)* live inside Settings.
- **UI polish pass:**
  - Redesigned the live recording panel into a crisp two-row layout that stays balanced from `860×580` to `1600×1000`.
  - Separated the warm parchment/lamplight sidebar from the reading pane with a full-height hairline divider and removed the duplicate meeting title from the toolbar.
  - Upgraded dark-mode wax red contrast (`#B53B30` fills with warm ivory text and `#E57265` accent ink), light-mode switch thumbs, and disabled primary button contrast.
  - Fixed the consent dialog's template picker to use a bordered full-width field and widened the export menu with a section divider.
  - Fixed default window dimensions (`980×680`, min `860×580`) to fit comfortably inside `1024×768` displays and fixed dialog initial focus (Cancel on destructive confirmations, main action elsewhere).
- **Complete public documentation:** comprehensive `README.md`, `docs/BUILDING.md`, `docs/USER-GUIDE.md`, `docs/TROUBLESHOOTING.md`, Mermaid architecture diagram, community files, and `cargo xtask screenshots` pipeline.

> **Known release notes:** macOS builds run Metal GPU acceleration on both Apple silicon and Intel Macs. Official Windows and Linux `1.0.0` packages currently run the speech and notes engines on the CPU (x86-64 with AVX2); Vulkan GPU engines can be built from source. Builds are currently unsigned; see [Getting started](README.md#getting-started).

## 1.0.0-beta.1 — 2026-12-01 (pre-release)

The first public test build (unsigned pre-release for macOS, Windows, and Linux).

- Record both sides of any call — microphone as **Me**, system audio as **Them** — or a meeting in the room.
- Near-live, on-device transcription with `whisper.cpp`; automatic language detection and custom vocabulary.
- Structured notes from a local model (`llama.cpp`): summary, decisions, action items, follow-ups, across 9 built-in profession templates — general meeting, legal memo, SOAP and DAP progress notes, consulting recap, sales call, interview, client review, and lecture — or your own templates.
- Full-text search across every meeting; export to Markdown, PDF, and Word (`.docx`), or copy as rich text.
- Encryption at rest (`XChaCha20-Poly1305`) with OS keychain or Argon2id passcode protection and optional deletion of audio after transcription.
- Mandatory consent reminder before every recording with a built-in recording-consent guide.
- Optional meeting detection for Zoom, Teams, Webex, FaceTime, and browser calls.
