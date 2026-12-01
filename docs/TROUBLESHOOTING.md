# Troubleshooting & FAQ

This guide covers the most common setup, permission, audio, Linux desktop, GPU, and bug-reporting questions for Waxseal.

---

## Unsigned-app warnings on first launch

Waxseal releases are free, open source, and currently **not signed** with paid Apple Developer ID or Microsoft Authenticode certificates. Every release includes a `SHA256SUMS` file so you can verify downloads against the GitHub Release built transparently by public GitHub Actions runners.

### macOS: "Apple could not verify Waxseal" or "Waxseal is damaged / cannot be opened"

1. Drag **Waxseal.app** from the `.dmg` into **Applications**.
2. Try to open Waxseal once — macOS will refuse and show a Gatekeeper dialog. Click **Done** (or **OK**).
3. Open **System Settings → Privacy & Security**, scroll down to the **Security** section, and click **Open Anyway** next to *"Waxseal was blocked to protect your Mac"*.
4. Confirm **Open Anyway** and authenticate with Touch ID or your Mac password. You only need to do this once per version.

If macOS still reports *"Waxseal is damaged and can't be opened"* (which happens when Gatekeeper flags an ad-hoc-signed downloaded bundle with the quarantine attribute), clear the quarantine attribute on the app you verified against `SHA256SUMS`:

```sh
xattr -dr com.apple.quarantine /Applications/Waxseal.app
```

### Windows: "Windows protected your PC" (SmartScreen)

1. Double-click `Waxseal-windows-x64-setup.exe` (or `waxseal.exe` from the portable zip).
2. In the blue **Windows protected your PC** window, click **More info**.
3. Click **Run anyway**.

You only need to confirm once per downloaded version.

---

## Permissions that didn't take

### macOS Microphone or Screen & System Audio Recording stays silent even when toggled ON

On macOS, **unsigned (ad-hoc signed) apps change their code-signing identity whenever you replace the app bundle** (for example after updating Waxseal or rebuilding from source). macOS's Privacy & Security list can show Waxseal's switch as **ON** while silently denying access to the new binary.

**Fix:**
1. Quit Waxseal completely (`⌘Q` or from the menu-bar icon).
2. Open **System Settings → Privacy & Security → Microphone** (and **Screen & System Audio Recording**).
3. Select **Waxseal**, click the **`−`** button at the bottom to **remove** the stale entry completely (toggling it off and on is often not enough).
4. Reopen Waxseal and trigger the permission again (*Settings* or start a recording), or reset the TCC entries from Terminal:
   ```sh
   tccutil reset Microphone io.github.nearbycoder.waxseal
   tccutil reset ScreenCapture io.github.nearbycoder.waxseal
   ```

### macOS version older than 14.2

Core Audio process taps (which capture the other side of calls without installing a virtual audio driver) were added in **macOS 14.2 Sonoma**. On macOS 13.0–14.1, Waxseal runs and records your microphone cleanly, but cannot capture system audio. Update to macOS 14.2+ for dual-channel call capture.

### Keychain prompt or "The key for your library is missing"

