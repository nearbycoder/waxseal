// Home page — Waxseal (Free, open-source private on-device meeting recorder).

import {
  checksumsUrl,
  downloadUrl,
  esc,
  figureCounter,
  fileName,
  formatBytes,
  icon,
  kicker,
  picture,
  releasePage,
  repoUrl,
  seal,
} from '../templates/ui.mjs';

const FEATURES = [
  [
    'Any call, or the room',
    'Zoom, Google Meet, Microsoft Teams, Webex, Slack huddles, phone calls routed through your computer, or an in-person meeting with the microphone. No bot joins the call.',
  ],
  [
    'Who said what',
    'Your microphone (“Me”) and system audio (“Them”) are captured on separate channels, so the transcript keeps both sides clearly apart.',
  ],
  [
    'Transcribed on your machine',
    'Whisper runs locally as you talk, across roughly 99 languages with automatic detection. Add a custom vocabulary for client names, case numbers and specialist terms.',
  ],
  [
    'Notes in your format',
    'A local language model drafts a summary, decisions, action items with owners, and follow-ups using the template your profession already relies on.',
  ],
  [
    'Long meetings fit',
    'Hours-long recordings are summarized in sections and stitched together cleanly, so a three-hour deposition or workshop fits without truncation.',
  ],
  [
    'Search, then export',
    'Instant full-text search across every transcript and note. Export any meeting to Markdown, Word (.docx) or PDF, or copy straight into your own records.',
  ],
];

