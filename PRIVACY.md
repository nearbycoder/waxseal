# Waxseal app privacy statement

> **Draft for the owner's review. This is not legal advice.** It describes what the Waxseal
> desktop app does with information, as of version 1.0.0-beta.1, and was written from the app's
> source code. The website, purchases and license delivery are covered by the website's privacy
> policy ([`site/src/legal/privacy.md`](site/src/legal/privacy.md)); keep the two consistent.
> Bracketed text such as `[Seller's legal name]` is for the owner to fill in.

## In short

- **Your meetings stay on your computer.** Waxseal records, transcribes and writes notes on your
  own computer. Audio, transcripts and notes are never sent to us or to anyone else.
- **They are encrypted on disk**, with a key kept in your system's keychain or protected by a
  passcode of your own.
- **No account, no telemetry, no analytics, no crash reporting, no advertising.**
- **The app connects to the internet for two things only:** downloading its speech and language
  models from Hugging Face, and checking for updates, which you can turn off. Some buttons, such
  as *Buy Waxseal*, open a page in your web browser.
- **You decide who gets recorded.** Waxseal reminds you to get everyone's consent before every
  recording.

## Who we are

"We" and "us" mean [Seller's legal name], [postal address]. You can reach us at [contact email].
We make Waxseal, but we never receive what you record or create with it.

## What the app records and keeps

### Your meetings

When you record, Waxseal captures:

- your **microphone**, shown in transcripts as *Me* (or the name you set);
- for calls, your computer's **audio output**, shown as *Them*. This is everything your computer
  plays through its default output device while you record — the call, but also any other sound
  that plays, such as another app's audio or a notification. Recordings of meetings *in person*
  use the microphone only.

From the recording, Waxseal makes a transcript and, with your notes model, written notes. It also
keeps what you add: titles, speaker names, bookmarks, edits, your templates, your custom
vocabulary and the name used for you in transcripts. When meeting detection offered the
recording, the meeting also notes which app the call was in (for example "Zoom"). When you
import an audio file, Waxseal keeps an encrypted copy of its audio along with the transcript.

All of this is stored in your **library**, a folder on your computer:

| | Library | Preferences | Models |
| --- | --- | --- | --- |
| macOS | `~/Library/Application Support/Waxseal/Library/` | `~/Library/Application Support/Waxseal/preferences.json` | `~/Library/Caches/Waxseal/Models/` |
| Windows | `%APPDATA%\Waxseal\Library\` | `%APPDATA%\Waxseal\preferences.json` | `%LOCALAPPDATA%\Waxseal\Cache\Models\` |
| Linux | `~/.local/share/waxseal/Library/` | `~/.config/waxseal/preferences.json` | `~/.cache/waxseal/Models/` |

*Settings → Privacy & security → Show in folder* opens the library folder.

### Encryption at rest

Everything Waxseal keeps in the library — meetings, audio, templates, vocabulary — is encrypted
with XChaCha20-Poly1305 using a random 256-bit key made for your library. Audio is encrypted
second by second as it is recorded, so unencrypted audio is never written to the disk. Encrypted
files can't be read without the key, and they can't be altered or swapped without Waxseal
noticing. The library folder also holds `vault.json`, which records how the key is protected and
contains nothing from your meetings.

The key is kept in one of three ways:

- **In your system's keychain** (the default): the macOS Keychain, Windows Credential Manager, or
  the Secret Service on Linux (GNOME Keyring, KWallet). Waxseal opens without a prompt while
  you're logged in to your computer.
- **Behind a passcode**, if you set one: the key is then stored only in encrypted form, locked
  with a key derived from your passcode by Argon2id. Nothing stored on the computer can open the
  library without the passcode. Waxseal locks after a time you choose (15 minutes idle by
  default), never while recording. **We can't recover a forgotten passcode, and neither can
  anyone else; a library whose passcode is lost can't be opened.**
- **In a key file**, only if no keychain is available (for example on a Linux system without a
  Secret Service): the key is in a file in the library folder that only your user account can
  read. This still protects copies of the library, such as backups, but not against someone who
  can read your files. Waxseal tells you when it uses this mode and suggests a passcode.

While Waxseal is open and unlocked, your meetings are decrypted in the computer's memory so you
can read, search and play them. The search index exists only in memory; playback decrypts audio
into memory, not onto the disk.

**Not encrypted:**

- the **preferences file** (see below);
- the **model files**, which are public downloads;
- **exports** — the Markdown, PDF and Word files you save — wherever you save them, and anything
  you **copy** to the clipboard. Once exported or copied, they are outside Waxseal's protection.

The names of the library's files are random identifiers, but their number, sizes and dates are
visible to anyone who can see the folder.

### The preferences file

Settings that Waxseal needs before the library is unlocked are kept in a plain JSON file,
`preferences.json` (locations above): appearance, whether setup is finished, the recording,
transcription, model, GPU, notes, audio-deletion, lock, shortcut, update-check and
meeting-detection settings (including the chosen microphone's name and the transcription
language), a version you chose to skip, the trial dates and, once you activate Waxseal, your
**license key**. A license key contains the email address and name it was issued to, in an
encoded but not encrypted form. The file contains nothing from your meetings.

On Windows, `%APPDATA%` is the *roaming* part of your user profile. On networks that use roaming
profiles, Windows may copy it to a server. The library stays encrypted when it is copied; the
preferences file does not.

### What goes in the system keychain

| Item (service name) | Account | What it holds | When |
| --- | --- | --- | --- |
| `io.github.nearbycoder.waxseal.vault` | your library's random id | your library's encryption key | when the key is kept in the keychain (the default); removed when you set a passcode |
| `io.github.nearbycoder.waxseal.trial` | `trial` | when your trial started and the latest time Waxseal has seen | whenever a keychain is available, so that deleting the preferences doesn't restart the trial |

On macOS these are generic password items in your keychain; Waxseal doesn't mark them to sync
with iCloud Keychain. On Windows they are generic credentials in Credential Manager; on Linux,
items in your Secret Service keyring.

### The models

The speech and notes models are stored, unencrypted, in the models folder (locations above).
They are public files and contain nothing about you.

## Deleting your data

- **A meeting:** delete it in the library. Its meeting file and its audio file are deleted.
- **Only the audio:** *Delete audio* on a meeting keeps the transcript and notes and deletes the
  recording. *Settings → Privacy & security → Delete audio after transcription* does this for
  every new recording, and for the copy of the audio kept when you import a file, as soon as its
  transcript is complete.
- **Everything:** quit Waxseal, then delete the library folder, the preferences file and the
  models folder (locations above), and the two keychain items (in Keychain Access on macOS,
  Credential Manager on Windows, or your keyring manager on Linux). Removing the app on its own
  may leave all of these in place.

Deleted files are removed from the file system, not overwritten. What may remain on the disk, or
in backups such as Time Machine, is encrypted, and can't be read without your library's key.

## Network requests

The app makes these requests, and no others:

| Request | When | To | What it sends | How to stop it |
| --- | --- | --- | --- | --- |
| **Model download** | When you click *Continue* on the model step of setup, or *Download* or *Retry* for a model in setup or Settings. Each model is downloaded once; an interrupted download resumes. | Fixed addresses on `huggingface.co`, pinned to exact file versions. Hugging Face may redirect the download to its own download servers. | An ordinary web request: your IP address, a user agent naming the app and its version (`Waxseal/1.0.0-beta.1`), and, when resuming, how much has already been downloaded. Nothing about you or your meetings. | Don't download models. Waxseal can't transcribe or write notes without them. |
| **Update check** | Soon after the app starts and then once a day while it keeps running, if *Check for updates once a day* is on (it is by default), and when you click *Check now*. | `https://nearbycoder.github.io/waxseal-site/updates/latest.json`, a static file on the Waxseal website, hosted by GitHub Pages. | An ordinary web request: your IP address and the same user agent, which includes your Waxseal version. | Turn off *Check for updates once a day* in setup or in *Settings → Updates*. |

Each downloaded model is checked against a SHA-256 checksum before use, and the update file must
carry Waxseal's digital signature, or it is ignored. When an update is available, Waxseal shows
it; *Download* opens the release page in your browser. The app never downloads or installs an
update by itself.

Hugging Face and GitHub receive these requests as any web server would, and their own privacy
policies apply to them.

**Pages opened in your browser.** Some buttons open a web page in your default browser instead of
making a request themselves: *Buy Waxseal*, the license-recovery page, the website, the privacy
policy, the third-party notices, and an update's release page. Waxseal hands the address to your
browser and sends nothing with it. Those pages are covered by the website's privacy policy; the
checkout page loads Stripe's script to take payment.

**What the app never does.** It has no telemetry, analytics, crash reporting, advertising
identifiers or account sign-in, and apart from the update check it sends nothing to us. License
activation is offline: a license key is checked on your computer against a public key built
into the app, including when it arrives through a `waxseal://` link from the purchase page.

## What stays on your computer

These features read information on your computer and keep it there:

- **Meeting detection** (*Offer to record when a call starts* in Settings, on by default). While
  the library is open, Waxseal checks every few seconds which apps are running and, where the
  system can tell, whether another app is using the microphone. On Linux it asks the sound server
  by running `pactl`. When a call seems to be in progress, it shows a notification and offers to
  record. It never starts recording by itself, and it doesn't store or send what it checks.
- **Setup checks.** The microphone check opens your microphone for about a second, and the
  system-audio test plays a quiet tone and listens for it. Neither keeps the audio.
- **The engines.** Speech recognition and notes run in two helper programs that come with
  Waxseal, on your computer. Audio and text pass to them through in-memory pipes.
- **The system-wide shortcut** (off by default) only starts and stops a recording.
- **Logs.** Waxseal writes no log files and has no crash reporter of its own.

## Permissions

Waxseal asks your operating system for:

- the **microphone**, to record your side;
- on macOS 14.2 and later, **Screen & System Audio Recording**, to record the other side of
  calls (on earlier macOS versions Waxseal records the microphone only);
- **notifications**, to tell you when a call starts, if meeting detection is on;
- access to your **keychain**, which some systems confirm with a prompt.

## Recording other people

Waxseal records conversations you take part in, on your computer. Because we never receive those
recordings, you alone hold and control them, including any information they contain about other
people. Recording laws differ from place to place, and many require the consent of everyone being
recorded. **You are responsible for getting any consent the law requires.**

Before every recording, Waxseal shows a reminder to tell everyone you're recording and get their
agreement, and you confirm it before recording starts. The reminder offers a consent script you
can read aloud, and the app includes a recording-consent guide. They are general information, not
legal advice.

## Changes to this statement

If we change how the app handles information, we will update this statement. If a new version of
the app changes what it sends over the network, its release notes will say so.

## Contact

[Seller's legal name] · [contact email] · [postal address]