- **macOS Keychain Access:** Waxseal stores its library key as a generic password under service `io.github.nearbycoder.waxseal.vault`. If macOS asks whether Waxseal can access this item after an unsigned update, click **Always Allow**.
- **If the keychain entry was deleted:** encrypted files cannot be decrypted without the key. If you have a Time Machine or manual backup of your library alongside a passcode-protected `vault.json`, restore both together. See [Security & Backups](USER-GUIDE.md#10-security-encryption-and-backups).

---

## Audio and call capture problems

### System audio ("Them") is silent during a call

- **macOS:** confirm you are on macOS 14.2+, grant **Screen & System Audio Recording**, and verify the call's speaker output in Zoom/Teams/Meet matches macOS's **default output device** (System Settings → Sound → Output).
- **Windows:** Waxseal captures via **WASAPI loopback** on Windows' **default playback device**. If Zoom or Teams routes audio to a secondary device (like a headset's "Communications Device") instead of the default output device, set that device as your default playback device in *Settings → System → Sound* or match the output device inside your call app.
- **Linux:** Waxseal connects over the PulseAudio protocol (served natively by PulseAudio or by PipeWire's `pipewire-pulse`) and captures the default sink's `.monitor` source. Check that `pactl info` works and `pactl list short sources` shows a `.monitor` source.

### Bluetooth headsets (AirPods, Sony WH-1000XM, Jabra, etc.) break capture or sound muffled

Bluetooth headsets use two incompatible profiles: **A2DP** (high-quality stereo output only) and **HFP/HSP** (low-bandwidth bidirectional headset profile used whenever the Bluetooth microphone is opened).

Common symptoms and fixes:

1. **System audio drops out or switches devices when recording starts:** Opening the Bluetooth headset's microphone forces the OS to switch the headset from A2DP to HFP, changing the audio stream format mid-capture.
   - **Best fix (all OSes):** Keep your Bluetooth headphones as the **output** (A2DP) and select your **laptop's built-in microphone** or a **USB microphone** in *Waxseal → Settings → Recording → Microphone* (and in Zoom/Teams). Audio stays crystal-clear on both sides and never renegotiates Bluetooth profiles.
2. **Windows "Headphones (Stereo)" vs "Headset (Hands-Free AG Audio)":** On Windows, Bluetooth headsets expose two separate audio endpoints. If your call uses *Hands-Free* while Windows' default output is *Stereo*, WASAPI loopback listens to the silent endpoint. Either set the same endpoint as default or use a wired/USB mic so the headset stays on *Stereo*.
3. **Linux PipeWire auto-profile switching:** If PipeWire switches your Bluetooth headset profile when Waxseal opens the mic, lock the headset to A2DP in `pavucontrol` (*Configuration* tab) and choose your built-in or USB mic in Waxseal's *Settings → Recording → Microphone*.

### Echo / duplicate lines in the transcript

Without headphones, your microphone picks up the other side coming out of your speakers. Waxseal automatically drops overlapping echoed segments from the *Me* channel when ≥ 60% of the words match the cleaner *Them* channel within 1.5 seconds, but loud speakers or room reverb can still leak through. **Wearing headphones** eliminates speaker bleed completely.

### Display, scaling, or window size problems

- Waxseal opens at `980×680` (minimum `860×580`), which fits comfortably on `1024×768` and standard laptop displays.
- On high-DPI screens, Rune renders natively at your display's fractional or integer scale factor.
- If the sidebar feels tight on a smaller screen, drag its right edge to resize (220–420 pt) or collapse it with `⇧⌘B` (macOS) / `Ctrl+Shift+B` (Windows/Linux).

---

## Linux desktop quirks

- **Wayland vs X11:** Waxseal supports both Wayland and X11. Tested in CI on headless X11 (`Xvfb`) and software Vulkan (`lavapipe`). Real-hardware audio recording on Linux has not been verified on every distro/DE combination yet — please file an issue if you hit a desktop-specific quirk.
- **PipeWire needs `pipewire-pulse`:** Waxseal uses the PulseAudio protocol to find `.monitor` sources and check active recording streams (`pactl`). Most modern distros (Ubuntu 22.10+, Fedora, Arch with `pipewire-pulse`) include it by default; if missing, install `pipewire-pulse` and `pulseaudio-utils` (`pactl`).
- **No Secret Service / Keyring ("Encrypted · key in a local file"):** Minimal window managers (Sway, i3, Hyprland) often don't run `gnome-keyring-daemon` or `kwalletd`. Waxseal falls back to storing the library key in `~/.local/share/waxseal/Library/vault.key` (`0600` permissions) and recommends adding a **Passcode** in *Settings → Privacy & security*.
- **AppImage fails to start with `dlopen(): error loading libfuse.so.2`:** Ubuntu 22.04+ does not ship FUSE 2 by default. Either install `libfuse2` (`sudo apt install libfuse2t64` or `libfuse2`), run `./Waxseal-linux-x86_64.AppImage --appimage-extract-and-run`, or install the `.deb` package instead (`sudo apt install ./waxseal-linux-amd64.deb`).
- **System tray icon missing on GNOME:** GNOME Shell hides AppIndicator/StatusNotifier tray icons by default. Install the *AppIndicator and KStatusNotifierItem Support* GNOME extension if you want the top-bar icon; Waxseal still works normally from your app launcher without it.

---

## GPU acceleration, CPU fallback, and older processors

- **macOS:** Metal GPU acceleration is compiled in and enabled by default on both Apple silicon and Intel Macs.
- **Windows and Linux:** Official `1.0.0` releases currently run speech recognition and notes on the **CPU** (compiled for x86-64 with AVX2, FMA, F16C, and BMI2). Vulkan GPU engines can be built from source (see [BUILDING.md](BUILDING.md#3-building)), and Waxseal automatically falls back to CPU whenever a GPU driver refuses to initialize or crashes mid-job.
- **Turn off GPU manually:** toggle **Settings → Notes → Use the GPU** off if a graphics driver misbehaves or runs out of VRAM.
- **Older x86-64 CPUs without AVX2:** CPUs older than ~2013 (pre-Intel Haswell / pre-AMD Excavator) lack AVX2 instructions required by the prebuilt x86-64 engines. Build the engines locally from source (`cargo build --release -p waxseal-stt -p waxseal-llm`) without `packaging/engine-cpu.sh` to target your processor's exact instruction set.
- **Slow transcription or notes:** switch to a smaller model in *Settings → Transcription* (*Whisper Small* or *Whisper Base*) and *Settings → Notes* (*Qwen3 1.7B*). Transcription queues cleanly in the background and never drops audio even if it runs slower than real time.

---

## Logs and filing a bug report

Waxseal **never writes log files to disk** (to avoid leaking anything about your meetings). To capture diagnostic output for a bug report, launch Waxseal from a terminal with `WAXSEAL_ENGINE_LOG=1`:

- **macOS:**
  ```sh
  WAXSEAL_ENGINE_LOG=1 /Applications/Waxseal.app/Contents/MacOS/waxseal
  ```
- **Windows (PowerShell):**
  ```powershell
  $env:WAXSEAL_ENGINE_LOG = "1"
  & "$env:LOCALAPPDATA\Programs\Waxseal\waxseal.exe"
  ```
  *(Or run `waxseal.exe` from the unzipped portable folder.)*
- **Linux:**
  ```sh
  WAXSEAL_ENGINE_LOG=1 waxseal
  # or for AppImage:
  WAXSEAL_ENGINE_LOG=1 ./Waxseal-linux-x86_64.AppImage
  ```

### What to include in a bug report

Open a [Bug Report](https://github.com/nearbycoder/waxseal/issues/new?template=bug_report.yml) and include:

1. **OS, version, and architecture** (e.g. macOS 15.2 Apple silicon, Windows 11 24H2 x64, Ubuntu 24.04 GNOME Wayland).
2. **Waxseal version** (from *Settings → About*).
3. **Engine backends** shown in *Settings → Notes* (e.g., `Engines: speech on Metal, notes on Metal`) and your chosen models.
4. **Steps to reproduce** and any stderr output captured above.
5. **Never paste confidential meeting text, real client names, audio files, or passcodes** into a public issue.

---

## Frequently asked questions

**Does Waxseal ever send audio, transcripts, or notes to the cloud?**  
No. All recording, transcription (`whisper.cpp`), summarization (`llama.cpp`), search, encryption, and exporting happen strictly on your device. See [PRIVACY.md](../PRIVACY.md).

**Can I use Waxseal completely offline?**  
Yes. Once the speech and notes models are downloaded (or copied into your Models folder), turn off *Check for updates once a day* in *Settings → About* and Waxseal makes zero network requests.

**What happens if I forget my passcode?**  
Your library **cannot be recovered**. Waxseal uses Argon2id to wrap your 256-bit data key and stores nothing that can bypass it. If you forget the passcode, the only option is to delete the Library folder and start a fresh library.

**Why did Waxseal ask me to confirm consent before recording?**  
Recording laws vary by jurisdiction (many states and countries require all-party consent) and many professional ethics rules require disclosure. The consent prompt cannot be turned off. See the built-in [recording-consent guide](legal/consent-guide.md) (*general information only, not legal advice*).

**Is Waxseal free forever?**  
Yes. Waxseal is 100% free and open source under the [MIT License](../LICENSE), with no trials, license keys, accounts, or paywalls.
