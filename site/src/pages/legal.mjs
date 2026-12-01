// Privacy policy rendered from src/legal/privacy.md, plus shared link resolver for repo docs.

import { renderMarkdown } from '../../lib/markdown.mjs';
import { docPage, draftBanner } from '../templates/doc.mjs';
import { formatDate, repoUrl } from '../templates/ui.mjs';

const DOCS = [{ slug: 'privacy', og: 'privacy.png' }];

export function siteLinkResolver(ctx) {
  return (href) => {
    if (!href || /^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(href)) return href;
    if (href.startsWith('/')) return ctx.url(href);
    // Relative links inside repo-root Markdown files (CHANGELOG.md, docs/legal/consent-guide.md)
    // point to files in the GitHub repository so they work both on GitHub and on the website.
    return repoUrl(ctx, `blob/main/${href.replace(/^\.\//, '')}`);
  };
}

export default async function legal(ctx) {
  const vars = {
    majorVersion: String(ctx.product.majorVersion),
    siteUrl: ctx.config.siteUrl,
    repoUrl: repoUrl(ctx),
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
    const updated = meta.updated ? `<time datetime="${meta.updated}">${formatDate(meta.updated)}</time>` : 'not yet published';
    pages.push({
      path: `/${d.slug}/`,
      title: meta.title,
      description: meta.description,
      ogImage: d.og,
      lastmod: meta.updated,
      bodyClass: 'page-doc',
      body: docPage({
        sect: 'Trust &amp; Legal',
        title: meta.title,
        lede: meta.lede,
        meta: `Updated ${updated}`,
        banner: draftBanner('Open source', 'Every claim below can be verified directly in the public source code on GitHub.'),
        toc: headings.filter((h) => h.level === 2),
        body: rendered.html,
      }),
    });
  }
  return pages;
}
