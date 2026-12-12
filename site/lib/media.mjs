// Screenshot media pipeline: ../docs/images/*.png → responsive WebP variants in dist.
//
// Derivatives are cached in site/.cache/media keyed by the source file's hash, so
// a rebuild only encodes new or changed images. Encoding uses `cwebp` when it is
// installed, then `ffmpeg`; if neither exists the original PNG is published as-is.

import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { copyFile, mkdir, readFile, readdir } from 'node:fs/promises';
import { availableParallelism } from 'node:os';
import { basename, extname, join } from 'node:path';
import { promisify } from 'node:util';

const run = promisify(execFile);
const WIDTHS = [480, 640, 800, 960, 1280, 1600, 1960];
const QUALITY = 84;

async function runPool(items, concurrency, fn) {
  let next = 0;
  const workers = Array.from({ length: Math.min(concurrency, items.length) }, async () => {
    while (next < items.length) {
      const idx = next++;
      await fn(items[idx], idx);
    }
  });
  await Promise.all(workers);
}

async function which(cmd) {
  try {
    await run(process.platform === 'win32' ? 'where' : 'which', [cmd]);
    return true;
  } catch {
    return false;
  }
}

function pngSize(buf) {
  if (buf.length < 24 || buf.readUInt32BE(0) !== 0x89504e47) return null;
  return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
}

function jpegSize(buf) {
  if (buf[0] !== 0xff || buf[1] !== 0xd8) return null;
  let o = 2;
  while (o < buf.length) {
    if (buf[o] !== 0xff) return null;
    const marker = buf[o + 1];
    const len = buf.readUInt16BE(o + 2);
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
      return { height: buf.readUInt16BE(o + 5), width: buf.readUInt16BE(o + 7) };
    }
    o += 2 + len;
  }
  return null;
}

let encoderPromise;
function detectEncoder() {
  encoderPromise ??= (async () => {
    if (process.env.WAXSEAL_NO_ENCODE) return null;
    if (await which('cwebp')) return 'cwebp';
    if (await which('ffmpeg')) return 'ffmpeg';
    return null;
  })();
  return encoderPromise;
}

async function encodeWebp(encoder, input, output, width) {
  if (encoder === 'cwebp') {
    await run('cwebp', ['-quiet', '-q', String(QUALITY), '-m', '6', '-sharp_yuv', '-resize', String(width), '0', input, '-o', output]);
  } else {
    await run('ffmpeg', ['-loglevel', 'error', '-y', '-i', input, '-vf', `scale=${width}:-2:flags=lanczos`, '-c:v', 'libwebp', '-quality', String(QUALITY), output]);
  }
}

/**
 * @returns {Promise<Record<string, any>>} manifest keyed by source file name
 */
export async function processDemoMedia({ srcDir, outDir, cacheDir, urlFor, only = null, log = () => {} }) {
  const manifest = {};
  if (!existsSync(srcDir)) return manifest;
  await mkdir(outDir, { recursive: true });
  await mkdir(cacheDir, { recursive: true });
  const encoder = await detectEncoder();
  let warned = false;
  const allow = only ? new Set(only) : null;
  const names = (await readdir(srcDir))
    .sort()
    .filter((name) => (!allow || allow.has(name)) && ['.png', '.jpg', '.jpeg', '.webp'].includes(extname(name).toLowerCase()));

  const items = await Promise.all(
    names.map(async (name) => {
      const ext = extname(name).toLowerCase();
      const stem = basename(name, extname(name));
      const file = join(srcDir, name);
      const buf = await readFile(file);
      const size = pngSize(buf) ?? jpegSize(buf);
      const hash = createHash('sha1').update(buf).digest('hex').slice(0, 12);
      const entry = { kind: 'image', width: size?.width ?? 1960, height: size?.height ?? 1360, variants: [] };
      const widths =
        encoder && size && ext !== '.webp'
          ? [...new Set([...WIDTHS.filter((w) => w < size.width), Math.min(size.width, WIDTHS[WIDTHS.length - 1])])]
          : [];
      return { name, stem, file, hash, entry, widths };
    }),
  );

  // Encode & copy responsive variants concurrently with a bounded worker pool.
  const jobs = [];
  for (const item of items) {
    for (const w of item.widths) jobs.push({ item, w });
  }
  const concurrency = Math.max(1, Math.min(availableParallelism?.() ?? 4, 6));
  await runPool(jobs, concurrency, async ({ item, w }) => {
    const cached = join(cacheDir, `${item.hash}-${w}-q${QUALITY}.webp`);
    if (!existsSync(cached)) {
      try {
        await encodeWebp(encoder, item.file, cached, w);
      } catch (err) {
        log(`media: could not encode ${item.name} at ${w}px (${err.message.split('\n')[0]})`);
        return;
      }
    }
    const outName = `${item.stem}-${w}.webp`;
    await copyFile(cached, join(outDir, outName));
    item.entry.variants.push({ width: w, url: `${urlFor(outName)}?v=${item.hash}` });
  });

  await Promise.all(
    items.map(async (item) => {
      item.entry.variants.sort((a, b) => a.width - b.width);
      if (item.entry.variants.length) {
        const fallback = item.entry.variants.find((v) => v.width >= 1280) ?? item.entry.variants[item.entry.variants.length - 1];
        item.entry.src = fallback.url;
      } else {
        if (!encoder && !warned) {
          log('media: no WebP encoder (cwebp or ffmpeg) found; publishing original images');
          warned = true;
        }
        await copyFile(item.file, join(outDir, item.name));
        item.entry.src = `${urlFor(item.name)}?v=${item.hash}`;
      }
    }),
  );

  for (const item of items) manifest[item.name] = item.entry;
  return manifest;
}
