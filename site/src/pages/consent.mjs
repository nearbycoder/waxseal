// Recording-consent guide, rendered from docs/legal/consent-guide.md at build time.

import { renderMarkdown } from '../../lib/markdown.mjs';
import { docPage, draftBanner } from '../templates/doc.mjs';
import { siteLinkResolver } from './legal.mjs';

const DEFAULT_TITLE = 'Recording consent, in plain language';

export default async function consent(ctx) {
  const src = await ctx.readRepoFile('docs/legal/consent-guide.md');
  let title = DEFAULT_TITLE;
  let body;
  let toc = [];
  let description =
    'A plain-language guide to one-party and all-party consent rules for recording conversations. Draft; not legal advice.';
  if (src) {
    let text = src.replace(/\r\n?/g, '\n');
    const h1 = text.match(/^# +(.+)$/m);
    if (h1) {
      title = h1[1].replace(/[*_`]/g, '').trim();
      text = text.replace(h1[0], '');
    }
    const { html, headings, meta } = renderMarkdown(text, { resolveLink: siteLinkResolver(ctx) });
    if (meta.title) title = meta.title;
    if (meta.description) description = meta.description;
    body = html;
    toc = headings.filter((h) => h.level === 2);
  } else {
    ctx.warn('docs/legal/consent-guide.md not found; rendering a placeholder');
    body = `<p>This guide is being written. It will explain, in plain language, the difference between one-party and all-party consent to recording, how the rules can change when the people on a call are in different places, and simple habits that keep you on the right side of them.</p>
<p>Until it is published, a good rule of thumb is to tell everyone on the call that you are recording, at the start, and to note their answer. Waxseal reminds you to do this before every recording.</p>`;
  }
  return {
    path: '/consent/',
    title,
    description,
    ogImage: 'consent.png',
    bodyClass: 'page-doc',
    body: docPage({
      sect: 'Guide',
      title,
      lede: 'Whether you may record a conversation depends on where you and the other people are. This guide explains the common rules.',
      banner: draftBanner('Draft', 'Not legal advice — pending review.'),
      toc,
      body,
    }),
  };
}
