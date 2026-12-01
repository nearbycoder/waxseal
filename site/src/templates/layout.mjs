// Page shell: <head> (meta, CSP, social cards, JSON-LD), header, footer.

import { createHash } from 'node:crypto';
import { esc, icon, seal, releasePage } from './ui.mjs';

// Runs before first paint: theme preference, platform for the download buttons,
// and whether this is a return from checkout. Its hash is allowed by the CSP.
const HEAD_SCRIPT =
  "(function(){var d=document.documentElement;d.classList.add('js');" +
  "try{var t=localStorage.getItem('waxseal-theme');if(t==='light'||t==='dark')d.setAttribute('data-theme',t)}catch(e){}" +
  "var n=navigator,u=n.userAgent,p=(n.userAgentData&&n.userAgentData.platform)||n.platform||'',o='other';" +
  "if(/Android|iPhone|iPad|iPod/i.test(u)||(/Mac/.test(p)&&n.maxTouchPoints>1))o='mobile';" +
  "else if(/Mac/i.test(p))o='macos';else if(/Win/i.test(p))o='windows';" +
  "else if(/Linux|X11/i.test(p)&&!/CrOS/.test(u))o='linux';d.setAttribute('data-os',o);" +
  "var pi=/[?&]payment_intent=/.test(location.search);if(!pi)try{pi=!!sessionStorage.getItem('waxseal-pi')}catch(e){}" +
  "if(pi)d.classList.add('has-pi')})();";

const HEAD_SCRIPT_HASH = `sha256-${createHash('sha256').update(HEAD_SCRIPT).digest('base64')}`;

function contentSecurityPolicy(page, ctx) {
  const api = ctx.config.apiBase ? new URL(ctx.config.apiBase).origin : '';
  if (page.stripe) {
    // Stripe.js needs frames, connections and images on Stripe's own hosts; restrict
    // scripts to this site and Stripe, and leave the rest to Stripe's documented needs.
    return [
      `script-src 'self' '${HEAD_SCRIPT_HASH}' https://js.stripe.com https://*.js.stripe.com`,
      "object-src 'none'",
      "base-uri 'self'",
      "form-action 'self'",
    ].join('; ');
  }
  return [
    "default-src 'self'",
    `script-src 'self' '${HEAD_SCRIPT_HASH}'`,
    "style-src 'self'",
    "img-src 'self' data:",
    "font-src 'self'",
    "media-src 'self'",
    `connect-src 'self'${api ? ' ' + api : ''}`,
    "frame-src 'none'",
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'self'",
  ].join('; ');
}

const NAV = [
  ['features', 'Features'],
  ['privacy', 'Privacy'],
  ['professions', 'Professions'],
  ['pricing', 'Pricing'],
  ['faq', 'FAQ'],
  ['download', 'Download'],
];

function header(page, ctx) {
  const { url } = ctx;
  const home = page.path === '/';
  return `<header class="site-header">
  <div class="wrap header-inner">
    <a class="brand" href="${url('/')}"${home ? ' aria-current="page"' : ''}>
      ${seal(ctx, { size: 30, cls: 'brand-mark' })}
      <span class="brand-name">Waxseal</span>
    </a>
    <nav class="site-nav" aria-label="Main">
      <button class="nav-toggle" type="button" aria-expanded="false" aria-controls="nav-list">
        <span class="nav-toggle-open">${icon('menu', { size: 18 })}</span><span class="nav-toggle-close">${icon('close', { size: 18 })}</span>
        <span class="nav-toggle-label">Menu</span>
      </button>
      <ul class="nav-list" id="nav-list">
        ${NAV.map(([id, label]) => `<li><a href="${home ? '' : url('/')}#${id}">${label}</a></li>`).join('\n        ')}
        <li class="nav-buy"><a href="${url('/buy/')}">Buy a license</a></li>
      </ul>
    </nav>
    <div class="header-actions">
      <button class="theme-toggle" type="button" aria-pressed="false" title="Dark theme">
        ${icon('theme', { size: 18 })}<span class="vh">Dark theme</span>
      </button>
      <a class="btn btn-wax btn-sm header-buy" href="${url('/buy/')}"${page.path === '/buy/' ? ' aria-current="page"' : ''}>Buy</a>
    </div>
  </div>
</header>`;
}

