<img src="assets/brand/waxseal-mark.svg" width="72" height="72" alt="">

# Waxseal

Waxseal is a private meeting recorder and note-taker for macOS, Windows and Linux. It records
both sides of a call — your microphone and the call's audio, kept apart — or a meeting in the
room, transcribes it on your computer with whisper.cpp as you talk, and writes structured notes
with a local language model through llama.cpp. Recordings, transcripts and notes are encrypted
on disk and never leave the computer: there is no account, no cloud service and no telemetry.
Waxseal is a one-time purchase (US$79 at launch, US$99 regular) with a 14-day trial of every
feature.

> **Status:** 1.0.0-beta.1, an unsigned pre-release. See [CHANGELOG.md](CHANGELOG.md).

## Features

- **Both sides of the call.** The microphone is recorded as **Me** and the computer's audio
  output as **Them**, on separate channels, so the transcript knows who said what. Without
  headphones the microphone also hears the other side; Waxseal drops those echoed words from the
  transcript. For meetings in person, Waxseal records one microphone as **Room**.
- **Near-live transcription on the computer.** Speech is cut into chunks at pauses and
  transcribed while the meeting goes on. The language is detected automatically or set in
  Settings, and a custom vocabulary (names, jargon) steers the spelling.
- **Structured notes from a local model.** A summary, action items with owners and due dates,
  decisions, follow-ups and the sections of a template: general meeting, legal memo, SOAP note,
  DAP note, consulting recap, sales call, interview or lecture, or templates of your own. Long
  meetings are summarized in parts, so memory use doesn't grow with the length of the meeting.
  Notes can be edited and rewritten with another template.
- **A searchable library.** Search across titles, notes and transcripts; rename speakers;
  bookmark moments while recording; play recordings back; import existing recordings (WAV, MP3,
  M4A/AAC/ALAC, FLAC, Ogg Vorbis).
- **Export.** Markdown, PDF and Word (DOCX), or copy notes and transcripts as rich text.
- **Encryption at rest.** XChaCha20-Poly1305 with a key kept in the system keychain, or
  wrapped by a passcode (Argon2id), with an idle lock. Audio can be deleted automatically once
  it has been transcribed.
- **Consent first.** Every recording starts with a reminder to get everyone's consent, a script
  to read aloud and a [recording-consent guide](docs/legal/consent-guide.md).
- **Meeting detection (optional).** Waxseal notices calls in Zoom, Microsoft Teams, Webex,
  FaceTime and other meeting apps, or in a browser, and offers to record. It never starts
  recording on its own.
- **Always at hand.** A menu-bar or tray icon, ⌘R / Ctrl+R to start and stop, and an optional
  system-wide shortcut.
- **Offline licensing.** License keys are verified on the computer; nothing is activated
  online. After the trial, recording needs a license; reading, searching and exporting never do.

## Platform support

| Platform | Versions | Audio | GPU |
| --- | --- | --- | --- |
| macOS | 13 Ventura or later, Apple silicon and Intel (universal app) | Core Audio. The other side of a call is captured with a Core Audio process tap, which needs macOS 14.2 or later and the *Screen & System Audio Recording* permission; on earlier versions Waxseal records the microphone only. | Metal |
| Windows | 10 and 11, x64 | WASAPI; the other side of a call is a loopback capture of the default output device | Vulkan |
| Linux | x86-64 with PipeWire (through `pipewire-pulse`) or PulseAudio | The PulseAudio protocol; the other side of a call is the default output's monitor source | Vulkan |

The engines fall back to the CPU when the GPU path fails. On Windows and Linux the GPU (Vulkan)
engines ship beside the CPU ones in release builds made from tags. The engines are compiled for a
fixed CPU baseline rather than the build machine's (`packaging/engine-cpu.sh`): AVX2, FMA, F16C
and BMI2 on x86-64 (the app says so instead of crashing on an older processor) and the M1
baseline on Apple silicon. On Linux the library key goes to the
Secret Service (GNOME Keyring, KWallet); without one, Waxseal keeps it in a file only your user
can read and suggests adding a passcode.

Waxseal picks its models for the computer's memory:

| Memory | Speech (whisper.cpp) | Notes (llama.cpp) |
| --- | --- | --- |
| Under 8 GB | Whisper Base (60 MB) | Qwen3 1.7B (1.1 GB) |
| 8 to 11 GB | Whisper Small (190 MB) | Qwen3 1.7B |
| 12 GB or more | Whisper Small | Qwen3 4B Instruct (2.5 GB) |
| Apple silicon with 16 GB or more | Whisper Large v3 Turbo (574 MB) | Qwen3 4B Instruct |

Settings offers the others when there is memory for them: Whisper Small from 4 GB, Whisper
Large v3 Turbo and Qwen3 4B Instruct from 8 GB, and Qwen3 30B-A3B Instruct (18.6 GB) from 40 GB.

