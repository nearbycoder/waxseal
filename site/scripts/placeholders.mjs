#!/usr/bin/env node
// Render placeholder demo assets into src/assets/demo/ until real captures from the
// app replace them. Images are 2560×1600 (16:10); the hero video is 1280×800.
//
//   node scripts/placeholders.mjs           create any missing files
//   node scripts/placeholders.mjs --force   also re-render files that are still placeholders
//
// Never overwrites a real capture: every generated file's SHA-256 is recorded in
// src/assets/demo/.placeholders.json, and --force only replaces files whose hash still matches.

import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { launch } from './lib/chrome.mjs';

const run = promisify(execFile);
const SITE = join(dirname(fileURLToPath(import.meta.url)), '..');
const DEMO = join(SITE, 'src/assets/demo');
const FONTS = join(SITE, 'src/assets/fonts');
const LEDGER = join(DEMO, '.placeholders.json');
const force = process.argv.includes('--force');

const sha = (buf) => createHash('sha256').update(buf).digest('hex');
const b64 = async (file, type) => `data:${type};base64,${(await readFile(file)).toString('base64')}`;

const ledger = existsSync(LEDGER) ? JSON.parse(await readFile(LEDGER, 'utf8')) : {};

async function shouldWrite(name) {
  const file = join(DEMO, name);
  if (!existsSync(file)) return true;
  if (!force) return false;
  return ledger[name] === sha(await readFile(file));
}

async function record(name, buf) {
  await writeFile(join(DEMO, name), buf);
  ledger[name] = sha(buf);
}

// ---------------------------------------------------------------------------
// Mock interface (an approximation of the app, clearly labelled as a placeholder)

const MEETINGS = [
  ['Today', [['Okafor, initial client interview', '10:30 · 52 min', true], ['Discovery call, regional distributor', '09:05 · 27 min']]],
  ['Yesterday', [['Session 7, J. R.', '16:00 · 50 min'], ['Operating model review, week 3', '11:00 · 38 min']]],
  ['This week', [['Interview, city planning official', 'Tue · 44 min'], ['Contracts II, week 5', 'Mon · 74 min'], ['Partner meeting', 'Mon · 31 min']]],
];

const TRANSCRIPT = [
  ['Them', '00:41:02', 'I sent the email on the twenty-second. I kept a copy, and the time sheets for the three weeks before it.'],
  ['Me', '00:41:15', 'Good. Did anyone reply to that email, in writing or in person?'],
  ['Them', '00:41:22', 'My supervisor came by the next morning. She said HR would look at it, and that was the last I heard.'],
  ['Me', '00:41:38', 'And the termination itself — who told you, and what reason did they give?'],
  ['Them', '00:41:47', 'The regional manager, on the second. He said it was restructuring, but nobody else on my shift was let go.'],
  ['Me', '00:42:03', 'Do you still have the two text messages you mentioned earlier?'],
  ['Them', '00:42:09', 'Yes, both of them. I can forward them tonight, with the time sheets.'],
  ['Me', '00:42:16', 'Please do. I’ll also request your personnel file this week.'],
];

const NOTES = {
  summary:
    'The client describes her termination on 2 September, eleven days after she reported unpaid overtime to her supervisor. She has kept her time sheets and two text messages.',
  facts: [
    ['Employed four years as a shift lead; no prior discipline.', '00:06:12'],
    ['Reported unpaid overtime by email on 22 August.', '00:11:40'],
    ['Terminated 2 September; reason given was “restructuring.”', '00:18:05'],
  ],
  actions: [
    ['Request the personnel file', 'M. Reyes · 21 Oct'],
    ['Send time sheets and texts', 'Client · 17 Oct'],
  ],
};

