# Building Waxseal from source

This guide walks through building, running, testing, and packaging Waxseal from source on **macOS**, **Windows**, and **Linux**. Every build command matches what [GitHub Actions CI](../.github/workflows/ci.yml) and the [release workflow](../.github/workflows/build.yml) run on clean machines.

Waxseal is a Rust workspace with two parts:

- **Default workspace members** (`waxseal`, `waxseal-core`, `waxseal-audio`, `xtask`): pure Rust + Rune GPU UI. No CMake or C++ compiler is needed to build, run tests, or iterate on the UI.
- **Native engine workers** (`waxseal-stt` wrapping `whisper.cpp`, and `waxseal-llm` wrapping `llama.cpp`): compiled as separate executables using CMake, a C/C++ compiler, and `libclang`.

---

## 1. Prerequisites

### Rust toolchain and Rune CLI (all platforms)

1. Install [rustup](https://rustup.rs/). The repository pins Rust **`1.99.1`** with `clippy` and `rustfmt` in [`rust-toolchain.toml`](../rust-toolchain.toml):
   ```sh
   rustup toolchain install
   ```
   Cargo automatically selects `1.99.1` inside the repository.
2. *(Optional — for hot-reload development and patch checks)* Install the **Rune CLI** (`rune`) at the exact revision pinned in [`Cargo.toml`](../Cargo.toml):
   ```sh
   cargo install --git https://github.com/anomalyco/rune --rev 12223125fde3e2bc0b7ea8a5a0eb8bbe8f78bd40 --locked rune-cli
   ```
   You do **not** need `rune-cli` to build, test, or package Waxseal; plain `cargo` handles everything.

### macOS

- **OS:** macOS 13 Ventura or later (macOS 14.2+ for system-audio loopback capture).
- **Xcode Command Line Tools** (provides `clang`, `libclang`, `lipo`, `codesign`, `hdiutil`, and Apple SDKs):
  ```sh
  xcode-select --install
  ```
- **CMake** (for `waxseal-stt` and `waxseal-llm`), plus optional **`ffmpeg`** (for screenshot PNG optimisation and `workflow.gif` generation):
  ```sh
  brew install cmake ffmpeg
  ```
- **Universal builds (Apple silicon + Intel):** install both Rust targets:
  ```sh
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  ```
- **Website (`site/`, optional):** Node.js 22+ (`brew install node`).

### Windows

- **OS:** Windows 10 or Windows 11 (x64).
- **Visual Studio 2022 Build Tools** (or Visual Studio 2022 Community) with the **Desktop development with C++** workload, including:
  - **MSVC v143 — VS 2022 C++ x64/x86 build tools**
  - **Windows 11 SDK** (or **Windows 10 SDK**, 10.0.19041+)
  - **C++ CMake tools for Windows**
  ```powershell
  winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  ```
- **LLVM / libclang** (required by `bindgen` for `whisper-rs-sys` and `llama-cpp-sys-2`), **CMake**, **NSIS** (for building the `.exe` installer), and optional **FFmpeg** / **Node.js 22**:
  ```powershell
  winget install LLVM.LLVM Kitware.CMake NSIS.NSIS
  ```
  Set `LIBCLANG_PATH` in your shell or System Environment Variables so `bindgen` finds `libclang.dll`:
  ```powershell
  $env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
  ```
- **Optional — Vulkan GPU engines:** install the [LunarG Vulkan SDK](https://vulkan.lunarg.com/sdk/home#windows) (ensuring `VULKAN_SDK` is set and `glslc.exe` is on `PATH`).

### Linux

Install CMake, Clang/libclang, `pkg-config`, ALSA, Fontconfig, Wayland/XKB, Mesa Vulkan drivers (for headless UI rendering and software Vulkan), and `espeak-ng` (for engine smoke tests):

- **Debian / Ubuntu (`apt`):**
  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    build-essential cmake ninja-build clang libclang-dev pkg-config curl \
    libasound2-dev libfontconfig1-dev libwayland-dev libxkbcommon-dev \
    libxkbcommon-x11-0 mesa-vulkan-drivers libvulkan-dev espeak-ng dpkg-dev
  ```
  *(Optional for screenshot optimisation and `workflow.gif`: `sudo apt-get install -y ffmpeg`.)*
- **Fedora (`dnf`):**
  ```sh
  sudo dnf install -y \
    gcc gcc-c++ cmake ninja-build clang clang-devel pkgconf-pkg-config curl \
    alsa-lib-devel fontconfig-devel wayland-devel libxkbcommon-devel \
    libxkbcommon-x11-devel mesa-vulkan-drivers vulkan-loader-devel espeak-ng
  ```
- **Arch Linux (`pacman`):**
  ```sh
  sudo pacman -S --needed \
    base-devel cmake ninja clang pkgconf curl \
    alsa-lib fontconfig wayland libxkbcommon libxkbcommon-x11 \
    vulkan-icd-loader vulkan-swrast vulkan-headers espeak-ng
  ```
- **Optional — Vulkan GPU engines:** install `shaderc` (`glslc`) or the [LunarG Vulkan SDK](https://vulkan.lunarg.com/sdk/home#linux).
- **Optional — Website (`site/`):** Node.js 22+.

---

## 2. Getting the code and models

Waxseal has **no Git submodules**; `whisper.cpp` and `llama.cpp` sources are vendored inside their pinned Rust crate dependencies (`whisper-rs-sys` and `llama-cpp-sys-2`).

```sh
git clone https://github.com/nearbycoder/waxseal.git
cd waxseal
```

### Fetching models (optional for local development & smoke tests)

The app downloads models on demand into your OS cache folder, or you can pre-fetch verified models into `.models/` for offline runs and engine smoke tests:

```sh
# List every supported model and size
cargo xtask fetch-model

# Download and SHA-256 verify compact models (fast for smoke tests)
cargo xtask fetch-model whisper-base-q5_1 qwen3-1.7b-q4_k_m

# Or download the recommended desktop models
cargo xtask fetch-model whisper-large-v3-turbo-q5_0 qwen3-4b-instruct-2507-q4_k_m
```

Every download is pinned to an immutable Hugging Face commit hash in [`crates/waxseal-core/src/engines.rs`](../crates/waxseal-core/src/engines.rs) and verified against its SHA-256 before being moved into place:

| Model ID | Filename | Size | SHA-256 |
| --- | --- | --- | --- |
| `whisper-base-q5_1` | `ggml-base-q5_1.bin` | 60 MB | `422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898` |
| `whisper-small-q5_1` | `ggml-small-q5_1.bin` | 190 MB | `ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb` |
| `whisper-large-v3-turbo-q5_0` | `ggml-large-v3-turbo-q5_0.bin` | 574 MB | `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2` |
| `qwen3-1.7b-q4_k_m` | `Qwen3-1.7B-Q4_K_M.gguf` | 1.1 GB | `b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897` |
| `qwen3-4b-instruct-2507-q4_k_m` | `Qwen3-4B-Instruct-2507-Q4_K_M.gguf` | 2.5 GB | `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597` |
| `qwen3-30b-a3b-instruct-2507-q4_k_m` | `Qwen3-30B-A3B-Instruct-2507-Q4_K_M.gguf` | 18.6 GB | `6c997b8af17debdfb01d890214400ccbab00db6acc0ba8da5de1cc906c4774d0` |

---

## 3. Building

### Fast debug build (app, core, audio, xtask — no CMake required)

```sh
cargo build
```

Builds the default workspace members (`waxseal`, `waxseal-core`, `waxseal-audio`, `xtask`) into `target/debug/`.

### Building the speech and notes engines

`waxseal` looks for `waxseal-stt` and `waxseal-llm` beside its own executable (`target/debug/` or `target/release/`), so build them in the same profile you intend to run.

| Command | What it builds |
| --- | --- |
| `cargo build --release -p waxseal -p waxseal-stt -p waxseal-llm` | Full release build with **CPU-only** engines (all platforms). |
| `cargo build --release -p waxseal -p waxseal-stt -p waxseal-llm --features waxseal-stt/metal,waxseal-llm/metal` | **macOS with Metal GPU acceleration** (recommended on Apple silicon and Intel Macs). |
| `cargo build --release -p waxseal -p waxseal-stt -p waxseal-llm --features waxseal-stt/vulkan,waxseal-llm/vulkan` | **Windows or Linux with Vulkan GPU acceleration** (requires Vulkan SDK / `glslc`). |
| `cargo build --release -p waxseal -p waxseal-stt -p waxseal-llm --features waxseal-stt/cuda,waxseal-llm/cuda` | **Windows or Linux with NVIDIA CUDA acceleration** (requires CUDA Toolkit). |
| `packaging/macos/build-app.sh --universal --dmg` | **macOS universal** (`arm64` + `x86_64`) Metal release bundle (`dist/Waxseal.app`) and disk image (`dist/Waxseal-macos-universal.dmg`). |

> **Note on CPU portability:** The packaging scripts (`packaging/engine-cpu.sh` and `packaging/windows/build.ps1`) disable `GGML_NATIVE` and target a portable `x86-64` AVX2/FMA/F16C/BMI2 baseline (and Apple M1 baseline on `arm64`) so binaries run cleanly on machines older than the build host. Direct `cargo build` without those scripts compiles for your local CPU.

---

## 4. Running from source

### Launching the app

```sh
# Build engines once (add --features waxseal-stt/metal,waxseal-llm/metal on macOS)
cargo build -p waxseal-stt -p waxseal-llm

# Launch Waxseal
cargo run -p waxseal
```

If you installed `rune-cli`, you can also check Rune workspace patches or run with hot reload:

```sh
rune check
rune dev -p waxseal
```

### Environment variables and debug flags

| Variable / Flag | Purpose |
| --- | --- |
| `RUNE_DIRS_ROOT=/tmp/waxseal-dev` | Redirects config, library, and cache folders under one temporary root so development runs never touch your real library. |
| `RUNE_CREDENTIALS=memory` | Uses an in-memory credential store instead of your OS keychain (ideal alongside `RUNE_DIRS_ROOT`). |
| `WAXSEAL_ENGINE_LOG=1` | Prints verbose `whisper.cpp` and `llama.cpp` diagnostics to stderr. |
| `WAXSEAL_UPDATE_PUBKEY=<b64>` | Overrides the embedded Ed25519 public key used to verify `updates/latest.json` at compile time (`crates/waxseal-core/keys/update.pub` is used by default). |
| `WAXSEAL_AUTOPILOT="..."` | *(Requires `--features autopilot`; never compiled into releases)* Drives a scripted end-to-end run (`record=15;export=/tmp/out;quit`). |
| `--list-scenes` | *(Debug builds or `--features tooling`)* Lists all deterministic headless UI scenes. |
| `--scene NAME --theme light\|dark --size 980x680 --scale 2 --snap out.png` | *(Debug builds or `--features tooling`)* Renders any scene offscreen to PNG without opening a window. |

### Where logs, data, and config live

Waxseal **does not write log files to disk**. Runtime errors and optional engine diagnostics (`WAXSEAL_ENGINE_LOG=1`) print to **stderr** when launched from a terminal.

| Folder | macOS | Windows | Linux |
| --- | --- | --- | --- |
| **Library (encrypted)** | `~/Library/Application Support/Waxseal/Library/` | `%APPDATA%\Waxseal\Library\` | `~/.local/share/waxseal/Library/` |
| **Preferences** | `~/Library/Application Support/Waxseal/preferences.json` | `%APPDATA%\Waxseal\preferences.json` | `~/.config/waxseal/preferences.json` |
| **Models cache** | `~/Library/Caches/Waxseal/Models/` | `%LOCALAPPDATA%\Waxseal\Cache\Models\` | `~/.cache/waxseal/Models/` |

### Resetting to a clean first run

- **Safest method (leaves your real data untouched):** run against an empty scratch root:
  ```sh
  rm -rf /tmp/waxseal-clean
  RUNE_DIRS_ROOT=/tmp/waxseal-clean RUNE_CREDENTIALS=memory cargo run -p waxseal
  ```
- **Resetting the default profile:** quit Waxseal, delete the Library and `preferences.json` paths above, and delete the `io.github.nearbycoder.waxseal.vault` item from macOS Keychain Access, Windows Credential Manager, or your Linux Secret Service keyring. *(You can keep the Models folder so you do not need to re-download models.)*

---

## 5. Testing

### Running the exact CI suite locally

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --exclude waxseal-stt --exclude waxseal-llm --all-targets -- -D warnings
cargo clippy --locked -p waxseal --features autopilot -- -D warnings
cargo test --locked --workspace --exclude waxseal-stt --exclude waxseal-llm
cargo fetch --locked
cargo xtask notices --check
```

What this covers:

- **`waxseal-core` (73 tests):** XChaCha20-Poly1305 crypto, Argon2id passcode vaults, encrypted store, full-text search, map-reduce summarizer, GBNF JSON grammars, model registry, resumable HTTP downloads, Ed25519 update manifest verification, PDF/DOCX/Markdown/HTML export.
- **`waxseal-audio` (11 tests):** windowed-sinc resampling, voice-activity detection, STREAM encrypted audio files, crash recovery, WAV/audio import.
- **`waxseal` (29 headless UI tests):** every scene rendered in light & dark at `860×580` and `980×680`, accessibility tree audit, onboarding, consent gate, live recording meters, keyboard focus order, modal focus, destructive dialog Enter safety, beta-to-1.0.0 migration, search navigation.
- **`xtask` (6 tests):** license classification and notice generation.

### Engine end-to-end smoke test

Tests the real compiled `waxseal-stt` and `waxseal-llm` binaries on a 16 kHz mono WAV file:

```sh
# macOS example using built-in `say`
say -o /tmp/smoke.aiff "Please review the contract before Thursday and check who pays for the roof repairs."
afconvert -f WAVE -d LEI16@16000 -c 1 /tmp/smoke.aiff /tmp/smoke.wav
cargo xtask fetch-model whisper-base-q5_1 qwen3-1.7b-q4_k_m
cargo xtask demo-notes --wav /tmp/smoke.wav --stt ggml-base-q5_1.bin --llm Qwen3-1.7B-Q4_K_M.gguf --ctx 4096 --expect review,thursday,roof,repairs
```

On Linux use `espeak-ng -s 140 -w /tmp/smoke.wav "..."` and pass `--no-gpu` if running CPU-only engines.

### Audio capture check

```sh
cargo run -p waxseal-audio --example capture_check
```

Records 4 seconds of microphone and system audio while playing a quiet test tone and prints peak levels.

### Updating documentation and website screenshots

Waxseal uses a single command to regenerate every light and dark screenshot in `docs/images/` (also consumed by the marketing website in `site/`), plus `workflow.gif` and `social-preview.png`:

```sh
cargo xtask screenshots
```

On headless Linux runners, pass Mesa's software Vulkan ICD if there is no hardware GPU:

```sh
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json cargo xtask screenshots --ci-platform linux --out target/ci-screenshots
```

### Website build and check (optional)

```sh
cd site
npm run build
npm run check
```

---

## 6. Packaging installers locally

Each platform has one self-contained packaging script called by both contributors and CI:

| Platform | Command | Output files in `dist/` |
| --- | --- | --- |
| **macOS (universal)** | `packaging/macos/build-app.sh --universal --dmg` | `Waxseal.app`, `Waxseal-macos-universal.dmg` |
| **macOS (host arch only)** | `packaging/macos/build-app.sh --dmg` | `Waxseal.app`, `Waxseal-macos-arm64.dmg` |
| **Windows (x64)** | `pwsh packaging/windows/build.ps1` | `Waxseal-windows-x64-setup.exe`, `Waxseal-windows-x64-portable.zip` |
| **Windows (with Vulkan GPU)** | `pwsh packaging/windows/build.ps1 -Gpu` | Same, bundling `waxseal-*-gpu.exe` beside CPU engines |
| **Linux (x86-64)** | `packaging/linux/build.sh` | `Waxseal-linux-x86_64.AppImage`, `waxseal-linux-amd64.deb` |
| **Linux (with Vulkan GPU)** | `packaging/linux/build.sh --gpu` | Same, bundling `waxseal-*-gpu` beside CPU engines |

### Where code signing plugs in

Builds default to unsigned (ad-hoc signed on macOS) so anyone can package locally without certificates:

- **macOS:** export `MACOS_SIGN_IDENTITY="Developer ID Application: … (TEAMID)"` before running `packaging/macos/build-app.sh --universal --dmg`, then run `packaging/macos/notarize.sh dist/Waxseal-macos-universal.dmg` with `APPLE_API_KEY_PATH`, `APPLE_API_KEY_ID`, and `APPLE_API_ISSUER`.
- **Windows:** set `$env:WINDOWS_SIGN_COMMAND` to your `signtool.exe sign …` command (OV/EV `.pfx` or Azure Trusted Signing) before running `packaging/windows/build.ps1`.
- **Linux:** packages are verified with `SHA256SUMS`.

See [RELEASE.md](../RELEASE.md) for the full release & manifest-signing workflow.

---

## 7. Build troubleshooting

Real issues encountered while building Waxseal across macOS, Windows, and Linux, and their fixes:

- **`could not find specification for target "arm64-apple-darwin"` on Apple silicon Macs:** macOS's `uname -m` returns `arm64`, whereas Rust's target triple is `aarch64-apple-darwin`. Use `aarch64-apple-darwin` (handled automatically in `packaging/macos/build-app.sh`).
- **`Unable to find libclang` on Windows:** `whisper-rs-sys` and `llama-cpp-sys-2` use `bindgen`. Install LLVM (`winget install LLVM.LLVM`) and set `$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"`.
- **Windows speech transcription runs ~15× slower than Linux on the same CPU:** The Rust-to-CMake glue overrides Release CMake flags on MSVC and can drop `/O2`. Always build Windows engines via `packaging/windows/build.ps1` or export `CMAKE_C_FLAGS_RELEASE="/O2 /Ob2 /DNDEBUG"` and `CMAKE_CXX_FLAGS_RELEASE="/O2 /Ob2 /DNDEBUG"`.
- **Windows Vulkan GPU build hits MSBuild's 260-character path limit:** The `ggml-vulkan` shader generator nests deeply under `target/`. Set `$env:WAXSEAL_GPU_TARGET_DIR = "C:\wg"` when running `packaging/windows/build.ps1 -Gpu`.
- **`cargo xtask notices --check` fails with missing crate license files:** `notices` inspects dependencies across macOS, Windows, and Linux targets. Run `cargo fetch --locked` first so platform-specific crates are present in your local Cargo cache.
- **Headless Linux `--snap` or `cargo xtask screenshots` fails to find a GPU adapter:** Install `mesa-vulkan-drivers` (`lavapipe`) and set `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json`.
- **Changing `GGML_*` CPU flags doesn't rebuild engines:** `whisper-rs-sys` and `llama-cpp-sys-2` build scripts don't always invalidate on env-var changes. Run `cargo clean --release -p whisper-rs-sys -p llama-cpp-sys-2` (done automatically via stamp files in `packaging/engine-cpu.sh` and `packaging/windows/build.ps1`).