The models are downloaded once, during setup, from pinned Hugging Face revisions and checked
against their SHA-256 (see [ARCHITECTURE.md](ARCHITECTURE.md#models-and-downloads)).

## Repository layout

| Path | What it is |
| --- | --- |
| [`crates/waxseal`](crates/waxseal) | The desktop app: the Rune user interface, tray and menus, and the background services (backend thread, recorder, engine supervisors, meeting detection, keychain access). |
| [`crates/waxseal-core`](crates/waxseal-core) | Domain logic with no UI or audio code: the vault and encryption, the encrypted store, search, templates, the notes summarizer and its JSON grammars, the engine protocol and worker client, the model registry and downloads, licensing and the trial, update checks, preferences and exports (PDF, DOCX, HTML, Markdown, text). |
| [`crates/waxseal-audio`](crates/waxseal-audio) | Microphone and system-audio capture, resampling to 16 kHz, voice-activity segmentation, encrypted audio files, playback and importing recordings. |
| [`crates/waxseal-stt`](crates/waxseal-stt) | `waxseal-stt`, the speech engine: whisper.cpp in a child process. |
| [`crates/waxseal-llm`](crates/waxseal-llm) | `waxseal-llm`, the notes engine: llama.cpp in a child process. |
| [`xtask`](xtask) | Developer tasks, run as `cargo xtask <command>`. |
| [`service/`](service) | The checkout and license service (TypeScript, Stripe; Cloudflare Workers or Node). Not deployed yet. |
| [`site/`](site) | The marketing website, a static site published to GitHub Pages. |
| [`packaging/`](packaging) | The macOS app bundle script, `Info.plist` template and entitlements, and the app icons. |
| [`docs/`](docs) | Specifications (licensing and payments, brand) and the recording-consent guide. |
| [`assets/`](assets) | Brand artwork and the fonts the app bundles. |

## Building from source

**Requirements**

- The Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (1.99.1, with
  clippy and rustfmt). With rustup installed, Cargo fetches it on first use.
- For the two engines, which compile whisper.cpp and llama.cpp: CMake, a C and C++ compiler, and
  libclang for bindgen.
  - macOS: the Xcode Command Line Tools.
  - Windows: Visual Studio Build Tools (MSVC), and the Vulkan SDK with `VULKAN_SDK` set for
    Vulkan builds.
  - Linux: GCC or Clang, `pkg-config` and the ALSA development headers (`libasound2-dev` or
    `alsa-lib-devel`); for Vulkan builds, the Vulkan headers and loader and `glslc`.

**The app**

`cargo build` with no `-p` builds the default members — the app, `waxseal-core`,
`waxseal-audio` and `xtask` — which don't need CMake.

**The engines**

The engine crates are left out of the default build because they compile C++ with CMake. Build
them by name, choosing the GPU backend with a feature:

```sh
cargo build -p waxseal-stt -p waxseal-llm                                         # CPU only
cargo build -p waxseal-stt -p waxseal-llm --features waxseal-stt/metal,waxseal-llm/metal    # macOS
cargo build -p waxseal-stt -p waxseal-llm --features waxseal-stt/vulkan,waxseal-llm/vulkan  # Windows, Linux
```

Both crates also have a `cuda` feature. The app looks for `waxseal-stt` and `waxseal-llm` next
to its own executable (also in `../lib/waxseal` and `..`), so build all three into the same
target directory:

```sh
cargo build --release -p waxseal -p waxseal-stt -p waxseal-llm --features waxseal-stt/metal,waxseal-llm/metal
```

**Signing keys**

License keys and update manifests are verified with Ed25519 public keys compiled into the app.
Release builds set `WAXSEAL_LICENSE_PUBKEY` and `WAXSEAL_UPDATE_PUBKEY` (base64url, 32 bytes) in
the environment. Without them the build uses the development keys in
[`crates/waxseal-core/keys/`](crates/waxseal-core/keys), accepts only development license keys,
and says so in Settings.

**The macOS app**

[`packaging/macos/build-app.sh`](packaging/macos/build-app.sh) builds the three binaries in
release mode with Metal (deployment target macOS 13.0) and assembles `dist/Waxseal.app`:

```sh
packaging/macos/build-app.sh                       # Apple silicon only
packaging/macos/build-app.sh --universal --dmg     # Apple silicon + Intel, and a disk image
packaging/macos/build-app.sh --skip-build          # reuse binaries already in target/
```

It signs with the hardened runtime when `MACOS_SIGN_IDENTITY` names a Developer ID certificate,
and ad hoc otherwise; `EXTRA_FEATURES` adds Cargo features to the build. For releases, see
[RELEASE.md](RELEASE.md).

## Running in development

```sh
cargo build -p waxseal-stt -p waxseal-llm     # once, so the engines sit next to the app
cargo run -p waxseal
```

The app runs against your real library, devices and keychain. Debug builds keep their data in
the same places as release builds:

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Library (encrypted) | `~/Library/Application Support/Waxseal/Library` | `%APPDATA%\Waxseal\Library` | `~/.local/share/waxseal/Library` |
| Preferences | `~/Library/Application Support/Waxseal/preferences.json` | `%APPDATA%\Waxseal\preferences.json` | `~/.config/waxseal/preferences.json` |
| Models | `~/Library/Caches/Waxseal/Models` | `%LOCALAPPDATA%\Waxseal\Cache\Models` | `~/.cache/waxseal/Models` |

**Headless scenes.** The app defines named scenes — fixed states built on a fictional library
and a fixed clock — that Rune can render without a window, devices, keychain or network:

```sh
cargo run -p waxseal -- --list-scenes
cargo run -p waxseal -- --scene library --snap library.png
cargo run -p waxseal -- --scene settings --tree settings.json
```

Debug builds always accept Rune's headless flags (`--snap`, `--tree`, `--script` and the
others); release builds accept them only with the `tooling` feature.

**Autopilot.** The `autopilot` feature (development only, never in release packages) drives the
real app through the core workflow — finish onboarding, confirm the consent reminder, record,
stop, wait for the transcript and notes, export — and reports on stderr:

```sh
WAXSEAL_AUTOPILOT="record=30;export=/tmp/waxseal-out;quit" cargo run -p waxseal --features autopilot
```

Steps are separated by `;`: `record=<seconds>`, `export=<directory>` (PDF, DOCX and Markdown),
`quit`, `abort` (quit while still recording, to check the recording is saved) and `report` (list
the library and record nothing). It uses real devices, models and the real library.

**Other tools**

- `cargo run -p waxseal-audio --example capture_check` records 4 seconds of microphone and
  system audio while playing a quiet tone, and reports what each source heard (`--no-mic`,
  `--no-system`).
- The engines run on their own for testing: `waxseal-stt --model <ggml-*.bin> --file <16 kHz mono
  .wav>` prints a transcript. Both take `--threads` and `--no-gpu`; set `WAXSEAL_ENGINE_LOG=1`
  to see whisper.cpp's and llama.cpp's own logs.
- `cargo xtask fetch-model` lists the models; `cargo xtask fetch-model <id>...` downloads and
  verifies them into `.models/`. `cargo xtask demo-notes --wav call.wav` then runs the whole
  pipeline on those models with the release-built engines and prints the notes (options:
  `--stt`, `--llm`, `--template`, `--ctx`).

**xtask commands**

| Command | What it does |
| --- | --- |
| `keygen <license\|update> [--out-dir .dev-keys] [--pub-out <file>]` | Creates an Ed25519 key pair; the private seed goes to `.dev-keys/` (git-ignored). |
| `pubkey --key <seed file>` | Prints the public key for a seed. |
| `mint-license --key <seed file> --email <email> [--name <name>] [--lid <id>] [--iat <unix>]` | Prints a license key, for tests and local runs. |
| `sign-manifest --key <seed file> <manifest.json>` | Signs an update manifest and checks it with the app's own verifier. |
| `sha256 <file>...` | Prints SHA-256 checksums. |
| `icons` | Renders `assets/brand/*.svg` into the packaging icons and tray images. |
| `notices [--check]` | Regenerates [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md); `--check` fails if it is out of date. |
| `fetch-model [<id>...] [--dir .models]` | Lists or downloads models (see above). |
| `demo-notes --wav <file>` | Runs speech and notes end to end (see above). |

## Tests

```sh
cargo test                       # waxseal-core, waxseal-audio, the app and xtask
cargo clippy --all-targets
cargo fmt --check
cargo xtask notices --check      # THIRD_PARTY_NOTICES.md matches Cargo.lock
```

The unit tests cover encryption, the vault and store, search, the summarizer (with a scripted
model), the JSON grammars, the engine protocol, resumable downloads (against a local HTTP
server), update-manifest and license verification (including a test vector shared with the
license service), exports, voice-activity segmentation, resampling, encrypted audio files and
importing. The engine crates have no unit tests; `cargo xtask demo-notes` checks them end to
end with real models. The license service and the website have their own tests; see
[service/README.md](service/README.md) and [site/README.md](site/README.md).

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md): processes and threads, audio, transcription, notes,
  storage and encryption, licensing, updates.
- [PRIVACY.md](PRIVACY.md): what the app stores and every network request it can make (draft).
- [PAYMENTS.md](PAYMENTS.md): checkout, license delivery and refunds (operator guide).
- [RELEASE.md](RELEASE.md): building, signing and publishing a release.
- [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md): open-source components and their licenses.
- [docs/spec/license-and-payments.md](docs/spec/license-and-payments.md): license key format and
  service API.

## License

Waxseal is proprietary software; see [LICENSE](LICENSE). Use of the app is governed by the
end-user license agreement in [EULA.md](EULA.md) (a draft). Open-source components are licensed
under their own terms, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