const css = (fonts) => `
@font-face{font-family:NR;src:url(${fonts.nr});font-weight:200 800}
@font-face{font-family:NR;src:url(${fonts.ni});font-weight:200 800;font-style:italic}
@font-face{font-family:IN;src:url(${fonts.in});font-weight:100 900}
@font-face{font-family:PM;src:url(${fonts.pm})}
*{box-sizing:border-box;margin:0;padding:0}
html,body{width:1280px;height:800px;overflow:hidden}
body{font:13px/1.45 IN,system-ui,sans-serif;font-optical-sizing:auto}
.light{--bg:#F6F1E7;--side:#EFE7D8;--card:#FBF8F1;--ink:#1D1A16;--ink2:#4A433B;--ink3:#7A7064;--rule:#D8CCB6;--wax:#8B2A22;--waxt:#F2E2DC;--gilt:#9C7A3C;--me:#24425E;--sel:#E6DBC8}
.dark{--bg:#14110E;--side:#1C1814;--card:#1A1612;--ink:#EFE8DC;--ink2:#C2B8A8;--ink3:#8F8576;--rule:#352E26;--wax:#D0574A;--waxt:#2A1A16;--gilt:#C9A564;--me:#8DB3D6;--sel:#26211B}
.win{position:relative;width:1280px;height:800px;display:grid;grid-template-columns:262px 1fr;background:var(--bg);color:var(--ink);-webkit-font-smoothing:antialiased}
.side{background:var(--side);border-right:1px solid var(--rule);padding:14px 14px 0;display:flex;flex-direction:column;gap:12px}
.lights{display:flex;gap:8px;height:18px;align-items:center}
.lights i{width:12px;height:12px;border-radius:50%;background:var(--rule)}
.brand{display:flex;align-items:center;gap:8px;font:500 20px/1 NR;letter-spacing:-.01em;margin-top:4px}
.brand img{width:24px;height:24px}
.new{display:flex;align-items:center;justify-content:center;gap:8px;height:36px;border-radius:3px;background:var(--wax);color:#fff;font:600 13px IN}
.dark .new{color:#14110E}
.new b{width:9px;height:9px;border-radius:50%;background:currentColor}
.search{display:flex;justify-content:space-between;align-items:center;height:32px;padding:0 10px;border:1px solid var(--rule);border-radius:3px;color:var(--ink3);background:var(--bg)}
.search kbd{font:11px PM;color:var(--ink3)}
.group{font:600 10px/1 IN;letter-spacing:.14em;text-transform:uppercase;color:var(--ink3);margin:6px 0 -4px 2px}
.item{padding:8px 10px;border-radius:3px;display:grid;gap:2px}
.item b{font:500 13px/1.3 IN;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.item span{font:11px/1.2 PM;color:var(--ink3)}
.item.active{background:var(--sel);box-shadow:inset 2px 0 0 var(--wax)}
.side-foot{margin-top:auto;border-top:1px solid var(--rule);padding:12px 2px 14px;display:flex;justify-content:space-between;font:11px/1.3 IN;color:var(--ink3)}
.pane{display:flex;flex-direction:column;min-width:0}
.head{display:flex;justify-content:space-between;align-items:flex-end;padding:22px 32px 16px;border-bottom:1px solid var(--rule)}
.crumb{font:600 10px/1 IN;letter-spacing:.14em;text-transform:uppercase;color:var(--ink3);margin-bottom:8px}
.head h1{font:400 28px/1.1 NR;letter-spacing:-.01em}
.rec{display:flex;align-items:center;gap:10px;font:500 13px PM;color:var(--wax)}
.rec i{width:10px;height:10px;border-radius:50%;background:var(--wax);box-shadow:0 0 0 4px var(--waxt)}
.tabs{display:flex;gap:22px;padding:0 32px;border-bottom:1px solid var(--rule);font:600 11px/1 IN;letter-spacing:.1em;text-transform:uppercase;color:var(--ink3)}
.tabs span{padding:12px 0}
.tabs .on{color:var(--ink);box-shadow:inset 0 -2px 0 var(--wax)}
.meters{display:grid;grid-template-columns:1fr 1fr;gap:28px;padding:14px 32px;border-bottom:1px solid var(--rule)}
.meter{display:grid;grid-template-columns:46px 1fr;align-items:center;gap:12px}
.meter b{font:600 10px/1 IN;letter-spacing:.14em;text-transform:uppercase;color:var(--ink2)}
.bars{display:flex;align-items:center;gap:3px;height:28px}
.bars i{flex:1;border-radius:2px;background:var(--rule);height:20%}
.bars.me i.lv{background:var(--me)}
.bars.them i.lv{background:var(--wax)}
.split{flex:1;display:grid;grid-template-columns:1.15fr 1fr;min-height:0}
.tx{padding:22px 32px;border-right:1px solid var(--rule);overflow:hidden;display:flex;flex-direction:column;justify-content:flex-start;gap:14px}
.line{display:grid;grid-template-columns:44px 1fr;gap:10px;font:16px/1.5 NR}
.line .who{font:600 10px/2.4 IN;letter-spacing:.12em;text-transform:uppercase}
.line.me .who{color:var(--me)}
.line.them .who{color:var(--wax)}
.line time{display:block;font:11px/1.3 PM;color:var(--ink3);margin-bottom:2px}
.line.live p::after{content:"";display:inline-block;width:2px;height:16px;margin-left:3px;vertical-align:-2px;background:var(--wax)}
.notes{padding:18px 30px;overflow:hidden;font:15px/1.5 NR}
.notes h2{font:600 10px/1 IN;letter-spacing:.14em;text-transform:uppercase;color:var(--ink3);margin:16px 0 8px}
.notes h2:first-child{margin-top:2px}
.notes ul{list-style:none}
.notes li{padding:5px 0;border-bottom:1px solid var(--rule)}
.notes .ts{font:11px PM;color:var(--ink3);margin-left:6px}
.act{display:flex;justify-content:space-between;gap:12px}
.act span:last-child{font:11px/1.9 PM;color:var(--ink2);white-space:nowrap}
.drafting{display:flex;align-items:center;gap:8px;font:12px IN;color:var(--ink3);margin-top:12px}
.drafting i{width:6px;height:6px;border-radius:50%;background:var(--gilt)}
.doc{flex:1;overflow:hidden;padding:28px 0;display:flex;justify-content:center}
.sheet{width:700px;background:var(--card);border:1px solid var(--rule);padding:34px 44px;font:16px/1.55 NR;box-shadow:0 20px 50px -30px rgba(0,0,0,.35)}
.sheet .type{font:400 30px/1.1 NR}
.sheet .flag{font:600 10px/1.4 IN;letter-spacing:.12em;text-transform:uppercase;color:var(--wax);margin:8px 0 12px}
.sheet .meta{display:flex;gap:28px;font:13px IN;color:var(--ink2);padding-bottom:14px;border-bottom:1px solid var(--ink)}
.sheet h2{font:600 10px/1 IN;letter-spacing:.14em;text-transform:uppercase;color:var(--ink3);margin:18px 0 8px}
.sheet ul{padding-left:18px}
.sheet li{margin-bottom:4px}
.sheet .acts{list-style:none;padding:0}
.sheet .acts li{display:flex;justify-content:space-between;border-bottom:1px dotted var(--rule);padding:5px 0}
.sheet .acts span:last-child{font:12px/1.9 PM;color:var(--ink2)}
.recview{flex:1;display:grid;place-items:center}
.reccard{width:660px;text-align:center}
.reccard .state{font:600 11px/1 IN;letter-spacing:.18em;text-transform:uppercase;color:var(--wax);display:flex;gap:10px;justify-content:center;align-items:center}
.reccard .state i{width:10px;height:10px;border-radius:50%;background:var(--wax);box-shadow:0 0 0 5px var(--waxt)}
.clock{font:300 92px/1 PM;letter-spacing:-.02em;margin:18px 0 30px}
.chan{display:grid;grid-template-columns:150px 1fr;gap:16px;align-items:center;text-align:left;padding:14px 0;border-top:1px solid var(--rule)}
.chan b{display:block;font:600 10px/1.3 IN;letter-spacing:.14em;text-transform:uppercase}
.chan span{font:12px IN;color:var(--ink3)}
.chan .bars{height:40px}
.consent{margin-top:26px;padding:14px 18px;border:1px solid var(--rule);background:var(--card);display:flex;gap:12px;align-items:center;text-align:left;font:14px/1.45 NR}
.consent b{font:600 10px/1 IN;letter-spacing:.14em;text-transform:uppercase;color:var(--gilt)}
.btns{display:flex;gap:12px;justify-content:center;margin-top:26px}
.btns span{height:40px;padding:0 22px;display:inline-flex;align-items:center;border:1px solid var(--ink);font:600 13px IN;border-radius:3px}
.btns .stop{background:var(--wax);border-color:var(--wax);color:#fff}
.dark .btns .stop{color:#14110E}
.txfull{flex:1;padding:22px 32px;overflow:hidden;display:grid;gap:14px;align-content:start;max-width:880px}
.txfull .line{grid-template-columns:52px 1fr}
.find{padding:22px 32px;border-bottom:1px solid var(--rule)}
.find .q{display:flex;align-items:center;height:46px;padding:0 16px;border:1px solid var(--ink2);border-radius:3px;font:20px NR;background:var(--card)}
.find .q::after{content:"";width:2px;height:22px;background:var(--wax);margin-left:2px}
.find p{font:12px IN;color:var(--ink3);margin-top:10px}
.results{padding:10px 32px;display:grid;gap:4px;overflow:hidden}
.res{padding:14px 0;border-bottom:1px solid var(--rule)}
.res h3{font:500 17px/1.3 NR}
.res .rm{font:11px PM;color:var(--ink3);margin:2px 0 6px}
.res p{font:15px/1.5 NR;color:var(--ink2)}
mark{background:var(--waxt);color:var(--ink);box-shadow:inset 0 -2px 0 var(--wax);padding:0 2px}
.tpl{flex:1;display:grid;grid-template-columns:270px 1fr;min-height:0}
.tpl-list{border-right:1px solid var(--rule);padding:16px 18px;display:grid;align-content:start;gap:2px}
.tpl-list div{padding:9px 10px;border-radius:3px;font:500 13px IN;display:flex;justify-content:space-between}
.tpl-list div span{font:11px PM;color:var(--ink3)}
.tpl-list .on{background:var(--sel);box-shadow:inset 2px 0 0 var(--wax)}
.tpl-list .add{color:var(--wax);margin-top:8px}
.tpl-edit{padding:24px 34px;overflow:hidden}
.tpl-edit h2{font:400 26px/1.1 NR;margin-bottom:4px}
.tpl-edit .sub{font:12px IN;color:var(--ink3);margin-bottom:18px}
.sec{display:grid;grid-template-columns:28px 180px 1fr;gap:12px;align-items:start;padding:12px 0;border-top:1px solid var(--rule)}
.sec i{font:italic 500 18px/1 NR;color:var(--gilt)}
.sec b{font:600 13px IN}
.sec p{font:14px/1.45 NR;color:var(--ink2)}
.stamp{position:absolute;right:14px;bottom:12px;font:500 10px/1 PM;letter-spacing:.08em;text-transform:uppercase;color:var(--ink3);border:1px dashed var(--rule);padding:6px 8px;border-radius:2px;background:var(--bg)}
`;

