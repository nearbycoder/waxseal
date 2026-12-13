// Changelog, rendered from the repository's CHANGELOG.md at build time.

import { renderMarkdown, slugify } from '../../lib/markdown.mjs';
import { docPage } from '../templates/doc.mjs';
import { esc, formatDate, releasePage } from '../templates/ui.mjs';
import { siteLinkResolver } from './legal.mjs';

const RE_VER = /^\[?([^\]\s]+)\]?/;
const RE_DATE = /(\d{4}-\d{2}(?:-\d{2})?)/;
const RE_PRE = /-(alpha|beta|rc|pre)/i;

function parse(src) {
  const text = src.replace(/\r\n?/g, '\n');
  const parts = text.split(/^## +/m);
  const intro = parts.shift().replace(/^# .*$/m, '').trim();
  const entries = parts.map((part) => {
    const nl = part.indexOf('\n');
    const head = (nl === -1 ? part : part.slice(0, nl)).trim();
    const body = nl === -1 ? '' : part.slice(nl + 1);
    const version = (head.match(RE_VER) || [, head])[1];
    const date = (head.match(RE_DATE) || [])[1] ?? null;
    return { version, date, body };
  });
  return { intro, entries };
}

export default async function changelog(ctx) {
  const src = await ctx.readRepoFile('CHANGELOG.md');
  const resolveLink = siteLinkResolver(ctx);
  let intro = '';
  let entries;
  if (src) {
    const parsed = parse(src);
    intro = parsed.intro ? renderMarkdown(parsed.intro, { resolveLink }).html : '';
    entries = parsed.entries.map((e) => ({ ...e, html: renderMarkdown(e.body, { resolveLink, headingOffset: 0, idPrefix: `v${slugify(e.version)}-` }).html }));
  } else {
    ctx.warn('CHANGELOG.md not found at the repository root; rendering a placeholder entry');
    entries = [
      {
        version: ctx.release.version,
        date: ctx.release.date,
        html: '<p>The first public pre-release of Waxseal. Detailed notes for this version will appear here.</p>',
      },
    ];
  }
  const isPre = (v) => RE_PRE.test(v);
  const list = entries
    .map((e) => {
      const id = `v${slugify(e.version)}`;
      return `<li class="release" id="${id}">
        <div class="release-meta">
          <h2 class="release-version"><a href="#${id}">${esc(e.version)}</a></h2>
          ${e.date ? `<p class="release-date"><time datetime="${e.date}">${formatDate(e.date)}</time></p>` : /unreleased/i.test(e.version) ? '' : '<p class="release-date">Date to be announced</p>'}
          ${isPre(e.version) ? '<p class="release-tag">Pre-release</p>' : ''}
        </div>
        <div class="release-body prose">${e.html}</div>
      </li>`;
    })
    .join('\n');
  const latest = entries.find((e) => e.date)?.date;

  return {
    path: '/changelog/',
    title: 'Changelog',
    description: 'What changed in each release of Waxseal, the private on-device meeting recorder and note-taker.',
    ogImage: 'changelog.png',
    lastmod: latest ?? undefined,
    bodyClass: 'page-doc page-changelog',
    body: docPage({
      sect: 'Changelog',
      title: 'Changelog',
      lede: 'What changed in each release. Pre-releases are marked. Downloads for every version are on <a href="' + releasePage(ctx).replace(/\/tag\/.*$/, '') + '">GitHub Releases</a>.',
      body: `${intro ? `<div class="changelog-intro">${intro}</div>` : ''}<ol class="changelog">\n${list}\n</ol>`,
    }),
  };
}
