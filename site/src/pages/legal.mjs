// Privacy policy, terms of sale & EULA, refund policy — drafts in src/legal/*.md.

import { renderMarkdown } from '../../lib/markdown.mjs';
import { docPage, draftBanner } from '../templates/doc.mjs';
import { formatDate, money } from '../templates/ui.mjs';

const DOCS = [
  { slug: 'privacy', og: 'privacy.png' },
  { slug: 'terms', og: 'terms.png' },
  { slug: 'refund', og: 'refund.png' },
];

const WORDS = ['zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten'];

export function siteLinkResolver(ctx) {
  return (href) => (href.startsWith('/') && !href.startsWith('//') ? ctx.url(href) : href);
}

export default async function legal(ctx) {
  const { product } = ctx;
  const vars = {
    price: money(product.priceCents, product.currency),
    regularPrice: money(product.regularPriceCents, product.currency),
    refundDays: String(product.refundDays),
    trialDays: String(product.trialDays),
    computers: String(product.computers),
    computersWord: WORDS[product.computers] ?? String(product.computers),
    majorVersion: String(product.majorVersion),
    siteUrl: ctx.config.siteUrl,
  };
  const pages = [];
  for (const d of DOCS) {
    const raw = await ctx.readSrcFile(`legal/${d.slug}.md`);
    if (!raw) {
      ctx.warn(`missing src/legal/${d.slug}.md`);
      continue;
    }
    const src = raw.replace(/\{\{\s*(\w+)\s*\}\}/g, (m, k) => vars[k] ?? m);
    const rendered = renderMarkdown(src, { resolveLink: siteLinkResolver(ctx) });
    const { headings, meta } = rendered;
    // Bracketed text left in a draft is a placeholder for the owner: make it stand out.
    const html = rendered.html.replace(/\[([^\]<>]{2,200})\]/g, '<mark class="todo">[$1]</mark>');
    const updated = meta.updated ? `<time datetime="${meta.updated}">${formatDate(meta.updated)}</time>` : 'not yet published';
    pages.push({
      path: `/${d.slug}/`,
      title: meta.title,
      description: meta.description,
      ogImage: d.og,
      lastmod: meta.updated,
      bodyClass: 'page-doc',
      body: docPage({
        sect: 'Legal',
        title: meta.title,
        lede: meta.lede,
        meta: `Draft of ${updated}`,
        banner: draftBanner('Draft', 'Pending review by the owner. This text is not final and is not yet in force.'),
        toc: headings.filter((h) => h.level === 2),
        body: html,
      }),
    });
  }
  return pages;
}