function sidebar(seal) {
  return `<aside class="side">
    <div class="lights"><i></i><i></i><i></i></div>
    <div class="brand"><img src="${seal}" alt="">Waxseal</div>
    <div class="new"><b></b>New recording</div>
    <div class="search">Search meetings <kbd>⌘K</kbd></div>
    ${MEETINGS.map(
      ([g, items]) =>
        `<div class="group">${g}</div>${items.map(([t, m, on]) => `<div class="item${on ? ' active' : ''}"><b>${t}</b><span>${m}</span></div>`).join('')}`,
    ).join('')}
    <div class="side-foot"><span>Encrypted library</span><span>Licensed</span></div>
  </aside>`;
}

const bars = (n, cls) => `<div class="bars ${cls}" data-bars>${'<i></i>'.repeat(n)}</div>`;

function headBlock(title, crumb, rec = true) {
  return `<div class="head"><div><p class="crumb">${crumb}</p><h1>${title}</h1></div>${rec ? '<div class="rec"><i></i><span data-clock>00:42:10</span></div>' : ''}</div>`;
}

const SCREENS = {
  hero: () => `${headBlock('Okafor, initial client interview', 'Legal memo · Recording')}
    <div class="meters"><div class="meter"><b>Me</b>${bars(48, 'me')}</div><div class="meter"><b>Them</b>${bars(48, 'them')}</div></div>
    <div class="split">
      <div class="tx" data-tx>${TRANSCRIPT.map(
        ([who, ts, text], i) =>
          `<div class="line ${who.toLowerCase()}" data-line="${i}"><span class="who">${who}</span><div><time>${ts}</time><p>${text}</p></div></div>`,
      ).join('')}</div>
      <div class="notes">
        <h2>Summary</h2><p>${NOTES.summary}</p>
        <h2>Key facts</h2><ul>${NOTES.facts.map(([f, t]) => `<li>${f}<span class="ts">${t}</span></li>`).join('')}</ul>
        <h2>Action items</h2><ul>${NOTES.actions.map(([a, o]) => `<li class="act"><span>${a}</span><span>${o}</span></li>`).join('')}</ul>
        <p class="drafting"><i></i>Drafting notes on this computer…</p>
      </div>
    </div>`,
  notes: () => `${headBlock('Okafor, initial client interview', 'Legal memo · 14 October · 52 min', false)}
    <div class="tabs"><span class="on">Notes</span><span>Transcript</span><span>Audio</span><span>Export</span></div>
    <div class="doc"><div class="sheet">
      <p class="type">Memorandum</p><p class="flag">Privileged and confidential · Attorney work product</p>
      <div class="meta"><span>Re: Okafor, initial client interview</span><span>Recorded 14 October · 52 min</span></div>
      <h2>Summary</h2><p>${NOTES.summary}</p>
      <h2>Key facts</h2><ul>${NOTES.facts.map(([f]) => `<li>${f}</li>`).join('')}</ul>
      <h2>Issues</h2><ul><li>Possible retaliation claim; the timing is close.</li><li>Confirm whether a severance agreement was offered or signed.</li></ul>
      <h2>Action items</h2><ul class="acts">${NOTES.actions.map(([a, o]) => `<li><span>${a}</span><span>${o}</span></li>`).join('')}</ul>
    </div></div>`,
  recording: () => `${headBlock('Okafor, initial client interview', 'Legal memo · Recording')}
    <div class="recview"><div class="reccard">
      <p class="state"><i></i>Recording both sides</p>
      <p class="clock" data-clock>00:42:18</p>
      <div class="chan"><div><b>Me</b><span>MacBook Pro microphone</span></div>${bars(64, 'me')}</div>
      <div class="chan"><div><b>Them</b><span>System audio · Zoom</span></div>${bars(64, 'them')}</div>
      <div class="consent"><b>Consent</b><span>You confirmed that everyone on this call knows it is being recorded.</span></div>
      <div class="btns"><span>Pause</span><span class="stop">Stop and write notes</span></div>
    </div></div>`,
  transcript: () => `${headBlock('Okafor, initial client interview', 'Transcript · English, detected', true)}
    <div class="tabs"><span>Notes</span><span class="on">Transcript</span><span>Audio</span><span>Export</span></div>
    <div class="txfull">${TRANSCRIPT.map(
      ([who, ts, text], i) =>
        `<div class="line ${who.toLowerCase()}${i === TRANSCRIPT.length - 1 ? ' live' : ''}"><span class="who">${who}</span><div><time>${ts}</time><p>${text}</p></div></div>`,
    ).join('')}</div>`,
  search: () => `<div class="find"><div class="q">overtime</div><p>12 results in 4 meetings · searched on this computer</p></div>
    <div class="results">
      <div class="res"><h3>Okafor, initial client interview</h3><p class="rm">Today · 00:11:40</p><p>…I reported the unpaid <mark>overtime</mark> by email on the twenty-second, and kept a copy of it…</p></div>
      <div class="res"><h3>Okafor, initial client interview</h3><p class="rm">Today · 00:41:02</p><p>…the time sheets for the three weeks before, which show the <mark>overtime</mark> hours…</p></div>
      <div class="res"><h3>Partner meeting</h3><p class="rm">Monday · 00:07:15</p><p>…the wage-and-hour matters, including two <mark>overtime</mark> claims, need a second associate…</p></div>
      <div class="res"><h3>Discovery call, regional distributor</h3><p class="rm">Today · 00:19:48</p><p>…their warehouse staff work <mark>overtime</mark> in December, so training has to happen in November…</p></div>
    </div>`,
  templates: () => `${headBlock('Templates', 'Settings', false)}
    <div class="tpl">
      <div class="tpl-list">
        <div class="on">Legal memo<span>built-in</span></div><div>Progress note, SOAP<span>built-in</span></div><div>Progress note, DAP<span>built-in</span></div>
        <div>Client recap<span>built-in</span></div><div>Sales call<span>built-in</span></div><div>Interview<span>built-in</span></div><div>Lecture<span>built-in</span></div>
        <div>Intake call<span>custom</span></div><div class="add">+ New template</div>
      </div>
      <div class="tpl-edit">
        <h2>Legal memo</h2><p class="sub">Sections are written in this order. Edit the guidance to change what each one contains.</p>
        <div class="sec"><i>i</i><b>Header</b><p>Matter, date, duration, and a privilege line.</p></div>
        <div class="sec"><i>ii</i><b>Summary</b><p>Three to five sentences on what the client described, in plain language.</p></div>
        <div class="sec"><i>iii</i><b>Key facts</b><p>Facts in date order, each with a timestamp back to the recording.</p></div>
        <div class="sec"><i>iv</i><b>Issues</b><p>Legal questions the facts raise. Mark anything that needs research.</p></div>
        <div class="sec"><i>v</i><b>Action items</b><p>Each with an owner and a due date where one was mentioned.</p></div>
      </div>
    </div>`,
};

