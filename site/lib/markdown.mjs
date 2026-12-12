// A small, dependency-free Markdown renderer for the site's long-form pages
// (changelog, consent guide, legal drafts). It covers what those documents use:
// CommonMark-style blocks (headings, paragraphs, lists, block quotes, code,
// rules, HTML blocks) plus GFM tables, strikethrough, autolinks and footnotes,
// with typographic quotes and dashes. Input is trusted repository content.

const escHtml = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const escAttr = (s) => escHtml(s).replace(/"/g, '&quot;');
const isBlank = (l) => /^\s*$/.test(l);
const LIST_RE = /^( {0,3})([-*+]|\d{1,9}[.)])(?:([ \t]+)(.*)|$)/;

export function parseFrontMatter(src) {
  const m = src.match(/^﻿?---\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/);
  if (!m) return { meta: {}, body: src };
  const meta = {};
  for (const line of m[1].split(/\r?\n/)) {
    const mm = line.match(/^([A-Za-z0-9_-]+)\s*:\s*(.*)$/);
    if (mm) meta[mm[1]] = mm[2].trim().replace(/^(["'])(.*)\1$/, '$2');
  }
  return { meta, body: src.slice(m[0].length) };
}

export function slugify(text) {
  return String(text)
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/&[a-z]+;|&#\d+;/g, ' ')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

export const stripTags = (html) =>
  String(html)
    .replace(/<[^>]+>/g, '')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"');

function isBlockStart(line) {
  return (
    /^ {0,3}(`{3,}|~{3,})/.test(line) ||
    /^ {0,3}#{1,6}(\s|$)/.test(line) ||
    /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(line) ||
    /^ {0,3}>/.test(line) ||
    /^ {0,3}([-*+]|1[.)])[ \t]+\S/.test(line) ||
    /^ {0,3}<(?:!--|\/?(?:div|section|aside|details|summary|table|figure|p|ul|ol|pre|blockquote|h[1-6]|hr|dl)\b)/i.test(line)
  );
}

function splitRow(line) {
  let s = line.trim();
  if (s.startsWith('|')) s = s.slice(1);
  if (s.endsWith('|') && !s.endsWith('\\|')) s = s.slice(0, -1);
  const cells = [];
  let cur = '';
  let inCode = false;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === '\\' && s[i + 1] === '|') {
      cur += '|';
      i++;
    } else if (c === '`') {
      inCode = !inCode;
      cur += c;
    } else if (c === '|' && !inCode) {
      cells.push(cur.trim());
      cur = '';
    } else cur += c;
  }
  cells.push(cur.trim());
  return cells;
}

function parseBlocks(lines, ctx) {
  const out = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (isBlank(line)) {
      i++;
      continue;
    }
    let m;

    // Fenced code
    if ((m = line.match(/^ {0,3}(`{3,}|~{3,})[ \t]*([^\s`]*)/))) {
      const fence = m[1];
      const close = new RegExp(`^ {0,3}${fence[0] === '`' ? '`' : '~'}{${fence.length},}[ \\t]*$`);
      const body = [];
      i++;
      while (i < lines.length && !close.test(lines[i])) body.push(lines[i++]);
      i++;
      out.push({ type: 'code', lang: m[2] || '', text: body.join('\n') });
      continue;
    }

    // ATX heading
    if ((m = line.match(/^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/))) {
      out.push({ type: 'heading', level: m[1].length, text: (m[2] || '').trim() });
      i++;
      continue;
    }

    // Thematic break
    if (/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(line)) {
      out.push({ type: 'hr' });
      i++;
      continue;
    }

    // HTML comment (dropped)
    if (/^ {0,3}<!--/.test(line)) {
      while (i < lines.length && !lines[i].includes('-->')) i++;
      i++;
      continue;
    }

    // HTML block (passed through)
    if (/^ {0,3}<\/?(?:div|section|aside|details|summary|table|figure|figcaption|p|ul|ol|pre|blockquote|h[1-6]|hr|dl|abbr|span|br|small)\b/i.test(line)) {
      const body = [];
      while (i < lines.length && !isBlank(lines[i])) body.push(lines[i++]);
      out.push({ type: 'html', raw: body.join('\n') });
      continue;
    }

    // Block quote
    if (/^ {0,3}>/.test(line)) {
      const body = [];
      while (i < lines.length && !isBlank(lines[i])) {
        body.push(lines[i].replace(/^ {0,3}> ?/, ''));
        i++;
      }
      out.push({ type: 'quote', children: parseBlocks(body, ctx) });
      continue;
    }

    // GFM table
    if (
      line.includes('|') &&
      i + 1 < lines.length &&
      /^ {0,3}\|?[ \t]*:?-+:?[ \t]*(\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/.test(lines[i + 1])
    ) {
      const header = splitRow(line);
      const align = splitRow(lines[i + 1]).map((c) =>
        c.startsWith(':') && c.endsWith(':') ? 'center' : c.endsWith(':') ? 'right' : c.startsWith(':') ? 'left' : null,
      );
      i += 2;
      const rows = [];
      while (i < lines.length && !isBlank(lines[i]) && lines[i].includes('|')) rows.push(splitRow(lines[i++]));
      out.push({ type: 'table', header, align, rows });
      continue;
    }

    // Footnote definition
    if ((m = line.match(/^ {0,3}\[\^([^\]]+)\]:[ \t]*(.*)$/))) {
      const body = [m[2]];
      i++;
      while (i < lines.length) {
        const l = lines[i];
        if (/^( {2,}|\t)\S/.test(l)) body.push(l.trim());
        else if (!isBlank(l) && !isBlockStart(l) && !/^ {0,3}\[\^[^\]]+\]:/.test(l)) body.push(l);
        else break;
        i++;
      }
      ctx.footnoteDefs.set(m[1], body.join('\n'));
      continue;
    }

    // Link reference definition
    if ((m = line.match(/^ {0,3}\[([^\]^][^\]]*)\]:[ \t]*<?([^\s>]+)>?(?:[ \t]+["'(](.*)["')])?[ \t]*$/))) {
      ctx.refs.set(m[1].trim().toLowerCase(), { href: m[2], title: m[3] });
      i++;
      continue;
    }

    // List
    if (LIST_RE.test(line)) {
      const [node, next] = parseList(lines, i, ctx);
      out.push(node);
      i = next;
      continue;
    }

    // Indented code
    if (/^( {4}|\t)/.test(line)) {
      const body = [];
      while (i < lines.length && (/^( {4}|\t)/.test(lines[i]) || isBlank(lines[i]))) {
        body.push(lines[i].replace(/^( {4}|\t)/, ''));
        i++;
      }
      while (body.length && isBlank(body[body.length - 1])) body.pop();
      out.push({ type: 'code', lang: '', text: body.join('\n') });
      continue;
    }

    // Paragraph (with setext headings)
    const para = [line];
    i++;
    let setext = 0;
    while (i < lines.length && !isBlank(lines[i])) {
      if (/^ {0,3}=+[ \t]*$/.test(lines[i])) {
        setext = 1;
        i++;
        break;
      }
      if (/^ {0,3}-+[ \t]*$/.test(lines[i])) {
        setext = 2;
        i++;
        break;
      }
      if (isBlockStart(lines[i])) break;
      para.push(lines[i++]);
    }
    if (setext) out.push({ type: 'heading', level: setext, text: para.join(' ').trim() });
    else out.push({ type: 'para', text: para.map((l) => l.replace(/^[ \t]+/, '')).join('\n') });
  }
  return out;
}

function parseList(lines, start, ctx) {
  const first = lines[start].match(LIST_RE);
  const ordered = /\d/.test(first[2]);
  const marker = ordered ? first[2].slice(-1) : first[2];
  const baseIndent = first[1].length;
  const items = [];
  let loose = false;
  let i = start;

  while (i < lines.length) {
    const m = lines[i].match(LIST_RE);
    if (!m) break;
    const isOrd = /\d/.test(m[2]);
    if (isOrd !== ordered || (ordered ? m[2].slice(-1) : m[2]) !== marker) break;
    if (m[1].length > baseIndent + 3) break;
    const spaces = m[3] ? m[3].length : 1;
    const contentOffset = m[1].length + m[2].length + (spaces > 4 ? 1 : spaces);
    const itemLines = [m[4] ?? ''];
    i++;
    let sawBlank = false;
    while (i < lines.length) {
      const l = lines[i];
      if (isBlank(l)) {
        itemLines.push('');
        sawBlank = true;
        i++;
        continue;
      }
      const indent = l.match(/^ */)[0].length;
      if (indent >= contentOffset) {
        itemLines.push(l.slice(contentOffset));
        sawBlank = false;
        i++;
        continue;
      }
      if (sawBlank) break;
      if (LIST_RE.test(l) || isBlockStart(l)) break;
      itemLines.push(l.trim()); // lazy continuation
      i++;
    }
    let trailingBlank = false;
    while (itemLines.length && isBlank(itemLines[itemLines.length - 1])) {
      itemLines.pop();
      trailingBlank = true;
    }
    if (trailingBlank && i < lines.length) {
      const nm = lines[i].match(LIST_RE);
      if (nm && /\d/.test(nm[2]) === ordered && nm[1].length <= baseIndent + 3) loose = true;
    }
    let task = null;
    const tm = itemLines[0].match(/^\[([ xX])\][ \t]+/);
    if (tm) {
      task = tm[1] !== ' ';
      itemLines[0] = itemLines[0].slice(tm[0].length);
    }
    const children = parseBlocks(itemLines, ctx);
    // Blank line between two direct children makes the list loose.
    if (children.length > 1) {
      const inner = itemLines.join('\n');
      if (/\n\s*\n/.test(inner) && children.filter((c) => c.type !== 'list').length > 1) loose = true;
    }
    items.push({ children, task });
  }
  return [{ type: 'list', ordered, start: ordered ? parseInt(first[2], 10) : 1, items, loose }, i];
}

function smartQuotes(text) {
  return text
    .replace(/---/g, '—')
    .replace(/(^|[^-!<])--(?!-|>)/g, '$1–')
    .replace(/\.\.\./g, '…')
    .replace(/(^|[\s(\[{—–/-])"/g, '$1“')
    .replace(/"/g, '”')
    .replace(/(^|[\s(\[{—–/-])'/g, '$1‘')
    .replace(/'/g, '’');
}

const LINK_TEXT = String.raw`((?:[^\[\]]|\[[^\[\]]*\])*)`;
const LINK_DEST = String.raw`<?((?:[^\s()<>]|\([^\s()]*\))*)>?(?:\s+(?:"([^"]*)"|'([^']*)'))?`;
const IMG_RE = new RegExp(String.raw`!\[${LINK_TEXT}\]\(\s*${LINK_DEST}\s*\)`, 'g');
const LINK_RE = new RegExp(String.raw`\[${LINK_TEXT}\]\(\s*${LINK_DEST}\s*\)`, 'g');
const REF_LINK_RE = new RegExp(String.raw`\[${LINK_TEXT}\](?:\[([^\]]*)\])?`, 'g');

function inline(src, ctx) {
  const stash = [];
  const put = (html) => `\u0000${stash.push(html) - 1}\u0000`;
  let s = src;

  s = s.replace(/\\([\\`*_{}[\]()#+\-.!|~<>"'])/g, (_, c) => put(escHtml(c)));
  s = s.replace(/(`+)([\s\S]*?[^`])\1(?!`)/g, (_, _t, code) =>
    put(`<code>${escHtml(code.replace(/^ ([\s\S]*) $/, '$1'))}</code>`),
  );
  s = s.replace(/<((?:https?|mailto):[^\s<>]+)>/g, (_, u) =>
    put(`<a href="${escAttr(ctx.resolveLink(u))}">${escHtml(u.replace(/^mailto:/, ''))}</a>`),
  );
  s = s.replace(/<([^\s<>@/]+@[^\s<>@]+\.[A-Za-z]{2,})>/g, (_, e) => put(`<a href="mailto:${escAttr(e)}">${escHtml(e)}</a>`));
  s = s.replace(/<!--[\s\S]*?-->/g, '');
  s = s.replace(
    /<\/?[A-Za-z][A-Za-z0-9-]*(?:\s+[A-Za-z_:][\w:.-]*(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*\s*\/?>/g,
    (t) => put(t),
  );

  s = s.replace(IMG_RE, (_, alt, href, t1, t2) => {
    const title = t1 ?? t2;
    return put(
      `<img src="${escAttr(ctx.resolveLink(href))}" alt="${escAttr(stripTags(alt))}"${title ? ` title="${escAttr(title)}"` : ''} loading="lazy" decoding="async">`,
    );
  });
  s = s.replace(LINK_RE, (_, text, href, t1, t2) => {
    const title = t1 ?? t2;
    return put(`<a href="${escAttr(ctx.resolveLink(href))}"${title ? ` title="${escAttr(title)}"` : ''}>`) + text + put('</a>');
  });
  s = s.replace(/\[\^([^\]]+)\]/g, (whole, id) => {
    if (!ctx.footnoteDefs.has(id)) return whole;
    let n = ctx.footnoteOrder.indexOf(id) + 1;
    if (!n) n = ctx.footnoteOrder.push(id);
    const fid = slugify(id) || n;
    const refId = `${ctx.idPrefix}fnref-${fid}${ctx.footnoteRefCount[id] ? '-' + ctx.footnoteRefCount[id] : ''}`;
    ctx.footnoteRefCount[id] = (ctx.footnoteRefCount[id] ?? 0) + 1;
    return put(`<sup class="fn-ref"><a href="#${ctx.idPrefix}fn-${fid}" id="${refId}" aria-label="Note ${n}">${n}</a></sup>`);
  });
  s = s.replace(REF_LINK_RE, (whole, text, ref) => {
    const key = (ref || text).trim().toLowerCase();
    const def = ctx.refs.get(key);
    if (!def) return whole;
    return (
      put(`<a href="${escAttr(ctx.resolveLink(def.href))}"${def.title ? ` title="${escAttr(def.title)}"` : ''}>`) + text + put('</a>')
    );
  });

  s = s.replace(/&(?!#?\w+;)/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

  s = s.replace(/(^|[\s(])(https?:\/\/[^\s<]*[^\s<.,:;"')\]])/g, (_, pre, u) => {
    const raw = u.replace(/&amp;/g, '&');
    return pre + put(`<a href="${escAttr(raw)}">${escHtml(raw)}</a>`);
  });

  s = s
    .replace(/\*\*\*(?=\S)([\s\S]*?\S)\*\*\*/g, '<strong><em>$1</em></strong>')
    .replace(/\*\*(?=\S)([\s\S]*?\S)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^\w])__(?=\S)([\s\S]*?\S)__(?!\w)/g, '$1<strong>$2</strong>')
    .replace(/\*(?=[^\s*])([\s\S]*?[^\s*])\*/g, '<em>$1</em>')
    .replace(/(^|[^\w])_(?=[^\s_])([\s\S]*?[^\s_])_(?!\w)/g, '$1<em>$2</em>')
    .replace(/~~(?=\S)([\s\S]*?\S)~~/g, '<del>$1</del>');

  s = s.replace(/(?: {2,}|\\)\n/g, '<br>\n');

  if (ctx.smart) s = s.split(/(<[^>]+>)/).map((part, idx) => (idx % 2 ? part : smartQuotes(part))).join('');

  for (let guard = 0; guard < 8 && s.includes('\u0000'); guard++) {
    s = s.replace(/\u0000(\d+)\u0000/g, (_, n) => stash[+n]);
  }
  return s;
}

function renderBlocks(blocks, ctx, tight = false) {
  return blocks
    .map((b) => {
      switch (b.type) {
        case 'heading': {
          const level = Math.min(6, Math.max(1, b.level + ctx.headingOffset));
          const html = inline(b.text, ctx);
          let base = slugify(stripTags(html)).replace(/^\d+(?:-\d+)*-(?=[a-z])/, '') || 'section';
          if (!/^[a-z]/.test(ctx.idPrefix + base)) base = `s-${base}`;
          let id = ctx.idPrefix + base;
          let n = 2;
          while (ctx.ids.has(id)) id = `${ctx.idPrefix}${base}-${n++}`;
          ctx.ids.add(id);
          ctx.headings.push({ level, id, html, text: stripTags(html) });
          return `<h${level} id="${id}">${html}</h${level}>`;
        }
        case 'para':
          return tight ? inline(b.text, ctx) : `<p>${inline(b.text, ctx)}</p>`;
        case 'hr':
          return '<hr>';
        case 'code':
          return `<pre><code${b.lang ? ` class="language-${escAttr(b.lang)}"` : ''}>${escHtml(b.text)}</code></pre>`;
        case 'quote':
          return `<blockquote>\n${renderBlocks(b.children, ctx)}\n</blockquote>`;
        case 'html':
          return b.raw;
        case 'table': {
          const al = (i) => (b.align[i] ? ` class="align-${b.align[i]}"` : '');
          const head = b.header.map((c, i) => `<th scope="col"${al(i)}>${inline(c, ctx)}</th>`).join('');
          const rows = b.rows
            .map((r) => `<tr>${b.header.map((_, i) => `<td${al(i)}>${inline(r[i] ?? '', ctx)}</td>`).join('')}</tr>`)
            .join('\n');
          return `<div class="table-wrap"><table>\n<thead><tr>${head}</tr></thead>\n<tbody>\n${rows}\n</tbody>\n</table></div>`;
        }
        case 'list': {
          const tag = b.ordered ? 'ol' : 'ul';
          const start = b.ordered && b.start !== 1 ? ` start="${b.start}"` : '';
          const items = b.items
            .map((it) => {
              const body = renderBlocks(it.children, ctx, !b.loose);
              if (it.task === null) return `<li>${body}</li>`;
              return `<li class="task"><span class="task-box" aria-hidden="true">${it.task ? '☑' : '☐'}</span> <span class="vh">${it.task ? 'Done: ' : 'To do: '}</span>${body}</li>`;
            })
            .join('\n');
          return `<${tag}${start}>\n${items}\n</${tag}>`;
        }
        default:
          return '';
      }
    })
    .join('\n');
}

/**
 * Render Markdown to HTML.
 * @param {string} src
 * @param {{ headingOffset?: number, idPrefix?: string, smart?: boolean, resolveLink?: (href: string) => string }} [opts]
 * @returns {{ html: string, headings: {level:number,id:string,html:string,text:string}[], meta: Record<string,string> }}
 */
export function renderMarkdown(src, opts = {}) {
  const { meta, body } = parseFrontMatter(String(src).replace(/\r\n?/g, '\n'));
  const ctx = {
    headingOffset: opts.headingOffset ?? 0,
    idPrefix: opts.idPrefix ?? '',
    smart: opts.smart ?? true,
    resolveLink: opts.resolveLink ?? ((h) => h),
    refs: new Map(),
    footnoteDefs: new Map(),
    footnoteOrder: [],
    footnoteRefCount: {},
    headings: [],
    ids: new Set(opts.reservedIds ?? []),
  };
  const lines = body.replace(/\t/g, '    ').split('\n');
  const blocks = parseBlocks(lines, ctx);
  let html = renderBlocks(blocks, ctx);
  if (ctx.footnoteOrder.length) {
    const items = ctx.footnoteOrder
      .map((id, idx) => {
        const fid = slugify(id) || idx + 1;
        const content = inline(ctx.footnoteDefs.get(id), ctx);
        return `<li id="${ctx.idPrefix}fn-${fid}">${content} <a class="fn-back" href="#${ctx.idPrefix}fnref-${fid}" aria-label="Back to reference ${idx + 1}">↑</a></li>`;
      })
      .join('\n');
    html += `\n<section class="footnotes" aria-label="Notes">\n<ol>\n${items}\n</ol>\n</section>`;
  }
  return { html, headings: ctx.headings, meta };
}
