// Layout for long-form documents: legal drafts, the consent guide, the changelog.

import { esc, kicker } from './ui.mjs';

export function draftBanner(label, text) {
  return `<div class="draft-banner" role="note">
  <div class="wrap"><p><strong class="draft-label">${label}</strong> <span>${text}</span></p></div>
</div>`;
}

/**
 * @param {object} o
 * @param {string} o.sect        kicker label, e.g. "Legal"
 * @param {string} o.title       h1 text (HTML allowed)
 * @param {string} [o.lede]
 * @param {string} [o.meta]      small line under the title (HTML)
 * @param {string} [o.banner]    HTML placed above the header
 * @param {{id:string,text:string}[]} [o.toc]
 * @param {string} o.body        prose HTML
 */
export function docPage({ sect, title, lede, meta, banner = '', toc = [], body, after = '' }) {
  const hasToc = toc.length >= 3;
  return `${banner}
<article class="doc" aria-labelledby="doc-title">
  <div class="wrap">
    <header class="doc-head">
      ${kicker('', sect)}
      <h1 id="doc-title">${title}</h1>
      ${lede ? `<p class="lede">${lede}</p>` : ''}
      ${meta ? `<p class="doc-meta">${meta}</p>` : ''}
    </header>
    <div class="doc-body${hasToc ? ' has-toc' : ''}">
      ${
        hasToc
          ? `<nav class="toc" aria-label="Contents">
        <p class="toc-title">Contents</p>
        <ol>
          ${toc.map((h) => `<li><a href="#${h.id}">${esc(h.text)}</a></li>`).join('\n          ')}
        </ol>
      </nav>`
          : ''
      }
      <div class="prose">
${body}
      </div>
    </div>
    ${after}
  </div>
</article>`;
}
