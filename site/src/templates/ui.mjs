// Small HTML helpers shared by every page template.

const ESC_MAP = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' };
export const esc = (s) => String(s ?? '').replace(/[&<>"]/g, (ch) => ESC_MAP[ch]);

/** Section label: “§ 2 · Privacy”. */
export function kicker(sect, label, { id } = {}) {
  return `<p class="kicker"${id ? ` id="${id}"` : ''}>${sect ? `<span class="kicker-sect">§&nbsp;${sect}</span>` : ''}<span class="kicker-label">${label}</span></p>`;
}

const ICONS = {
  arrow: '<path d="M4 12h15M13 6l6 6-6 6"/>',
  down: '<path d="M12 4v14M6 12l6 6 6-6M5 21h14"/>',
  external: '<path d="M14 5h5v5M19 5l-8 8M18 14v5H5V6h5"/>',
  copy: '<rect x="8" y="8" width="11" height="11" rx="1"/><path d="M5 15V5h10"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  menu: '<path d="M4 8h16M4 16h16"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  open: '<path d="M14 4h6v6M20 4l-9 9M19 14v6H4V5h6"/>',
  theme:
    '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor" stroke="none"/>',
  coffee: '<path d="M4 9h13v7a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4zM17 10h1a3 3 0 0 1 0 6h-1M8 3v2M13 3v2"/>',
  lock: '<rect x="5" y="11" width="14" height="9" rx="1"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
  code: '<path d="M8 8l-4 4 4 4M16 8l4 4-4 4M13.5 5l-3 14"/>',
  github:
    '<path fill="currentColor" stroke="none" d="M12 2.2A9.8 9.8 0 0 0 8.9 21.3c.49.09.67-.21.67-.47v-1.66c-2.73.59-3.3-1.31-3.3-1.31-.45-1.14-1.09-1.44-1.09-1.44-.89-.61.07-.6.07-.6.99.07 1.51 1.01 1.51 1.01.87 1.5 2.3 1.07 2.86.82.09-.64.34-1.07.62-1.31-2.18-.25-4.47-1.09-4.47-4.85 0-1.07.38-1.95 1.01-2.64-.1-.25-.44-1.25.1-2.6 0 0 .83-.26 2.71 1.01a9.4 9.4 0 0 1 4.94 0c1.88-1.27 2.71-1.01 2.71-1.01.54 1.35.2 2.35.1 2.6.63.69 1.01 1.57 1.01 2.64 0 3.77-2.29 4.6-4.48 4.84.35.31.67.91.67 1.84v2.73c0 .26.18.57.68.47A9.8 9.8 0 0 0 12 2.2Z"/>',
};

export function icon(name, { cls = 'icon', size = 20 } = {}) {
  return `<svg class="${cls}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${ICONS[name] ?? ''}</svg>`;
}

/** The wax seal mark as an image (an <img> avoids duplicate SVG gradient ids). */
export function seal(ctx, { size = 64, cls = 'seal', alt = '' } = {}) {
  return `<img class="${cls}" src="${ctx.url('/assets/brand/waxseal-mark.svg')}" width="${size}" height="${size}" alt="${esc(alt)}" decoding="async">`;
}

/**
 * Responsive, theme-aware real application screenshot.
 * `dark` names the matching dark-theme capture from docs/images/.
 */
export function picture(ctx, name, { alt, sizes, eager = false, dark, cls = '' }) {
  const m = ctx.media[name];
  if (!m) {
    ctx.warn(`missing screenshot ${name}`);
    return `<div class="media-missing ${cls}" role="img" aria-label="${esc(alt)}"><span>${esc(name)}</span></div>`;
  }
  const srcset = (x) => (x.variants?.length ? x.variants.map((v) => `${v.url} ${v.width}w`).join(', ') : '');
  const d = dark && ctx.media[dark];
  const source =
    d && srcset(d)
      ? `<source media="(prefers-color-scheme: dark)" srcset="${srcset(d)}" sizes="${sizes}" data-dark-source>`
      : d
        ? `<source media="(prefers-color-scheme: dark)" srcset="${d.src}" data-dark-source>`
        : '';
  const set = srcset(m);
  return `<picture class="${cls}">${source}<img src="${m.src}"${set ? ` srcset="${set}" sizes="${sizes}"` : ''} width="${m.width}" height="${m.height}" alt="${esc(alt)}" ${eager ? 'fetchpriority="high"' : 'loading="lazy"'} decoding="async"></picture>`;
}

/** Figure numbering in order of appearance on a page. */
export function figureCounter() {
  let n = 0;
  return () => ++n;
}

export function downloadUrl(ctx, file) {
  const { release, config } = ctx;
  const fill = (s) => s.replaceAll('{repo}', config.releasesRepo).replaceAll('{version}', release.version);
  return fill(release.downloadBase) + fill(typeof file === 'string' ? file : file.file);
}

export function checksumsUrl(ctx) {
  return downloadUrl(ctx, ctx.release.checksumsFile ?? 'SHA256SUMS');
}

export function releasePage(ctx) {
  return ctx.release.releasePage
    .replaceAll('{repo}', ctx.config.releasesRepo)
    .replaceAll('{version}', ctx.release.version);
}

export function repoUrl(ctx, subpath = '') {
  const base = ctx.config.repoUrl || `https://github.com/${ctx.config.releasesRepo}`;
  return subpath ? `${base}/${subpath.replace(/^\/+/, '')}` : base;
}

export const fileName = (ctx, file) => file.file.replaceAll('{version}', ctx.release.version);

export function formatBytes(n) {
  if (!n) return '';
  const mb = n / 1024 / 1024;
  return mb >= 10 ? `${Math.round(mb)} MB` : `${mb.toFixed(1)} MB`;
}

const DATE_FMT_MONTH = new Intl.DateTimeFormat('en-US', { year: 'numeric', month: 'long', timeZone: 'UTC' });
const DATE_FMT_FULL = new Intl.DateTimeFormat('en-US', { year: 'numeric', month: 'long', day: 'numeric', timeZone: 'UTC' });

export function formatDate(iso) {
  if (!iso) return '';
  if (/^\d{4}-\d{2}$/.test(iso)) {
    return DATE_FMT_MONTH.format(new Date(`${iso}-01T00:00:00Z`));
  }
  const d = new Date(`${iso}T00:00:00Z`);
  if (Number.isNaN(d.getTime())) return iso;
  return DATE_FMT_FULL.format(d);
}