const SPECIMENS = [
  {
    id: 'legal',
    who: 'Attorneys',
    what: 'Legal memo',
    intro: 'A memo for the file: the facts in order, the issues they raise, and who does what next, with timestamps back to the recording.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Memorandum</p>
        <p class="spec-flag">Privileged and confidential · Attorney work product</p>
        <dl class="spec-meta">
          <div><dt>Re</dt><dd>Rivera v. Northwind — initial intake</dd></div>
          <div><dt>Recorded</dt><dd>2 December · 38 min</dd></div>
        </dl>
      </header>
      <h4>Summary</h4>
      <p>The client describes her termination eleven days after reporting unpaid overtime to her supervisor. She kept her time sheets and two text messages from the supervisor.</p>
      <h4>Facts as stated</h4>
      <ul>
        <li>Employed four years as a shift lead; no prior discipline. <span class="ts">00:06:12</span></li>
        <li>Reported unpaid overtime by email on 22 August. <span class="ts">00:11:40</span></li>
        <li>Terminated 2 September; reason given was “restructuring.” <span class="ts">00:18:05</span></li>
      </ul>
      <h4>Issues</h4>
      <ul>
        <li>Possible retaliation claim; the eleven-day gap is narrow.</li>
        <li>Confirm whether a severance agreement was offered or signed.</li>
      </ul>
      <h4>Action items</h4>
      <ul class="spec-actions">
        <li><span>Request the personnel file</span><span>M. Reyes · by 9 Dec</span></li>
        <li><span>Send time sheets and texts</span><span>Client · by 5 Dec</span></li>
      </ul>`,
  },
  {
    id: 'therapy',
    who: 'Therapists & clinicians',
    what: 'SOAP & DAP notes',
    intro: 'A progress note in SOAP or DAP form, drafted locally from the session for you to review, correct and sign off in your EHR.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Progress note · SOAP</p>
        <dl class="spec-meta">
          <div><dt>Client</dt><dd>J. R.</dd></div>
          <div><dt>Session</dt><dd>7 · 50 min</dd></div>
        </dl>
      </header>
      <dl class="spec-soap">
        <div><dt>S</dt><dd>Reports sleeping six to seven hours, up from four or five. Describes work stress as “manageable this week.” Practiced the breathing exercise on four of seven days.</dd></div>
        <div><dt>O</dt><dd>Alert and engaged; affect brighter than last session. Speech normal in rate and volume.</dd></div>
        <div><dt>A</dt><dd>Progress toward the sleep goal. Anxiety persists around performance reviews; avoidance has decreased.</dd></div>
        <div><dt>P</dt><dd>Continue the sleep log. Introduce the cognitive restructuring worksheet. Next session in one week.</dd></div>
      </dl>
      <p class="spec-aside">Also includes a dedicated DAP template: Data, Assessment, Plan.</p>`,
  },
  {
    id: 'consulting',
    who: 'Consultants',
    what: 'Consulting recap',
    intro: 'A recap you can send the same afternoon: findings, recommendations, risks, decisions, and who owns each follow-up.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Consulting recap</p>
        <dl class="spec-meta">
          <div><dt>Meeting</dt><dd>Operating model review, week 3</dd></div>
          <div><dt>Recorded</dt><dd>38 min</dd></div>
        </dl>
      </header>
      <h4>Summary</h4>
      <p>The client agreed to pilot the consolidated intake process in two regions before any wider rollout.</p>
      <h4>Decisions</h4>
      <ul>
        <li>Pilot in the North and Coastal regions from 1 January.</li>
        <li>Weekly reporting moves to Thursdays.</li>
      </ul>
      <h4>Action items</h4>
      <ul class="spec-actions">
        <li><span>Draft pilot success criteria</span><span>Me · Friday</span></li>
        <li><span>Share current intake volumes</span><span>D. Lindqvist · Wednesday</span></li>
      </ul>
      <h4>Risks &amp; constraints</h4>
      <ul><li>Confirm who owns the budget for phase two before vendor selection.</li></ul>`,
  },
  {
    id: 'advisor',
    who: 'Financial advisors',
    what: 'Client review',
    intro: 'Client objectives, life changes, recommendations, explicit client instructions and fee disclosures captured cleanly for compliance.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Client review</p>
        <dl class="spec-meta">
          <div><dt>Client</dt><dd>H. &amp; S. Patel — annual portfolio review</dd></div>
          <div><dt>Recorded</dt><dd>46 min</dd></div>
        </dl>
      </header>
      <h4>Situation &amp; changes</h4>
      <p>Planning to retire in four years rather than six; liquid cash reserve increased following property sale.</p>
      <h4>Recommendations</h4>
      <ul>
        <li>Rebalance equity exposure from 75% toward 60/40 over two quarters.</li>
        <li>Fund a two-year short-term Treasury ladder for initial retirement withdrawals.</li>
      </ul>
      <h4>Client instructions</h4>
      <ul class="spec-actions">
        <li><span>Proceed with Q1 rebalance tranche</span><span>Confirmed · 00:31:18</span></li>
        <li><span>Send updated IPS and fee schedule</span><span>Me · by Friday</span></li>
      </ul>`,
  },
  {
    id: 'sales',
    who: 'Sales',
    what: 'Call summary',
    intro: 'Prospect context, pain points, budget and timeline, objections and next steps — ready for your own records or CRM.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Call summary · Renewal</p>
        <dl class="spec-meta">
          <div><dt>Account</dt><dd>Regional distributor</dd></div>
          <div><dt>Recorded</dt><dd>27 min</dd></div>
        </dl>
      </header>
      <h4>Situation</h4>
      <p>Using three of five modules. The reporting module has not been set up yet.</p>
      <h4>Objections</h4>
      <ul>
        <li>Concern over an eight percent price increase at renewal.</li>
        <li>Onboarding six new staff members in January.</li>
      </ul>
      <h4>Agreed</h4>
      <ul><li>Two live training sessions included with the renewal.</li></ul>
      <h4>Next steps</h4>
      <ul class="spec-actions">
        <li><span>Send revised multi-year quote</span><span>Me · Thursday</span></li>
        <li><span>Confirm attendee list</span><span>Them · next week</span></li>
      </ul>`,
  },
  {
    id: 'interview',
    who: 'Journalists',
    what: 'Interview notes',
    intro: 'Direct quotes with exact timestamps, claims to verify and follow-ups, without a source’s words ever leaving your laptop.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Interview notes</p>
        <dl class="spec-meta">
          <div><dt>Source</dt><dd>City planning official, on background</dd></div>
          <div><dt>Recorded</dt><dd>44 min</dd></div>
        </dl>
      </header>
      <h4>Key quotes</h4>
      <ul class="spec-quotes">
        <li><span class="ts">00:12:31</span> “The traffic study was finished in March, but nobody asked to see it.”</li>
        <li><span class="ts">00:27:04</span> “We were told to wait until after the budget vote.”</li>
      </ul>
      <h4>Claims to verify</h4>
      <ul>
        <li>Completion date of the study; request the primary document.</li>
        <li>Timing of the budget vote relative to the study.</li>
      </ul>
      <h4>Follow-ups</h4>
      <ul><li>File a public records request with the transport office.</li></ul>`,
  },
  {
    id: 'lecture',
    who: 'Educators & students',
    what: 'Lecture notes',
    intro: 'Key concepts, definitions, worked examples and review questions from a seminar, lecture or supervision.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Lecture notes</p>
        <dl class="spec-meta">
          <div><dt>Course</dt><dd>Contracts II, week 5: consideration</dd></div>
          <div><dt>Recorded</dt><dd>74 min</dd></div>
        </dl>
      </header>
      <h4>Key concepts</h4>
      <ul>
        <li>Consideration is a bargained-for exchange; a promise of a gift is generally unenforceable.</li>
        <li>Past consideration does not support a new promise.</li>
      </ul>
      <h4>Definitions</h4>
      <dl class="spec-terms"><div><dt>Promissory estoppel</dt><dd>Reasonable, detrimental reliance can make a promise enforceable even without consideration.</dd></div></dl>
      <h4>To review</h4>
      <ul><li>How do courts treat a promise to pay for services already rendered?</li></ul>`,
  },
];

const COMPARISON = [
  ['Where audio is processed', 'Your computer', 'Vendor’s servers'],
  ['Price &amp; license', 'Free, open source (MIT)', 'Monthly or yearly subscription'],
  ['Source code', 'Public on GitHub', 'Closed'],
  ['Account required', 'No', 'Yes'],
  ['Bot joins the call', 'No', 'Often'],
  ['Works offline', 'Yes', 'No'],
  ['Data retention', 'You decide; delete anytime', 'Vendor policy'],
  ['Platforms', 'macOS, Windows, Linux', 'Varies'],
];

function faq(ctx) {
  const { url } = ctx;
  return [
    [
      'Is Waxseal really free and open source?',
      `<p>Yes. Waxseal is released under the <a href="${repoUrl(ctx, 'blob/main/LICENSE')}">MIT License</a> with every feature unlocked — no account, no trial timer, no watermark and no paywall. You can inspect the code, compile it yourself or modify it freely.</p>`,
    ],
    [
      'Does anything leave my computer?',
      `<p>No audio, transcript or note ever does. The app makes two kinds of network request: a one-time download of its speech and language models from Hugging Face, each verified against a hard-coded SHA-256 checksum, and an optional update check for a small signed JSON file on this site (which you can switch off in Settings). There is no account, no telemetry and no cloud service.</p>`,
    ],
    [
      'Does a bot join my meetings?',
      `<p>No. Waxseal captures your microphone and system audio locally on your computer, so nothing appears in the call’s participant list. Because no bot announces itself, telling the other participants you are recording is up to you.</p>`,
    ],
    [
      'Do I need to tell people I’m recording?',
      `<p>Often yes, and it is good practice everywhere. Some jurisdictions require one party’s consent; others require everyone’s. Waxseal shows a consent reminder before each recording, and our <a href="${url('/consent/')}">recording-consent guide</a> summarizes the common rules in plain language (not legal advice).</p>`,
    ],
    [
      'Is Waxseal HIPAA- or GDPR-compliant?',
      `<p>Compliance depends on an organization’s overall policies and safeguards, so we never claim certification for software alone. What we state plainly — and what you can verify in the source code — is that audio, transcripts and notes are processed and stored strictly on your computer, encrypted at rest with XChaCha20-Poly1305, with no account and zero telemetry. Your compliance officer or counsel can evaluate how that fits your obligations.</p>`,
    ],
    [
      'What hardware does it need?',
      `<p>macOS 14.2 or later (Apple silicon or Intel), Windows 10 or 11 (x64), or 64-bit Linux with PipeWire or PulseAudio. PC processors need AVX2 (standard since roughly 2015). On macOS, Waxseal accelerates speech and note generation with Metal; official Windows and Linux builds currently run on the CPU (you can compile with Vulkan GPU support from source — see <a href="${repoUrl(ctx, 'blob/main/docs/BUILDING.md')}">BUILDING.md</a>). 8&nbsp;GB of RAM fits the fast models; 16&nbsp;GB or more lets you run the larger, higher-accuracy models.</p>`,
    ],
    [
      'Which languages does it transcribe?',
      `<p>Roughly 99 languages via Whisper, with automatic language detection. You can also add a custom vocabulary in Settings to improve spelling for proper names, client matters and technical terms.</p>`,
    ],
    [
      'How long can a meeting be?',
      `<p>Long recordings are summarized in sections and combined into a single structured note, so a three-hour deposition or seminar fits cleanly.</p>`,
    ],
    [
      'Is it built with Electron?',
      `<p>No. Waxseal is a native Rust application built with Rune, a GPU-rendered UI toolkit. Installers are roughly 14–55&nbsp;MB, plus the speech and note models downloaded once during setup.</p>`,
    ],
    [
      'Why does macOS or Windows warn me on first launch?',
      `<p>Official open-source builds are currently unsigned, so macOS Gatekeeper and Windows SmartScreen display a first-run warning. This is expected and does not mean the download is corrupted — you can verify every binary against <a href="${checksumsUrl(ctx)}">SHA256SUMS</a>, or follow the step-by-step instructions in the <a href="#unsigned">download section below</a>.</p>`,
    ],
  ];
}

function hero(ctx, fig) {
  const { release } = ctx;
  const n = fig();
  return `<section class="hero" aria-labelledby="hero-title">
  <div class="wrap">
    <div class="hero-head">
      <div class="masthead">
        <p class="masthead-item">Free · Open source <span class="masthead-lic">(MIT)</span></p>
        <p class="masthead-item masthead-mid">Version <span class="tnum">${esc(release.version)}</span>${release.prerelease ? ' · Pre-release' : ''}</p>
        <p class="masthead-item masthead-end">macOS · Windows · Linux · No account</p>
      </div>
      <h1 id="hero-title" class="hero-title">Meeting notes,<br> <em>sealed.</em><span class="hero-seal">${seal(ctx, { size: 160, cls: 'seal seal-press' })}</span></h1>
      <p class="deck"><strong class="deck-lead">Free. Open source. No account.</strong> Waxseal records, transcribes and summarizes your calls on your own computer — nothing ever leaves it.<sup class="fn-ref"><a href="#note-network" id="ref-network" aria-label="Note 1">1</a></sup></p>
      <div class="cta-row">
        <a class="btn btn-wax btn-lg" href="#download">${icon('down', { size: 18 })}<span class="os-default">Download Waxseal</span><span class="os-label" data-os-label="macos">Download for macOS</span><span class="os-label" data-os-label="windows">Download for Windows</span><span class="os-label" data-os-label="linux">Download for Linux</span></a>
        <a class="btn btn-line btn-lg" href="${repoUrl(ctx)}">${icon('github', { size: 18 })}<span>View source on GitHub</span></a>
      </div>
      <p class="fineprint">MIT License · Zero telemetry · Runs 100% offline after setup</p>
      <div class="margin-note hero-note" role="note" id="note-network">
        <p><span class="note-num">1</span>Two kinds of request, and only two: a one-time download of the speech and language models from Hugging Face, checked against SHA-256 checksums, and an optional update check you can switch off. Audio, transcripts and notes never leave your device.</p>
      </div>
    </div>

    <ul class="spec-strip" aria-label="At a glance">
      <li><span class="spec-k">Processing</span><strong>100% on-device</strong><span>Whisper + Qwen3 local engines</span></li>
      <li><span class="spec-k">Vault</span><strong>XChaCha20-Poly1305</strong><span>Keychain or Argon2id passcode</span></li>
      <li><span class="spec-k">Templates</span><strong>9 built-in formats</strong><span>Law, therapy, consulting &amp; more</span></li>
      <li><span class="spec-k">License</span><strong>Free · MIT</strong><span>Inspect or build every line</span></li>
    </ul>

    <figure class="plate plate-hero">
      <div class="plate-frame">
        <div class="plate-media">
          ${picture(ctx, 'library-light.png', {
            alt: 'Waxseal desktop window showing the meeting library sidebar beside structured legal intake notes with summary, matter details, facts as stated, and action items.',
            sizes: '(min-width: 1320px) 1216px, calc(100vw - 2 * clamp(16px, 4vw, 48px) - 24px)',
            eager: true,
            dark: 'library-dark.png',
            cls: 'plate-picture',
          })}
        </div>
      </div>
      <figcaption><span class="fig-num">Fig. ${n}</span> A client intake call in Waxseal: both sides captured, transcribed and structured on the computer it took place on.</figcaption>
    </figure>
  </div>
</section>`;
}

function features(ctx, fig) {
  const plate = (name, dark, alt, caption, { sizes = '(min-width: 1320px) 600px, (min-width: 800px) 46vw, 100vw', cls = '' } = {}) => {
    const n = fig();
    return `<figure class="plate reveal ${cls}">
      <div class="plate-frame"><div class="plate-media">${picture(ctx, name, { alt, sizes, dark, cls: 'plate-picture' })}</div></div>
      <figcaption><span class="fig-num">Fig. ${n}</span> ${caption}</figcaption>
    </figure>`;
  };
  return `<section class="section" id="features" aria-labelledby="features-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(1, 'What it does')}
      <h2 id="features-title">Waxseal hears both sides, writes the notes, and <em>keeps them to itself.</em></h2>
      <p class="lede">No bot joins your call and nothing is uploaded. Waxseal captures your audio locally, transcribes as you talk, and drafts structured notes in the format your work already takes.</p>
    </header>
    <ol class="entries reveal">
      ${FEATURES.map(
        ([title, text], i) => `<li class="entry">
        <p class="entry-num" aria-hidden="true">1.${i + 1}</p>
        <h3>${title}</h3>
        <p>${text}</p>
      </li>`,
      ).join('\n      ')}
    </ol>
    <div class="plates-2up">
      ${plate(
        'recording-light.png',
        'recording-dark.png',
        'Waxseal recording view showing the elapsed timer, Mark moment and Stop buttons, and separate live level meters for Me (microphone) and Them (system audio).',
        'Recording. Your microphone and the other side of the call, captured on separate channels.',
      )}
      ${plate(
        'transcript-light.png',
        'transcript-dark.png',
        'Waxseal transcript view showing timestamped lines separated by speaker label, with audio playback controls.',
        'The transcript, written locally as you talk, with timestamps and speaker separation.',
      )}
    </div>
    <div class="plate-row">
      ${plate(
        'consulting-light.png',
        'consulting-dark.png',
        'Structured consulting recap in Waxseal with summary, context, findings, recommendations, risks and action items.',
        'Structured notes: summary, decisions, action items with owners, and follow-ups.',
        { sizes: '(min-width: 1320px) 800px, (min-width: 900px) 64vw, 100vw', cls: 'plate-wide' },
      )}
      <div class="plate-aside">
        <h3>Find any word in seconds</h3>
        <p>Full-text search spans every title, summary, note and spoken transcript line inside your encrypted local library — completely offline.</p>
        ${plate(
          'search-light.png',
          'search-dark.png',
          'Waxseal full-text search showing highlighted matching excerpts across multiple meetings.',
          'Instant offline search across every meeting.',
          { sizes: '(min-width: 1320px) 380px, (min-width: 900px) 30vw, 100vw', cls: 'plate-small' },
        )}
      </div>
    </div>
    <div class="plate-row plate-row-flip">
      <div class="plate-aside reveal">
        <h3>Your notes, in your own records</h3>
        <p>Export any meeting to Markdown, Word (.docx) or PDF — notes alone or alongside the full timestamped transcript — or copy directly into your case-management system, EHR or CRM. Nothing is ever locked inside Waxseal.</p>
        <p class="aside-link"><a href="${repoUrl(ctx, 'blob/main/docs/USER-GUIDE.md#9-exporting-and-file-formats')}">See export formats in the User Guide &rarr;</a></p>
      </div>
      ${plate(
        'export-menu-light.png',
        'export-menu-dark.png',
        'Waxseal export menu offering Markdown, Word (.docx), PDF and clipboard copy options.',
        'Export to Markdown, Word, PDF or clipboard in one click.',
        { sizes: '(min-width: 1320px) 800px, (min-width: 900px) 64vw, 100vw', cls: 'plate-wide' },
      )}
    </div>
  </div>
</section>`;
}

function pullQuote() {
  return `<aside class="pull" aria-label="Pull quote">
  <div class="wrap">
    <p class="pull-text reveal"><span class="pull-mark" aria-hidden="true">“</span>What is said in confidence should be written down in confidence.</p>
  </div>
</aside>`;
}

function privacy(ctx, fig) {
  const { url } = ctx;
  const n = fig();
  return `<section class="section section-privacy" id="privacy" aria-labelledby="privacy-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(2, 'Privacy')}
      <h2 id="privacy-title">Sealed at the source. <em>Opened only by you.</em></h2>
    </header>
    <div class="privacy-lead">
      <p class="dropcap">A privileged conversation should not become a file on someone else’s server. Waxseal does all of its work — capture, transcription, summarizing, search — on the computer in front of you, and stores the results encrypted on that computer’s disk.</p>
    </div>

    <figure class="pipeline reveal">
      <div class="pipe-machine">
        <p class="pipe-label">Your computer</p>
        <ol class="pipe-steps">
          <li><span class="pipe-num" aria-hidden="true">i</span><strong>Capture</strong><span>Microphone and system audio, as two channels</span></li>
          <li><span class="pipe-num" aria-hidden="true">ii</span><strong>Transcribe</strong><span>Whisper, on the device, as you talk</span></li>
          <li><span class="pipe-num" aria-hidden="true">iii</span><strong>Summarize</strong><span>A local language model writes the notes</span></li>
          <li><span class="pipe-num" aria-hidden="true">iv</span><strong>Keep</strong><span>An encrypted vault on your own disk</span></li>
        </ol>
      </div>
      <ul class="pipe-edges">
        <li><span class="edge-tag">Fetched once</span><span>The speech and language models, from Hugging Face, each verified against a hard-coded SHA-256 checksum.</span></li>
        <li><span class="edge-tag">Fetched, optional</span><span>A small Ed25519-signed update manifest from this site. Switch it off anytime in Settings.</span></li>
        <li class="edge-never"><span class="edge-tag">Never sent</span><span>Audio, transcripts, notes, crash dumps, or anything about how you use the app.</span></li>
      </ul>
      <figcaption><span class="fig-num">Fig. ${n}</span> Everything happens inside the seal.</figcaption>
    </figure>

    <div class="privacy-grid">
      <div class="privacy-stays">
        <h3>What stays on your computer</h3>
        <ul class="ledger">
          <li>Recordings<span>unless you enable auto-delete after transcription</span></li>
          <li>Transcripts &amp; speaker labels</li>
          <li>Notes &amp; summaries</li>
          <li>The full-text search index</li>
          <li>Templates &amp; custom vocabulary</li>
        </ul>
        <p class="ledger-total">In short, everything.</p>
      </div>
      <div class="privacy-schedule">
        <div class="table-scroll">
          <table class="schedule">
            <caption><span class="schedule-label">Schedule A</span> Every network request the app makes</caption>
            <thead>
              <tr><th scope="col">Request</th><th scope="col">Host</th><th scope="col">When</th></tr>
            </thead>
            <tbody>
              <tr><th scope="row">Model download<span>Public GGUF model weights, SHA-256 verified before use</span></th><td>huggingface.co</td><td>Once, at setup</td></tr>
              <tr><th scope="row">Update check<span>Signed JSON manifest naming the latest release</span></th><td>nearbycoder.github.io</td><td>Optional (switch off anytime)</td></tr>
              <tr class="schedule-none"><th scope="row">Anything else</th><td>—</td><td>Never</td></tr>
            </tbody>
          </table>
        </div>
        <div class="margin-note" role="note">
          <p>Don’t take a privacy schedule on faith — Waxseal is MIT open source. Every network endpoint is inspectable in <a href="${repoUrl(ctx, 'blob/main/PRIVACY.md')}">PRIVACY.md</a> and the Rust source tree.</p>
        </div>
      </div>
    </div>

    <div class="privacy-cols">
      <div>
        <h3>Encrypted at rest</h3>
        <p>Your library is encrypted with XChaCha20-Poly1305. The key lives in your operating system’s keychain or, if you set a passcode, locked with Argon2id. Audio can be deleted automatically right after transcription.</p>
      </div>
      <div>
        <h3>No account. No telemetry.</h3>
        <p>Nothing to sign up for and no usage data collected: no calendar connection, no contacts sync, no cloud backend. Once models are downloaded (or pre-placed locally), Waxseal works 100% offline.</p>
      </div>
      <div>
        <h3>Consent, built in</h3>
        <p>Before every recording, Waxseal reminds you to inform the other side. Recording laws vary: some places need one party’s consent, others everyone’s. <a href="${url('/consent/')}">Read the recording-consent guide</a>.</p>
      </div>
    </div>
    <p class="privacy-foot">Optional: Waxseal can notice locally when a Zoom, Teams, Webex, FaceTime or browser call starts and offer to record it. It asks; you decide.</p>
  </div>
</section>`;
}

function professions(ctx, fig) {
  const n = fig();
  return `<section class="section" id="professions" aria-labelledby="professions-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(3, 'For your profession')}
      <h2 id="professions-title">Notes in the form your work <em>already takes.</em></h2>
      <p class="lede">Choose from nine built-in templates — General, Legal memo, SOAP, DAP, Consulting recap, Sales call, Journalist interview, Financial advisor review and Lecture — or write your own.</p>
    </header>
    <div class="specimens reveal" data-tabs>
      <div class="tablist" role="tablist" aria-label="Note templates" aria-orientation="vertical">
        ${SPECIMENS.map(
          (s, i) => `<button class="tab" type="button" role="tab" id="tab-${s.id}" aria-controls="panel-${s.id}" aria-selected="${i === 0}"${i ? ' tabindex="-1"' : ''}><span class="tab-who">${esc(s.who)}</span><span class="tab-what">${esc(s.what)}</span></button>`,
        ).join('\n        ')}
      </div>
      <div class="panels">
        ${SPECIMENS.map(
          (s, i) => `<div class="panel${i === 0 ? ' is-active' : ''}" role="tabpanel" id="panel-${s.id}" aria-labelledby="tab-${s.id}" tabindex="0">
          <h3 class="panel-title">${esc(s.what)} <span>for ${esc(s.who.toLowerCase())}</span></h3>
          <p class="panel-intro">${s.intro}</p>
          <article class="specimen" aria-label="Illustrative ${s.what.toLowerCase()}">
            ${s.doc}
            <p class="spec-foot">Illustrative specimen · written from a fictional conversation</p>
          </article>
        </div>`,
        ).join('\n        ')}
      </div>
    </div>
    <div class="templates-row">
      <div class="templates-aside reveal">
        <h3>Or write your own</h3>
        <p>Edit any built-in template or create new ones for the meetings you hold most often: client intakes, board reviews, clinical supervision, or depositions. Templates are stored locally in your encrypted library.</p>
        <p class="aside-link"><a href="${repoUrl(ctx, 'blob/main/docs/USER-GUIDE.md#7-profession-templates')}">See all 9 templates in the User Guide &rarr;</a></p>
      </div>
      <figure class="plate plate-templates reveal">
        <div class="plate-frame"><div class="plate-media">${picture(ctx, 'templates-light.png', {
          alt: 'The template editor in Waxseal, listing all nine built-in profession templates beside a customizable prompt editor.',
          sizes: '(min-width: 1320px) 900px, (min-width: 900px) 72vw, 100vw',
          dark: 'templates-dark.png',
          cls: 'plate-picture',
        })}</div></div>
        <figcaption><span class="fig-num">Fig. ${n}</span> Templates: nine built-in profession formats, plus your own.</figcaption>
      </figure>
    </div>
  </div>
</section>`;
}

function comparison() {
  return `<section class="section" id="compare" aria-labelledby="compare-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(4, 'Compared')}
      <h2 id="compare-title">Against the <em>usual arrangement.</em></h2>
      <p class="lede">Most AI note-takers are closed subscription services that upload your audio to someone else’s cloud. Waxseal is free, open-source software that runs on a computer you control.</p>
    </header>
    <div class="compare-wrap table-scroll reveal">
      <table class="compare">
        <caption class="vh">Waxseal compared with a typical cloud AI note-taker</caption>
        <thead>
          <tr><td></td><th scope="col" class="col-ws">Waxseal</th><th scope="col">Typical cloud AI note-taker<sup class="fn-ref"><a href="#note-compare" id="ref-compare" aria-label="Note on the comparison">2</a></sup></th></tr>
        </thead>
        <tbody>
          ${COMPARISON.map(([k, a, b]) => `<tr><th scope="row">${k}</th><td class="col-ws">${a}</td><td>${b}</td></tr>`).join('\n          ')}
        </tbody>
      </table>
    </div>
    <p class="table-note" id="note-compare"><span class="note-num">2</span>Subscription cloud AI note-takers as a category. Individual services differ; read their terms.</p>
  </div>
</section>`;
}

function openSource(ctx) {
  const { product } = ctx;
  return `<section class="section section-opensource" id="open-source" aria-labelledby="opensource-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(5, 'Open source')}
      <h2 id="opensource-title">Free forever. <em>Inspect every line.</em></h2>
      <p class="lede">Privacy software shouldn’t ask you to trust a closed binary. Waxseal is published under the MIT License so anyone can verify how it works, audit every network call, and build it from source.</p>
    </header>
    <div class="pricing-grid">
      <div class="certificate reveal">
        <div class="cert-inner">
          <p class="cert-kicker">${esc(product.license)} License · Waxseal ${product.majorVersion}</p>
          <p class="cert-price">
            <span class="cert-amount">Free.</span>
            <span class="cert-sub">Open source · No account · Forever</span>
          </p>
          <p class="cert-terms">No subscription, no trial clock, no license key.</p>
          <ul class="cert-list">
            <li>Every feature unlocked on macOS, Windows &amp; Linux</li>
            <li>Complete Rust source code public on GitHub</li>
            <li>SHA-256 verified releases and model weights</li>
            <li>Ed25519-signed update manifest you can verify or disable</li>
            <li>Built on whisper.cpp, llama.cpp, SQLite &amp; Rune</li>
          </ul>
          <a class="btn btn-wax btn-lg btn-block" href="#download">${icon('down', { size: 18 })}<span>Download Waxseal</span></a>
          <p class="cert-fine"><a href="${repoUrl(ctx, 'blob/main/LICENSE')}">Read the MIT License</a> · <a href="${repoUrl(ctx)}">Browse source on GitHub</a></p>
          <div class="cert-seal">${seal(ctx, { size: 96 })}</div>
        </div>
      </div>
      <div class="pricing-side">
        <div class="pricing-block">
          <h3>Inspect every line</h3>
          <p>Read the audio capture pipeline, the XChaCha20-Poly1305 encrypted vault, and the exact model URLs in the public repository.</p>
          <p class="block-links"><a href="${repoUrl(ctx)}">GitHub repository</a> · <a href="${repoUrl(ctx, 'blob/main/ARCHITECTURE.md')}">Architecture</a> · <a href="${repoUrl(ctx, 'blob/main/PRIVACY.md')}">PRIVACY.md</a></p>
        </div>
        <div class="pricing-block">
          <h3>Build it yourself</h3>
          <p>Prefer compiling your own binary? Waxseal builds from a fresh clone with standard Rust and CMake toolchains on macOS, Windows and Linux.</p>
          <pre class="mini-code"><code>git clone ${esc(repoUrl(ctx))}.git
cd waxseal
cargo build --release -p waxseal</code></pre>
          <p><a href="${repoUrl(ctx, 'blob/main/docs/BUILDING.md')}">Complete build guide for macOS, Windows &amp; Linux &rarr;</a></p>
        </div>
        <div class="pricing-block">
          <h3>Documentation &amp; contributions</h3>
          <p>Full setup instructions, troubleshooting guides and contribution guidelines live right alongside the code.</p>
          <p class="block-links"><a href="${repoUrl(ctx, 'blob/main/docs/USER-GUIDE.md')}">User guide</a> · <a href="${repoUrl(ctx, 'blob/main/docs/TROUBLESHOOTING.md')}">Troubleshooting</a> · <a href="${repoUrl(ctx, 'blob/main/CONTRIBUTING.md')}">Contributing</a></p>
        </div>
      </div>
    </div>
  </div>
</section>`;
}

function faqSection(ctx) {
  return `<section class="section" id="faq" aria-labelledby="faq-title">
  <div class="wrap">
    <div class="faq-layout">
      <header class="section-head reveal">
        ${kicker(6, 'Questions')}
        <h2 id="faq-title">Questions, <em>answered plainly.</em></h2>
      </header>
      <div class="faq">
        ${faq(ctx)
          .map(
            ([q, a]) => `<details class="faq-item">
          <summary><span class="faq-q">${q}</span><span class="faq-mark" aria-hidden="true"></span></summary>
          <div class="faq-a">${a}</div>
        </details>`,
          )
          .join('\n        ')}
      </div>
    </div>
  </div>
</section>`;
}

function download(ctx) {
  const { release, url } = ctx;
  const platforms = release.platforms;
  const reqs = {
    macos: ['macOS 14.2 Sonoma or later', 'Apple silicon (M1+) or Intel', 'GPU acceleration via Metal'],
    windows: ['Windows 10 or 11 (64-bit x64)', 'CPU with AVX2 (most PCs since 2015)', 'CPU engine (build with Vulkan for GPU)'],
    linux: ['64-bit x86-64 with AVX2', 'PipeWire or PulseAudio', 'CPU engine (build with Vulkan for GPU)'],
  };
  const panel = (p) => {
    const primary = p.files.find((f) => f.primary) ?? p.files[0];
    const rest = p.files.filter((f) => f !== primary);
    const size = formatBytes(primary.size);
    return `<div class="dl-os" data-os-panel="${p.id}">
        <p class="dl-detected">For your ${p.id === 'macos' ? 'Mac' : p.id === 'windows' ? 'Windows PC' : 'Linux computer'}</p>
        <div class="dl-cta-row">
          <a class="btn btn-wax btn-lg" href="${downloadUrl(ctx, primary)}">${icon('down', { size: 18 })}<span>Download for ${p.name}</span></a>
          <a class="btn btn-line btn-lg" href="${repoUrl(ctx)}">${icon('github', { size: 18 })}<span>View source</span></a>
        </div>
        <p class="dl-meta">Waxseal <span class="tnum">${esc(release.version)}</span> · ${esc(primary.label)} (${esc(primary.ext)})${size ? ` · ${size}` : ''} · ${esc(primary.detail)}</p>
        ${rest.map((f) => `<p class="dl-alt">Or download the <a href="${downloadUrl(ctx, f)}">${esc(f.label)} (${esc(f.ext)})</a>${f.size ? ` (${formatBytes(f.size)})` : ''} — ${esc(f.detail)}.</p>`).join('')}
        <p class="dl-others">Other platforms: ${platforms
          .filter((o) => o.id !== p.id)
          .map((o) => `<a href="#dl-${o.id}">${esc(o.name)}</a>`)
          .join(' · ')} · <a href="#all-downloads">all downloads</a> · <a href="${checksumsUrl(ctx)}">SHA256SUMS</a></p>
      </div>`;
  };
  const groups = platforms
    .map(
      (p) => `<tbody id="dl-${p.id}">
          ${p.files
            .map(
              (f, i) => `<tr>
            ${i === 0 ? `<th scope="rowgroup" rowspan="${p.files.length}">${esc(p.name)}</th>` : ''}
            <td>${esc(f.label)}<span class="dl-detail">${esc(f.detail)}${f.size ? ` · ${formatBytes(f.size)}` : ''}</span></td>
            <td><a class="dl-file" href="${downloadUrl(ctx, f)}">${esc(fileName(ctx, f))}</a></td>
          </tr>`,
            )
            .join('\n          ')}
        </tbody>`,
    )
    .join('\n        ');
  const linuxFiles = platforms.find((p) => p.id === 'linux').files;
  const appImage = fileName(ctx, linuxFiles.find((f) => f.id === 'appimage'));
  const deb = fileName(ctx, linuxFiles.find((f) => f.id === 'deb'));

  return `<section class="section section-download" id="download" aria-labelledby="download-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(7, 'Download')}
      <h2 id="download-title">Download <em>Waxseal.</em></h2>
      <p class="lede">Version <span class="tnum">${esc(release.version)}</span> — free and open source under the MIT License. Every feature included, no account required.</p>
    </header>
    <div class="dl-primary">
      ${platforms.map(panel).join('\n      ')}
      <div class="dl-os" data-os-panel="other">
        <p class="dl-detected">Desktop application</p>
        <p class="dl-other">Waxseal runs natively on macOS, Windows and Linux. Choose your platform below, or <a href="${repoUrl(ctx)}">browse the source on GitHub</a>.</p>
      </div>
    </div>
    <div class="dl-table-wrap" id="all-downloads">
      <table class="dl-table">
        <caption>All downloads · Version <span class="tnum">${esc(release.version)}</span></caption>
        <thead><tr><th scope="col">Platform</th><th scope="col">Package</th><th scope="col">File</th></tr></thead>
        ${groups}
      </table>
    </div>
    <p class="dl-links">
      <a href="${checksumsUrl(ctx)}">SHA256SUMS checksums</a><span aria-hidden="true"> · </span>
      <a href="${releasePage(ctx)}">Release notes on GitHub</a><span aria-hidden="true"> · </span>
      <a href="${url('/changelog/')}">Changelog</a><span aria-hidden="true"> · </span>
      <a href="${repoUrl(ctx, 'blob/main/docs/BUILDING.md')}">Build from source</a>
    </p>

    <div class="reqs">
      <h3 class="reqs-title">System requirements</h3>
      <dl class="reqs-grid">
        ${platforms.map((p) => `<div><dt>${p.name}</dt>${reqs[p.id].map((r) => `<dd>${r}</dd>`).join('')}</div>`).join('\n        ')}
      </dl>
      <p class="reqs-note">8&nbsp;GB RAM minimum (16&nbsp;GB+ recommended for larger models). App download is ~14–55&nbsp;MB, plus a one-time on-device model download (~1.2–4.2&nbsp;GB) on first run.</p>
    </div>

    <div class="notice" id="unsigned">
      <p class="notice-label">First launch</p>
      <h3>Unsigned open-source builds</h3>
      <p>Official GitHub Release builds are currently unsigned, so macOS Gatekeeper and Windows SmartScreen warn you the first time you open them. Verify your download against <a href="${checksumsUrl(ctx)}">SHA256SUMS</a>, then follow these steps:</p>
      <div class="notice-grid">
        <div>
          <h4>macOS</h4>
          <ol>
            <li>Open the disk image and drag <b>Waxseal</b> into <b>Applications</b>.</li>
            <li>In Applications, Control-click <b>Waxseal</b>, choose <b>Open</b>, then click <b>Open</b> again.</li>
            <li>On macOS 15+, if macOS shows only <b>Done</b> or <b>Move to Trash</b>, open <b>System Settings → Privacy &amp; Security</b>, scroll to Security, click <b>Open Anyway</b> beside Waxseal, and confirm.</li>
          </ol>
        </div>
        <div>
          <h4>Windows</h4>
          <ol>
            <li>Run the installer, or unzip the portable archive and run <code>waxseal.exe</code>.</li>
            <li>If SmartScreen says “Windows protected your PC”, click <b>More info</b>, then <b>Run anyway</b>.</li>
          </ol>
        </div>
        <div>
          <h4>Linux</h4>
          <p>Make the AppImage executable and run it:</p>
          <pre><code>chmod +x ${esc(appImage)}
./${esc(appImage)}</code></pre>
          <p>Or install the package on Debian or Ubuntu:</p>
          <pre><code>sudo apt install ./${esc(deb)}</code></pre>
        </div>
      </div>
    </div>
  </div>
</section>`;
}

export default function home(ctx) {
  const { abs, product, release } = ctx;
  const fig = figureCounter();
  const body = [
    hero(ctx, fig),
    features(ctx, fig),
    pullQuote(),
    privacy(ctx, fig),
    professions(ctx, fig),
    comparison(),
    openSource(ctx),
    faqSection(ctx),
    download(ctx),
  ].join('\n');

  const description =
    'Free, open-source private meeting recorder and note-taker. Records, transcribes and summarizes calls on your own computer — no account, no cloud, MIT license.';

  return {
    path: '/',
    fullTitle: 'Waxseal — Free, open-source private meeting recorder and notes',
    title: 'Waxseal',
    ogTitle: 'Waxseal — Meeting notes, sealed.',
    description,
    ogImage: 'home.png',
    ogImageAlt: 'Waxseal. Meeting notes, sealed. Free, open-source private meeting recorder that runs on your own computer.',
    bodyClass: 'page-home',
    jsonLd: [
      {
        '@context': 'https://schema.org',
        '@type': 'SoftwareApplication',
        name: 'Waxseal',
        description,
        applicationCategory: 'BusinessApplication',
        applicationSubCategory: 'Meeting recorder and note-taker',
        operatingSystem: 'macOS 14.2 or later, Windows 10 or 11 (x64), Linux (x86-64)',
        softwareVersion: release.version,
        isAccessibleForFree: true,
        license: product.licenseUrl,
        url: abs('/'),
        downloadUrl: abs('/#download'),
        codeRepository: repoUrl(ctx),
        image: abs('/assets/og/home.png'),
        offers: {
          '@type': 'Offer',
          price: '0',
          priceCurrency: 'USD',
          availability: 'https://schema.org/InStock',
        },
      },
      { '@context': 'https://schema.org', '@type': 'WebSite', name: 'Waxseal', url: abs('/') },
    ],
    body,
  };
}