function footer(page, ctx) {
  const { url, release } = ctx;
  const link = (href, label) => `<li><a href="${href}">${label}</a></li>`;
  return `<footer class="site-footer">
  <div class="wrap">
    <div class="footer-grid">
      <div class="footer-brand">
        <a class="brand brand-lg" href="${url('/')}">${seal(ctx, { size: 44, cls: 'brand-mark' })}<span class="brand-name">Waxseal</span></a>
        <p class="footer-tagline">Meeting notes, <em>sealed.</em></p>
        <p class="footer-note">A private meeting recorder and note-taker for macOS, Windows and Linux. Everything runs on your own computer.</p>
      </div>
      <nav class="footer-col" aria-label="Product">
        <h2 class="footer-head">Product</h2>
        <ul>
          ${link(url('/#features'), 'Features')}
          ${link(url('/#privacy'), 'Privacy')}
          ${link(url('/#pricing'), 'Pricing')}
          ${link(url('/#download'), 'Download')}
          ${link(url('/changelog/'), 'Changelog')}
        </ul>
      </nav>
      <nav class="footer-col" aria-label="Help">
        <h2 class="footer-head">Help</h2>
        <ul>
          ${link(url('/recover/'), 'Recover a license')}
          ${link(url('/consent/'), 'Recording-consent guide')}
          ${link(url('/#faq'), 'Questions')}
          ${link(releasePage(ctx), 'Releases on GitHub')}
        </ul>
      </nav>
      <nav class="footer-col" aria-label="Legal">
        <h2 class="footer-head">Legal</h2>
        <ul>
          ${link(url('/privacy/'), 'Privacy policy')}
          ${link(url('/terms/'), 'Terms of sale &amp; EULA')}
          ${link(url('/refund/'), 'Refund policy')}
          ${link(url('/notices/'), 'Open-source notices')}
        </ul>
      </nav>
    </div>
    <div class="colophon">
      <p><span class="colophon-head">Colophon.</span> Set in Newsreader, Inter and IBM Plex Mono, served from this site. No analytics, no tracking and no cookies here, except on the checkout page, where Stripe’s script handles payment and fraud prevention.</p>
      <p class="colophon-meta"><span>© ${ctx.year} Waxseal</span><span>Version ${esc(release.version)}${release.prerelease ? ' (pre-release)' : ''}</span></p>
    </div>
  </div>
</footer>`;
}

function socialImage(page, ctx) {
  const name = page.ogImage && ctx.ogImages.has(page.ogImage) ? page.ogImage : ctx.ogImages.has('default.png') ? 'default.png' : null;
  return name ? ctx.abs(`/assets/og/${name}`) : null;
}

export function renderPage(page, ctx) {
  const { url, abs, assets, config } = ctx;
  const title = page.fullTitle ?? `${page.title} · Waxseal`;
  const canonical = abs(page.canonicalPath ?? page.path ?? '/');
  const image = socialImage(page, ctx);
  const imageAlt = page.ogImageAlt ?? `${page.ogTitle ?? page.title} — Waxseal`;
  const jsonLd = [].concat(page.jsonLd ?? []);
  const scripts = ['site', ...(page.scripts ?? [])];
  const preloads = page.preloadFonts ?? ['newsreader-roman.woff2', 'inter-roman.woff2'];

  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="${contentSecurityPolicy(page, ctx)}">
<title>${esc(title)}</title>
<script>${HEAD_SCRIPT}</script>
${preloads.map((f) => `<link rel="preload" href="${url('/assets/fonts/' + f)}" as="font" type="font/woff2" crossorigin>`).join('\n')}
<link rel="stylesheet" href="${assets.css}" integrity="${assets.cssIntegrity}">
<meta name="description" content="${esc(page.description)}">
<link rel="canonical" href="${canonical}">
${page.headExtra ?? ''}
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#F6F1E7" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#14110E" media="(prefers-color-scheme: dark)">
<link rel="icon" href="${url('/assets/brand/waxseal-mark.svg')}" type="image/svg+xml">
<link rel="icon" href="${url('/assets/icons/icon-32.png')}" sizes="32x32" type="image/png">
<link rel="apple-touch-icon" href="${url('/assets/icons/apple-touch-icon.png')}">
<meta property="og:type" content="${page.ogType ?? 'website'}">
<meta property="og:site_name" content="Waxseal">
<meta property="og:locale" content="en_US">
<meta property="og:title" content="${esc(page.ogTitle ?? title)}">
<meta property="og:description" content="${esc(page.ogDescription ?? page.description)}">
<meta property="og:url" content="${canonical}">
${image ? `<meta property="og:image" content="${image}">
<meta property="og:image:type" content="image/png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="${esc(imageAlt)}">` : ''}
<meta name="twitter:card" content="${image ? 'summary_large_image' : 'summary'}">
<meta name="twitter:title" content="${esc(page.ogTitle ?? title)}">
<meta name="twitter:description" content="${esc(page.ogDescription ?? page.description)}">
${image ? `<meta name="twitter:image" content="${image}">
<meta name="twitter:image:alt" content="${esc(imageAlt)}">` : ''}
${jsonLd.map((j) => `<script type="application/ld+json">${JSON.stringify(j).replace(/</g, '\\u003c')}</script>`).join('\n')}
${scripts
  .filter((s) => assets.js[s])
  .map((s) => `<script src="${assets.js[s]}" integrity="${assets.jsIntegrity[s]}" defer></script>`)
  .join('\n')}
</head>
<body class="${page.bodyClass ?? ''}"${page.apiBase !== false && config.apiBase ? ` data-api-base="${esc(config.apiBase)}"` : ''} data-base="${esc(config.basePath)}">
<a class="skip-link" href="#main">Skip to content</a>
${header(page, ctx)}
<main id="main" tabindex="-1">
${page.body}
</main>
${footer(page, ctx)}
</body>
</html>
`;
}