function pageHtml({ screen, theme, fonts, seal }) {
  return `<!doctype html><html><head><meta charset="utf-8"><style>${css(fonts)}</style></head>
<body><div class="win ${theme}">${sidebar(seal)}<main class="pane">${SCREENS[screen]()}</main>
<div class="stamp">Placeholder · replace with a capture from the app</div></div>
<script>
(()=>{
const R=(i,t)=>{const x=Math.sin(i*12.9898+t*78.233)*43758.5453;return x-Math.floor(x)};
window.__setT=(t)=>{
  document.querySelectorAll('[data-bars]').forEach((b,k)=>{
    const them=b.classList.contains('them');const bs=b.children;const n=bs.length;
    const speaking=(Math.floor(t/1.6)+(them?1:0))%2===0;
    for(let i=0;i<n;i++){const env=Math.sin(Math.PI*(i+.5)/n);const v=speaking?(.25+.75*R(i+k*7,Math.floor(t*12)/12)*env):(.08+.12*R(i+k*3,Math.floor(t*6)/6));
      bs[i].style.height=Math.round(12+88*v)+'%';bs[i].classList.toggle('lv',v>.18)}
  });
  const clock=document.querySelector('[data-clock]');
  if(clock){const s=42*60+10+Math.floor(t);clock.textContent='00:'+String(Math.floor(s/60)).padStart(2,'0')+':'+String(s%60).padStart(2,'0')}
  const lines=document.querySelectorAll('[data-line]');
  if(lines.length){const shown=Math.min(lines.length,5+Math.floor(t/2.2));lines.forEach((l,i)=>{l.style.display=i<shown?'':'none';l.classList.toggle('live',i===shown-1)})}
};
window.__setT(0);
})();
</script></body></html>`;
}

