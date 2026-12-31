// Page shell: <head> (meta, strict CSP, social cards, JSON-LD), header, footer.

import { createHash } from 'node:crypto';
import { esc, icon, releasePage, repoUrl, seal } from './ui.mjs';

// Runs before first paint: theme preference and platform detection for download CTAs.
// Its SHA-256 hash is permitted by the strict Content-Security-Policy below.
const HEAD_SCRIPT =
  "(function(){var d=document.documentElement;d.classList.add('js');" +
  "try{var t=localStorage.getItem('waxseal-theme');if(t==='light'||t==='dark')d.setAttribute('data-theme',t)}catch(e){}" +
  "var n=navigator,u=n.userAgent,p=(n.userAgentData&&n.userAgentData.platform)||n.platform||'',o='other';" +
  "if(/Android|iPhone|iPad|iPod/i.test(u)||(/Mac/.test(p)&&n.maxTouchPoints>1))o='mobile';" +
  "else if(/Mac/i.test(p))o='macos';else if(/Win/i.test(p))o='windows';" +
  "else if(/Linux|X11/i.test(p)&&!/CrOS/.test(u))o='linux';d.setAttribute('data-os',o)})();";

const HEAD_SCRIPT_HASH = `sha256-${createHash('sha256').update(HEAD_SCRIPT).digest('base64')}`;

const csp = (counter) => [
  "default-src 'self'",
  `script-src 'self' '${HEAD_SCRIPT_HASH}'${counter}`,
  "style-src 'self'",
  "img-src 'self' data:",
  "font-src 'self'",
  "media-src 'self'",
  `connect-src 'self'${counter}`,
  "frame-src 'none'",
  "object-src 'none'",
  "base-uri 'self'",
  "form-action 'self'",
].join('; ');

const NAV = [
  ['features', 'Features'],
  ['privacy', 'Privacy'],
  ['professions', 'Professions'],
  ['open-source', 'Open source'],
  ['faq', 'FAQ'],
  ['download', 'Download'],
];

function header(page, ctx) {
  const { url } = ctx;
  const home = page.path === '/';
  const dlHref = home ? '#download' : url('/#download');
  const ghHref = repoUrl(ctx);
  return `<header class="site-header">
  <div class="read-progress" aria-hidden="true"></div>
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
        <li class="nav-gh"><a href="${ghHref}">View source on GitHub</a></li>
      </ul>
    </nav>
    <div class="header-actions">
      <a class="icon-link header-gh" href="${ghHref}" aria-label="Waxseal on GitHub" title="View source on GitHub">
        ${icon('github', { size: 19 })}
      </a>
      <button class="theme-toggle" type="button" aria-pressed="false" title="Toggle light and dark theme">
        ${icon('theme', { size: 18 })}<span class="vh">Toggle light and dark theme</span>
      </button>
      <a class="btn btn-wax btn-sm header-dl" href="${dlHref}">Download</a>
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
        <p class="footer-note">Free, open-source private meeting recorder and note-taker for macOS, Windows and Linux. Everything runs on your own computer.</p>
      </div>
      <nav class="footer-col" aria-label="Product">
        <h2 class="footer-head">Product</h2>
        <ul>
          ${link(url('/#features'), 'Features')}
          ${link(url('/#privacy'), 'Privacy')}
          ${link(url('/#professions'), 'Professions')}
          ${link(url('/#download'), 'Download')}
          ${link(url('/changelog/'), 'Changelog')}
        </ul>
      </nav>
      <nav class="footer-col" aria-label="Open source">
        <h2 class="footer-head">Open source</h2>
        <ul>
          ${link(repoUrl(ctx), 'Source code on GitHub')}
          ${link(repoUrl(ctx, 'blob/main/docs/USER-GUIDE.md'), 'User guide')}
          ${link(repoUrl(ctx, 'blob/main/docs/BUILDING.md'), 'Build from source')}
          ${link(repoUrl(ctx, 'blob/main/ARCHITECTURE.md'), 'Architecture')}
          ${link(releasePage(ctx), 'Releases &amp; checksums')}
          ${link('https://buymeacoffee.com/nearbycoder', `${icon('coffee', { size: 15 })} Buy me a coffee`)}
        </ul>
      </nav>
      <nav class="footer-col" aria-label="Trust and legal">
        <h2 class="footer-head">Trust &amp; legal</h2>
        <ul>
          ${link(url('/privacy/'), 'Privacy policy')}
          ${link(url('/consent/'), 'Recording-consent guide')}
          ${link(url('/notices/'), 'Third-party notices')}
          ${link(repoUrl(ctx, 'blob/main/LICENSE'), 'MIT License')}
          ${link(repoUrl(ctx, 'issues'), 'Report an issue')}
        </ul>
      </nav>
    </div>
    <div class="colophon">
      <p><span class="colophon-head">Colophon.</span> Set in Newsreader, Inter and IBM Plex Mono, self-hosted from this site. This website counts visits anonymously, without cookies. Zero third-party scripts anywhere. Released under the MIT License.</p>
      <p class="colophon-meta"><span>MIT License · Waxseal</span><span>Version ${esc(release.version)}${release.prerelease ? ' (pre-release)' : ''}</span></p>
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
<meta http-equiv="Content-Security-Policy" content="${csp(config.counter ? ` ${new URL(config.counter).origin}` : '')}">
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
  .join('\n')}${config.counter ? `
<script async crossorigin="anonymous" referrerpolicy="no-referrer" src="${config.counter}"></script>` : ''}
</head>
<body class="${page.bodyClass ?? ''}" data-base="${esc(config.basePath)}">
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
