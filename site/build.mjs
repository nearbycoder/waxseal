#!/usr/bin/env node
// Waxseal marketing site builder. No dependencies; Node 22 or later.
//
//   node build.mjs           build src/ → dist/ for production
//   node build.mjs --dev     build, serve on :4200, rebuild and reload on change
//   node build.mjs --serve   serve the existing dist/ the way GitHub Pages does (gzip, 404.html)
//
// Environment overrides (any mode): WAXSEAL_SITE_URL, WAXSEAL_BASE_PATH, PORT.

import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, createReadStream, watch, watchFile } from 'node:fs';
import { cp, mkdir, readFile, readdir, rename, rm, stat, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { dirname, extname, join, normalize, relative, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { gzipSync } from 'node:zlib';
import { processDemoMedia } from './lib/media.mjs';

const SITE = dirname(fileURLToPath(import.meta.url));
const SRC = join(SITE, 'src');
const DIST = join(SITE, 'dist');
const REPO = resolve(SITE, '..');
const PORT = Number(process.env.PORT || 4200);
const argv = new Set(process.argv.slice(2));

// Shared with the repository README and docs — regenerated via `cargo xtask screenshots`.
const SITE_SCREENSHOTS = [
  'library-light.png',
  'library-dark.png',
  'recording-light.png',
  'recording-dark.png',
  'transcript-light.png',
  'transcript-dark.png',
  'consulting-light.png',
  'consulting-dark.png',
  'search-light.png',
  'search-dark.png',
  'export-menu-light.png',
  'export-menu-dark.png',
  'templates-light.png',
  'templates-dark.png',
];

const log = (...a) => console.log('\x1b[2m[site]\x1b[0m', ...a);
const hash = (s) => createHash('sha256').update(s).digest('hex').slice(0, 10);
const sri = (s) => `sha384-${createHash('sha384').update(s).digest('base64')}`;

// ---------------------------------------------------------------------------
// Configuration

function trimSlash(s) {
  return String(s ?? '').replace(/\/+$/, '');
}

async function loadConfig({ dev }) {
  const raw = JSON.parse(await readFile(join(SRC, 'data/config.json'), 'utf8'));
  const env = process.env;
  const config = { ...raw };
  if (env.WAXSEAL_SITE_URL !== undefined) config.siteUrl = env.WAXSEAL_SITE_URL;
  if (env.WAXSEAL_BASE_PATH !== undefined) config.basePath = env.WAXSEAL_BASE_PATH;
  config.siteUrl = trimSlash(config.siteUrl);
  config.basePath = trimSlash(config.basePath);
  if (config.basePath && !config.basePath.startsWith('/')) config.basePath = '/' + config.basePath;
  config.repoUrl = trimSlash(config.repoUrl || `https://github.com/${config.releasesRepo}`);
  config.dev = !!dev;
  // The visit counter belongs to the public site only, not to dev builds or copies hosted elsewhere.
  if (config.dev || config.siteUrl !== trimSlash(raw.siteUrl)) config.counter = '';
  return config;
}

// ---------------------------------------------------------------------------
// Asset helpers

function minifyCss(css) {
  // Preserve quoted strings intact while stripping comments and collapsing whitespace outside them.
  let out = '';
  let i = 0;
  const len = css.length;
  while (i < len) {
    const ch = css[i];
    if (ch === '"' || ch === "'") {
      let j = i + 1;
      while (j < len && css[j] !== ch) {
        if (css[j] === '\\') j++;
        j++;
      }
      out += css.slice(i, Math.min(len, j + 1));
      i = j + 1;
    } else if (ch === '/' && css[i + 1] === '*') {
      const end = css.indexOf('*/', i + 2);
      i = end === -1 ? len : end + 2;
    } else {
      let j = i;
      while (j < len && css[j] !== '"' && css[j] !== "'" && !(css[j] === '/' && css[j + 1] === '*')) j++;
      out += css
        .slice(i, j)
        .replace(/\s+/g, ' ')
        .replace(/\s*([{};,])\s*/g, '$1')
        .replace(/;}/g, '}');
      i = j;
    }
  }
  return out.trim();
}

function minifyJs(js) {
  // Conservative: drop whole-line comments and indentation only.
  return js
    .replace(/^\s*\/\*[\s\S]*?\*\/\s*$/gm, '')
    .replace(/^\s*\/\/.*$/gm, '')
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
    .join('\n');
}

async function copyDir(from, to) {
  if (!existsSync(from)) return;
  await cp(from, to, { recursive: true, filter: (p) => !p.split(sep).pop().startsWith('.') });
}

async function readOptional(file) {
  try {
    return await readFile(file, 'utf8');
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// Build

async function build({ dev = false } = {}) {
  const t0 = performance.now();
  const config = await loadConfig({ dev });
  const release = JSON.parse(await readFile(join(SRC, 'data/release.json'), 'utf8'));
  const product = JSON.parse(await readFile(join(SRC, 'data/product.json'), 'utf8'));
  const out = `${DIST}.tmp-${process.pid}`;
  await rm(out, { recursive: true, force: true });
  await mkdir(join(out, 'assets'), { recursive: true });

  const url = (p = '/') => config.basePath + (p.startsWith('/') ? p : '/' + p);
  const abs = (p = '/') => config.siteUrl + (p.startsWith('/') ? p : '/' + p);
  const warnings = new Set();
  const warn = (m) => warnings.add(m);

  // Static assets, CSS, JS, and demo media processed in parallel.
  const assets = { js: {}, jsIntegrity: {} };
  const jsFiles = (await readdir(join(SRC, 'assets/js'))).filter((f) => f.endsWith('.js')).sort();
  if (jsFiles.length) await mkdir(join(out, 'assets/js'), { recursive: true });

  const [, , media, ogImages] = await Promise.all([
    Promise.all([
      ...['fonts', 'brand', 'icons', 'og'].map((dir) => copyDir(join(SRC, 'assets', dir), join(out, 'assets', dir))),
      copyDir(join(SRC, 'static'), out),
    ]),
    Promise.all([
      (async () => {
        const css = minifyCss(await readFile(join(SRC, 'assets/css/site.css'), 'utf8'));
        await writeFile(join(out, 'assets/site.css'), css);
        assets.css = `${url('/assets/site.css')}?v=${hash(css)}`;
        assets.cssIntegrity = sri(css);
      })(),
      ...jsFiles.map(async (f) => {
        const js = minifyJs(await readFile(join(SRC, 'assets/js', f), 'utf8'));
        await writeFile(join(out, 'assets/js', f), js);
        const key = f.replace(/\.js$/, '');
        assets.js[key] = `${url('/assets/js/' + f)}?v=${hash(js)}`;
        assets.jsIntegrity[key] = sri(js);
      }),
    ]),
    processDemoMedia({
      srcDir: join(REPO, 'docs/images'),
      outDir: join(out, 'assets/screens'),
      cacheDir: join(SITE, '.cache/media'),
      urlFor: (name) => url('/assets/screens/' + name),
      only: SITE_SCREENSHOTS,
      log: warn,
    }),
    existsSync(join(SRC, 'assets/og')) ? readdir(join(SRC, 'assets/og')).then((l) => new Set(l)) : Promise.resolve(new Set()),
  ]);

  const ctx = {
    config,
    release,
    product,
    assets,
    media,
    ogImages,
    dev,
    url,
    abs,
    warn,
    repo: REPO,
    src: SRC,
    year: new Date().getFullYear(),
    readRepoFile: (rel) => readOptional(join(REPO, rel)),
    readSrcFile: (rel) => readOptional(join(SRC, rel)),
  };

  const [{ renderPage }, pageFiles] = await Promise.all([
    import(pathToFileURL(join(SRC, 'templates/layout.mjs')).href),
    readdir(join(SRC, 'pages')).then((l) => l.filter((f) => f.endsWith('.mjs')).sort()),
  ]);
  const pageGroups = await Promise.all(
    pageFiles.map(async (f) => {
      const mod = await import(pathToFileURL(join(SRC, 'pages', f)).href);
      return [].concat(await mod.default(ctx));
    }),
  );
  const pages = pageGroups.flat();

  const renderedDocs = new Map();
  await Promise.all(
    pages.map(async (page) => {
      const html = renderPage(page, ctx);
      const file = page.output ?? (page.path === '/' ? 'index.html' : `${page.path.replace(/^\/|\/$/g, '')}/index.html`);
      const fullPath = join(out, file);
      renderedDocs.set(fullPath, html);
      await mkdir(dirname(fullPath), { recursive: true });
      await writeFile(fullPath, html);
    }),
  );

  // sitemap.xml and robots.txt
  const today = new Date().toISOString().slice(0, 10);
  const inSitemap = pages
    .filter((p) => p.sitemap !== false && !p.output)
    .sort((a, b) => (a.path === '/' ? -1 : b.path === '/' ? 1 : a.path.localeCompare(b.path)))
    .map((p) => ({ ...p, lastmod: /^\d{4}-\d{2}-\d{2}$/.test(p.lastmod ?? '') && p.lastmod <= today ? p.lastmod : null }));
  const sitemap = `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${inSitemap
  .map((p) => `  <url><loc>${abs(p.path)}</loc>${p.lastmod ? `<lastmod>${p.lastmod}</lastmod>` : ''}</url>`)
  .join('\n')}
</urlset>
`;
  await Promise.all([
    writeFile(join(out, 'sitemap.xml'), sitemap),
    writeFile(join(out, 'robots.txt'), `User-agent: *\nAllow: /\n\nSitemap: ${abs('/sitemap.xml')}\n`),
  ]);

  await checkLinks(out, config, warn, renderedDocs);

  await rm(DIST, { recursive: true, force: true });
  await rename(out, DIST);
  for (const w of warnings) log('\x1b[33mwarning\x1b[0m', w);
  log(`built ${pages.length} pages in ${Math.round(performance.now() - t0)} ms (base ${config.basePath || '/'})`);
  return { pages, warnings: [...warnings] };
}

// Every internal href/src in the built HTML must resolve to a file in dist,
// and every #fragment to an id on the target page.
async function checkLinks(out, config, warn, renderedDocs = new Map()) {
  const files = [];
  const walk = async (d) => {
    for (const e of await readdir(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) await walk(p);
      else files.push(p);
    }
  };
  await walk(out);
  const htmlFiles = files.filter((f) => f.endsWith('.html'));
  const ids = new Map();
  const docs = new Map();
  await Promise.all(
    htmlFiles.map(async (f) => {
      const html = renderedDocs.get(f) ?? (await readFile(f, 'utf8'));
      docs.set(f, html);
      const idSet = new Set();
      for (const m of html.matchAll(/\sid="([^"]+)"/g)) idSet.add(m[1]);
      ids.set(f, idSet);
    }),
  );
  const base = config.basePath;
  const resolveTarget = (pathname) => {
    if (base && !pathname.startsWith(base + '/') && pathname !== base) return null;
    let rel = decodeURIComponent(pathname.slice(base.length)) || '/';
    let p = join(out, rel);
    if (rel.endsWith('/')) p = join(p, 'index.html');
    return existsSync(p) ? p : null;
  };
  for (const [file, html] of docs) {
    const where = relative(out, file);
    const checkRef = (ref) => {
      if (/^(?:[a-z]+:|\/\/)/i.test(ref)) return;
      const [pathPart, frag] = ref.split('#');
      const pathname = pathPart.split('?')[0];
      const target = pathname ? resolveTarget(pathname) : file;
      if (!target) {
        warn(`broken link in ${where}: ${ref}`);
        return;
      }
      if (frag && target.endsWith('.html') && !ids.get(target)?.has(frag)) warn(`missing anchor in ${where}: ${ref}`);
    };
    for (const m of html.matchAll(/\s(?:href|src)="([^"]+)"/g)) checkRef(m[1]);
    for (const m of html.matchAll(/\ssrcset="([^"]+)"/g)) {
      for (const s of m[1].split(',')) checkRef(s.trim().split(/\s+/)[0]);
    }
  }
}

// ---------------------------------------------------------------------------
// Static server (dev and preview)

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.xml': 'application/xml; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
};
const COMPRESSIBLE = new Set(['.html', '.css', '.js', '.mjs', '.json', '.xml', '.txt', '.svg']);

const reloadClients = new Set();
const DEV_RELOAD_JS = `(()=>{const es=new EventSource('/__dev/events');es.onmessage=e=>{if(e.data==='reload')location.reload()};})();`;

function serve({ dev, basePath }) {
  const gzCache = new Map();
  const server = createServer(async (req, res) => {
    try {
      const u = new URL(req.url, 'http://localhost');
      if (dev && u.pathname === '/__dev/events') {
        res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store', connection: 'keep-alive' });
        res.write('retry: 500\n\n');
        reloadClients.add(res);
        req.on('close', () => reloadClients.delete(res));
        return;
      }
      if (dev && u.pathname === '/__dev/reload.js') {
        res.writeHead(200, { 'content-type': TYPES['.js'], 'cache-control': 'no-store' });
        return res.end(DEV_RELOAD_JS);
      }
      if (basePath && (u.pathname === '/' || u.pathname === basePath)) {
        res.writeHead(302, { location: basePath + '/' });
        return res.end();
      }
      if (basePath && !u.pathname.startsWith(basePath + '/')) return send404(res, dev);

      let rel = decodeURIComponent(u.pathname.slice(basePath.length));
      let file = normalize(join(DIST, rel));
      if (!file.startsWith(DIST)) return send404(res, dev);
      let st = await stat(file).catch(() => null);
      if (st?.isDirectory()) {
        if (!rel.endsWith('/')) {
          res.writeHead(301, { location: u.pathname + '/' + u.search });
          return res.end();
        }
        file = join(file, 'index.html');
        st = await stat(file).catch(() => null);
      }
      if (!st) return send404(res, dev);
      await sendFile(req, res, file, st, 200, dev, gzCache);
    } catch (err) {
      res.writeHead(500, { 'content-type': 'text/plain' });
      res.end(String(err?.stack ?? err));
    }
  });

  async function send404(res, dev) {
    const file = join(DIST, '404.html');
    const st = await stat(file).catch(() => null);
    if (!st) {
      res.writeHead(404, { 'content-type': 'text/plain' });
      return res.end('Not found');
    }
    return sendFile({ headers: {} }, res, file, st, 404, dev, gzCache);
  }

  server.listen(PORT, '127.0.0.1', () => {
    log(`serving ${dev ? 'dev build' : 'dist/'} at \x1b[1mhttp://localhost:${PORT}${basePath}/\x1b[0m`);
  });
  return server;
}

const MAX_GZ_CACHE = 256;
function cacheSet(map, key, val) {
  if (map.size >= MAX_GZ_CACHE) map.delete(map.keys().next().value);
  map.set(key, val);
}

async function sendFile(req, res, file, st, status, dev, gzCache) {
  const ext = extname(file).toLowerCase();
  const headers = {
    'content-type': TYPES[ext] ?? 'application/octet-stream',
    'cache-control': dev ? 'no-store' : 'max-age=600',
    'access-control-allow-origin': '*',
    'x-content-type-options': 'nosniff',
  };
  if (ext === '.html') {
    const key = `${file}:${st.mtimeMs}:${dev ? 1 : 0}`;
    let entry = gzCache.get(key);
    if (!entry) {
      let html = await readFile(file, 'utf8');
      if (dev) html = html.replace('</body>', '<script src="/__dev/reload.js"></script>\n</body>');
      const raw = Buffer.from(html);
      entry = { raw, gz: null };
      cacheSet(gzCache, key, entry);
    }
    return sendCachedBody(req, res, status, headers, entry);
  }
  if (COMPRESSIBLE.has(ext)) {
    const key = `${file}:${st.mtimeMs}`;
    let entry = gzCache.get(key);
    if (!entry) {
      entry = { raw: await readFile(file), gz: null };
      cacheSet(gzCache, key, entry);
    }
    return sendCachedBody(req, res, status, headers, entry);
  }
  headers['accept-ranges'] = 'bytes';
  res.writeHead(status, { ...headers, 'content-length': st.size });
  if (req.method === 'HEAD') return res.end();
  createReadStream(file).pipe(res);
}

function sendCachedBody(req, res, status, headers, entry) {
  const gzip = /\bgzip\b/.test(req.headers?.['accept-encoding'] ?? '');
  const data = gzip ? (entry.gz ??= gzipSync(entry.raw, { level: 9 })) : entry.raw;
  res.writeHead(status, {
    ...headers,
    ...(gzip ? { 'content-encoding': 'gzip', vary: 'Accept-Encoding' } : {}),
    'content-length': data.length,
  });
  res.end(req.method === 'HEAD' ? undefined : data);
}

// ---------------------------------------------------------------------------
// Dev: rebuild in a fresh child process on change (so edited templates reload),
// then tell open pages to reload.

function childBuild() {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [fileURLToPath(import.meta.url), '--build-dev'], { stdio: 'inherit' });
    child.on('exit', (code) => resolve(code === 0));
  });
}