// ---------------------------------------------------------------------------

const IMAGES = [
  ['hero-poster-light.png', 'hero', 'light'],
  ['hero-poster-dark.png', 'hero', 'dark'],
  ['screen-notes-light.png', 'notes', 'light'],
  ['screen-notes-dark.png', 'notes', 'dark'],
  ['screen-recording-light.png', 'recording', 'light'],
  ['screen-transcript-light.png', 'transcript', 'light'],
  ['screen-search-light.png', 'search', 'light'],
  ['screen-templates-light.png', 'templates', 'light'],
];

await mkdir(DEMO, { recursive: true });
const fonts = {
  nr: await b64(join(FONTS, 'newsreader-roman.woff2'), 'font/woff2'),
  ni: await b64(join(FONTS, 'newsreader-italic.woff2'), 'font/woff2'),
  in: await b64(join(FONTS, 'inter-roman.woff2'), 'font/woff2'),
  pm: await b64(join(FONTS, 'plex-mono-400.woff2'), 'font/woff2'),
};
const seal = await b64(join(SITE, 'src/assets/brand/waxseal-mark.svg'), 'image/svg+xml');

const todo = [];
for (const [name, screen, theme] of IMAGES) if (await shouldWrite(name)) todo.push([name, screen, theme]);
const wantVideo = (await shouldWrite('hero.mp4')) || (await shouldWrite('hero.webm'));

