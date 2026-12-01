# Waxseal architecture

Waxseal is three executables written in Rust. `waxseal` is the desktop app: its window and tray are drawn with the [Rune](https://github.com/anomalyco/rune) UI framework, and background threads handle recording, encryption, storage, exports, and downloads. `waxseal-stt` (`whisper.cpp`) and `waxseal-llm` (`llama.cpp`) are the speech and notes engines; the app spawns them as isolated child processes and communicates over stdin/stdout pipes.

Everything runs on the user's computer. The only network traffic is one-time model downloads (pinned Hugging Face commits, verified with SHA-256) and an optional signed update check (see [PRIVACY.md](PRIVACY.md)).

## System overview

```mermaid
flowchart TD
    subgraph App["waxseal (desktop process)"]
        UI["UI thread (Rune)<br/>views, input, Live meters, in-memory search"]
        HUB["waxseal-backend thread (Hub)<br/>vault, encrypted store, job orchestration"]
        REC["waxseal-recorder + cpal capture threads<br/>Mic (Me) & System Audio (Them) -> 16 kHz PCM + VAD"]
        TR["waxseal-transcriber / notes / import threads"]
        EXP["Exporters<br/>PDF (krilla), DOCX, Markdown, Clipboard"]
        WATCH["waxseal-detect + Tray icon"]
        NET["Optional network threads<br/>Hugging Face models & signed latest.json"]
    end

    subgraph Disk["Local disk (OS user folders)"]
        VAULT["Library/ (XChaCha20-Poly1305)<br/>vault.json, library.wxs, meetings/*.wxs, audio/*.wxa"]
        KEYCHAIN["OS Keychain / Argon2id Passcode / vault.key"]
        PREFS["preferences.json (non-sensitive settings)"]
        MODELS["Models/ (Whisper GGML + Qwen3 GGUF)"]
    end

    subgraph Engines["Isolated child processes (JSONL + PCM over pipes)"]
        STT["waxseal-stt<br/>whisper.cpp + ggml"]
        LLM["waxseal-llm<br/>llama.cpp + ggml (GBNF grammars)"]
    end

    UI -- "Cmd (mpsc)" --> HUB
    HUB -- "Event (AppHandle)" --> UI
    REC -- "Live meters" --> UI
    HUB --> REC
    HUB --> TR
    HUB --> EXP
    WATCH -- "Call detected" --> UI
    HUB --> NET

    REC -- "STREAM encrypted 1s chunks" --> VAULT
    HUB <--> VAULT
    HUB <--> KEYCHAIN
    HUB <--> PREFS
    NET -- "SHA-256 verified" --> MODELS

    TR <--> |"JSONL + 16 kHz PCM"| STT
    TR <--> |"JSONL + GBNF grammar"| LLM
    MODELS -. "read-only" .-> STT
    MODELS -. "read-only" .-> LLM
```

## Crate and module map

File paths below are relative to the repository root:

| Crate / Path | Role | Key modules |
| --- | --- | --- |
| [`crates/waxseal`](crates/waxseal) | Desktop app (`#![deny(unsafe_code)]`) | `main.rs` (Rune `AppSpec`, shortcuts, startup cleanup), `state.rs` (`App` state & `Event`), `actions.rs` (state transitions), `theme.rs` (Paper/Lamplight palettes), `tray.rs`, `scenes.rs` (headless fixtures), `ui_tests.rs` (29 headless UI tests), `ui/` (`library`, `meeting`, `settings`, `templates`, `onboarding`, `dialogs`, `widgets`), `services/` (`hub`, `recorder`, `engines`, `keystore`, `watch`) |
| [`crates/waxseal-core`](crates/waxseal-core) | Pure-Rust domain library (no UI or audio I/O) | `crypto.rs` (`XChaCha20-Poly1305`), `vault.rs` (Keychain/Argon2id/KeyFile key management), `store.rs` (atomic encrypted meeting/library persistence), `model.rs`, `transcript.rs` (hallucination & echo filtering), `search.rs` (in-memory Unicode-folded search), `templates.rs` (9 built-in profession templates), `summarize.rs` (map-reduce summarizer), `gbnf.rs` (JSON grammar generator), `ipc.rs` & `worker.rs` (engine protocol & client), `engines.rs` (model registry & hardware sizing), `download.rs` (resumable SHA-256 downloads), `update.rs` (Ed25519 manifest verification), `prefs.rs`, `export/` (`markdown`, `pdf/`, `docx`) |
| [`crates/waxseal-audio`](crates/waxseal-audio) | Audio capture, processing & sealed storage | `capture.rs` (Core Audio process tap, WASAPI loopback, PulseAudio/PipeWire monitor), `resample.rs` (windowed-sinc 16 kHz mono), `vad.rs` (adaptive energy VAD), `sealed.rs` (`WXA1` STREAM encrypted audio), `playback.rs` (in-memory decryption playback), `import.rs` (`symphonia` decoder) |
| [`crates/waxseal-stt`](crates/waxseal-stt) | Speech-to-text worker executable | Wraps `whisper-rs` (`whisper.cpp`) over JSONL + PCM stdin/stdout |
| [`crates/waxseal-llm`](crates/waxseal-llm) | Note-generation worker executable | Wraps `llama-cpp-2` (`llama.cpp`) with GBNF grammar-constrained sampling |
| [`xtask`](xtask) | Developer & release tooling | `main.rs` (`keygen`, `sign-manifest`, `verify-manifest`, `sha256`, `fetch-model`, `demo-notes`), `icons.rs`, `notices.rs`, `screenshots.rs` |
| [`packaging/`](packaging) | Cross-platform installers & scripts | macOS universal `.app`/`.dmg`, Windows NSIS installer + portable `.zip`, Linux `.AppImage` + `.deb`, `engine-cpu.sh`, `release.sh` |
| [`site/`](site) | Static marketing website | Zero-framework ESM generator published to GitHub Pages (`nearbycoder/waxseal-site`), sharing screenshots from `docs/images/` |

## Threading model

### UI thread and backend hub

`crates/waxseal/src/main.rs` runs Rune's UI loop on the main thread (`ui::view`, `on_key`, `poll`). The UI thread **never** touches disk, audio devices, keychains, models, or the network. Every user action sends a `Cmd` over an `mpsc` channel to the `waxseal-backend` thread (`services/hub.rs`), which executes commands serially and pushes `Event` updates back via `AppHandle::update`. Live recording level meters bypass full view rebuilds by writing directly to `rune::Live<[f32; 2]>` values.

Long-running work runs on dedicated named threads:

| Thread | Responsibility |
| --- | --- |
| `waxseal-backend` | Serializes vault open/unlock, atomic meeting saves/deletes, preferences, playback commands, exports, and job spawning. |
| `waxseal-recorder` | Routes captured audio packets simultaneously into the STREAM encrypted `.wxa` file and per-channel VAD segmenters. |
| `waxseal-capture-mic`, `waxseal-capture-system`, `waxseal-capture` | Hold OS capture streams independently (on macOS, creating a process tap on the mic thread can stall) and stop them cleanly. |
| `waxseal-transcriber` | Feeds completed speech chunks to `waxseal-stt` in order without ever blocking audio capture. |
| `waxseal-notes` | Runs map-reduce summarization through `waxseal-llm`; starting a new job for the same meeting cancels the prior one. |
| `waxseal-import` | Decodes imported audio files, seals an encrypted copy, segments via VAD, and transcribes. |
| `waxseal-download` | Downloads and SHA-256-verifies one model per kind (`Speech` / `Notes`) with resume and cancellation support. |
| `waxseal-updates` | Performs the optional signed manifest fetch. |
| `waxseal-audio-test`, `waxseal-mic-check` | Non-persistent onboarding audio checks. |
| `waxseal-playback-clock` | Reports playback position at 4 Hz. |
| `waxseal-engine-reaper` | Checks every 20 s and shuts down idle engines (speech after 2 min, notes after 5 min) to free RAM/VRAM. |
| `waxseal-worker-out`, `waxseal-worker-err` | Stream stdout JSONL replies and retain the last 12 stderr lines per child engine. |
| `waxseal-detect` | Polls every 5 s for active call apps + mic usage when call detection is enabled. |

Only one instance runs per user (`rune::single_instance`). On quit while recording, the backend stops capture, flushes remaining audio and transcript chunks (up to 20 s), saves the meeting, and terminates child engines.

### Isolated engine processes

Running `whisper.cpp` and `llama.cpp` as child processes prevents a C++ crash, OOM, or GPU driver reset from taking down the UI or losing a live recording, and isolates the two separate `ggml` builds they vendor.

- **Protocol (`core/ipc.rs`):** One JSON object per line on stdin/stdout; `transcribe` requests are followed by exact raw little-endian 16-bit 16 kHz mono PCM bytes (capped at 64 MiB).
- **Supervisors (`app/services/engines.rs`):** Start engines lazily with `(cores - 2).clamp(2, 8)` threads and memory-sized `--ctx`. If a GPU launch fails, the supervisor transparently falls back to CPU (`--no-gpu`). Cancelling a notes generation kills the `waxseal-llm` child immediately.

## Audio capture, VAD, and transcription

- **Capture (`audio/capture.rs`):** `cpal` on all three OSes, resampled to 16 kHz mono via a windowed-sinc filter (`audio/resample.rs`):
  - **macOS:** Core Audio input + Core Audio process tap (macOS 14.2+, *Screen & System Audio Recording* permission).
  - **Windows:** WASAPI microphone + WASAPI default-output loopback.
  - **Linux:** PulseAudio protocol (PulseAudio or PipeWire's `pipewire-pulse`) microphone + default sink `.monitor` source.
- **Voice-activity segmentation (`audio/vad.rs`):** Tracks an adaptive noise floor, opens a chunk after three consecutive 20 ms frames 10 dB above the floor (and above −52 dBFS) with 300 ms pre-roll, closes after 700 ms of quiet, drops chunks under 300 ms, and splits monologues at 25 s on the quietest frame in the last 4 s.
- **Cleaning & echo suppression (`core/transcript.rs`):** Strips Whisper non-speech artifacts (`[BLANK_AUDIO]`, `(music)`) and near-silence hallucinations (`no_speech > 0.6`), caps runaway repetitions, and drops `Me` segments when ≥ 60% of their words overlap a `Them` segment within 1.5 s (removing speaker bleed when not using headphones).

## Notes summarization and templates

`core/summarize.rs` fits any meeting length into a fixed memory footprint (`6,144`, `8,192`, or `16,384` context tokens depending on system RAM):

1. **One pass** if prompt + transcript + 2,048 output tokens fit in context.
2. **Map-reduce** otherwise: splits the transcript into context-sized slices, condenses each slice into section bullets + action items/decisions/follow-ups, iteratively reduces groups until they fit, and runs a final formatting pass.
3. **GBNF grammars (`core/gbnf.rs`):** Every `llama.cpp` completion is constrained token-by-token to exact valid JSON matching the selected template's section IDs and array caps, ordering short lists (`summary`, `action_items`, `decisions`, `follow_ups`) before long sections so the token budget never truncates action items.
4. **Templates (`core/templates.rs`):** 9 built-in profession templates (`general`, `legal_memo`, `soap`, `dap`, `consulting`, `sales_call`, `interview`, `advisor_review`, `lecture`), plus user edits and custom templates stored inside `library.wxs`.

## Storage and encryption

| Folder | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Library (encrypted) | `~/Library/Application Support/Waxseal/Library/` | `%APPDATA%\Waxseal\Library\` | `~/.local/share/waxseal/Library/` |
| Preferences (plain JSON) | `~/Library/Application Support/Waxseal/preferences.json` | `%APPDATA%\Waxseal\preferences.json` | `~/.config/waxseal/preferences.json` |
| Models (public files) | `~/Library/Caches/Waxseal/Models/` | `%LOCALAPPDATA%\Waxseal\Cache\Models\` | `~/.cache/waxseal/Models/` |

```text
Library/
  vault.json          protection mode, Argon2id params, wrapped key, key verifier
  vault.key           256-bit data key (only in key-file fallback mode, 0600)
  library.wxs         templates, default template, custom vocabulary, your name
  meetings/<id>.wxs   one meeting (title, metadata, speakers, transcript, notes, bookmarks)
  audio/<id>.wxa      STREAM-encrypted 16 kHz PCM audio (left = Me, right = Them)
```

- **Vault (`core/vault.rs`):** Random 256-bit data key protected by either the OS keychain (`io.github.nearbycoder.waxseal.vault`), an **Argon2id** passphrase (64 MiB, 3 iterations, 1 lane, random 16-byte salt; key wrapped with XChaCha20-Poly1305; zeroed on drop/lock), or `vault.key` when no system keyring exists.
- **Records (`core/crypto.rs`):** `WXS1` header + fresh 24-byte random nonce + XChaCha20-Poly1305 ciphertext with record type and meeting ID bound in AAD (preventing record swapping or tampering). Written atomically via temp file + fsync + rename.
- **Audio (`audio/sealed.rs`):** `WXA1` STREAM construction over XChaCha20-Poly1305 with a 19-byte random prefix, 32-bit chunk index, and final-chunk flag, flushed once per second. Plaintext audio is never written to disk; a crash loses at most the current second.
- **Search (`core/search.rs`):** Built in memory only when unlocked (no plaintext search index on disk). Unicode NFD accent-folded substring matching with AND terms and `"quoted phrases"`.
- **Exports (`core/export/`):** Shared Markdown AST rendered to **PDF** (`rustybuzz` + `krilla`, embedded font subsets, outline bookmarks, page numbers), **Word (`.docx`)** (hand-written minimal OOXML zip), **Markdown**, or **HTML + plain-text clipboard copy**.

## Model management

`core/engines.rs` defines pinned Hugging Face revisions, exact byte lengths, SHA-256 digests, licenses, and RAM gates for Whisper (`Base`, `Small`, `Large v3 Turbo`) and Qwen3 (`1.7B`, `4B Instruct`, `30B-A3B Instruct`). `core/download.rs` streams into `<file>.partial`, resumes via HTTP `Range` after hashing existing bytes, and renames the file into place only after full-file SHA-256 verification.

## Update mechanism

`core/update.rs` optionally fetches `https://nearbycoder.github.io/waxseal-site/updates/latest.json` at startup (when *Check for updates once a day* is enabled) or on *Check now*. The manifest's canonical JSON must carry a valid **Ed25519** signature over `waxseal-update-v1\n` + canonical JSON, verified against the public key baked in at compile time (`crates/waxseal-core/keys/update.pub`, overridable via `WAXSEAL_UPDATE_PUBKEY`). Unsigned or tampered manifests are silently ignored. When a newer SemVer release is found, Waxseal shows a banner linking to the release page in your browser — it never downloads or runs installers automatically.
