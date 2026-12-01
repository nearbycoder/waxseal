#!/usr/bin/env node
// Review screenshots of the built site (light & dark, desktop, tablet, phone, plus
// 320 px horizontal-overflow check). Serves dist/ on :4200 unless already listening.
//
//   node scripts/screenshots.mjs                   home page → review/
//   node scripts/screenshots.mjs / /privacy/       specific pages

import { execFile, spawn } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { promisify } from 'node:util';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './lib/chrome.mjs';

const SITE = join(dirname(fileURLToPath(import.meta.url)), '..');
const OUT = join(SITE, 'review');
const PORT = Number(process.env.PORT || 4200);
const config = JSON.parse(await readFile(join(SITE, 'src/data/config.json'), 'utf8'));
const basePath = process.env.WAXSEAL_BASE_PATH ?? config.basePath;
const ORIGIN = `http://localhost:${PORT}`;
const pages = process.argv.slice(2).filter((a) => a.startsWith('/'));
if (!pages.length) pages.push('/');

const VIEWPORTS = [
  { name: 'desktop', width: 1440, height: 900, deviceScaleFactor: 1, mobile: false, full: true },
  { name: 'tablet', width: 768, height: 1024, deviceScaleFactor: 1, mobile: true, full: false },
  { name: 'mobile', width: 375, height: 812, deviceScaleFactor: 2, mobile: true, full: true },
  { name: 'narrow320', width: 320, height: 640, deviceScaleFactor: 1, mobile: true, full: false },
];
const THEMES = ['light', 'dark'];

async function up() {
  try {
    await fetch(`${ORIGIN}${basePath}/`);
    return true;
  } catch {
    return false;
  }
}

async function fullPageShot(page, file, dpr) {
  const { width, height } = await page.evaluate(
    '({ width: document.documentElement.clientWidth, height: document.documentElement.scrollHeight })',
  );
  if (height * dpr <= 14000) return writeFile(file, await page.screenshot({ fullPage: true }));
  const segCss = Math.floor(6000 / dpr);
  const dir = await mkdtemp(join(tmpdir(), 'waxseal-shot-'));
  const parts = [];
  for (let y = 0; y < height; y += segCss) {
    const part = join(dir, `part-${String(parts.length).padStart(2, '0')}.png`);
    await writeFile(part, await page.screenshot({ fullPage: true, clip: { x: 0, y, width, height: Math.min(segCss, height - y) } }));
    parts.push(part);
  }
  try {
    await promisify(execFile)('ffmpeg', [
      '-loglevel', 'error', '-y',
      ...parts.flatMap((p) => ['-i', p]),
      '-filter_complex', `vstack=inputs=${parts.length}`,
      file,
    ]);
  } catch {
    const { copyFile } = await import('node:fs/promises');
    for (const [i, p] of parts.entries()) await copyFile(p, file.replace(/\.png$/, `-part${i + 1}.png`));
  }
  await rm(dir, { recursive: true, force: true });
}

let server = null;
if (!(await up())) {
  server = spawn(process.execPath, [join(SITE, 'build.mjs'), '--serve'], { stdio: 'ignore' });
  for (let i = 0; i < 50 && !(await up()); i++) await new Promise((r) => setTimeout(r, 100));
}

await mkdir(OUT, { recursive: true });
const browser = await launch();
let failed = false;
try {
  for (const path of pages) {
    for (const vp of VIEWPORTS) {
      for (const theme of THEMES) {
        const page = await browser.newPage(vp);
        await page.emulateMedia({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' });
        await page.goto(`${ORIGIN}${basePath}${path}`);
        await page.evaluate(`(async () => {
          const step = innerHeight * 0.8;
          for (let y = 0; y < document.documentElement.scrollHeight; y += step) {
            scrollTo(0, y);
            await new Promise((r) => setTimeout(r, 50));
          }
          await Promise.all([...document.images].map((i) => i.complete ? null : new Promise((r) => { i.onload = i.onerror = r; })));
          scrollTo(0, 0);
          await new Promise((r) => setTimeout(r, 150));
          return true;
        })()`);
        const overflow = await page.evaluate('document.documentElement.scrollWidth - document.documentElement.clientWidth');
        const brokenImgs = await page.evaluate('[...document.images].filter(i => !i.complete || i.naturalWidth === 0).map(i => i.src)');
        const slug = path === '/' ? 'home' : path.replace(/^\/|\/$/g, '').replace(/\//g, '-');
        const heroFile = join(OUT, `${slug}-hero-${theme}-${vp.name}.png`);
        await writeFile(heroFile, await page.screenshot({ fullPage: false }));
        if (vp.full) {
          const fullFile = join(OUT, `${slug}-${theme}-${vp.name}.png`);
          await fullPageShot(page, fullFile, vp.deviceScaleFactor);
        }
        const errors = page.console.filter((m) => m.type === 'error' || m.type === 'exception');
        if (overflow > 0 || errors.length || brokenImgs.length) failed = true;
        console.log(
          `screenshot: review/${slug}-hero-${theme}-${vp.name}.png${vp.full ? ' (+ full)' : ''}` +
            (overflow > 0 ? `  \x1b[33mhorizontal overflow ${overflow}px\x1b[0m` : '  overflow=0px') +
            (brokenImgs.length ? `  \x1b[31m${brokenImgs.length} broken img(s)\x1b[0m` : '') +
            (errors.length ? `  \x1b[31m${errors.length} console error(s): ${errors.map((e) => e.text).join(' | ')}\x1b[0m` : ''),
        );
        await page.close();
      }
    }
  }
} finally {
  await browser.close();
  if (server) server.kill();
}
if (failed) process.exit(1);