if (!todo.length && !wantVideo) {
  console.log('placeholders: nothing to do (all demo assets exist; real captures are never overwritten)');
  process.exit(0);
}

const browser = await launch();
try {
  const page = await browser.newPage({ width: 1280, height: 800, deviceScaleFactor: 2 });
  for (const [name, screen, theme] of todo) {
    await page.setContent(pageHtml({ screen, theme, fonts, seal }));
    await record(name, await page.screenshot());
    console.log(`placeholders: wrote ${name}`);
  }

  if (wantVideo) {
    let ffmpeg = true;
    try {
      await run('ffmpeg', ['-version']);
    } catch {
      ffmpeg = false;
      console.log('placeholders: ffmpeg not found; skipping hero.mp4 and hero.webm (the hero shows its poster)');
    }
    if (ffmpeg) {
      const frames = await mkdtemp(join(tmpdir(), 'waxseal-frames-'));
      const vpage = await browser.newPage({ width: 1280, height: 800, deviceScaleFactor: 1 });
      await vpage.setContent(pageHtml({ screen: 'hero', theme: 'light', fonts, seal }));
      const fps = 24;
      const seconds = 9;
      for (let f = 0; f < fps * seconds; f++) {
        await vpage.evaluate(`window.__setT(${f / fps})`);
        await writeFile(join(frames, `f${String(f).padStart(4, '0')}.png`), await vpage.screenshot());
      }
      const input = ['-loglevel', 'error', '-y', '-framerate', String(fps), '-i', join(frames, 'f%04d.png')];
      const mp4 = join(frames, 'hero.mp4');
      const webm = join(frames, 'hero.webm');
      await run('ffmpeg', [...input, '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-crf', '28', '-preset', 'slow', '-movflags', '+faststart', '-an', mp4]);
      await run('ffmpeg', [...input, '-c:v', 'libvpx-vp9', '-pix_fmt', 'yuv420p', '-b:v', '0', '-crf', '40', '-row-mt', '1', '-deadline', 'good', '-an', webm]);
      if (await shouldWrite('hero.mp4')) await record('hero.mp4', await readFile(mp4));
      if (await shouldWrite('hero.webm')) await record('hero.webm', await readFile(webm));
      console.log('placeholders: wrote hero.mp4 and hero.webm');
      await rm(frames, { recursive: true, force: true });
    }
  }
} finally {
  await browser.close();
  await writeFile(LEDGER, JSON.stringify(ledger, null, 2) + '\n');
}
