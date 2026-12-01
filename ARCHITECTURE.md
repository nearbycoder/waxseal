# Waxseal architecture

Waxseal is three executables written in Rust. `waxseal` is the app: its window and tray are
drawn with the [Rune](https://github.com/anomalyco/rune) UI framework, and background threads do
the recording, storage and downloads. `waxseal-stt` (whisper.cpp) and `waxseal-llm`
(llama.cpp) are the speech and notes engines; the app runs them as child processes and talks to
them over pipes. Everything runs on the user's computer. The only network traffic is model
downloads and the optional update check (see [PRIVACY.md](PRIVACY.md)).

This document describes the code as it is. File paths are relative to the repository root;
`core/` stands for `crates/waxseal-core/src/`, `audio/` for `crates/waxseal-audio/src/` and
`app/` for `crates/waxseal/src/`.

## Processes and threads

```text
waxseal (the app) ...........................................................
:                                                                           :
:  UI thread: Rune App (view, input, poll) -- applies Events                :
:       |  Cmd (mpsc channel)                    ^  Event (AppHandle)       :
:       v                                        |                          :
:  backend thread "waxseal-backend" (Hub) -------+                          :
:    owns the vault and store; runs commands in order; starts jobs:         :
:    |                                                                      :
:    +-- recorder thread  <-- capture threads (mic, system audio; cpal)     :
:    |     +-- sealed audio file (encrypted as it arrives)                  :
:    |     +-- voice-activity segmenters --> transcriber thread --+         :
:    +-- notes, import, download, update-check threads            |         :
:    +-- Engines: one supervisor per engine, idle reaper  <-------+         :
:                                                         |                 :
:  meeting-detection thread, tray icon                    |                 :
:.........................................................|.................:
                stdin: JSON line (+ PCM)  |  stdout: one JSON reply per line
                    +---------------------+--------------------+
                    v                                          v
         waxseal-stt: whisper.cpp + ggml           waxseal-llm: llama.cpp + ggml
```

### The UI thread and the backend

`app/main.rs` builds a Rune `App` around the `App` state in `app/state.rs`. The UI thread draws
the views (`app/ui/`), handles input and runs `poll` (the recording timer, toasts, the trial
countdown and the idle lock). It never touches the disk, audio devices, models or the network.
It sends a `Cmd` to the backend over a channel (`app/services/mod.rs`); the backend reports
back with `Event`s, which `AppHandle::update` delivers to the UI thread and `actions::apply`
applies. Recording level meters skip the queue: the recorder writes them into `rune::Live`
values that the view reads.

The backend thread, `waxseal-backend` (`app/services/hub.rs`), owns the vault and the store and
runs commands one at a time, in order: opening, creating and unlocking the library, saving and
deleting meetings, saving preferences, starting and stopping recordings, exporting, playback.
Anything long gets a thread of its own:

| Thread | What it does |
| --- | --- |
| `waxseal-recorder` | One per recording: routes captured audio to the encrypted file and the segmenters (`app/services/recorder.rs`). |
| `waxseal-capture-mic`, `waxseal-capture-system`, `waxseal-capture` | One per audio source, holding its stream for the length of the recording, and one that stops them (`audio/capture.rs`). |
| `waxseal-transcriber` | One per recording: sends speech chunks to the speech engine in order. |
| `waxseal-notes` | One per notes job; a new job for the same meeting cancels the old one. |
| `waxseal-import` | Decodes and transcribes an imported recording. |
| `waxseal-download` | One per model download (one at a time per model kind). |
| `waxseal-updates` | One update check. |
| `waxseal-audio-test`, `waxseal-mic-check` | The system-audio self-test and the microphone permission check. |
| `waxseal-playback-clock` | Reports the playback position four times a second. |
| `waxseal-engine-reaper` | Every 20 s, stops an engine that has been idle (speech after 2 minutes, notes after 5) to give its memory back. |
| `waxseal-worker-out`, `waxseal-worker-err` | Two per running engine: read its replies, and keep the last 12 lines of its stderr for error messages. |
| `waxseal-detect` | Meeting detection, every 5 s. |

Keychain calls can block on a system prompt, so they also run on the backend thread: unlocking
the library, and merging the keychain's copy of the trial clock at startup.

Only one instance runs at a time (`rune::single_instance`), and the app registers the
`waxseal://` URL scheme for license links. When the app quits, the backend finishes its queue.
If a recording is in progress, it stops it, waits up to 20 s for the audio to be sealed and the
transcript to catch up, saves the meeting itself, and then stops the engines.

### The engine processes

whisper.cpp and llama.cpp run in their own processes so that a crash, an out-of-memory failure
or a GPU driver fault takes down an engine, not the app or a recording, and so that the two
copies of ggml they each vendor never share a binary.

**Protocol** (`core/ipc.rs`). Each request is one line of JSON on the engine's stdin. A
`transcribe` request is followed by exactly `pcm_bytes` bytes of little-endian 16-bit mono PCM at
16 kHz (at most 64 MiB). Replies are one JSON object per line on stdout; logs go to stderr.

| Request | Reply |
| --- | --- |
| *(on start)* | `ready`: model name, backend (`Metal`, `Vulkan`, `CUDA` or `CPU`), context size, load time |
| `transcribe`: id, offset, language (`auto` or ISO 639-1), prompt, PCM length | `transcribed`: id, detected language, segments (start, end, text, no-speech probability) |
| `complete`: id, chat messages, token limit, temperature, optional GBNF grammar | `progress` every 32 tokens, then `completed`: id, text, token counts |
| `shutdown` | the process exits |
| *(any failure)* | `error`: id if known, message |

**Client** (`core/worker.rs`). `Worker::spawn` starts an engine with its arguments and waits for
`ready`. Requests carry ids; a transcription times out after 3 minutes and a completion after 30.
Cancelling a completion kills the process, which is the only way to stop llama.cpp while it is
generating. If the engine exits, calls fail with its last stderr lines. On Windows the engines
run without a console window at below-normal priority.

**Supervisors** (`app/services/engines.rs`). Each engine is started on first use with the chosen
model, `--threads` (the core count minus two, between 2 and 8), `--ctx` for the notes engine,
and `--no-gpu` when the GPU is off. If the GPU launch fails, the supervisor retries on the CPU
and stays there. If the speech engine dies mid-transcription, the chunk is retried once on a
fresh CPU engine. Changing the model or the GPU setting stops the running engine; the next
request starts a new one.

**`waxseal-stt`** (`crates/waxseal-stt`) loads one Whisper GGML model with whisper-rs. Each chunk
is decoded greedily, without context from earlier chunks (the prompt carries that instead), with
blank and non-speech tokens suppressed and a no-speech threshold of 0.6. Chunks shorter than
1.1 s are padded with silence, and segment times are offset to the chunk's place in the meeting.
`--file` transcribes a WAV once, for testing.

**`waxseal-llm`** (`crates/waxseal-llm`) loads one GGUF model with llama-cpp-2, all layers on the
GPU unless `--no-gpu`. It renders the chat with the model's own template (ChatML if that fails),
creates a fresh context for each request, refuses a prompt that doesn't fit the context, and
samples through the request's grammar, then greedily or with top-k 40, top-p 0.9 and the
requested temperature.

## Audio capture

`audio/capture.rs` captures through cpal on all three platforms and turns every source into
16 kHz mono:

| | Microphone | Other side of the call ("system audio") |
| --- | --- | --- |
| macOS | Core Audio, the chosen or default input | A Core Audio process tap on the default output device. It needs macOS 14.2 or later and the *Screen & System Audio Recording* permission, and it doesn't mute anything. |
| Windows | WASAPI | WASAPI loopback of the default output device |
| Linux | PulseAudio's protocol in Rust, served by PulseAudio or PipeWire's `pipewire-pulse` (cpal's default host if that isn't available) | The default sink's `.monitor` source, or the first monitor source found |

Each source runs on its own thread: on macOS, creating the process tap's aggregate device on the
thread that runs the microphone can stall. A source that fails to start is reported in its
state, and the other keeps running; capture fails only if neither starts. The audio callbacks
convert the samples to 32-bit float, mix down to mono, resample to 16 kHz with a windowed-sinc
filter (`audio/resample.rs`), update the level meters and send the packet on. They do nothing
else.

Two self-tests use the same code. The system-audio test plays a quiet 660 Hz tone and checks
that the tap hears it; the microphone check opens the microphone for 1.2 s (on macOS a denied
microphone delivers exact zeros). Neither keeps the audio.

## From audio to transcript

### A recording

`app/services/recorder.rs` runs one recording on the `waxseal-recorder` thread:

1. It creates the encrypted audio file, then starts capture. If either fails, the meeting is
   marked failed and the user is told why (for capture, with a pointer to the system's
   microphone permission).
2. Each packet goes two ways: into the encrypted file, a second at a time, and into that
   source's voice-activity segmenter. Each source's chunk times are shifted by when its first
   packet arrived, so the two channels line up.
3. Finished speech chunks queue for the `waxseal-transcriber` thread, which sends them to the
   speech engine one at a time. Transcription never holds up recording: if the engine is slow
   or crashes, audio keeps being written, and the queue length shows in the window.
4. On stop, capture ends at once. The buffered audio is written, the segmenters are flushed and
   the file gets its final chunk. The transcriber then works through what's left
   ("Transcribing…"), and the meeting is marked ready. With *Write notes when a recording ends*
   on (the default), notes are written next.

If the app crashes, the audio written so far stays readable (see [Audio files](#audio-files)).
At the next launch, meetings left mid-recording are marked failed with what was captured kept,
and meetings left mid-transcription or mid-notes go back to ready.

### Voice-activity detection

`audio/vad.rs` cuts each 16 kHz stream into speech chunks by energy, against a noise floor it
learns outside speech (falling fast, rising slowly). A chunk starts when three 20 ms frames in a
row are 10 dB above the floor (and above −52 dBFS), with 300 ms of earlier audio kept so first
syllables aren't clipped. It ends after 700 ms of quiet, keeping 200 ms of it. Chunks with less
than 300 ms of speech are dropped. A chunk that reaches 25 s is cut at the quietest frame of its
last 4 s, so transcription stays close to live during long monologues.

### Me, Them and echoes

A call has two speakers: the microphone is `me` (labeled "Me", or the name set in Settings) and
system audio is `them` ("Them"). A room recording has one, `room`. Each channel has its own
segmenter and is transcribed on its own. The prompt for each chunk is the custom vocabulary
("Glossary: …") followed by the last few hundred characters that speaker said, which keeps
spelling and sentences consistent across chunks. Until a chunk with speech comes back, the
language is `auto` (or the one set in Settings); after that it stays fixed to what whisper.cpp
detected.

`core/transcript.rs` cleans each segment: Whisper's markers such as `[BLANK_AUDIO]` and
`(music)` are removed; well-known phrases it invents on near-silence ("Thanks for watching!")
are dropped when the no-speech probability is above 0.6; and a sentence repeated more than twice
in a row is cut back to two.

Without headphones, the microphone also hears the other side through the speakers, so the same
words arrive on both channels. System audio is the clean copy. When a Me segment overlaps a
Them segment in time (with 1.5 s of slack) and at least 60% of its words are in it, the Me
segment is dropped. If the echo arrives first, it is removed when the clean copy lands, unless
the user has edited it.

### Imported recordings

`audio/import.rs` decodes WAV, MP3, AAC and ALAC (in M4A/MP4), FLAC and Ogg Vorbis with
symphonia, to 16 kHz mono. The hub keeps an encrypted mono copy, segments it with the same
detector and transcribes it as a single speaker.

## Notes

### Summarizing at any length

`core/summarize.rs` turns a transcript into notes with a small local model whose context window
is a few thousand tokens (6,144, 8,192 or 16,384, chosen from the computer's memory and the
model in `core/engines.rs`). Token counts are estimated conservatively: one per CJK character,
one per three other characters.

The model sees the transcript as `[mm:ss] Speaker: text` lines. Default speaker labels are
replaced with role names ("Note-taker", "Other party", "Participants"), because a small model
treats "Me" and "Them" as people's names; action-item owners are mapped back afterwards.

- **One pass** when the instructions, the whole transcript and room for 2,048 tokens of output
  fit in the context.
- **Map:** otherwise the transcript is split into parts that fit. Each part is reduced to compact
  notes: a short summary, bullet points for each of the template's sections, and the action
  items, decisions and follow-ups it contains.
- **Reduce:** while the notes from all parts don't fit for the final pass, they are combined in
  groups that do, and condensed again. If a round can't shrink them, the combined text is cut
  to fit.
- **Final pass:** the notes are written in the template's shape, from the transcript or from the
  part notes.

Every prompt carries the same rules: use only what is in the source, never invent names,
numbers, dates or facts, say when something is unclear, and write in the transcript's language.
The window shows the stage ("Reading part 2 of 5", "Combining sections", "Writing notes").
Memory use is bounded by the context window, not by the length of the meeting.

### JSON output from a small model

Every call to the model is constrained by a GBNF grammar (`core/gbnf.rs`), which llama.cpp's
sampler enforces token by token. The grammar is generated from the JSON shape wanted: objects
with their keys in a fixed order, strings, and arrays with a maximum length (for example at most
25 action items, each with a task, an owner and a due date). Even a small model then produces
parseable JSON with exactly the expected keys. The final shape puts the short lists before the
long sections, so a long section can't push the action items out of the token budget. A
`repair_json` fallback closes output that was cut off, and the parser tolerates missing or
odd-typed fields.

### Templates

`core/templates.rs` defines eight templates: general meeting, legal memo, SOAP note, DAP note,
consulting recap, sales call, interview and lecture. A template has sections (each with an
instruction for the model), a style, an audience, switches for action items, decisions and
follow-ups, and an optional header note printed on exports (such as a confidentiality notice).
Users can edit the built-in templates or add their own; those are kept in the encrypted library.

## Storage and encryption

### Where things are

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Library (encrypted) | `~/Library/Application Support/Waxseal/Library/` | `%APPDATA%\Waxseal\Library\` | `~/.local/share/waxseal/Library/` |
| Preferences (not encrypted) | `~/Library/Application Support/Waxseal/preferences.json` | `%APPDATA%\Waxseal\preferences.json` | `~/.config/waxseal/preferences.json` |
| Models | `~/Library/Caches/Waxseal/Models/` | `%LOCALAPPDATA%\Waxseal\Cache\Models\` | `~/.cache/waxseal/Models/` |

```text
Library/
  vault.json          protection mode, passcode parameters, wrapped key, key check
  vault.key           the key, only in key-file mode
  library.wxs         templates, default template, custom vocabulary, your name
  meetings/<id>.wxs   one meeting: title, times, speakers, transcript, notes, bookmarks
  audio/<id>.wxa      its audio
```

Meeting and library files are written to a temporary file, flushed to disk and renamed into
place, so a crash leaves the old version or the new one. File names are random ids, checked
before use so they can't reach outside the folder. A meeting file that fails to open is skipped,
and the user is told how many were.

Preferences are plain JSON (`core/prefs.rs`) because they're needed before the library is
unlocked. They hold settings (appearance, models, devices, update checks, detection), the trial
clock and the license key, and nothing from meetings.

### The vault

`core/vault.rs`. A random 256-bit data key encrypts everything in the library. It is kept in one
of three ways:

- **System keychain** (the default): the macOS Keychain, Windows Credential Manager or the Secret
  Service on Linux, under the service `io.github.nearbycoder.waxseal.vault` with the vault's
  random id as the account (`app/services/keystore.rs`). The library opens without a prompt
  while the user is logged in.
- **Key file**, when no credential store is available: `vault.key`, readable only by the user.
  Encryption still protects copies of the library (backups, synced folders), but not against
  someone who can read the user's files; Settings says so and suggests a passcode.
- **Passcode**: the data key is wrapped (XChaCha20-Poly1305) with a key derived from the
  passcode by Argon2id (64 MiB, 3 passes, 1 lane, random 16-byte salt; the parameters are stored
  so they can be raised later). Nothing stored can unlock the library, and a forgotten passcode
  can't be recovered.

`vault.json` holds the mode, the passcode parameters and wrapped key, and a known value sealed
with the data key, which proves a key is the right one. Adding a passcode removes the key from
the keychain or key file; removing it puts the key back. A passcode library locks after a
chosen idle time (5, 15 or 60 minutes, or only on quit; 15 by default) and with ⌘L, but never
while recording. Locking drops the key and stops playback. The data key is zeroed in memory when
it is dropped, and so is the copy of the passcode used to derive the wrapping key.

### Records

`core/crypto.rs`. Meeting files and `library.wxs` are XChaCha20-Poly1305 with a random 24-byte
nonce per write. A file is `WXS1`, a byte saying what kind of record it is, three reserved
bytes, the nonce and the ciphertext. The header and the record's id are authenticated with it, so
a file can't be swapped for another record's or another kind's.

### Audio files

Audio is recorded straight into an encrypted file (`audio/sealed.rs`): 16 kHz, 16-bit PCM,
stereo for calls (left is the microphone, right is system audio) or mono for room recordings.
If one side stops delivering, it is padded with silence so the other side keeps being written.

The file uses the STREAM construction over XChaCha20-Poly1305. The header (`WXA1`, version,
sample rate, channels) carries a random 19-byte nonce prefix; each one-second chunk is sealed
with that prefix, a 32-bit chunk counter and a last-chunk flag, and written and flushed on its
own. The header and the meeting's id are authenticated with every chunk. Plaintext audio never
reaches the disk, a crash loses at most the second being written, and chunks can't be
reordered, dropped or cut off without it being detected; a missing final chunk is reported as an
incomplete recording, with everything before it intact. Playback (`audio/playback.rs`) decrypts
into memory and plays from there.

### Deleting

Deleting a meeting removes its meeting file and audio file. *Delete audio* removes only the
audio, and *Delete audio after transcription* does that automatically when a recording's
transcript is complete (it doesn't apply to the copy kept of an imported file). Files are
deleted, not overwritten; what remains on the disk is ciphertext.

## Search

`core/search.rs` keeps the search index in memory only, so there is no plaintext index on disk.
It is built from all meetings when the library opens and updated as meetings change. Text is
folded (lower case, accents removed) so "resume" finds "Résumé", and matched by substring, which
works for languages written without spaces. Terms are combined with AND; `"quoted phrases"`
match as a whole. Results are grouped by where they were found (title, notes or transcript, with
the time and speaker) and limited to 50; searches run off the UI thread as the user types.

## Export

A meeting is rendered to Markdown first (`core/notes.rs`: the notes, the transcript or both,
with the template's header note), then parsed once (`core/export/markdown.rs`, with
pulldown-cmark) into a small block model that every exporter shares:

- **PDF** (`core/export/pdf/`): text shaped with rustybuzz, laid out on US Letter pages with
  1-inch margins and written with krilla. The bundled fonts (Newsreader, Inter, IBM Plex Mono)
  are embedded as subsets; scripts they don't cover use a font the operating system already has.
  The PDF has an outline of the headings, working links and "page N of M" footers.
- **Word** (`core/export/docx.rs`): WordprocessingML written by hand into a zip, using only
  widely supported constructs, so it opens without repair prompts in Word, Pages and
  LibreOffice.
- **Markdown**, written as is.
- **Copy**: HTML with inline styles (no scripts) and plain text, together on the clipboard.

Exports are written where the user chooses and are not encrypted: they are meant to be shared.

## Licensing and the trial

`core/license.rs`; the format and the purchase flow are specified in
[docs/spec/license-and-payments.md](docs/spec/license-and-payments.md).

A license key is `WAX1-` followed by base64url of a JSON payload (license id, product, major
version, email, name, issue time, edition) and an Ed25519 signature over
`waxseal-license-v1\n` and the payload. The app verifies it offline against a public key compiled
in at build time (`crates/waxseal-core/build.rs`); nothing is sent anywhere. A key works with
the major version it was sold for and earlier ones. It is entered in the License dialog or
arrives through a `waxseal://activate?key=…` link from the purchase page, which opens the dialog
with the key filled in and checked; the user confirms. The key is kept in the preferences and
verified again at every launch. *Deactivate* removes it; the three-computer limit is on the
honor system.

The trial lasts 14 days from first launch. The trial clock records when it started and the
latest time the app has seen, so setting the computer's clock back doesn't extend it. It is kept
in the preferences and in the keychain (service `io.github.nearbycoder.waxseal.trial`); at
startup the backend merges the two, keeping the earlier start, so deleting the preferences
doesn't restart the trial. Only recording needs a license or a running trial; opening,
searching and exporting meetings never do.

The license service that issues keys after a payment is in [`service/`](service), and its
operation is described in [PAYMENTS.md](PAYMENTS.md).

## Update checks

`core/update.rs`. When *Check for updates once a day* is on (the default), the app checks once at
launch, and again whenever the user clicks *Check now*. Despite the label,
`Prefs::last_update_check` isn't used yet, so a running app doesn't check again on its own.

A check fetches `https://nearbycoder.github.io/waxseal-site/updates/latest.json` with a 20 s
timeout and a `Waxseal/<version>` user agent. The manifest names the latest version, its date
and notes, a release page, and per platform a download URL, SHA-256 and size. Its `signature`
is Ed25519 over `waxseal-update-v1\n` and the manifest's canonical JSON (keys sorted, no
whitespace, without the signature), checked against the update key compiled into the app; an
unsigned or altered manifest is rejected. A newer version (semantic versioning, with
pre-releases ordered) shows a banner with *Download* and *Skip this version*. *Download* opens
the release page in the browser: the app doesn't download or install updates itself.
`cargo xtask sign-manifest` signs a manifest.

## Models and downloads

`core/engines.rs` lists the models the app can use, each with a download URL pinned to a Hugging
Face revision, its SHA-256 and size, its license and the memory it needs:

| Kind | Models | Source | License |
| --- | --- | --- | --- |
| Speech | Whisper Base, Small, Large v3 Turbo (quantized GGML) | `huggingface.co/ggerganov/whisper.cpp` | MIT |
| Notes | Qwen3 1.7B, Qwen3 4B Instruct 2507, Qwen3 30B-A3B Instruct 2507 (Q4_K_M GGUF) | `huggingface.co/unsloth/…-GGUF` | Apache-2.0 |

`recommend` picks a speech and a notes model from the computer's memory (and Apple silicon),
and `llm_context` sets the notes model's context window. Models are not bundled: the user
starts the downloads during onboarding or in Settings.

`core/download.rs` downloads into `<file>.partial` with ureq (20 s to connect, 60 s per read, up
to 10 redirects). An interrupted download resumes with an HTTP `Range` request, after hashing the
part already on disk; if the server ignores the range, it starts over. The file is renamed into
place only when its size and SHA-256 match the registry; otherwise it is deleted. Downloads can
be cancelled and report their progress. At startup a model counts as installed when its file has
the expected size.

## Meeting-app detection

`core/detect.rs` and `app/services/watch.rs`. While *Offer to record when a call starts* is on
(the default) and the library is open, a thread looks every 5 s at the names of the running
processes and, where the platform can tell, whether another app is using the microphone:

- macOS: whether the default input device is running somewhere (a Core Audio property).
- Windows: the per-app microphone usage that Windows records in the registry
  (`CapabilityAccessManager\ConsentStore\microphone`), ignoring Waxseal.
- Linux: whether `pactl list short source-outputs` lists any recording stream.

Zoom's in-call helper process counts as a call on its own. Otherwise a known meeting app (Zoom,
Microsoft Teams, Webex, FaceTime, Slack, Discord, Skype, GoTo Meeting, Phone Link) or a browser,
together with a busy microphone, does. The app offers once per call — it stays quiet until the
call has been gone for two minutes — with a system notification and a banner in the window.
Nothing is recorded automatically: recording still starts with the consent reminder. None of
this is stored.

## Tray, menus and shortcuts

`app/tray.rs` puts an icon in the menu bar or system tray (a template image on macOS, red while
recording) with *Start recording…* or *Stop recording*, *Open Waxseal* and *Quit Waxseal*.
Closing the window keeps Waxseal running, and recording; quitting while recording asks first,
while a logout or shutdown saves the recording and quits. On macOS the app menu adds *About*,
*Settings…* and *Enter License…*.

Keyboard shortcuts: ⌘R start or stop recording, ⌘, Settings, ⌘K or ⌘F search, ⌘E export, ⌘L lock,
Esc back (Ctrl instead of ⌘ on Windows and Linux). The system-wide shortcut ⌘⌥⇧R
(Ctrl+Alt+Shift+R) is off by default.

## Development hooks

- **Headless scenes** (`app/scenes.rs`): named states built on a fictional library and a fixed
  clock, which Rune renders without a window (`--scene NAME --snap out.png`, `--list-scenes`). A
  headless run starts no backend, opens no devices and uses an in-memory credential store.
- **Autopilot** (`app/autopilot.rs`, feature `autopilot`, never in release packages): drives the
  real app through onboarding, consent, recording, notes and export from `WAXSEAL_AUTOPILOT`.
- **`cargo xtask demo-notes`**: the speech and notes pipeline on a WAV file, outside the app.

See [README.md](README.md#running-in-development) for the commands.
