// 404 page (GitHub Pages serves /404.html for any missing path).

import { kicker, repoUrl } from '../templates/ui.mjs';

export default function notFound(ctx) {
  const { url } = ctx;
  return {
    path: '/404.html',
    output: '404.html',
    sitemap: false,
    title: 'Page not found',
    description: 'This page isn’t here. Waxseal is a free, open-source private meeting recorder and note-taker that runs on your own computer.',
    ogImage: 'default.png',
    bodyClass: 'page-404',
    body: `<section class="notfound" aria-labelledby="nf-title">
  <div class="wrap">
    ${kicker('404', 'Not found')}
    <h1 id="nf-title">This page <em>isn’t here.</em></h1>
    <p class="lede">The address may be mistyped, or the page may have moved.</p>
    <ul class="nf-links">
      <li><a href="${url('/')}">Home</a></li>
      <li><a href="${url('/#download')}">Download</a></li>
      <li><a href="${repoUrl(ctx)}">Source on GitHub</a></li>
      <li><a href="${url('/consent/')}">Recording-consent guide</a></li>
      <li><a href="${url('/changelog/')}">Changelog</a></li>
    </ul>
  </div>
</section>`,
  };
}
