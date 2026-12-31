#!/usr/bin/env node
// Check the built site in dist/ against the site's rules:
//  - every page: lang, one <h1>, title, description, canonical under siteUrl, CSP,
//    Open Graph and Twitter tags, an og:image that exists, valid JSON-LD
//  - every internal href/src/srcset resolves under the base path; #fragments exist
//  - zero third-party scripts, styles or fonts anywhere, apart from our own visit counter
//  - sitemap.xml lists only pages that exist
//   node scripts/check.mjs             rules above
//   node scripts/check.mjs --validate  also run html-validate (via npx)

import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { readFile, readdir } from 'node:fs/promises';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const SITE = join(dirname(fileURLToPath(import.meta.url)), '..');
const DIST = join(SITE, 'dist');
const config = JSON.parse(await readFile(join(SITE, 'src/data/config.json'), 'utf8'));
const siteUrl = (process.env.WAXSEAL_SITE_URL ?? config.siteUrl).replace(/\/+$/, '');
const base = (process.env.WAXSEAL_BASE_PATH ?? config.basePath).replace(/\/+$/, '');

if (!existsSync(DIST)) {
  console.error('dist/ not found; run `npm run build` first');
  process.exit(1);
}

const errors = [];
const fail = (file, msg) => errors.push(`${relative(DIST, file)}: ${msg}`);

async function walk(dir, out = []) {
  for (const e of await readdir(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) await walk(p, out);
    else out.push(p);
  }
  return out;
}

const files = await walk(DIST);
const html = files.filter((f) => f.endsWith('.html'));
const docs = new Map();
const idsByFile = new Map();
await Promise.all(
  html.map(async (f) => {
    const src = await readFile(f, 'utf8');
    docs.set(f, src);
    idsByFile.set(f, new Set([...src.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1])));
  }),
);

function resolveLocal(pathname) {
  if (base && !pathname.startsWith(base + '/')) return null;
  let rel = decodeURIComponent(pathname.slice(base.length)) || '/';
  let p = join(DIST, rel);
  if (rel.endsWith('/')) p = join(p, 'index.html');
  return existsSync(p) ? p : null;
}

const metaReCache = new Map();
const meta = (src, attr, name) => {
  const key = `${attr}:${name}`;
  let re = metaReCache.get(key);
  if (!re) {
    re = new RegExp(`<meta ${attr}="${name}" content="([^"]*)"`);
    metaReCache.set(key, re);
  }
  const m = src.match(re);
  return m ? m[1] : null;
};

for (const [file, src] of docs) {
  const isNotFound = file.endsWith('404.html');
  if (!/<html lang="[a-z-]+"/.test(src)) fail(file, 'missing <html lang>');
  const h1 = (src.match(/<h1[\s>]/g) || []).length;
  if (h1 !== 1) fail(file, `expected one <h1>, found ${h1}`);
  if (!/<title>[^<]{10,}<\/title>/.test(src)) fail(file, 'missing or short <title>');
  const desc = meta(src, 'name', 'description');
  if (!desc || desc.length < 50 || desc.length > 170) fail(file, `meta description length ${desc?.length ?? 0} (want 50–170)`);
  const canonical = (src.match(/<link rel="canonical" href="([^"]+)"/) || [])[1];
  if (!canonical || !canonical.startsWith(siteUrl + '/')) fail(file, `canonical ${canonical} is not under ${siteUrl}/`);
  if (!/http-equiv="Content-Security-Policy"/.test(src)) fail(file, 'missing Content-Security-Policy');
  for (const [attr, name] of [['property', 'og:title'], ['property', 'og:description'], ['property', 'og:url'], ['property', 'og:image'], ['name', 'twitter:card']]) {
    if (!meta(src, attr, name)) fail(file, `missing ${name}`);
  }
  const og = meta(src, 'property', 'og:image');
  if (og) {
    if (!og.startsWith(siteUrl + '/')) fail(file, `og:image ${og} is not under ${siteUrl}/`);
    else if (!existsSync(join(DIST, og.slice(siteUrl.length)))) fail(file, `og:image file missing: ${og}`);
  }
  for (const m of src.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)) {
    try {
      JSON.parse(m[1]);
    } catch (e) {
      fail(file, `invalid JSON-LD: ${e.message}`);
    }
  }

  // Zero third-party resources anywhere, apart from our own visit counter
  for (const m of src.matchAll(/<(script|link|img|source|video|iframe)\b[^>]*\s(?:src|href|srcset)="(https?:)?\/\/([^/"]+)/g)) {
    if (m[1] === 'link' && /rel="(canonical|alternate)"/.test(m[0])) continue;
    if (m[1] === 'script' && config.counter && src.startsWith(config.counter + '"', m.index + m[0].indexOf('src="') + 5)) continue;
    fail(file, `third-party ${m[1]} from ${m[3]}`);
  }

  // Internal links and fragments
  const refs = [...src.matchAll(/\s(?:href|src)="([^"]+)"/g)].map((m) => m[1]);
  for (const m of src.matchAll(/\ssrcset="([^"]+)"/g)) refs.push(...m[1].split(',').map((s) => s.trim().split(/\s+/)[0]));
  for (const ref of refs) {
    if (!ref || /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(ref)) continue;
    const [pathPart, frag] = ref.split('#');
    const pathname = pathPart.split('?')[0];
    if (pathname && !pathname.startsWith(base + '/') && !isNotFound) {
      fail(file, `link without base path: ${ref}`);
      continue;
    }
    const target = pathname ? resolveLocal(pathname) : file;
    if (!target) fail(file, `broken link: ${ref}`);
    else if (frag && target.endsWith('.html') && !idsByFile.get(target)?.has(frag)) fail(file, `missing anchor: ${ref}`);
  }
}

// Scripts and styles must never reach any third-party host.
for (const f of files.filter((f) => f.endsWith('.js'))) {
  const js = await readFile(f, 'utf8');
  for (const m of js.matchAll(/https?:\/\/([a-z0-9.-]+)/gi)) {
    fail(f, `script references ${m[0]}`);
  }
}
for (const f of files.filter((f) => f.endsWith('.css'))) {
  const css = await readFile(f, 'utf8');
  if (/url\(\s*["']?(https?:)?\/\//.test(css) || /@import/.test(css)) fail(f, 'stylesheet loads a remote resource');
}

// Sitemap
const sitemap = await readFile(join(DIST, 'sitemap.xml'), 'utf8');
for (const [, loc] of sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)) {
  if (!loc.startsWith(siteUrl + '/')) errors.push(`sitemap.xml: ${loc} is not under ${siteUrl}/`);
  else if (!resolveLocal(new URL(loc).pathname)) errors.push(`sitemap.xml: ${loc} does not exist`);
}

if (process.argv.includes('--validate')) {
  try {
    await promisify(execFile)(
      'npx',
      ['--yes', 'html-validate@11.28.0', '--config', join(SITE, 'scripts/html-validate.json'), join(DIST, '**/*.html')],
      { maxBuffer: 16 * 1024 * 1024 },
    );
    console.log('html-validate: no problems');
  } catch (err) {
    errors.push(`html-validate:\n${err.stdout || err.message}`);
  }
}

if (errors.length) {
  console.error(errors.map((e) => `✗ ${e}`).join('\n'));
  console.error(`\n${errors.length} problem(s)`);
  process.exit(1);
}
console.log(`check: ${html.length} pages, ${files.length} files: all rules pass`);