async function dev() {
  const config = await loadConfig({ dev: true });
  const ok = await childBuild();
  if (!ok) log('initial build failed; fix the error and save to retry');
  serve({ dev: true, basePath: config.basePath });

  let timer = null;
  let building = false;
  let again = false;
  const rebuild = (why) => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (building) {
        again = true;
        return;
      }
      building = true;
      log(`change: ${why}`);
      const ok = await childBuild();
      building = false;
      if (ok) for (const c of reloadClients) c.write('data: reload\n\n');
      if (again) {
        again = false;
        rebuild('queued change');
      }
    }, 120);
  };

  watch(SRC, { recursive: true }, (_e, f) => f && !f.split(sep).some((s) => s.startsWith('.')) && rebuild(`src/${f}`));
  watch(join(SITE, 'lib'), { recursive: true }, (_e, f) => rebuild(`lib/${f}`));
  watch(fileURLToPath(import.meta.url), () => rebuild('build.mjs'));
  for (const rel of ['CHANGELOG.md', 'docs/legal/consent-guide.md', 'THIRD_PARTY_NOTICES.md']) {
    watchFile(join(REPO, rel), { interval: 1000 }, (cur, prev) => {
      if (cur.mtimeMs !== prev.mtimeMs) rebuild(rel);
    });
  }
}

// ---------------------------------------------------------------------------

if (argv.has('--dev')) {
  await dev();
} else if (argv.has('--serve')) {
  if (!existsSync(DIST)) {
    console.error('dist/ does not exist; run `npm run build` first');
    process.exit(1);
  }
  const config = await loadConfig({ dev: false });
  serve({ dev: false, basePath: config.basePath });
} else {
  try {
    await build({ dev: argv.has('--build-dev') });
  } catch (err) {
    console.error(err);
    process.exit(1);
  }
}
