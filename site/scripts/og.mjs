#!/usr/bin/env node
// Render Open Graph images (1200×630 PNG) and the apple-touch-icon in the brand
// style with headless Chrome. Output goes to src/assets/og/ and src/assets/icons/;
// the build copies them. Re-run after changing a title here.

import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './lib/chrome.mjs';

const SITE = join(dirname(fileURLToPath(import.meta.url)), '..');
const FONTS = join(SITE, 'src/assets/fonts');
const OUT = join(SITE, 'src/assets/og');
const ICONS = join(SITE, 'src/assets/icons');
const product = JSON.parse(await readFile(join(SITE, 'src/data/product.json'), 'utf8'));
const release = JSON.parse(await readFile(join(SITE, 'src/data/release.json'), 'utf8'));

const money = (c) => `US$${c % 100 ? (c / 100).toFixed(2) : c / 100}`;
const price = money(product.launchPricing ? product.priceCents : product.regularPriceCents);

const CARDS = {
  'home.png': {
    kicker: 'Private meeting notes',
    title: 'Meeting notes, <em>sealed.</em>',
    sub: 'Records, transcribes and summarizes your calls on your own computer. Nothing ever leaves it. Pay once.',
  },
  'default.png': {
    kicker: 'Private meeting notes',
    title: 'Meeting notes, <em>sealed.</em>',
    sub: 'A private meeting recorder and note-taker that runs entirely on your own computer.',
  },
  'buy.png': {
    kicker: '§ Checkout',
    title: 'One license. <em>Paid once.</em>',
    sub: `${price} at launch${product.launchPricing ? `, regular ${money(product.regularPriceCents)}` : ''}. Every ${product.majorVersion}.x update, on up to three of your own computers.`,
  },
  'changelog.png': {
    kicker: '§ Changelog',
    title: 'What changed, <em>release by release.</em>',
    sub: `The release notes for Waxseal, from ${release.version} onward.`,
  },
  'consent.png': {
    kicker: '§ Guide',
    title: 'Recording consent, <em>in plain language.</em>',
    sub: 'One-party and all-party consent rules for recording conversations, explained.',
  },
  'privacy.png': {
    kicker: '§ Legal',
    title: 'Privacy <em>policy.</em>',
    sub: 'Your meetings stay on your computer. No account, no telemetry, no analytics.',
  },
  'terms.png': {
    kicker: '§ Legal',
    title: 'Terms of sale <em>and license.</em>',
    sub: `A personal license for one person, on up to three of their own computers. ${product.refundDays}-day refunds.`,
  },
  'refund.png': {
    kicker: '§ Legal',
    title: 'Fourteen days, <em>no questions asked.</em>',
    sub: 'Reply to your email receipt within 14 days for a full refund.',
  },
  'recover.png': {
    kicker: '§ Recover',
    title: 'Recover your <em>license.</em>',
    sub: 'Enter the email you bought Waxseal with, and the key is sent again.',
  },
};

const data = async (file, type) => `data:${type};base64,${(await readFile(file)).toString('base64')}`;
const fonts = {
  nr: await data(join(FONTS, 'newsreader-roman.woff2'), 'font/woff2'),
  ni: await data(join(FONTS, 'newsreader-italic.woff2'), 'font/woff2'),
  in: await data(join(FONTS, 'inter-roman.woff2'), 'font/woff2'),
};
const seal = await data(join(SITE, 'src/assets/brand/waxseal-mark.svg'), 'image/svg+xml');

const base = `
@font-face{font-family:NR;src:url(${fonts.nr});font-weight:200 800}
@font-face{font-family:NR;src:url(${fonts.ni});font-weight:200 800;font-style:italic}
@font-face{font-family:IN;src:url(${fonts.in});font-weight:100 900}
*{box-sizing:border-box;margin:0;padding:0}
body{font-optical-sizing:auto;-webkit-font-smoothing:antialiased}`;

function card({ kicker, title, sub }) {
  return `<!doctype html><html><head><meta charset="utf-8"><style>${base}
html,body{width:1200px;height:630px;overflow:hidden}
.c{position:relative;width:1200px;height:630px;padding:44px 64px 48px;background:radial-gradient(120% 90% at 30% 20%,#FAF6EE 0%,#F6F1E7 55%,#EFE7D8 100%);color:#1D1A16;display:flex;flex-direction:column}
.top{display:flex;justify-content:space-between;align-items:center;padding-bottom:14px;border-bottom:1px solid #1D1A16;position:relative}
.top::after{content:"";position:absolute;left:0;right:0;bottom:-6px;border-bottom:2px solid #1D1A16}
.brand{display:flex;align-items:center;gap:12px;font:500 30px/1 NR;letter-spacing:-.01em}
.brand img{width:36px;height:36px}
.meta{font:600 14px/1 IN;letter-spacing:.18em;text-transform:uppercase;color:#4A433B}
.main{flex:1;display:grid;grid-template-columns:1fr 250px;gap:56px;align-items:center}
.k{font:600 15px/1 IN;letter-spacing:.2em;text-transform:uppercase;color:#8B2A22;margin-bottom:22px}
h1{font:380 76px/0.98 NR;letter-spacing:-.022em}
h1 em{font-style:italic;font-weight:360;color:#8B2A22}
p{font:400 25px/1.4 NR;color:#4A433B;margin-top:22px;max-width:30em}
.seal{width:250px;height:250px;filter:drop-shadow(0 16px 22px rgba(70,22,16,.3))}
.foot{display:flex;justify-content:space-between;font:600 14px/1 IN;letter-spacing:.16em;text-transform:uppercase;color:#4A433B;border-top:1px solid #D8CCB6;padding-top:16px}
</style></head><body><div class="c">
<div class="top"><div class="brand"><img src="${seal}" alt="">Waxseal</div><div class="meta">macOS · Windows · Linux</div></div>
<div class="main"><div><p class="k">${kicker}</p><h1>${title}</h1><p>${sub}</p></div><img class="seal" src="${seal}" alt=""></div>
<div class="foot"><span>Recorded, transcribed and summarized on your own computer</span><span>${price}, once</span></div>
</div></body></html>`;
}

function touchIcon() {
  return `<!doctype html><html><head><meta charset="utf-8"><style>${base}
html,body{width:180px;height:180px;overflow:hidden}
.i{width:180px;height:180px;display:grid;place-items:center;background:linear-gradient(#FBF6EC,#EFE5D3)}
.i img{width:112px;height:112px;filter:drop-shadow(0 5px 6px rgba(58,20,16,.28))}
</style></head><body><div class="i"><img src="${seal}" alt=""></div></body></html>`;
}

await mkdir(OUT, { recursive: true });
await mkdir(ICONS, { recursive: true });
const browser = await launch();
try {
  const page = await browser.newPage({ width: 1200, height: 630, deviceScaleFactor: 1 });
  for (const [name, c] of Object.entries(CARDS)) {
    await page.setContent(card(c));
    await writeFile(join(OUT, name), await page.screenshot({ clip: { x: 0, y: 0, width: 1200, height: 630 } }));
    console.log(`og: wrote src/assets/og/${name}`);
  }
  const icon = await browser.newPage({ width: 180, height: 180, deviceScaleFactor: 1 });
  await icon.setContent(touchIcon());
  await writeFile(join(ICONS, 'apple-touch-icon.png'), await icon.screenshot({ clip: { x: 0, y: 0, width: 180, height: 180 } }));
  console.log('og: wrote src/assets/icons/apple-touch-icon.png');
} finally {
  await browser.close();
}
