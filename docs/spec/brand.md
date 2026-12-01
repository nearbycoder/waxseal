# Waxseal brand and product facts

## Name and promise

**Waxseal** — a private meeting recorder and note-taker that runs entirely on your computer.

- One line: *Meeting notes, sealed. Waxseal records, transcribes and summarizes your calls on
  your own computer — nothing ever leaves it. Pay once.*
- Center of the story: **privilege-grade privacy.** Built for people whose conversations are
  confidential by law or by ethics: attorneys, therapists and clinicians, consultants,
  journalists, financial advisors.
- The metaphor: a wax seal on a letter. Sealed at the source, opened only by you.

## Voice

Calm, exact, unhurried — a well-edited law review or medical journal, not a startup landing
page. Short declarative sentences. Concrete facts over adjectives. No hype words ("revolutionary",
"supercharge", "AI-powered magic"), no emoji, no exclamation marks. Never claim legal or
regulatory compliance (no "HIPAA compliant", "GDPR certified"); say what the software does
("audio and notes never leave your computer") and let professionals judge.

## Palette

| Token | Light ("Paper") | Dark ("Lamplight") | Use |
| --- | --- | --- | --- |
| paper | `#F6F1E7` | `#14110E` | page background |
| paper-2 | `#EFE7D8` | `#1C1814` | cards, sidebar |
| paper-3 | `#E6DBC8` | `#26211B` | subtle fills |
| ink | `#1D1A16` | `#EFE8DC` | primary text |
| ink-2 | `#4A433B` | `#C2B8A8` | secondary text |
| ink-3 | `#7A7064` | `#8F8576` | captions (large text only on paper-3) |
| rule | `#D8CCB6` | `#352E26` | hairlines |
| wax | `#8B2A22` | `#D0574A` | brand accent, primary buttons, record |
| wax-2 | `#A8362C` | `#E06A5C` | hover |
| wax-tint | `#F2E2DC` | `#2A1A16` | tinted panels |
| gilt | `#9C7A3C` | `#C9A564` | small ornaments, numerals |
| ink-blue | `#24425E` | `#8DB3D6` | links |
| sage | `#4F6B52` | `#8FB592` | success |

Keep body text at ≥ 4.5:1 contrast. Wax on paper is 7.6:1; white on wax is 8.1:1.

## Type

- **Newsreader** (Production Type, SIL OFL 1.1) — display, headings, long-form body. Use optical
  sizes; headings tight (−0.01em), italics for emphasis and pull quotes.
- **Inter** (Rasmus Andersson, SIL OFL 1.1) — UI, labels, small print, buttons.
- **IBM Plex Mono** (IBM, SIL OFL 1.1) — timestamps, license keys, keyboard shortcuts.
- Self-host all fonts (WOFF2). No Google Fonts CDN, no font services: the site practices what
  the product preaches.

## Marks

- `assets/brand/waxseal-mark.svg` — the seal (oxblood wax, impressed waveform). Use on paper.
- `assets/brand/waxseal-icon.svg` — app icon (seal on a paper tile).
- `assets/brand/waxseal-tray.svg` — monochrome template glyph for menu bar / tray.
- Clear space around the seal: ½ its diameter. Never recolor the wax except to the monochrome
  glyph. Never put the seal on a busy photo.

## Editorial devices

Hairline rules, small caps section labels ("§ 1 · PRIVACY"), marginal notes, numbered
footnote-style asides, generous whitespace, a narrow measure (60–72 characters) for prose,
tabular figures for numbers, drop caps sparingly.

## Product facts (for copy)

- Records both sides of any call — Zoom, Google Meet, Microsoft Teams, Webex, Slack huddles,
  phone calls routed through the computer — or a meeting in the room with the built-in mic.
- Captures the microphone ("Me") and system audio ("Them") as separate channels, so the
  transcript knows who said what.
- Transcribes on device with Whisper (whisper.cpp), near-live while you talk, in ~99 languages
  with automatic language detection. Custom vocabulary for names and jargon.
- Writes structured notes with a local language model (llama.cpp): summary, decisions, action
  items with owners, follow-ups — formatted by profession: legal memo, therapy progress note
  (SOAP or DAP), consulting recap, sales call, interview, lecture, or your own templates.
- Long meetings are summarized in sections, then combined, so a three-hour deposition fits.
- Full-text search across every meeting. Export to Markdown, PDF and Word (DOCX), or copy.
- Encrypted at rest (XChaCha20-Poly1305) with the key in the OS keychain, or behind your own
  passcode (Argon2id). Optionally delete audio as soon as it's transcribed.
- A consent reminder before every recording, plus a plain-language guide to one-party and
  all-party consent laws.
- Detects Zoom, Teams, Webex, FaceTime and browser calls and offers to record (optional).
- No account, no calendar connection, no telemetry, no cloud. Works offline after a one-time
  model download (verified with SHA-256 checksums).
- Native on macOS (Apple silicon and Intel; macOS 14.2+ for system audio), Windows 10/11 x64
  and Linux x64 (PipeWire or PulseAudio). GPU-accelerated with Metal, Vulkan or the CPU.
- Not Electron. Built with Rune, a native GPU-rendered Rust UI framework. ~30 MB download plus
  models.
- Price: US$79 at launch (regular US$99), one time. All 1.x updates included. 14-day full trial,
  no card required. After the trial your library stays readable and exportable; recording needs
  a license. 14-day refunds.

## Honest comparison (subscription cloud note-takers, generally)

Use category-level facts only; never name or disparage a competitor.

| | Waxseal | Typical cloud AI note-taker |
| --- | --- | --- |
| Where audio is processed | Your computer | Vendor's servers |
| Account required | No | Yes |
| Bot joins the call | No | Often |
| Works offline | Yes | No |
| Pricing | US$79 once | Monthly or yearly subscription |
| Data retention | You decide; delete anytime | Vendor policy |
| Platforms | macOS, Windows, Linux | Varies |
