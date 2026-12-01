// Small HTML helpers shared by every page template.

export const esc = (s) =>
  String(s ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');

/** US$79, US$99.50; other currencies via Intl. */
export function money(cents, currency = 'usd') {
  const amount = cents / 100;
  if (String(currency).toLowerCase() === 'usd') {
    return `US$${Number.isInteger(amount) ? amount : amount.toFixed(2)}`;
  }
  return new Intl.NumberFormat('en-US', { style: 'currency', currency: String(currency).toUpperCase() }).format(amount);
}

/** Launch price with the regular price struck through (when launch pricing is on). */
export function priceTag(product, { cls = '' } = {}) {
  const now = money(product.launchPricing ? product.priceCents : product.regularPriceCents, product.currency);
  const was = product.launchPricing
    ? ` <s class="price-was"><span class="vh">regular price </span>${money(product.regularPriceCents, product.currency)}</s>`
    : '';
  return `<span class="price ${cls}"><span class="price-now">${now}</span>${was}</span>`;
}

export const currentPrice = (product) =>
  money(product.launchPricing ? product.priceCents : product.regularPriceCents, product.currency);

/** Section label: “§ 2 · Privacy”. */
export function kicker(sect, label, { id } = {}) {
  return `<p class="kicker"${id ? ` id="${id}"` : ''}>${sect ? `<span class="kicker-sect">§ ${sect}</span>` : ''}<span class="kicker-label">${label}</span></p>`;
}

const ICONS = {
  arrow: '<path d="M4 12h15M13 6l6 6-6 6"/>',
  down: '<path d="M12 4v14M6 12l6 6 6-6M5 21h14"/>',
  external: '<path d="M14 5h5v5M19 5l-8 8M18 14v5H5V6h5"/>',
  copy: '<rect x="8" y="8" width="11" height="11" rx="1"/><path d="M5 15V5h10"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  pause: '<path d="M9 6v12M15 6v12"/>',
  play: '<path d="M8 5.5v13l11-6.5z"/>',
  menu: '<path d="M4 8h16M4 16h16"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  open: '<path d="M14 4h6v6M20 4l-9 9M19 14v6H4V5h6"/>',
  theme:
    '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor" stroke="none"/>',
  lock: '<rect x="5" y="11" width="14" height="9" rx="1"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
};

export function icon(name, { cls = 'icon', size = 20 } = {}) {
  return `<svg class="${cls}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${ICONS[name] ?? ''}</svg>`;
}

/** The wax seal mark as an image (an <img> avoids duplicate SVG gradient ids). */
export function seal(ctx, { size = 64, cls = 'seal', alt = '' } = {}) {
  return `<img class="${cls}" src="${ctx.url('/assets/brand/waxseal-mark.svg')}" width="${size}" height="${size}" alt="${esc(alt)}" decoding="async">`;
}

/**
 * Responsive, optionally theme-aware screenshot.
 * `dark` names a second image used when the dark theme is active.
 */
export function picture(ctx, name, { alt, sizes, eager = false, dark, cls = '' }) {
  const m = ctx.media[name];
  if (!m) {
    ctx.warn(`missing demo image ${name}`);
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
  return fill(release.downloadBase) + fill(file.file);
}

export function releasePage(ctx) {
  return ctx.release.releasePage
    .replaceAll('{repo}', ctx.config.releasesRepo)
    .replaceAll('{version}', ctx.release.version);
}

export const fileName = (ctx, file) => file.file.replaceAll('{version}', ctx.release.version);

export function formatBytes(n) {
  if (!n) return '';
  const mb = n / 1024 / 1024;
  return mb >= 10 ? `${Math.round(mb)} MB` : `${mb.toFixed(1)} MB`;
}

export function formatDate(iso) {
  if (!iso) return '';
  if (/^\d{4}-\d{2}$/.test(iso)) {
    const d = new Date(`${iso}-01T00:00:00Z`);
    return d.toLocaleDateString('en-US', { year: 'numeric', month: 'long', timeZone: 'UTC' });
  }
  const d = new Date(`${iso}T00:00:00Z`);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString('en-US', { year: 'numeric', month: 'long', day: 'numeric', timeZone: 'UTC' });
}
