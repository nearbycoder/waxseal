// Home page.

import {
  currentPrice,
  downloadUrl,
  esc,
  figureCounter,
  fileName,
  formatBytes,
  icon,
  kicker,
  money,
  picture,
  priceTag,
  releasePage,
  seal,
} from '../templates/ui.mjs';

const FEATURES = [
  [
    'Any call, or the room',
    'Zoom, Google Meet, Microsoft Teams, Webex, Slack huddles, phone calls routed through the computer, or a meeting in the room with the built-in microphone. No bot joins the call.',
  ],
  [
    'Who said what',
    'Your microphone (“Me”) and the computer’s audio (“Them”) are captured as separate channels, so the transcript keeps the two sides apart.',
  ],
  [
    'Transcribed as you talk',
    'Whisper runs on your computer, near-live, in about 99 languages with automatic language detection. A custom vocabulary handles names and jargon.',
  ],
  [
    'Notes, not just a transcript',
    'A local language model drafts a summary, decisions, action items with owners, and follow-ups, in the format your profession uses.',
  ],
  ['Long meetings fit', 'Long recordings are summarized in sections, then combined. A three-hour deposition fits.'],
  [
    'Search, then export',
    'Full-text search across every meeting. Export to Markdown, PDF or Word, or copy the notes into your own records.',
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
          <div><dt>Re</dt><dd>Okafor, initial client interview</dd></div>
          <div><dt>Recorded</dt><dd>14 October · 52 min</dd></div>
        </dl>
      </header>
      <h4>Summary</h4>
      <p>The client describes her termination on 2 September, eleven days after she reported unpaid overtime to her supervisor. She has kept her time sheets and two text messages from the supervisor.</p>
      <h4>Key facts</h4>
      <ul>
        <li>Employed four years as a shift lead; no prior discipline. <span class="ts">00:06:12</span></li>
        <li>Reported unpaid overtime by email on 22 August. <span class="ts">00:11:40</span></li>
        <li>Terminated 2 September; reason given was “restructuring.” <span class="ts">00:18:05</span></li>
      </ul>
      <h4>Issues</h4>
      <ul>
        <li>Possible retaliation claim; the timing is close.</li>
        <li>Confirm whether a severance agreement was offered or signed.</li>
      </ul>
      <h4>Action items</h4>
      <ul class="spec-actions">
        <li><span>Request the personnel file</span><span>M. Reyes · by 21 Oct</span></li>
        <li><span>Send time sheets and texts</span><span>Client · by 17 Oct</span></li>
      </ul>`,
  },
  {
    id: 'therapy',
    who: 'Therapists & clinicians',
    what: 'Progress note',
    intro: 'A progress note in SOAP or DAP form, drafted from the session for you to review, correct and sign off.',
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
      <p class="spec-aside">Also available as DAP: Data, Assessment, Plan.</p>`,
  },
  {
    id: 'consulting',
    who: 'Consultants & advisors',
    what: 'Client recap',
    intro: 'A recap you can send the same afternoon: what was decided, who owns each action, and what is still open.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Client recap</p>
        <dl class="spec-meta">
          <div><dt>Meeting</dt><dd>Operating model review, week 3</dd></div>
          <div><dt>Recorded</dt><dd>38 min</dd></div>
        </dl>
      </header>
      <h4>Summary</h4>
      <p>The client agreed to pilot the consolidated intake process in two regions before any wider rollout.</p>
      <h4>Decisions</h4>
      <ul>
        <li>Pilot in the North and Coastal regions from 1 November.</li>
        <li>Weekly reporting moves to Thursdays.</li>
      </ul>
      <h4>Action items</h4>
      <ul class="spec-actions">
        <li><span>Draft pilot success criteria</span><span>Me · Friday</span></li>
        <li><span>Share current intake volumes</span><span>D. Lindqvist · Wednesday</span></li>
      </ul>
      <h4>Follow-ups</h4>
      <ul><li>Confirm who owns the budget for phase two.</li></ul>`,
  },
  {
    id: 'sales',
    who: 'Sales',
    what: 'Call summary',
    intro: 'The situation, the concerns, what was agreed and the next steps, ready for your own records or CRM.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Call summary · Renewal</p>
        <dl class="spec-meta">
          <div><dt>Account</dt><dd>Regional distributor</dd></div>
          <div><dt>Recorded</dt><dd>27 min</dd></div>
        </dl>
      </header>
      <h4>Situation</h4>
      <p>Using three of five modules. The reporting module has not been set up.</p>
      <h4>Concerns</h4>
      <ul>
        <li>An eight percent price increase at renewal.</li>
        <li>Onboarding for six new staff in December.</li>
      </ul>
      <h4>Agreed</h4>
      <ul><li>Two training sessions in November, included in the renewal.</li></ul>
      <h4>Next steps</h4>
      <ul class="spec-actions">
        <li><span>Send the revised quote</span><span>Me · Thursday</span></li>
        <li><span>Confirm the attendee list</span><span>Them · next week</span></li>
      </ul>`,
  },
  {
    id: 'interview',
    who: 'Journalists',
    what: 'Interview',
    intro: 'Quotes with exact timestamps, the claims you need to check, and the follow-ups, without your source’s words leaving your laptop.',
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
        <li>Completion date of the study; request the document.</li>
        <li>Timing of the budget vote relative to the study.</li>
      </ul>
      <h4>Follow-ups</h4>
      <ul><li>File a records request with the transport office.</li></ul>`,
  },
  {
    id: 'lecture',
    who: 'Educators & students',
    what: 'Lecture notes',
    intro: 'Key ideas, terms and questions to review, from a seminar, a lecture or a supervision.',
    doc: `
      <header class="spec-head">
        <p class="spec-type">Lecture notes</p>
        <dl class="spec-meta">
          <div><dt>Course</dt><dd>Contracts II, week 5: consideration</dd></div>
          <div><dt>Recorded</dt><dd>74 min</dd></div>
        </dl>
      </header>
      <h4>Key ideas</h4>
      <ul>
        <li>Consideration is the bargained-for exchange; a promise of a gift is not enforceable as a contract.</li>
        <li>Past consideration generally does not count.</li>
      </ul>
      <h4>Terms</h4>
      <dl class="spec-terms"><div><dt>Promissory estoppel</dt><dd>Reasonable reliance can make a promise enforceable without consideration.</dd></div></dl>
      <h4>Questions to review</h4>
      <ul><li>How do courts treat a promise to pay for services already rendered?</li></ul>`,
  },
];

const COMPARISON = [
  ['Where audio is processed', 'Your computer', 'Vendor’s servers'],
  ['Account required', 'No', 'Yes'],
  ['Bot joins the call', 'No', 'Often'],
  ['Works offline', 'Yes', 'No'],
  ['Pricing', 'US$79 once', 'Monthly or yearly subscription'],
  ['Data retention', 'You decide; delete anytime', 'Vendor policy'],
  ['Platforms', 'macOS, Windows, Linux', 'Varies'],
];

function faq(ctx) {
  const { url, product } = ctx;
  return [
    [
      'Does anything leave my computer?',
      `<p>No audio, transcript or note ever does. The app makes two kinds of network request: a one-time download of its speech and language models from Hugging Face, each file checked against a SHA-256 checksum, and an update check, a request for a small static file on this website, which you can switch off. There is no account, no telemetry and no cloud service.</p>`,
    ],
    [
      'Does a bot join my meetings?',
      `<p>No. Waxseal records on your computer, from your microphone and the computer’s own audio, so nothing appears in the call’s list of participants. It also means telling the other side you are recording is up to you.</p>`,
    ],
    [
      'Do I need to tell people I’m recording?',
      `<p>Often, yes, and it is good practice everywhere. Some places require the consent of one party to a conversation, others the consent of everyone in it. Waxseal reminds you before each recording, and our <a href="${url('/consent/')}">recording-consent guide</a> explains the rules in plain language. It is not legal advice.</p>`,
    ],
    [
      'Is Waxseal HIPAA- or GDPR-compliant?',
      `<p>Compliance depends on how an organization handles information as a whole, so we don’t claim it for a piece of software. What we can state exactly: audio, transcripts and notes are processed and stored only on your computer, encrypted at rest, and the app has no account and sends no telemetry. Your compliance officer or counsel can judge how that fits your obligations.</p>`,
    ],
    [
      'What does it need to run?',
      `<p>macOS 14.2 or later on Apple silicon or Intel; Windows 10 or 11 on x64; or 64-bit Linux with PipeWire or PulseAudio. On a PC the processor needs AVX2, which most have had since about 2015. On the Mac, Waxseal uses the GPU (Metal); on Windows and Linux the current build runs on the CPU, and GPU support (Vulkan) is coming. 8 GB of memory is enough for the smaller models; 16 GB or more lets it use the larger, more accurate ones.</p>`,
    ],
    [
      'Which languages does it transcribe?',
      `<p>About 99, with automatic language detection. A custom vocabulary helps with names, places and specialist terms.</p>`,
    ],
    [
      'How long can a meeting be?',
      `<p>Long meetings are summarized in sections and then combined, so a three-hour deposition fits.</p>`,
    ],
    [
      'Is it built with Electron?',
      `<p>No. Waxseal is a native application written in Rust, with Rune, a GPU-rendered interface framework. The download is well under 100&nbsp;MB, plus the speech and notes models it fetches once, at setup.</p>`,
    ],
    [
      'What happens when the trial ends?',
      `<p>Your library stays readable: you can open, search and export every meeting. Recording new meetings needs a license.</p>`,
    ],
    [
      'How many computers can I use it on?',
      `<p>One license covers one person on up to ${product.computers === 3 ? 'three' : product.computers} of their own computers. Activation happens offline, so nothing is counted on a server; we rely on your honesty.</p>`,
    ],
    [
      'Are updates included?',
      `<p>Every ${product.majorVersion}.x update is included. A future major version, if there is one, may be sold separately.</p>`,
    ],
    [
      'I’ve lost my license key.',
      `<p>Enter the email you bought it with on the <a href="${url('/recover/')}">recovery page</a> and we’ll send it again.</p>`,
    ],
    [
      'Can I get a refund?',
      `<p>Yes, within ${product.refundDays} days of purchase, no questions asked. Reply to your email receipt to ask. The <a href="${url('/refund/')}">refund policy</a> has the details.</p>`,
    ],
    [
      'Why does my computer warn me when I open it?',
      `<p>Early builds are unsigned pre-releases, so macOS and Windows warn you the first time you open them. The <a href="#unsigned">download section</a> explains exactly how to proceed.</p>`,
    ],
  ];
}

function hero(ctx, fig) {
  const { url, product, release, media } = ctx;
  const n = fig();
  const video = media['hero.webm'] || media['hero.mp4'];
  const darkVideo = media['hero-dark.webm'] || media['hero-dark.mp4'];
  const v = (k) => media[k]?.src ?? '';
  return `<section class="hero" aria-labelledby="hero-title">
  <div class="wrap">
    <div class="hero-head">
      <div class="masthead">
        <p class="masthead-item">Private meeting notes</p>
        <p class="masthead-item masthead-mid">Version <span class="tnum">${esc(release.version)}</span>${release.prerelease ? ' · Pre-release' : ''}</p>
        <p class="masthead-item masthead-end">macOS · Windows · Linux<span class="masthead-price"> · ${currentPrice(product)}, once</span></p>
      </div>
      <h1 id="hero-title" class="hero-title">Meeting notes,<br> <em>sealed.</em><span class="hero-seal">${seal(ctx, { size: 160, cls: 'seal seal-press' })}</span></h1>
      <p class="deck">Waxseal records, transcribes and summarizes your calls on your own computer — nothing ever leaves it.<sup class="fn-ref"><a href="#note-network" id="ref-network" aria-label="Note 1">1</a></sup> Pay once.</p>
      <div class="cta-row">
        <a class="btn btn-wax btn-lg" href="#download">${icon('down', { size: 18 })}<span class="os-default">Download the free trial</span><span class="os-label" data-os-label="macos">Download for macOS</span><span class="os-label" data-os-label="windows">Download for Windows</span><span class="os-label" data-os-label="linux">Download for Linux</span></a>
        <a class="btn btn-line btn-lg" href="${url('/buy/')}">Buy a license ${priceTag(product)}</a>
      </div>
      <p class="fineprint">${product.trialDays}-day full trial · No account · No card</p>
      <div class="margin-note hero-note" role="note" id="note-network">
        <p><span class="note-num">1</span>Two kinds of request, and only two: a one-time download of the speech and language models, checked against SHA-256 checksums, and an update check you can switch off. Audio, transcripts and notes are never sent anywhere.</p>
      </div>
    </div>
    <figure class="plate plate-hero">
      <div class="plate-frame">
        <div class="plate-media"${video ? ` data-hero-video` : ''}>
          ${picture(ctx, 'hero-poster-light.png', {
            alt: 'The Waxseal window: the library of meetings beside the notes from a client intake call, with a summary, the matter and participants, and the facts as stated.',
            sizes: '(min-width: 1320px) 1216px, calc(100vw - 2 * clamp(16px, 4vw, 48px) - 24px)',
            eager: true,
            dark: 'hero-poster-dark.png',
            cls: 'plate-picture',
          })}
          ${
            video
              ? `<video class="plate-video" muted loop playsinline preload="none" aria-hidden="true" tabindex="-1" data-webm="${v('hero.webm')}" data-mp4="${v('hero.mp4')}"${darkVideo ? ` data-webm-dark="${v('hero-dark.webm')}" data-mp4-dark="${v('hero-dark.mp4')}"` : ''}></video>
          <button class="video-toggle" type="button" hidden><span class="video-toggle-pause">${icon('pause', { size: 16 })}<span>Pause the demo</span></span><span class="video-toggle-play">${icon('play', { size: 16 })}<span>Play the demo</span></span></button>`
              : ''
          }
        </div>
      </div>
      <figcaption><span class="fig-num">Fig. ${n}</span> A client call in Waxseal: both sides recorded, transcribed and summarized on the computer it took place on.</figcaption>
    </figure>
  </div>
</section>`;
}

function features(ctx, fig) {
  const plate = (name, alt, caption, { dark, sizes = '(min-width: 1320px) 600px, (min-width: 800px) 46vw, 100vw', cls = '' } = {}) => {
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
      <p class="lede">No bot joins your call and nothing is uploaded. Waxseal captures the audio on your computer, transcribes it as you talk, and drafts notes in the form your work already takes.</p>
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
      ${plate('screen-recording-light.png', 'The recording view: two level meters, one for your microphone and one for the call, and a running timer.', 'Recording. Your side and theirs, captured as separate channels.')}
      ${plate('screen-transcript-light.png', 'A transcript with each line labelled by speaker, Me or the client by name, and a timestamp beside each line.', 'The transcript, written as you talk, with the two sides kept apart.')}
    </div>
    <div class="plate-row">
      ${plate('screen-notes-light.png', 'Structured notes from a consulting review: findings, recommendations, risks, a decision, and an action item with its owner and due date.', 'Notes: summary, decisions, action items with owners, follow-ups.', { dark: 'screen-notes-dark.png', sizes: '(min-width: 1320px) 800px, (min-width: 900px) 64vw, 100vw', cls: 'plate-wide' })}
      <div class="plate-aside">
        <h3>Your notes, in your records</h3>
        <p>Export any meeting to Markdown, PDF or Word, or copy it into your case-management system, EHR or CRM. Nothing is locked into Waxseal.</p>
        ${plate('screen-search-light.png', 'Search results for the word contract across two meetings, each with an excerpt around the match.', 'Full-text search across every meeting.', { sizes: '(min-width: 1320px) 380px, (min-width: 900px) 30vw, 100vw', cls: 'plate-small' })}
      </div>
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
          <li><span class="pipe-num" aria-hidden="true">iv</span><strong>Keep</strong><span>An encrypted library on your own disk</span></li>
        </ol>
      </div>
      <ul class="pipe-edges">
        <li><span class="edge-tag">Fetched once</span><span>The speech and language models, from Hugging Face, each checked against its SHA-256 checksum.</span></li>
        <li><span class="edge-tag">Fetched, optional</span><span>A small update file from this website. You can switch it off.</span></li>
        <li class="edge-never"><span class="edge-tag">Never sent</span><span>Audio, transcripts, notes, or anything about how you use the app.</span></li>
      </ul>
      <figcaption><span class="fig-num">Fig. ${n}</span> Everything happens inside the seal.</figcaption>
    </figure>

    <div class="privacy-grid">
      <div class="privacy-stays">
        <h3>What stays on your computer</h3>
        <ul class="ledger">
          <li>Recordings<span>unless you have audio deleted after transcription</span></li>
          <li>Transcripts</li>
          <li>Notes and summaries</li>
          <li>The search index</li>
          <li>Templates and custom vocabulary</li>
          <li>Your license key</li>
        </ul>
        <p class="ledger-total">In short, everything.</p>
      </div>
      <div class="privacy-schedule">
        <table class="schedule">
          <caption><span class="schedule-label">Schedule A</span> Every network request the app makes</caption>
          <thead>
            <tr><th scope="col">Request</th><th scope="col">Goes to</th><th scope="col">When</th></tr>
          </thead>
          <tbody>
            <tr><th scope="row">Model download<span>A public model file, verified by SHA-256 before use</span></th><td>Hugging Face</td><td>Once, at setup</td></tr>
            <tr><th scope="row">Update check<span>A small public file naming the latest version</span></th><td>This website</td><td>Unless you switch it off</td></tr>
            <tr class="schedule-none"><th scope="row">Anything else</th><td>—</td><td>Never</td></tr>
          </tbody>
        </table>
        <div class="margin-note" role="note">
          <p>Even activation is offline. A license key is a signed certificate, checked on your computer against a public key built into the app; no server is contacted.</p>
        </div>
      </div>
    </div>

    <div class="privacy-cols">
      <div>
        <h3>Encrypted at rest</h3>
        <p>Your library is encrypted with XChaCha20-Poly1305. The key is kept in your operating system’s keychain or, if you set a passcode, locked with one derived from it using Argon2id. Audio can be deleted automatically as soon as it has been transcribed.</p>
      </div>
      <div>
        <h3>No account. No telemetry.</h3>
        <p>There is nothing to sign up for and no usage data to collect: no calendar connection, no contacts, no cloud. After the one-time model download, Waxseal works offline.</p>
      </div>
      <div>
        <h3>Consent, built in</h3>
        <p>Before every recording, Waxseal reminds you to tell the other side. Recording laws differ: some places need one party’s consent, others everyone’s. <a href="${url('/consent/')}">Read the recording-consent guide</a>.</p>
      </div>
    </div>
    <p class="privacy-foot">Optional: Waxseal can notice when a Zoom, Teams, Webex, FaceTime or browser call starts and offer to record it. It asks; you decide.</p>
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
      <p class="lede">Choose a template and Waxseal writes to it: the headings, the order, the level of detail. Use the built-in templates for law, therapy, consulting, sales, interviews and lectures, or write your own.</p>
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
      <h3>Or your own</h3>
      <p>Alongside the built-in set, write templates of your own for the meetings you hold most often: intake calls, board meetings, supervision, depositions.</p>
    </div>
    <figure class="plate plate-templates reveal">
      <div class="plate-frame"><div class="plate-media">${picture(ctx, 'screen-templates-light.png', {
        alt: 'The template editor in Waxseal, listing the built-in templates beside a custom one being edited.',
        sizes: '(min-width: 1320px) 900px, (min-width: 900px) 72vw, 100vw',
        cls: 'plate-picture',
      })}</div></div>
      <figcaption><span class="fig-num">Fig. ${n}</span> Templates: the built-in set, and your own.</figcaption>
    </figure>
    </div>
  </div>
</section>`;
}

function comparison(ctx) {
  return `<section class="section" id="compare" aria-labelledby="compare-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(4, 'Compared')}
      <h2 id="compare-title">Against the <em>usual arrangement.</em></h2>
      <p class="lede">Most AI note-takers are subscription services that process your audio on their servers. Waxseal is software you buy once and run on a computer you control.</p>
    </header>
    <div class="compare-wrap reveal">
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

function pricing(ctx) {
  const { url, product } = ctx;
  const price = currentPrice(product);
  return `<section class="section section-pricing" id="pricing" aria-labelledby="pricing-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(5, 'Price')}
      <h2 id="pricing-title">One license. <em>Paid once.</em></h2>
    </header>
    <div class="pricing-grid">
      <div class="certificate reveal">
        <div class="cert-inner">
          <p class="cert-kicker">License · Waxseal ${product.majorVersion}</p>
          <p class="cert-price"><span class="cert-amount">${price}</span>${
            product.launchPricing
              ? ` <span class="cert-was"><s><span class="vh">regular price </span>${money(product.regularPriceCents, product.currency)}</s> <span class="cert-launch">Launch price</span></span>`
              : ''
          }</p>
          <p class="cert-terms">One payment. No subscription, no renewal.</p>
          <ul class="cert-list">
            <li>Every feature, for one person</li>
            <li>On up to three of your own computers</li>
            <li>All ${product.majorVersion}.x updates included</li>
            <li>Activated offline, with no account</li>
            <li>${product.refundDays}-day refund, no questions asked</li>
          </ul>
          <a class="btn btn-wax btn-lg btn-block" href="${url('/buy/')}">Buy Waxseal — ${price}</a>
          <p class="cert-fine">Checkout runs on this site. Payment is processed by Stripe.</p>
          <div class="cert-seal">${seal(ctx, { size: 96 })}</div>
        </div>
      </div>
      <div class="pricing-side">
        <div class="pricing-block">
          <h3>Try it first</h3>
          <p>The trial lasts ${product.trialDays} days, includes every feature and asks for no card. After the trial your library stays readable and exportable; recording needs a license.</p>
          <a class="btn btn-line" href="#download">${icon('down', { size: 18 })}Download the trial</a>
        </div>
        <div class="pricing-block">
          <h3>Refunds</h3>
          <p>If Waxseal isn’t right for you, reply to your receipt within ${product.refundDays} days for a full refund. No questions asked. <a href="${url('/refund/')}">Refund policy</a></p>
        </div>
        <div class="pricing-block">
          <h3>Lost your key?</h3>
          <p><a href="${url('/recover/')}">Recover your license</a> with the email address you bought it with.</p>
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
    macos: ['macOS 14.2 or later', 'Apple silicon or Intel', 'GPU acceleration with Metal'],
    windows: ['Windows 10 or 11', '64-bit (x64) with AVX2', 'Runs on the CPU (GPU support is coming)'],
    linux: ['64-bit (x86-64) with AVX2', 'PipeWire or PulseAudio', 'Runs on the CPU (GPU support is coming)'],
  };
  const panel = (p) => {
    const [primary, ...rest] = [...p.files].sort((a, b) => (b.primary ? 1 : 0) - (a.primary ? 1 : 0));
    const size = formatBytes(primary.size);
    return `<div class="dl-os" data-os-panel="${p.id}">
        <p class="dl-detected">For your ${p.id === 'macos' ? 'Mac' : p.id === 'windows' ? 'Windows PC' : 'Linux computer'}</p>
        <a class="btn btn-wax btn-lg" href="${downloadUrl(ctx, primary)}">${icon('down', { size: 18 })}Download for ${p.name}</a>
        <p class="dl-meta">${primary.label} (${primary.ext})${size ? ` · ${size}` : ''} · ${primary.detail}</p>
        ${rest.map((f) => `<p class="dl-alt">Or the <a href="${downloadUrl(ctx, f)}">${f.label.toLowerCase()} (${f.ext})</a>: ${f.detail.charAt(0).toLowerCase() + f.detail.slice(1)}.</p>`).join('')}
        <p class="dl-others">Other platforms: ${platforms
          .filter((o) => o.id !== p.id)
          .map((o) => `<a href="#dl-${o.id}">${o.name}</a>`)
          .join(' · ')} · <a href="#all-downloads">all downloads</a></p>
      </div>`;
  };
  const groups = platforms
    .map(
      (p) => `<tbody id="dl-${p.id}">
          ${p.files
            .map(
              (f, i) => `<tr>
            ${i === 0 ? `<th scope="rowgroup" rowspan="${p.files.length}">${p.name}</th>` : ''}
            <td>${f.label}<span class="dl-detail">${f.detail}${f.size ? ` · ${formatBytes(f.size)}` : ''}</span></td>
            <td><a class="dl-file" href="${downloadUrl(ctx, f)}">${esc(fileName(ctx, f))}</a></td>
          </tr>`,
            )
            .join('\n          ')}
        </tbody>`,
    )
    .join('\n        ');
  const appImage = fileName(ctx, platforms.find((p) => p.id === 'linux').files.find((f) => f.id === 'appimage'));
  const deb = fileName(ctx, platforms.find((p) => p.id === 'linux').files.find((f) => f.id === 'deb'));

  return `<section class="section section-download" id="download" aria-labelledby="download-title">
  <div class="wrap">
    <header class="section-head reveal">
      ${kicker(7, 'Download')}
      <h2 id="download-title">Download <em>Waxseal.</em></h2>
      <p class="lede">Version <span class="tnum">${esc(release.version)}</span>${release.prerelease ? ', a pre-release' : ''}. The trial is ${ctx.product.trialDays} days, every feature, no card.</p>
    </header>
    <div class="dl-primary">
      ${platforms.map(panel).join('\n      ')}
      <div class="dl-os" data-os-panel="other">
        <p class="dl-detected">Desktop only</p>
        <p class="dl-other">Waxseal runs on macOS, Windows and Linux. Choose your platform below.</p>
      </div>
    </div>
    <div class="dl-table-wrap" id="all-downloads">
      <table class="dl-table">
        <caption>All downloads <span class="tnum">${esc(release.version)}</span></caption>
        <thead><tr><th scope="col">Platform</th><th scope="col">Package</th><th scope="col">File</th></tr></thead>
        ${groups}
      </table>
    </div>
    <p class="dl-links"><a href="${releasePage(ctx)}">Release notes and files on GitHub</a><span aria-hidden="true"> · </span><a href="${url('/changelog/')}">Changelog</a></p>

    <div class="reqs">
      <h3 class="reqs-title">System requirements</h3>
      <dl class="reqs-grid">
        ${platforms.map((p) => `<div><dt>${p.name}</dt>${reqs[p.id].map((r) => `<dd>${r}</dd>`).join('')}</div>`).join('\n        ')}
      </dl>
      <p class="reqs-note">15 to 55&nbsp;MB to download, depending on the system, plus a one-time model download on first run.</p>
    </div>

    <div class="notice" id="unsigned">
      <p class="notice-label">Notice</p>
      <h3>Early builds are unsigned pre-releases</h3>
      <p>macOS and Windows warn you the first time you open unsigned software. This is expected. Here is exactly how to proceed.</p>
      <div class="notice-grid">
        <div>
          <h4>macOS</h4>
          <ol>
            <li>Open the disk image and drag Waxseal into Applications.</li>
            <li>In Applications, Control-click Waxseal, choose <b>Open</b>, then click <b>Open</b> again.</li>
            <li>If macOS offers only <b>Done</b> or <b>Move to Trash</b> (macOS 15 and later), open <b>System Settings → Privacy &amp; Security</b>, scroll to Security, click <b>Open Anyway</b> beside the Waxseal message, and confirm.</li>
          </ol>
        </div>
        <div>
          <h4>Windows</h4>
          <ol>
            <li>Run the installer, or unzip the portable build and run Waxseal.</li>
            <li>If SmartScreen says “Windows protected your PC”, click <b>More info</b>, then <b>Run anyway</b>.</li>
          </ol>
        </div>
        <div>
          <h4>Linux</h4>
          <p>Make the AppImage executable, then run it:</p>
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
    comparison(ctx),
    pricing(ctx),
    faqSection(ctx),
    download(ctx),
  ].join('\n');

  const price = ((product.launchPricing ? product.priceCents : product.regularPriceCents) / 100).toFixed(2);
  const description =
    'Waxseal records, transcribes and summarizes your calls on your own computer. Nothing leaves it. For attorneys, clinicians, consultants and journalists. US$79, once.';

  return {
    path: '/',
    fullTitle: 'Waxseal — Private meeting recorder and notes, on your own computer',
    title: 'Waxseal',
    ogTitle: 'Waxseal — Meeting notes, sealed.',
    description,
    ogImage: 'home.png',
    ogImageAlt: 'Waxseal. Meeting notes, sealed. A private meeting recorder that runs on your own computer.',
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
        url: abs('/'),
        downloadUrl: abs('/#download'),
        image: abs('/assets/og/home.png'),
        offers: {
          '@type': 'Offer',
          price,
          priceCurrency: product.currency.toUpperCase(),
          availability: 'https://schema.org/InStock',
          url: abs('/buy/'),
        },
      },
      { '@context': 'https://schema.org', '@type': 'WebSite', name: 'Waxseal', url: abs('/') },
    ],
    body,
  };
}
