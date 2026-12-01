# Waxseal Privacy Statement

> **Plain-language notice — pending owner review, not legal advice.** This statement describes what the Waxseal desktop application does with information as of version **1.0.0**, written directly from the open-source code in [`nearbycoder/waxseal`](https://github.com/nearbycoder/waxseal). The static project website is covered by [`site/src/legal/privacy.md`](site/src/legal/privacy.md).

## In short

- **Your meetings stay on your computer.** Waxseal records, transcribes, searches, summarizes, and exports entirely on your device. Audio, transcripts, and notes are never sent to us or to anyone else.
- **Encrypted at rest.** Your library is encrypted on disk with XChaCha20-Poly1305 using a 256-bit key stored in your operating system's keychain or wrapped with a passcode of your own.
- **No account, no telemetry, no analytics, no crash reporting, no advertising.**
- **Only two possible network requests:** downloading open-weights speech and notes models from pinned Hugging Face commits (only when you choose to download them), and an optional update check against a signed static file on GitHub Pages (which you can turn off).
- **You decide who gets recorded.** Waxseal displays a mandatory consent reminder before every recording.

## Project maintainer

Waxseal is a free, open-source (MIT) project maintained by **nearbycoder** at [`https://github.com/nearbycoder/waxseal`](https://github.com/nearbycoder/waxseal). We do not operate servers that receive your data, and we never receive anything you record or write in Waxseal.

## What the app records and keeps locally

### Your meetings

When you record, Waxseal captures:

- Your **microphone**, labelled *Me* (or the custom name you set in Settings).
- For calls, your computer's **audio output**, labelled *Them*. This captures audio played through your default output device while recording — the call, as well as other system sounds if any play. *In person* mode records your microphone only.

From the recording, Waxseal produces a local transcript and structured notes, plus metadata you edit (titles, speaker names, bookmarks, edited notes, custom templates, custom vocabulary, your transcript name, and — when meeting detection offered the recording — the name of the call app such as "Zoom"). When you import an audio file, Waxseal stores an encrypted copy alongside its transcript.

Everything is stored locally inside your **Library** folder:

| Platform | Library (encrypted) | Preferences (plain JSON) | Models cache (public weights) |
| --- | --- | --- | --- |
| **macOS** | `~/Library/Application Support/Waxseal/Library/` | `~/Library/Application Support/Waxseal/preferences.json` | `~/Library/Caches/Waxseal/Models/` |
| **Windows** | `%APPDATA%\Waxseal\Library\` | `%APPDATA%\Waxseal\preferences.json` | `%LOCALAPPDATA%\Waxseal\Cache\Models\` |
| **Linux** | `~/.local/share/waxseal/Library/` | `~/.config/waxseal/preferences.json` | `~/.cache/waxseal/Models/` |

*Settings → Privacy & security → Show in folder* opens your Library folder directly.

### Encryption at rest

Every meeting record (`meetings/<id>.wxs`), library metadata file (`library.wxs`), and audio file (`audio/<id>.wxa`) is encrypted with **XChaCha20-Poly1305** using a random 256-bit key generated on your machine:

- Audio is sealed one second at a time using the `STREAM` construction as it is recorded; unencrypted audio is never written to disk.
- Authenticated associated data binds each file to its record type and ID so files cannot be swapped or tampered with silently.
- `vault.json` records only the protection mode, Argon2id parameters (when using a passcode), wrapped key, and verifier — never meeting content.

Your 256-bit data key is protected in one of three ways:

1. **System keychain (default):** macOS Keychain, Windows Credential Manager, or Linux Secret Service (GNOME Keyring / KWallet). Opens without a prompt while you are signed in to your OS account.
2. **Passcode (optional):** The data key is removed from the keychain and wrapped with a key derived from your passcode using **Argon2id** (64 MiB memory, 3 iterations, 1 lane, random 16-byte salt). Waxseal locks automatically after your chosen idle period (15 minutes by default, never during recording). **A forgotten passcode cannot be recovered by anyone.**
3. **Local key file (fallback):** Used only when no OS keychain is available (e.g. a minimal Linux session without Secret Service). Stored in `Library/vault.key` readable only by your OS user account; Settings displays a clear notice and recommends adding a passcode.

While Waxseal is open and unlocked, meetings are decrypted in RAM for reading, searching (the search index exists only in RAM), and playback (audio decrypts into RAM, never onto disk).

**What is not encrypted:**

- `preferences.json` (contains UI/audio/model preferences only — never meeting content).
- Public model weights in the Models folder.
- **Exports** (PDF, Word `.docx`, Markdown files you save) and anything you **copy** to the clipboard; once exported or copied, those files are under your control outside Waxseal's vault.

### The preferences file

`preferences.json` stores only settings needed before unlocking the library: appearance theme, onboarding completion, microphone choice, call-audio toggle, call detection, global shortcut, chosen model IDs, transcription language, GPU toggle, auto-notes toggle, delete-audio-after-transcription toggle, idle-lock duration, update-check preference, and any skipped update version. It contains nothing from your meetings.

*(Upgrading from `1.0.0-beta.1` automatically removes legacy trial/license fields from `preferences.json`, deletes any leftover `license.key` file, and deletes the legacy `io.github.nearbycoder.waxseal.trial` keychain entry.)*

### System keychain items

| Service name | Account | Purpose | When stored |
| --- | --- | --- | --- |
| `io.github.nearbycoder.waxseal.vault` | Random vault ID | Your library's 256-bit encryption key | Default keychain mode; removed if you set a passcode |

On macOS, Waxseal stores a local generic password item (not marked for iCloud Keychain sync). On Windows it uses Credential Manager; on Linux it uses the Secret Service keyring.

## Deleting your data

- **One meeting:** Click the trash icon on a meeting to delete its encrypted meeting file and audio file.
- **Audio only:** Open a meeting's **Details** tab → **Delete audio, keep transcript**, or enable **Settings → Privacy & security → Delete audio after transcription** to delete audio automatically after transcription completes.
- **Everything:** Quit Waxseal, delete the Library, `preferences.json`, and Models paths listed above, and remove `io.github.nearbycoder.waxseal.vault` from your OS keychain.

Deleted files are unlinked from the filesystem rather than overwritten; anything remaining on disk or in OS backups (such as Time Machine) remains encrypted ciphertext unreadable without your key.

## Network requests

Waxseal makes **at most two** kinds of outbound network requests:

| Request | When | URL | What is sent | How to stop it |
| --- | --- | --- | --- | --- |
| **Model downloads** | Only when you start or retry a download during onboarding or in *Settings*. | Pinned commits on `https://huggingface.co/ggerganov/whisper.cpp/...` and `https://huggingface.co/unsloth/Qwen3-...-GGUF/...` (and Hugging Face CDN redirects). | Standard HTTPS GET: IP address, `User-Agent: Waxseal/<version>`, and `Range` header when resuming. Zero user/meeting data. | Pre-copy models into the Models folder for offline use, or don't initiate downloads. |
| **Update check** | At startup (if enabled) and when clicking *Check now* in *Settings → About*. | `https://nearbycoder.github.io/waxseal-site/updates/latest.json` | Standard HTTPS GET: IP address and `User-Agent: Waxseal/<version>`. Zero user/meeting data. | Turn off **Check for updates once a day** during setup or in *Settings → About*. |

Every downloaded model is verified against its hardcoded SHA-256 checksum before use. Every update manifest is verified against Waxseal's embedded Ed25519 public key before being displayed; Waxseal never downloads or runs installers automatically.

Hugging Face and GitHub Pages receive standard HTTP connection metadata (such as your IP address) under their own privacy policies when you use those optional features.

**Links opened in your browser:** Clicking *View source on GitHub*, *Website*, *Privacy policy*, *Third-party notices*, or *Download* (on an update banner) simply opens that URL in your default web browser.

**What Waxseal never does:** No accounts, no sign-in, no telemetry, no analytics, no crash reporting, no background cloud sync, no advertising SDKs, and no log files written to disk.

## Local-only features

- **Meeting detection** (*Settings → Recording → Offer to record when a call starts*): polls local running process names and microphone-active state every 5 seconds (Core Audio on macOS, Windows microphone ConsentStore registry on Windows, `pactl` on Linux). Never records automatically and stores nothing.
- **Setup audio checks:** briefly tests your microphone (1.2 s) and system audio (quiet 660 Hz tone). Nothing is saved.
- **Local AI engines:** `waxseal-stt` and `waxseal-llm` run strictly as local child processes communicating over in-memory stdin/stdout pipes with zero network access.

## Recording other people

You control all recordings locally. Recording laws differ widely across jurisdictions, and many places and professional ethics codes require every participant's consent. **You are responsible for obtaining any consent required by law or professional rules.** Waxseal's mandatory consent reminder, sample script, and built-in [recording-consent guide](docs/legal/consent-guide.md) are general information, not legal advice.

## Questions or security reports

Open an issue at [`https://github.com/nearbycoder/waxseal/issues`](https://github.com/nearbycoder/waxseal/issues) or report a security concern privately via [GitHub Security Advisories](https://github.com/nearbycoder/waxseal/security/advisories/new).
