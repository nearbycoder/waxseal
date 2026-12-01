# Waxseal User Guide

Welcome to the complete manual for **Waxseal** — a private, on-device meeting recorder, transcriber, and structured note-taker for macOS, Windows, and Linux.

## Contents

1. [First-run setup](#1-first-run-setup)
2. [Recording a call or in-person meeting](#2-recording-a-call-or-in-person-meeting)
3. [Capturing call audio on macOS, Windows, and Linux (plus Bluetooth fixes)](#3-capturing-call-audio-on-each-os)
4. [Consent reminder and recording-consent guide](#4-consent-reminder-and-recording-consent-guide)
5. [Reading notes, transcripts, playback, and search](#5-reading-notes-transcripts-playback-and-search)
6. [Importing existing recordings](#6-importing-existing-recordings)
7. [Profession templates (all 9 built-in examples + custom templates)](#7-profession-templates)
8. [On-device models, hardware sizing, and running 100% offline](#8-on-device-models-and-offline-use)
9. [Exporting and file formats (with examples)](#9-exporting-and-file-formats)
10. [Security, encryption, passcodes, and backups](#10-security-encryption-and-backups)
11. [Settings reference](#11-settings-reference)
12. [Keyboard shortcuts](#12-keyboard-shortcuts)
13. [Updates and clean uninstall](#13-updates-and-clean-uninstall)

---

## 1. First-run setup

When you open Waxseal for the first time, a six-step guided setup prepares your encrypted library, tests audio permissions, downloads your chosen local AI models, and reviews recording consent.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/onboarding-welcome-dark.png">
  <img src="images/onboarding-welcome-light.png" alt="Waxseal first-run welcome screen introducing dual-channel recording, local encryption, and profession templates">
</picture>

1. **Welcome:** Introduces Waxseal's core guarantees (both sides of the call, encrypted local storage, structured notes, no account).
2. **Privacy & encryption:** Creates your `XChaCha20-Poly1305` encrypted vault. By default, the key lives in your operating system's keychain so Waxseal opens seamlessly when you are logged in. You can optionally enable a **passcode** here (or later in Settings) for shared computers.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="images/onboarding-privacy-dark.png">
     <img src="images/onboarding-privacy-light.png" alt="Waxseal encryption setup screen with optional passcode toggle">
   </picture>
3. **Audio permissions:** Tests your microphone and (with a quiet tone) system-audio loopback so you know both channels work before your first real call.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="images/onboarding-permissions-dark.png">
     <img src="images/onboarding-permissions-light.png" alt="Waxseal audio permissions test confirming microphone and system audio are working">
   </picture>
4. **On-device models:** Recommends one Whisper speech model and one Qwen3 notes model tailored to your computer's memory and Apple silicon / CPU hardware. Downloads verify with SHA-256 and continue in the background while you use Waxseal.
   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="images/onboarding-models-dark.png">
     <img src="images/onboarding-models-light.png" alt="Waxseal model download screen showing Whisper Large v3 Turbo ready and Qwen3 4B Instruct downloading">
   </picture>
5. **Consent:** Displays a read-aloud consent script and links to the built-in recording-consent guide.
6. **Updates:** Lets you opt in or out of daily signed update checks before opening your library.

---

## 2. Recording a call or in-person meeting

### Starting a recording

- Click **Record** in the top-left of the sidebar, press `⌘R` (macOS) / `Ctrl+R` (Windows/Linux), click the menu-bar / system-tray icon, or accept an optional call-detection banner when Zoom, Teams, Webex, FaceTime, or a browser call starts.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/detected-dark.png">
  <img src="images/detected-light.png" alt="Waxseal call-detected banner offering to record a Zoom call">
</picture>

Every recording opens the **Before you record** dialog first:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/consent-dark.png">
  <img src="images/consent-light.png" alt="Waxseal Before you record dialog showing consent reminder, meeting title, Call vs In person toggle, notes template picker, and confirmation checkbox">
</picture>

- **Title:** Pre-filled with the call app and timestamp (editable before or after recording).
- **Recording mode:**
  - **Call:** Captures your microphone (*Me*) and system audio (*Them*) as two separate channels so the transcript labels each side accurately.
  - **In person:** Captures one microphone (*Room*) for in-room conversations, lectures, or dictation.
- **Notes template:** Pick which structure Waxseal will use when the meeting finishes (you can always rewrite notes with another template later).
- **Consent checkbox:** Tick *"Everyone in this conversation has agreed to be recorded"* to enable **Start recording**.

### During a recording

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/recording-dark.png">
  <img src="images/recording-light.png" alt="Waxseal live recording view showing elapsed timer, Mark moment and Stop buttons, dual audio level meters for Me and Them, and near-live transcript">
</picture>

- **Live meters:** Confirm at a glance that both your microphone (*Me*) and system audio (*Them*) are active.
- **Near-live transcript:** Speech is segmented automatically at pauses and transcribed by `whisper.cpp` on your computer while you talk.
- **Mark moment:** Click **Mark moment** at any time to drop a timestamped bookmark in the meeting.
- **Closing the window:** Closing the window keeps recording in the background; the menu-bar / tray icon turns red while recording is active.
- **Stopping:** Click **Stop** (or press `⌘R` / `Ctrl+R`). Capture stops immediately, remaining speech chunks finish transcribing, and (if *Write notes when a recording ends* is on) Waxseal generates structured notes automatically.

---

## 3. Capturing call audio on each OS

Waxseal captures the remote side of calls directly from your operating system's audio stack — **it never joins your meeting as a bot**, works with every call app (Zoom, Microsoft Teams, Google Meet, Webex, Slack huddles, FaceTime, browser calls, softphones), and never requires installing third-party virtual audio drivers.

| OS | Mechanism | Permission / Requirements |
| --- | --- | --- |
| **macOS** | **Core Audio process tap** on the default output device | Requires **macOS 14.2 Sonoma or later** and **Screen & System Audio Recording** permission (*System Settings → Privacy & Security*). On macOS 13.0–14.1, Waxseal records your microphone only. |
| **Windows** | **WASAPI loopback** on the default playback device | Built into Windows 10 and 11; no extra permission required. |
| **Linux** | **PulseAudio protocol** (served by PipeWire's `pipewire-pulse` or PulseAudio) capturing the default sink's `.monitor` source | Requires PipeWire with `pipewire-pulse` (default on Ubuntu 22.10+, Fedora, modern Arch) or PulseAudio. |

### Bluetooth headsets and setups that commonly break capture

Bluetooth headsets switch between two mutually exclusive profiles: **A2DP** (high-quality audio output) and **HFP/HSP** (low-bandwidth bidirectional call profile triggered whenever an app opens the headset's microphone). That switch often mutes loopback capture or degrades audio quality.

**Reliable fixes:**

1. **Use Bluetooth headphones for output + a wired/built-in/USB mic for input (recommended on all OSes):** Select your laptop's built-in mic or a USB microphone in *Waxseal → Settings → Recording → Microphone* (and in Zoom/Teams). Your Bluetooth headphones stay locked in crisp A2DP output mode and never disconnect loopback.
2. **Match output devices on macOS & Windows:** Loopback captures the OS **default output device**. If Zoom/Teams routes call audio to a secondary "Communications" device (common with Bluetooth *Hands-Free AG Audio* on Windows), either set that same device as the OS default output or select your default output inside your call app.
3. **Without headphones (speaker bleed):** When speakers play into your microphone, Waxseal's echo filter automatically suppresses *Me* segments when ≥ 60% of the words overlap a cleaner *Them* segment within 1.5 seconds. Wearing headphones eliminates echo completely.
4. **Linux PipeWire profile locking:** If PipeWire drops your headset out of A2DP, open `pavucontrol` → *Configuration*, lock the headset to *High Fidelity Playback (A2DP Sink)*, and pick your built-in or USB mic in Waxseal.

See [TROUBLESHOOTING.md](TROUBLESHOOTING.md#audio-and-call-capture-problems) for additional fixes.

---

## 4. Consent reminder and recording-consent guide

> **Important:** Waxseal's consent reminder, sample script, and built-in recording-consent guide provide **general information only and are not legal advice**. Recording laws vary by country, state, and professional licensing board. You are responsible for obtaining any consent required where you and the other participants are located.

- **Mandatory reminder:** Appears before every recording and cannot be turned off.
- **Sample read-aloud script** (one-click *Copy a consent script* in the dialog):
  > *"Before we start: I'd like to record this conversation so I can take accurate notes. The recording stays on my computer — it isn't uploaded anywhere — and I'll only use it for my notes. Is that all right with everyone?"*
- **Built-in consent guide:** Accessible from onboarding, the consent dialog, or *Settings → About → Recording-consent guide* (source: [`docs/legal/consent-guide.md`](legal/consent-guide.md)).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/consent-guide-dark.png">
  <img src="images/consent-guide-light.png" alt="Waxseal built-in recording-consent guide clearly marked as draft general information and not legal advice">
</picture>

---

## 5. Reading notes, transcripts, playback, and search

### Notes tab

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/library-dark.png">
  <img src="images/library-light.png" alt="Waxseal Library view showing structured legal memo notes, sidebar meetings list, Export button, and bottom audio playback bar">
</picture>

- **Rename a meeting:** Double-click the meeting title at the top of the page.
- **Interactive action items:** Click any checkbox under *Action items* to mark tasks complete.
- **Edit notes:** Click **Edit** below the notes to modify the Markdown directly.
- **Rewrite with another template:** Click **Rewrite with a template…** to regenerate the notes from the original transcript in any other format.

### Transcript tab and speaker renaming

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/transcript-dark.png">
  <img src="images/transcript-light.png" alt="Waxseal Transcript view with colour-coded speaker turns, clickable timestamps, and audio player">
</picture>

- **Click any timestamp** (e.g. `01:39`) to seek audio playback straight to that moment.
- **Click any speaker name** (e.g. *Ms. Rivera* or *Them*) to rename that speaker everywhere across the meeting's transcript, notes, and exports.
- **Audio player bar:** Play/pause encrypted audio directly from RAM (never decrypted to disk) and scrub across the timeline.

### Details tab

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/details-dark.png">
  <img src="images/details-light.png" alt="Waxseal Details tab displaying meeting date, length, speakers, language, word count, model used, encryption status, and Delete audio button">
</picture>

Shows start time, duration, speakers, detected language, word count, template, notes model, encrypted audio size, and a **Delete audio, keep transcript** button when you want to discard the recording while preserving written records.

### Instant full-text search

Press `⌘K` / `⌘F` (macOS) or `Ctrl+K` / `Ctrl+F` (Windows/Linux) to search across all titles, notes, and transcripts simultaneously.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/search-dark.png">
  <img src="images/search-light.png" alt="Waxseal full-text search results matching the word contract across multiple meetings">
</picture>

- **Accent-insensitive & multilingual:** Searching `resume` matches `Résumé`; substring matching works for CJK and non-space-delimited languages.
- **Operators:** Multiple words match with `AND`; wrap `"exact phrases"` in quotes.
- **Jump straight to context:** Clicking a transcript match opens that meeting's Transcript tab and scrolls straight to the matching speaker turn.
- **In-memory only:** The search index exists solely in RAM while your library is unlocked — never written unencrypted to disk.

---

## 6. Importing existing recordings

Click **Import a recording…** at the bottom of the sidebar to transcribe an existing audio file on your computer.

- **Supported formats:** WAV, MP3, M4A / MP4 (AAC and ALAC), FLAC, and Ogg Vorbis.
- **What happens:** Waxseal decodes the file to 16 kHz mono, stores an encrypted copy inside your vault (unless *Delete audio after transcription* is enabled), transcribes it locally with Whisper, and writes notes with your default template.

---

## 7. Profession templates

Waxseal ships with **9 built-in profession templates** (`crates/waxseal-core/src/templates.rs`). Every template constrains the local language model's structure, tone, optional confidentiality header, and whether to include *Action items*, *Decisions*, and *Follow-ups*.

### Editing and creating templates

Open **Templates** from the sidebar footer:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/templates-dark.png">
  <img src="images/templates-light.png" alt="Waxseal Templates editor showing all 9 built-in templates and editable section instructions for Progress note (SOAP)">
</picture>

- **Edit any built-in template:** Select it on the left, customize its name, audience, overall style rules, sections, or section order (`↑` / `Remove` / `Add section`), and click **Save template**. Modified built-ins show an `· edited` label and can be reset anytime with **Restore default**.
- **Create your own template:** Click **+ New template** at the bottom of the list. Custom templates are saved inside your encrypted `library.wxs` file.

### Fictional examples of all 9 built-in templates

Every example below uses purely fictional scenarios and illustrates the exact headings each built-in template produces.

#### 1. General meeting (`general` — Anyone)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/general-dark.png">
  <img src="images/general-light.png" alt="General meeting template example showing Summary, Discussion, Key details, and Decisions">
</picture>

```markdown
## Summary
Aligned on shipping offline export improvements in January and moving mobile companion research to February so core desktop reliability stays first.

## Discussion
- **Offline exports:** Engineering confirmed streaming PDF layout cuts memory in half for two-hour transcripts (Me).
- **Onboarding clarity:** Design walked through simplified microphone and loopback permission checks (Design & Eng).

## Key details
- Code freeze for 1.1: **18 January**.
- Beta testing cohort: **25 volunteers**.

## Decisions
- Ship export improvements in January; defer mobile scoping to February.

## Action items
- [ ] Publish updated permission troubleshooting steps — Design & Eng (Friday)
- [x] Benchmark two-hour transcript export memory — Me (Tuesday)

## Follow-ups
- Review beta cohort feedback on 25 January.
```

#### 2. Legal memo (`legal_memo` — Attorneys)

Includes header note: `PRIVILEGED & CONFIDENTIAL — ATTORNEY WORK PRODUCT`. *(Shown in the Library screenshot above.)*

```markdown
> PRIVILEGED & CONFIDENTIAL — ATTORNEY WORK PRODUCT

## Summary
Intake call with Ms. Rivera about Northwind's six-week late delivery under a March 3 fixtures contract. The contract's late-delivery penalty (0.5% per day, capped at 10%) may limit recovery; Ms. Rivera estimates at least $90,000 in further losses from a delayed Denver opening.

## Matter and participants
Prospective client **Ms. Rivera** (purchaser) regarding a supply contract with **Northwind** (custom fixtures). Participants: Me (counsel), Ms. Rivera.

## Facts as stated
- Contract signed **3 March**; first shipment due **1 May** (Ms. Rivera).
- Shipment arrived **12 June**, six weeks late (Ms. Rivera).
- Late-delivery penalty: 0.5% per day, capped at 10% (Ms. Rivera).
- Denver opening delayed three weeks; estimated $90,000+ in wages and lost sales (Ms. Rivera).

## Issues
- Whether the penalty clause is the exclusive remedy or caps recoverable damages.
- Whether consequential losses from the Denver delay are recoverable separately.

## Advice and positions
- Do not respond to Northwind's credit offer until documents are reviewed (Me).

## Dates and deadlines
- Documents from Ms. Rivera by **Friday**.

## Open questions
- Exact contract terms on remedies and limitation of liability.
```

#### 3. Progress note (SOAP) (`soap` — Therapists and clinicians)

Includes header note: `CONFIDENTIAL CLINICAL RECORD`. Never invents names, diagnoses, or clinical judgments; writes `Not discussed.` for uncovered sections.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/therapy-dark.png">
  <img src="images/therapy-light.png" alt="Progress note (SOAP) template example showing Subjective, Objective, Assessment, and Plan sections">
</picture>

```markdown
> CONFIDENTIAL CLINICAL RECORD

## Summary
Seventh session. The client reports improved sleep and successful use of a breathing technique during a stressful work review.

## Subjective
The client reports sleeping about six hours most nights (previously four). Work stress persists. Used the breathing exercise before a review meeting and found it helpful; noticed chest tightness when a deadline was raised, paused, and responded.

## Objective
Not discussed.

## Assessment
Progress toward the goal of managing acute work-related anxiety; the client is applying in-session skills independently.

## Plan
Continue breathing practice before known stressors; begin cognitive restructuring for deadline-related thoughts next session.
```

#### 4. Progress note (DAP) (`dap` — Therapists and clinicians)

Includes header note: `CONFIDENTIAL CLINICAL RECORD`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/dap-dark.png">
  <img src="images/dap-light.png" alt="Progress note (DAP) template example showing Data, Assessment, and Plan sections">
</picture>

```markdown
> CONFIDENTIAL CLINICAL RECORD

## Summary
Fourth session. Client reported steadier mood following a structured evening routine and practiced boundary-setting with family.

## Data
The client arrived on time with calm, congruent affect. Reported following a 10 p.m. screen-off routine five of seven nights and declining an unplanned weekend request from a relative without lingering guilt. Denied safety concerns.

## Assessment
Steady engagement and growing confidence applying boundary scripts discussed in session 3; sleep consistency improving.

## Plan
Maintain evening routine; rehearse workplace workload conversation in next session in two weeks.
```

#### 5. Consulting recap (`consulting` — Consultants)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/consulting-dark.png">
  <img src="images/consulting-light.png" alt="Consulting recap template example showing Context and objectives, Findings, Recommendations, and Risks">
</picture>

```markdown
## Summary
Margins fell two points on freight after a September carrier switch. West-region returns are nearly double other regions; the packaging change is suspected but unverified.

## Context and objectives
Quarterly operating review with the Acme team.

## Findings
- Margin down 2 points, mainly freight.
- West returns ~2× other regions.

## Recommendations
- Renegotiate carrier rates (Me).
- Correlate returns with packaging and damage reports (Me).

## Risks and constraints
- Packaging hypothesis is unverified.
```

#### 6. Sales call (`sales_call` — Sales and business development)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/sales-dark.png">
  <img src="images/sales-light.png" alt="Sales call template example showing Prospect, Needs and pain points, and Budget/Authority/Need/Timeline qualification">
</picture>

```markdown
## Summary
Discovery call with Harborline Logistics VP Ops Priya Nair on replacing manual customs-invoice reconciliation across 14 ports before Q2 audit.

## Prospect
**Harborline Logistics** — Priya Nair (VP Operations). Currently reconciling broker invoices in spreadsheets across 14 port offices.

## Needs and pain points
- Month-end close slips by 4–5 business days due to mismatched demurrage line items.
- Wants auditable exception routing without adding headcount.

## Budget, authority, need, timeline
- **Budget:** Preliminary Q1 ops tooling envelope (~$40k–$60k); CFO sign-off required.
- **Authority:** Priya owns technical evaluation; CFO approves final contract.
- **Need:** High — external audit begins in April.
- **Timeline:** Pilot target mid-January.

## Objections
- Concerned about ERP integration effort; explained read-only CSV/SFTP pilot requires zero ERP changes.

## Alternatives considered
- Evaluating one legacy EDI vendor alongside building an internal script.
```

#### 7. Interview (`interview` — Journalists and researchers)

Copies verbatim quotes with `[mm:ss]` timestamps and flags factual claims to verify.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/interview-dark.png">
  <img src="images/interview-light.png" alt="Interview template example showing Subject, Key points, verbatim timestamped Quotes, and Claims to verify">
</picture>

```markdown
## Summary
Hydrologist Dr. Lena Ortiz describes a 12-metre ten-year drop in eastern basin wells and warns that wet-year recharge is no longer replacing extraction.

## Subject
**Dr. Lena Ortiz**, basin hydrologist, interviewed on ten-year groundwater depletion.

## Key points
- Eastern monitoring wells have dropped roughly 12 metres over the last decade.
- Recharge during wet years no longer offsets seasonal pumping.

## Quotes
- "In the last decade the aquifer has fallen about twelve metres in the eastern wells. What worries me is that recharge in wet years isn't catching up anymore." — [00:10]

## Claims to verify
- Ten-year eastern well drawdown of ~12 metres against state water-board gauge logs (Dr. Ortiz).
```

#### 8. Client review (`advisor_review` — Financial advisors)

Includes header note: `CONFIDENTIAL CLIENT RECORD`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/advisor-dark.png">
  <img src="images/advisor-light.png" alt="Client review template example showing Client and purpose, Situation and changes, Recommendations, and Client instructions">
</picture>

```markdown
> CONFIDENTIAL CLIENT RECORD

## Summary
Annual portfolio review with Mr. & Mrs. Okafor focused on reducing volatility ahead of university tuition payments starting next autumn.

## Client and purpose
Clients **Mr. & Mrs. Okafor** with advisor (Me) for annual portfolio review.

## Situation and changes
- Plan to contribute toward daughter's university tuition beginning next autumn.
- Expressed preference for lower near-term volatility on the tuition tranche.

## Recommendations
- Carve out two years of projected tuition into short-duration Treasuries and cash equivalents (Me).
- Leave long-horizon retirement accounts at current 70/30 allocation (Me).

## Client instructions
- Hold execution until clients confirm final tuition figure next week.

## Risks, fees and disclosures
- Discussed reinvestment risk on short-term Treasuries and zero commission on Treasury ladder trades.
```

#### 9. Lecture (`lecture` — Students and lifelong learners)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/lecture-dark.png">
  <img src="images/lecture-light.png" alt="Lecture template example showing Topic, Key concepts, Examples, and Questions and answers">
</picture>

```markdown
## Summary
Contracts II lecture defining consideration, distinguishing sufficiency from adequacy, and reviewing bargain-for-exchange boundaries.

## Topic
Contracts II — Doctrine of Consideration (Lecturer).

## Key concepts
- **Consideration:** The price paid for the other side's promise.
- **Sufficiency vs. adequacy:** Consideration need not be adequate (equal market value), but it must be legally sufficient — something the law recognises as having value.

## Examples
- Peppercorn nominal-value doctrine vs. sham consideration where nothing changes hands.

## Questions and answers
- Q: Does past performance count? A: Generally no — past consideration is not bargained for in exchange for the new promise.

## To review
- Restatement (Second) of Contracts § 71 and § 79 on adequacy.
```

---

## 8. On-device models and offline use

### Available models

All models are open-weights, permissively licensed, downloaded once from pinned Hugging Face commit hashes, and verified with **SHA-256** before Waxseal ever loads them:

| Kind | Model | Download size | Minimum RAM offered | License |
| --- | --- | --- | --- | --- |
| **Speech (`whisper.cpp`)** | Whisper Base (`ggml-base-q5_1.bin`) | 60 MB | Any | MIT |
| **Speech (`whisper.cpp`)** | Whisper Small (`ggml-small-q5_1.bin`) | 190 MB | 4 GB | MIT |
| **Speech (`whisper.cpp`)** | Whisper Large v3 Turbo (`ggml-large-v3-turbo-q5_0.bin`) | 574 MB | 8 GB | MIT |
| **Notes (`llama.cpp`)** | Qwen3 1.7B (`Qwen3-1.7B-Q4_K_M.gguf`) | 1.1 GB | Any | Apache-2.0 |
| **Notes (`llama.cpp`)** | Qwen3 4B Instruct (`Qwen3-4B-Instruct-2507-Q4_K_M.gguf`) | 2.5 GB | 8 GB | Apache-2.0 |
| **Notes (`llama.cpp`)** | Qwen3 30B-A3B Instruct (`Qwen3-30B-A3B-Instruct-2507-Q4_K_M.gguf`) | 18.6 GB | 40 GB | Apache-2.0 |

### How Waxseal picks default models and context size

- **Under 8 GB RAM:** Whisper Base + Qwen3 1.7B (6,144-token context).
- **8–11 GB RAM:** Whisper Small + Qwen3 1.7B (6,144-token context).
- **12+ GB RAM (x86-64 / Intel Mac):** Whisper Small + Qwen3 4B Instruct (8,192-token context; 16,384 tokens at 24+ GB RAM).
- **Apple silicon with 16+ GB RAM:** Whisper Large v3 Turbo + Qwen3 4B Instruct (Metal GPU).

### CPU vs. GPU

- **macOS:** Uses **Metal** GPU acceleration automatically.
- **Windows & Linux:** Official `1.0.0` releases run on the CPU (`x86-64` with AVX2, using `(cores - 2).clamp(2, 8)` worker threads so the UI and audio capture stay responsive). Source builds with `--features waxseal-stt/vulkan,waxseal-llm/vulkan` (or `cuda`) use the GPU and automatically fall back to CPU if the driver fails.
- Both engines unload automatically after being idle (speech after 2 minutes, notes after 5 minutes) to return RAM/VRAM to the system.

### Running 100% offline (air-gapped workflow)

1. Download the models once on a connected machine — either via Waxseal's setup or with `cargo xtask fetch-model <model-id>` — and verify their SHA-256 checksums against [BUILDING.md](BUILDING.md#fetching-models-optional-for-local-development--smoke-tests).
2. Copy the model files (`ggml-*.bin` and `Qwen3-*.gguf`) into the Models folder on the offline computer:
   - macOS: `~/Library/Caches/Waxseal/Models/`
   - Windows: `%LOCALAPPDATA%\Waxseal\Cache\Models\`
   - Linux: `~/.cache/waxseal/Models/`
3. Turn off **Check for updates once a day** during setup or in *Settings → About*.

Waxseal detects the pre-placed model files automatically and makes **zero** network connections.

---

## 9. Exporting and file formats

Click **Export** (or press `⌘E` / `Ctrl+E`) on any meeting:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/export-menu-dark.png">
  <img src="images/export-menu-light.png" alt="Waxseal Export menu offering PDF notes, PDF notes and transcript, Word docx, Markdown, Copy notes, and Copy transcript">
</picture>

### Formats Waxseal reads and writes

| Direction | Format | Extension | Notes |
| --- | --- | --- | --- |
| **Read (Import)** | WAV, MP3, M4A/MP4 (AAC, ALAC), FLAC, Ogg Vorbis | `.wav`, `.mp3`, `.m4a`, `.mp4`, `.flac`, `.ogg` | Decoded via `symphonia` to 16 kHz mono |
| **Internal vault** | Encrypted meeting/library records | `.wxs` | `WXS1` + `XChaCha20-Poly1305` |
| **Internal vault** | Encrypted audio stream | `.wxa` | `WXA1` `STREAM` + `XChaCha20-Poly1305` |
| **Write (Export)** | **PDF** (notes only, or notes + transcript) | `.pdf` | Typeset on US Letter with 1 in margins, embedded Newsreader/Inter/IBM Plex Mono font subsets, PDF outline bookmarks, and *"Page N of M"* footers |
| **Write (Export)** | **Word (OOXML)** (notes + transcript) | `.docx` | Standard WordprocessingML with styled headings, callout header note, bulleted lists, checkable task symbols, and timestamped speaker turns |
| **Write (Export)** | **Markdown** (notes + transcript) | `.md` | Clean GitHub-flavored Markdown with task lists (`- [x]` / `- [ ]`) |
| **Write (Clipboard)** | **Rich text + plain text** | HTML + UTF-8 | Inline-styled HTML + plain text fallback so pasting into Word, Google Docs, Mail, Notion, or Obsidian keeps formatting cleanly |

### Export output examples

- **Markdown (`.md`) example:**
  ```markdown
  > PRIVILEGED & CONFIDENTIAL — ATTORNEY WORK PRODUCT

  # Rivera v. Northwind — intake call

  _Wednesday 2 December 2026, 08:30 · 38 min · Zoom · Me, Ms. Rivera_

  ## Summary

  Intake call with Ms. Rivera about Northwind's six-week late delivery under a March 3 fixtures contract...

  ## Action items

  - [x] Send engagement letter — Me (Today)
  - [ ] Send contract, March and April emails, and Denver figures — Ms. Rivera (Friday)

  ---

  ## Transcript

  **[00:02] Me:** Thanks for making the time today. Before we start, I'm recording this call for my notes. It stays on my computer. Is that all right?

  **[00:10] Ms. Rivera:** Yes, that's fine.
  ```
- **PDF (`.pdf`) layout:** Uses Newsreader serif headings and body text, an oxblood uppercase confidentiality banner (when the template sets a header note), muted hairline dividers, tabular monospace timestamps (`[00:02]`), embedded PDF outline bookmarks for every `##` heading, and automatic pagination with *"Page 1 of N"* footers.
- **Word (`.docx`) layout:** Contains `word/document.xml` and `word/styles.xml` mapping `Title`, `Heading 1`/`2`, bold speaker labels, task checkboxes (`☑` / `☐`), and optional header-note callouts in clean OOXML compatible with Microsoft Word, Apple Pages, and LibreOffice Writer. *(Note: DOCX output has been verified against OOXML unit tests and XML schema checks, though not yet opened manually in Microsoft Word.)*

---

## 10. Security, encryption, and backups

### Encryption at rest & passcodes

- Every meeting, transcript, note, template, vocabulary entry, and audio second is encrypted with **XChaCha20-Poly1305** using a random 256-bit library key.
- By default, that key is stored in your OS keychain so your library unlocks seamlessly while you are signed in.
- To add a **passcode**, open **Settings → Privacy & security → Add a passcode** (minimum 8 characters). Waxseal wraps your 256-bit key with **Argon2id** (64 MiB, 3 passes, 1 lane), removes the key from your OS keychain, and locks automatically after your chosen idle period (5 min, 15 min, 1 hour, or only on quit) or immediately when you press `⌘L` / `Ctrl+L`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/locked-dark.png">
  <img src="images/locked-light.png" alt="Waxseal lock screen prompting for the library passcode">
</picture>

> **Warning — forgotten passcodes cannot be recovered:** Waxseal stores zero backdoors, recovery keys, or cloud copies. If you forget your passcode, your encrypted library cannot be decrypted. Store your passcode in a trusted password manager.

### Deleting audio automatically

Enable **Settings → Privacy & security → Delete audio after transcription** if you only want to keep transcripts and written notes. Waxseal deletes the encrypted `.wxa` audio file automatically as soon as transcription completes (you can also delete audio per meeting from the **Details** tab).

### Where your data lives, backing up, and moving computers

| Platform | Library folder (encrypted) | Preferences | Models cache |
| --- | --- | --- | --- |
| **macOS** | `~/Library/Application Support/Waxseal/Library/` | `~/Library/Application Support/Waxseal/preferences.json` | `~/Library/Caches/Waxseal/Models/` |
| **Windows** | `%APPDATA%\Waxseal\Library\` | `%APPDATA%\Waxseal\preferences.json` | `%LOCALAPPDATA%\Waxseal\Cache\Models\` |
| **Linux** | `~/.local/share/waxseal/Library/` | `~/.config/waxseal/preferences.json` | `~/.cache/waxseal/Models/` |

- **Backing up safely:** Back up the **Library** folder with Time Machine, File History, rsync, Borg, or any backup tool — everything inside is already encrypted at rest.
  - **Important for keychain mode:** If you use the default OS keychain (without a passcode), a backup of the `Library/` folder alone **cannot** be opened on a new computer unless your OS keychain item `io.github.nearbycoder.waxseal.vault` is also migrated.
  - **Portable backups / moving to a new computer:** Set a **passcode** in *Settings → Privacy & security* first. With a passcode set, `Library/vault.json` carries the Argon2id-wrapped key, so copying the `Library/` folder to a new macOS, Windows, or Linux computer lets you unlock your entire library immediately with your passcode (and remove the passcode afterward if you prefer keychain mode on the new machine).

---

## 11. Settings reference

Open Settings from the sidebar footer or with `⌘,` (macOS) / `Ctrl+,` (Windows/Linux).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-dark.png">
  <img src="images/settings-light.png" alt="Waxseal Settings screen showing Recording, Microphone selector, and Transcription model controls">
</picture>

| Section | Setting | Default | Description |
| --- | --- | --- | --- |
| **Recording** | **Microphone** | System default | Input device used for your voice (*Me* / *Room*). |
| **Recording** | **Record the other side of calls** | On | Captures system audio as *Them* by default when starting a call recording. |
| **Recording** | **Offer to record when a call starts** | On | Watches for Zoom, Teams, Webex, FaceTime, Slack, Discord, Skype, GoTo, Phone Link, or browser calls with an active microphone and offers to record. Never records automatically. |
| **Recording** | **System-wide shortcut** | Off | Registers `⌥⇧⌘R` (macOS) or `Ctrl+Alt+Shift+R` (Windows/Linux) to start/stop recording from any app (takes effect after restart). |
| **Transcription** | **Speech model** | Hardware-picked | Selects Whisper Base, Small, or Large v3 Turbo (`whisper.cpp`). |
| **Transcription** | **Language** | Detect automatically | Auto-detects across ~99 languages or locks to one of 16 quick-pick languages. |
| **Transcription** | **Custom vocabulary** | Empty | One name, acronym, medication, or case term per line to guide Whisper spelling. Stored encrypted inside `library.wxs`. |
| **Transcription** | **Your name in transcripts** | `Me` | Label printed for your microphone channel in new transcripts and exports. |
| **Notes** | **Notes model** | Hardware-picked | Selects Qwen3 1.7B, Qwen3 4B Instruct, or Qwen3 30B-A3B Instruct (`llama.cpp`). |
| **Notes** | **Default template** | General meeting | Template pre-selected in the *Before you record* dialog and for imports. |
| **Notes** | **Write notes when a recording ends** | On | Automatically summarizes the transcript as soon as recording stops. |
| **Notes** | **Use the GPU** | On | Uses Metal (macOS) or Vulkan (source-built Windows/Linux GPU engines); turn off to force CPU execution. Displays the active speech & notes backends below. |
| **Privacy & security** | **Passcode** (*Add / Change / Remove*) | Keychain | Switches between OS keychain protection and an Argon2id passcode. |
| **Privacy & security** | **Lock when idle** *(passcode mode)* | 15 minutes | Locks automatically after 5 min, 15 min, 1 hour, or only when you quit (never while recording). |
| **Privacy & security** | **Delete audio after transcription** | Off | Deletes encrypted `.wxa` audio automatically once transcription finishes, keeping transcript and notes. |
| **Privacy & security** | **Show in folder** | — | Opens your encrypted `Library/` folder in Finder / Explorer / file manager. |
| **Appearance** | **Theme** | System | Follows your OS appearance, or locks to *Light (Paper)* or *Dark (Lamplight)*. |
| **About** | **Check for updates once a day** | On | Checks the signed `updates/latest.json` file at startup (plus manual **Check now**). |
| **About** | **Links** | — | Opens source repository on GitHub, website, built-in recording-consent guide, privacy policy, and third-party notices. |

---

## 12. Keyboard shortcuts

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| Start or stop recording | `⌘R` | `Ctrl+R` |
| System-wide start / stop *(when enabled in Settings)* | `⌥⇧⌘R` | `Ctrl+Alt+Shift+R` |
| Search meetings, notes, and transcripts | `⌘K` or `⌘F` | `Ctrl+K` or `Ctrl+F` |
| Open Export menu | `⌘E` | `Ctrl+E` |
| Open Settings | `⌘,` | `Ctrl+,` |
| Lock library *(when passcode is set)* | `⌘L` | `Ctrl+L` |
| Toggle sidebar | `⇧⌘B` | `Ctrl+Shift+B` |
| Close dialog / menu / return to Library | `Esc` | `Esc` |
| Activate focused control | `Space` | `Space` |
| Trigger safe default dialog action *(Cancel on destructive confirmations)* | `Return` | `Enter` |
| Move through meeting list | `↑` / `↓` | `↑` / `↓` |
| Quit Waxseal | `⌘Q` | `Ctrl+Q` or tray → *Quit Waxseal* |

---

## 13. Updates and clean uninstall

### How updates work

When **Check for updates once a day** is enabled (or when you click **Check now** in *Settings → About*), Waxseal fetches `https://nearbycoder.github.io/waxseal-site/updates/latest.json` and verifies its Ed25519 signature against the public key compiled into the app. If a newer version is available, Waxseal shows a subtle banner at the top of the library with **Download** (opens the GitHub Release page in your browser) and **Skip this version**. Waxseal never silently downloads or executes installers in the background.

### Uninstalling cleanly

1. **Quit Waxseal** completely (from the menu bar / system tray → *Quit Waxseal*, or `⌘Q`).
2. **Remove the application:**
   - **macOS:** Drag `/Applications/Waxseal.app` to the Trash.
   - **Windows (installer):** Open *Settings → Apps → Installed apps → Waxseal → Uninstall*.
   - **Windows (portable):** Delete the unzipped `Waxseal` folder.
   - **Linux (`.deb`):** Run `sudo apt remove waxseal`.
   - **Linux (AppImage):** Delete `Waxseal-linux-x86_64.AppImage`.
3. **Remove your data, preferences, and downloaded models** *(optional — skip if reinstalling)*:
   - **macOS:**
     ```sh
     rm -rf "$HOME/Library/Application Support/Waxseal" "$HOME/Library/Caches/Waxseal"
     ```
     Then open **Keychain Access**, search for `io.github.nearbycoder.waxseal`, and delete the entry.
   - **Windows (PowerShell):**
     ```powershell
     Remove-Item -Recurse -Force "$env:APPDATA\Waxseal", "$env:LOCALAPPDATA\Waxseal"
     ```
     Then open **Credential Manager → Windows Credentials** and remove any `io.github.nearbycoder.waxseal` entry.
   - **Linux:**
     ```sh
     rm -rf ~/.local/share/waxseal ~/.config/waxseal ~/.cache/waxseal
     ```
     Then remove `io.github.nearbycoder.waxseal` in GNOME Passwords & Keys (`seahorse`) or KWalletManager if present.
