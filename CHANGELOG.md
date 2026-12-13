# Changelog

All notable changes to Waxseal. Versions follow [Semantic Versioning](https://semver.org).

## 1.0.2 — 2026-12-13

Second deep optimization pass across core storage, search, audio DSP, playback, export engines, desktop UI, background services, packaging, and website, plus Rune and CI runner updates.

### Performance & architecture
- **Core storage, crypto & search:** parallel multi-core library decryption/loading (`Store::load_all`), pre-sized JSON serialization buffers, stack-allocated stream AAD and overflow-checked chunk bounds, `Zeroizing` plaintext guards on seal error paths, atomic rollback of vault metadata on save failure, single-pass startup preference loading and legacy cleanup (`Prefs::load_and_cleanup`), durable `sync_all()` on preference writes, top-`limit` partial selection (`select_nth_unstable_by`) with deferred snippet formatting and single-pass single-term search, zero-allocation live process detection (`ProcessScanner::detect`), fast-fail `Content-Length`/`Content-Range` download validation, and 256 KiB response caps + zero-alloc canonical JSON formatting in update verification.
- **Audio DSP, playback & AI workers:** 4-way unrolled SIMD-friendly FIR dot products with drift-free exact integer stepping (e.g. 48 kHz → 16 kHz), 4-way unrolled VAD energy calculation and slice-based pre-roll copies, exact-sized audio capture packet copies (cutting callback memory churn by 8×–25×), click-free 4 ms fade-in/fade-out gain ramps on playback start/pause/seek, bulk `SealedWriter` channel draining, zero-clone per-packet audio import, 8 MiB IPC request caps with buffered worker stdin pipes, cached GGUF chat templates and zero-copy UTF-8 completion returns in `waxseal-llm`, and zero-allocation empty-segment filtering in `waxseal-stt`.
- **Exporters, summarization & desktop UI:** single-buffer streaming plain-text export (eliminating intermediate `Vec<String>` allocations), zero-alloc inline `<br>` detection and in-place inline trimming, cached 128-bit ASCII font coverage bitsets, pure-LTR single-pass PDF line building, deduplicated PDF fill state emissions, zero-clone map-reduce group ranges in `summarize`, borrowed template iteration (`App::template_refs`) eliminating deep template clones on UI frames, and single-pass speaker metadata lookups in transcripts.
- **Services, tooling & website:** automatic cancellation of in-flight summaries and active playback on meeting delete/lock/shutdown, zero-HashMap fixed-slot audio segmenter and speaker-tail tables in the recorder, parallelized `cargo xtask notices` metadata resolution, safe temp-file cleanup traps in macOS/Linux packaging scripts, cached CSP/date formatters and quote-safe CSS minification in `site/`, and auto-disconnecting scroll reveal observers + cached tab panel references in `site.js`.

### Dependencies & CI
- Updated Rune (`rune`, `rune-kit`, `rune-notify`, `rune-mac`, and patches) to `e475ac3b` and refreshed `Cargo.lock` and `THIRD_PARTY_NOTICES.md`.
- Upgraded GitHub Actions workflows across the repository and website publisher to Node 24 actions (`actions/checkout@v7`, `actions/setup-node@v7`, `actions/cache@v6`, `actions/upload-artifact@v7`, `actions/download-artifact@v8`, `actions/configure-pages@v6`, `actions/upload-pages-artifact@v5`, `actions/deploy-pages@v5`) and Node 24 LTS.

## 1.0.1 — 2026-12-12

Performance, reliability, and dependency maintenance release across the core library, audio pipeline, local AI workers, desktop UI, and website.

### Performance & architecture
- **Crypto & vault hardening:** single-allocation in-place XChaCha20-Poly1305 encryption/decryption, cached stream cipher state, zeroized plaintext and key buffers (`Zeroizing`), durable `sync_all()` + temp-file cleanup on atomic writes, and path-traversal guards on all audio store lookups.
- **Search & meeting detection:** zero-allocation ASCII folding, compact index offset maps (~89% smaller index memory on ASCII transcripts), O(1) index upsert/remove/lookup, merged overlapping highlights, zero-allocation case-insensitive process matching, and persistent `sysinfo::System` reuse in the call watcher.
- **Audio pipeline & local engines:** precomputed polyphase Blackman-windowed sinc resampler (fast integer-ratio path + 256-phase LUT), zero-copy `F32` capture callbacks, event-driven capture shutdown, zeroized/reused sealed audio scratch buffers, streaming 16 KiB IPC PCM framing, proper child reaping to prevent zombie workers, and persistent `LlamaContext`/`LlamaBatch` KV-cache reuse across summarization passes in `waxseal-llm`.
- **Transcript, notes & export engines:** UTF-8-safe zero-allocation marker stripping and echo detection, zero-clone LLM prompt speaker views, CJK-aware token chunking, cached built-in templates, streaming HTML/DOCX XML escaping with cached static OOXML parts, cached bundled PDF fonts, reused `rustybuzz` buffers, and single-pass table shaping.
- **Desktop UI, services & website:** cached light/dark `Ink` and `Kit` palettes, cached tray icon bitmaps, off-thread PDF/DOCX exports and audio device enumeration, atomic state-version checks in the recorder loop, streaming SHA-256 hashing in `xtask` and `packaging/release.sh`, parallelized website builds and WebP encoding, and layout-thrash-free scroll/reveal scripts.

### Bug fixes
- **Playback scrubber:** fixed the playback clock thread failing to restart after pausing and resuming or seeking a recording.
- **Passcode idle auto-lock:** scheduled wakeups in the UI event loop so idle locking fires reliably even when the window receives no input.
- **Template editor:** preserved section IDs when reordering or removing sections in custom or edited templates.
- **Playback seek race:** guarded concurrent playback seeks with a generation counter.
- **Summarization & JSON repair:** replaced fragile transcript string matching for map-reduce detection, bounded overlong CJK lines within the context token budget, and repaired truncated `\uXXXX` escapes and dangling object keys.
- **Bookmark persistence:** persisted live recording bookmarks immediately instead of waiting for recording end.

### Dependencies
- Updated Rune (`rune`, `rune-kit`, `rune-notify`, `rune-mac`, and patches) to `0d44733c`, `symphonia` to `0.6` (with SIMD and AIFF/CAF support), `base64` to `0.23`, `getrandom` to `0.4`, `windows-registry` to `0.101`, `resvg` to `0.50`, `html-validate` to `11.28.0`, and refreshed `Cargo.lock` and `THIRD_PARTY_NOTICES.md`.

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
