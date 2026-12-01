// Demo media pipeline: src/assets/demo/*.png → responsive WebP variants in dist.
//
// Derivatives are cached in site/.cache/media keyed by the source file's hash, so
// a rebuild only encodes new or changed images. Encoding uses `cwebp` when it is
// installed, then `ffmpeg`; if neither exists the original PNG is published as-is
// (the build never fails because of a missing tool or a missing file).

import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { copyFile, mkdir, readFile, readdir } from 'node:fs/promises';
import { basename, extname, join } from 'node:path';
import { promisify } from 'node:util';

const run = promisify(execFile);
const WIDTHS = [480, 640, 800, 960, 1280, 1600, 2000, 2560];
const QUALITY = 82;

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
export async function processDemoMedia({ srcDir, outDir, cacheDir, urlFor, log = () => {} }) {
  const manifest = {};
  if (!existsSync(srcDir)) return manifest;
  await mkdir(outDir, { recursive: true });
  await mkdir(cacheDir, { recursive: true });
  const encoder = await detectEncoder();
  let warned = false;
  // Files rendered by scripts/placeholders.mjs are listed with their hashes; flag any still in use.
  let placeholders = {};
  try {
    placeholders = JSON.parse(await readFile(join(srcDir, '.placeholders.json'), 'utf8'));
  } catch {
    /* no ledger */
  }
  const stillPlaceholder = [];

  for (const name of (await readdir(srcDir)).sort()) {
    const ext = extname(name).toLowerCase();
    const stem = basename(name, extname(name));
    const file = join(srcDir, name);

    if (placeholders[name]) {
      const digest = createHash('sha256').update(await readFile(file)).digest('hex');
      if (digest === placeholders[name]) stillPlaceholder.push(name);
    }

    if (ext === '.mp4' || ext === '.webm') {
      const buf = await readFile(file);
      const hash = createHash('sha1').update(buf).digest('hex').slice(0, 10);
      await copyFile(file, join(outDir, name));
      manifest[name] = {
        kind: 'video',
        src: `${urlFor(name)}?v=${hash}`,
        type: ext === '.mp4' ? 'video/mp4' : 'video/webm',
        bytes: buf.length,
      };
      continue;
    }
    if (!['.png', '.jpg', '.jpeg', '.webp'].includes(ext)) continue;

    const buf = await readFile(file);
    const size = pngSize(buf) ?? jpegSize(buf);
    const hash = createHash('sha1').update(buf).digest('hex').slice(0, 12);
    const entry = { kind: 'image', width: size?.width ?? 2560, height: size?.height ?? 1600, variants: [] };

    if (encoder && size && ext !== '.webp') {
      const widths = WIDTHS.filter((w) => w < size.width);
      widths.push(Math.min(size.width, WIDTHS[WIDTHS.length - 1]));
      for (const w of [...new Set(widths)]) {
        const cached = join(cacheDir, `${hash}-${w}-q${QUALITY}.webp`);
        if (!existsSync(cached)) {
          try {
            await encodeWebp(encoder, file, cached, w);
          } catch (err) {
            log(`media: could not encode ${name} at ${w}px (${err.message.split('\n')[0]})`);
            continue;
          }
        }
        const outName = `${stem}-${w}.webp`;
        await copyFile(cached, join(outDir, outName));
        entry.variants.push({ width: w, url: `${urlFor(outName)}?v=${hash}` });
      }
    }

    if (entry.variants.length) {
      const fallback = entry.variants.find((v) => v.width >= 1280) ?? entry.variants[entry.variants.length - 1];
      entry.src = fallback.url;
    } else {
      if (!encoder && !warned) {
        log('media: no WebP encoder (cwebp or ffmpeg) found; publishing original images');
        warned = true;
      }
      await copyFile(file, join(outDir, name));
      entry.src = `${urlFor(name)}?v=${hash}`;
    }
    manifest[name] = entry;
  }
  if (stillPlaceholder.length) log(`demo: ${stillPlaceholder.length} placeholder asset(s) still in use (${stillPlaceholder.join(', ')})`);
  return manifest;
}
