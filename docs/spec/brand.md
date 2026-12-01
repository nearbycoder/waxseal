# Waxseal brand and product facts

## Name and promise

**Waxseal** — a free, open-source, private meeting recorder and note-taker that runs entirely on your computer.

- One line: *Meeting notes, sealed. Waxseal records, transcribes and summarizes your calls on your own computer — nothing ever leaves it. Free, open source (MIT), no account.*
- Center of the story: **privilege-grade privacy.** Built for people whose conversations are confidential by law or by ethics: attorneys, therapists and clinicians, consultants, journalists, financial advisors.
- The metaphor: a wax seal on a letter. Sealed at the source, opened only by you.

## Voice

Calm, exact, unhurried — a well-edited law review or medical journal, not a startup landing page. Short declarative sentences. Concrete facts over adjectives. No hype words ("revolutionary", "supercharge", "AI-powered magic"), no emoji, no exclamation marks. Never claim legal or regulatory compliance (no "HIPAA compliant", "GDPR certified"); say what the software does ("audio and notes never leave your computer") and let professionals judge.

## Palette

| Token | Light ("Paper") | Dark ("Lamplight") | Use |
| --- | --- | --- | --- |
| paper | `#F6F1E7` | `#14110E` | page / reading pane background |
| paper-2 | `#EFE7D8` | `#1C1814` | cards, sidebar |
| paper-3 | `#E6DBC8` | `#26211B` | subtle fills, disabled surfaces |
| ink | `#1D1A16` | `#EFE8DC` | primary text |
| ink-2 | `#4A433B` | `#C2B8A8` | secondary text |
| ink-3 | `#6F665A` | `#978C7C` | captions, muted metadata |
| rule | `#D8CCB6` | `#352E26` | hairlines |
| wax | `#8B2A22` | `#B53B30` | brand seal, primary buttons, record |
| wax-2 | `#A6342A` | `#C9493D` | primary button hover |
| wax-ink | `#8B2A22` | `#E57265` | accent text and icons on paper |
| wax-tint | `#F2E2DC` | `#291916` | tinted panels, selected cards |
| on-wax | `#FFF8F2` | `#FFF8F2` | text/icons on wax fills |
| gilt | `#9C7A3C` | `#C9A564` | small ornaments, numerals |
| ink-blue | `#24425E` | `#8DB3D6` | links, "Them" channel |
| sage | `#4F6B52` | `#8FB592` | success, MIT badge |

Keep body text at ≥ 4.5:1 contrast. Wax on light paper is 7.1:1; warm ivory on dark wax is 6.1:1; `wax-ink` on dark paper is 6.2:1.

## Type

- **Newsreader** (Production Type, SIL OFL 1.1) — display, headings, long-form body. Use optical sizes; headings tight (−0.01em), italics for emphasis and pull quotes.
- **Inter** (Rasmus Andersson, SIL OFL 1.1) — UI, labels, small print, buttons.
- **IBM Plex Mono** (IBM, SIL OFL 1.1) — timestamps, checksums, keyboard shortcuts.
- Self-host all fonts (WOFF2). No Google Fonts CDN, no third-party font services: the site practices what the product preaches.

## Marks

- `assets/brand/waxseal-mark.svg` — the seal (oxblood wax, impressed waveform). Use on paper.
- `assets/brand/waxseal-icon.svg` — app icon (seal on a paper tile).
- `assets/brand/waxseal-tray.svg` — monochrome template glyph for menu bar / tray.
- Clear space around the seal: ½ its diameter. Never recolor the wax except to the monochrome glyph. Never put the seal on a busy photo.

## Editorial devices

Hairline rules, small caps section labels ("§ 1 · PRIVACY"), marginal notes, numbered footnote-style asides, generous whitespace, a narrow measure (60–72 characters) for prose, tabular figures for numbers, drop caps sparingly.

## Product facts (for copy)

- **Free and open source (MIT).** No subscription, no account, no trial, no license key, no telemetry. Source code at `https://github.com/nearbycoder/waxseal`.
- Records both sides of any call — Zoom, Google Meet, Microsoft Teams, Webex, Slack huddles, phone calls routed through the computer — or a meeting in the room with a microphone. Never joins a call as a bot.
- Captures the microphone ("Me") and system audio ("Them") as separate channels, so the transcript knows who said what.
- Transcribes on device with Whisper (`whisper.cpp`), near-live while you talk, in ~99 languages with automatic language detection. Custom vocabulary for names and jargon.
- Writes structured notes with a local language model (`llama.cpp` + Qwen3): summary, decisions, action items with owners, follow-ups — formatted across 9 built-in profession templates (general meeting, legal memo, SOAP and DAP progress notes, consulting recap, sales call, interview, client review, lecture) or your own custom templates.
- Long meetings are summarized in sections (map-reduce), so memory stays bounded regardless of length.
- Full-text search across every meeting. Export to Markdown, PDF, and Word (`.docx`), or copy as rich text.
- Encrypted at rest (`XChaCha20-Poly1305`) with the key in the OS keychain or behind your own Argon2id passcode. Optionally delete audio as soon as it is transcribed.
- Mandatory consent reminder before every recording, plus a built-in recording-consent guide.
- Detects Zoom, Teams, Webex, FaceTime, and browser calls and offers to record (optional).
- Native on macOS (universal Apple silicon + Intel; macOS 14.2+ for system audio, Metal GPU), Windows 10/11 x64 (WASAPI loopback), and Linux x86-64 (PipeWire/PulseAudio). Built with Rune in Rust — not Electron.

## Honest comparison (cloud subscription note-takers, generally)

Use category-level facts only; never name or disparage a competitor.

| | Waxseal | Typical cloud AI note-taker |
| --- | --- | --- |
| Where audio is processed | Your computer | Vendor's servers |
| Account required | No | Yes |
| Bot joins the call | No | Often |
| Works offline | Yes | No |
| Price & license | Free, open source (MIT) | Monthly or yearly subscription |
| Data retention | You decide; delete anytime | Vendor policy |
| Platforms | macOS, Windows, Linux | Varies |
