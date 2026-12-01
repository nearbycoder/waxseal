# Changelog

All notable changes to Waxseal. Versions follow [Semantic Versioning](https://semver.org);
every 1.x release is included with a Waxseal 1 license.

## Unreleased

- GPU engines (Vulkan) for Windows and Linux: built and packaged by the release workflow, not yet
  released while they wait for testing on real GPUs. Waxseal tries them first and falls back to
  the CPU engines by itself when the graphics driver can't start them, or when they stall or fail;
  *Settings → Use the GPU* turns them off.
- The notes engine reports the GPU it actually found (or the CPU) in Settings.

## 1.0.0-beta.1 — 2026-12-01 (pre-release)

The first public build. Unsigned pre-release for macOS, Windows and Linux.

- Record both sides of any call — microphone as **Me**, system audio as **Them** — or a
  meeting in the room.
- Near-live, on-device transcription with whisper.cpp; automatic language detection and custom
  vocabulary.
- Structured notes from a local model (llama.cpp): summary, decisions, action items,
  follow-ups, in profession templates — legal memo, SOAP and DAP progress notes, consulting
  recap, sales call, interview, lecture — or your own.
- Full-text search across every meeting; export to Markdown, PDF and Word, or copy.
- Encryption at rest with the key in your OS keychain or behind a passcode; optional deletion
  of audio after transcription.
- Consent reminder before every recording, with a guide to recording-consent laws.
- Meeting detection for Zoom, Teams, Webex, FaceTime and browser calls (optional).
- 14-day trial with every feature; offline license activation.

In this pre-release the Windows and Linux builds run the speech and notes engines on the CPU
(an x86-64 processor with AVX2); GPU engines for Windows and Linux come in a later build. The Mac
build uses the GPU (Metal). The builds are not code-signed yet: the download section explains how
to open them.
