#!/usr/bin/env node
// Run Lighthouse (performance, accessibility, best practices, SEO) on the built site,
// mobile and desktop, and print a score table. Reports go to review/lighthouse/.
// Serves dist/ itself on :4200 (GitHub Pages-like: gzip, 404.html) unless a server is up.
//
//   node scripts/lighthouse.mjs                    home, privacy, consent, changelog
//   node scripts/lighthouse.mjs / /privacy/        specific pages
//   LIGHTHOUSE_VERSION=13.6.0 node scripts/lighthouse.mjs

import { execFile, spawn } from 'node:child_process';
import { mkdir, readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { findChrome } from './lib/chrome.mjs';

const run = promisify(execFile);
const SITE = join(dirname(fileURLToPath(import.meta.url)), '..');
const OUT = join(SITE, 'review/lighthouse');
const PORT = Number(process.env.PORT || 4200);
const VERSION = process.env.LIGHTHOUSE_VERSION || '13.6.0';
const config = JSON.parse(await readFile(join(SITE, 'src/data/config.json'), 'utf8'));
const basePath = process.env.WAXSEAL_BASE_PATH ?? config.basePath;
const ORIGIN = `http://localhost:${PORT}`;
const pages = process.argv.slice(2).filter((a) => a.startsWith('/'));
if (!pages.length) pages.push('/', '/privacy/', '/consent/', '/changelog/');
const CATEGORIES = ['performance', 'accessibility', 'best-practices', 'seo'];

async function up() {
  try {
    await fetch(`${ORIGIN}${basePath}/`);
    return true;
  } catch {
    return false;
  }
}

let server = null;
if (!(await up())) {
  server = spawn(process.execPath, [join(SITE, 'build.mjs'), '--serve'], { stdio: 'ignore' });
  for (let i = 0; i < 50 && !(await up()); i++) await new Promise((r) => setTimeout(r, 100));
}
await mkdir(OUT, { recursive: true });

const rows = [];
let worst = 100;
try {
  for (const path of pages) {
    for (const ff of ['mobile', 'desktop']) {
      const slug = path === '/' ? 'home' : path.replace(/^\/|\/$/g, '').replace(/\//g, '-');
      const report = join(OUT, `${slug}-${ff}.json`);
      const args = [
        '--yes',
        `lighthouse@${VERSION}`,
        `${ORIGIN}${basePath}${path}`,
        '--quiet',
        '--output=json',
        `--output-path=${report}`,
        `--only-categories=${CATEGORIES.join(',')}`,
        '--chrome-flags=--headless=new',
        ...(ff === 'desktop' ? ['--preset=desktop'] : []),
      ];
      const env = { ...process.env };
      const chrome = findChrome();
      if (chrome && !env.CHROME_PATH) env.CHROME_PATH = chrome;
      await run('npx', args, { env, maxBuffer: 64 * 1024 * 1024 });
      const lhr = JSON.parse(await readFile(report, 'utf8'));
      const scores = CATEGORIES.map((c) => Math.round(lhr.categories[c].score * 100));
      worst = Math.min(worst, ...scores);
      const failing = Object.values(lhr.audits)
        .filter((a) => a.score !== null && a.score < 1 && ['binary', 'numeric', 'metricSavings'].includes(a.scoreDisplayMode))
        .filter((a) => Object.values(lhr.categories).some((cat) => cat.auditRefs.some((r) => r.id === a.id && r.weight > 0)))
        .map((a) => a.id);
      rows.push({ path, ff, scores, lcp: lhr.audits['largest-contentful-paint'].displayValue, cls: lhr.audits['cumulative-layout-shift'].displayValue, failing });
      console.log(`${path.padEnd(14)} ${ff.padEnd(8)} ${scores.map((s) => String(s).padStart(4)).join('')}   LCP ${lhr.audits['largest-contentful-paint'].displayValue}  CLS ${lhr.audits['cumulative-layout-shift'].displayValue}${failing.length ? `  weighted audits below 100: ${failing.join(', ')}` : ''}`);
    }
  }
} finally {
  if (server) server.kill();
}

console.log(`\n${'page'.padEnd(14)} ${'device'.padEnd(8)} perf a11y  bp  seo`);
for (const r of rows) console.log(`${r.path.padEnd(14)} ${r.ff.padEnd(8)} ${r.scores.map((s) => String(s).padStart(4)).join('')}`);
console.log(`\nlowest score: ${worst}. Reports: review/lighthouse/`);
process.exitCode = worst >= 95 ? 0 : 1;
