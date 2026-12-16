#!/usr/bin/env node
// Builds the three demo books in seed/books from public-domain texts of
// ru.wikisource.org: FB2 (Пушкин), EPUB 3 (Гоголь) and windows-1251 TXT (Тургенев).
// Usage: node tools/make-seed.mjs

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { decodeEntities } from '../src/core/xml.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '..');
const outDir = path.join(root, 'seed', 'books');
const UA = 'MiniReaderSeed/1.0 (local demo reader; https://code.ml.ai)';
const DELAY_MS = 350;
const MAX_ATTEMPTS = 3;
const MAX_REDIRECTS = 3;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function fetchRaw(title, depth = 0) {
  const url = 'https://ru.wikisource.org/w/index.php?title=' + encodeURIComponent(title) + '&action=raw';
  let lastStatus = 0;
  for (let attempt = 1; attempt <= MAX_ATTEMPTS; attempt++) {
    const res = await fetch(url, { headers: { 'User-Agent': UA } });
    if (res.ok) {
      const text = await res.text();
      await sleep(DELAY_MS);
      const redirect = /^\s*#(?:перенаправление|redirect)\s*\[\[([^\]|#]+)/i.exec(text);
      if (redirect) {
        if (depth >= MAX_REDIRECTS) throw new Error(`Слишком длинная цепочка перенаправлений: «${title}»`);
        return fetchRaw(redirect[1].trim(), depth + 1);
      }
      return text;
    }
    lastStatus = res.status;
    if (attempt < MAX_ATTEMPTS) await sleep(1500 * attempt);
  }
  throw new Error(`Не удалось получить «${title}»: HTTP ${lastStatus}`);
}

// ---------- wikitext → blocks ----------

function splitParams(inner) {
  const parts = [];
  let depth = 0;
  let cur = '';
  for (let i = 0; i < inner.length; i++) {
    const two = inner.slice(i, i + 2);
    if (two === '{{' || two === '[[') { depth++; cur += two; i++; continue; }
    if (two === '}}' || two === ']]') { depth--; cur += two; i++; continue; }
    if (inner[i] === '|' && depth === 0) { parts.push(cur); cur = ''; continue; }
    cur += inner[i];
  }
  parts.push(cur);
  return parts;
}

function expandTemplates(text, handlers) {
  let out = '';
  let i = 0;
  while (i < text.length) {
    const open = text.indexOf('{{', i);
    if (open < 0) { out += text.slice(i); break; }
    out += text.slice(i, open);
    let depth = 0;
    let j = open;
    while (j < text.length) {
      if (text.startsWith('{{', j)) { depth++; j += 2; continue; }
      if (text.startsWith('}}', j)) { depth--; j += 2; if (depth === 0) break; continue; }
      j++;
    }
    if (depth !== 0) break;
    const inner = text.slice(open + 2, j - 2);
    const replaced = handlers(inner);
    out += replaced == null ? '' : replaced;
    i = j;
  }
  return out;
}

function formatInline(s) {
  let t = s;
  t = t.replace(/<\/?(?:div|span|center|p|poem|blockquote|small|big|u|sub|sup|font|table|tbody|tr|td|th|ul|ol|li|code|pre|tt|ruby|rb|rt|section|ref)[^>]*>/gi, ' ');
  t = t.replace(/\[\[(?:Файл|File|Изображение|Image):[^\]]*\]\]/gi, '');
  t = t.replace(/\[\[([^\]|]+)\|([^\]]+)\]\]/g, '$2');
  t = t.replace(/\[\[([^\]]+)\]\]/g, '$1');
  t = t.replace(/\[(?:https?:)?\/\/\S+\s+([^\]]+)\]/g, '$1');
  t = t.replace(/'''([^']+)'''/g, '<b>$1</b>');
  t = t.replace(/''([^']+)''/g, '<i>$1</i>');
  t = decodeEntities(t.replace(/<br\s*\/?>/gi, ' '));
  return t.replace(/[ \t\u00a0]+/g, ' ').trim();
}

function cleanWikitext(raw, opts = {}) {
  let text = raw.replace(/\r\n?/g, '\n');
  const startM = /^\{\{Отексте[\s\S]*?\n\}\}/.exec(text);
  if (startM) text = text.slice(startM[0].length);
  text = text.replace(/__[A-Z]+__/g, '');
  text = text.replace(/<ref[^>]*\/>/g, '').replace(/<ref[^>]*>[\s\S]*?<\/ref>/g, '');
  const notesIdx = text.search(/^==\s*(Примечани[ея]|Сноски|Литература)\s*==\s*$/m);
  if (notesIdx >= 0) text = text.slice(0, notesIdx);
  text = text.split('\n').filter((line) => {
    const t = line.trim();
    if (/^\[\[(Категория|Файл|Image|Изображение):/i.test(t)) return false;
    if (/^\[\[[a-z]{2,3}(-[a-z]+)?:/i.test(t)) return false;
    return true;
  }).join('\n');

  const handlers = (inner) => {
    const parts = splitParams(inner);
    const name = (parts[0].split(':').pop() || '').trim().toLowerCase();
    const positional = parts.slice(1).filter((p) => !/^\s*[\wА-Яа-яЁё -]+\s*=/.test(p) || p.includes('{{')).map((p) => p.trim());
    const expand = (s) => expandTemplates(s, handlers);

    if (name === 'h' || /^h[1-6]$/.test(name)) {
      const title = positional.map((p) => expand(p).trim()).filter(Boolean).join('. ');
      return title ? `\n§H§ ${formatInline(title)}\n` : '';
    }
    if (name === 'эпиграф' || name === 'эпиграф2' || name === 'epigraph') {
      const body = expand(positional[0] || '');
      const source = positional.length > 1 ? formatInline(expand(positional[positional.length - 1])) : '';
      const lines = body.replace(/<\/?poem[^>]*>/gi, '').split(/\n|<br\s*\/?>/i)
        .map((l) => formatInline(l.replace(/^:+/, '')))
        .filter(Boolean);
      const out = lines.map((l) => `§EP§ ${l}`);
      if (source) out.push(`§SRC§ ${source}`);
      return '\n' + out.join('\n') + '\n';
    }
    if (name === 'ext') {
      const arg = positional.length > 1 ? positional[positional.length - 1] : positional[0] || '';
      return expand(arg);
    }
    if (name === 'lang' || name === 'langi') {
      return expand(positional[positional.length - 1] || '');
    }
    if (name === 'right' || name === 'подпись' || name === 'стих') {
      const t = formatInline(expand(positional[0] || ''));
      return t ? `\n§SRC§ ${t}\n` : '';
    }
    if (name === 'стихотворение' || name === 'poem') {
      return expand(positional[0] || '');
    }
    return '';
  };

  text = expandTemplates(text, handlers);

  const blocks = [];
  let para = [];
  let inTable = false;
  const flush = () => {
    const joined = formatInline(para.join(' '));
    para = [];
    if (joined) blocks.push({ type: 'p', text: joined });
  };

  for (const rawLine of text.split('\n')) {
    const line = rawLine.trim();
    if (inTable) { if (line.startsWith('|}')) inTable = false; continue; }
    if (line.startsWith('{|')) { inTable = true; continue; }
    if (!line) { flush(); continue; }
    const m = /^§(H|EP|SRC|V)§\s*(.*)$/.exec(line);
    if (m) {
      flush();
      const kind = { H: 'h', EP: 'epigraph', SRC: 'src', V: 'v' }[m[1]];
      const t = formatInline(m[2]);
      if (t) blocks.push({ type: kind, text: t });
      continue;
    }
    if (/^=+[^=]+=+$/.test(line)) {
      flush();
      const t = formatInline(line.replace(/^=+|=+$/g, ''));
      if (t) blocks.push({ type: 'h', text: t });
      continue;
    }
    if (/^\[\[(Категория|Файл|Image):/i.test(line)) continue;
    const body = line.replace(/^[:*#]+\s*/, '');
    if (body) para.push(body);
  }
  flush();
  if (opts.dropLeadingShort) {
    // Wikisource TXT pages sometimes start with a title line and publication
    // credits ("Cобрание сочинений…", "Гослитиздат, Москва, 1961").
    while (blocks.length && blocks[0].text.replace(/<[^>]+>/g, '').length < 100) blocks.shift();
  }
  return blocks;
}

function blocksToChapters(pages) {
  const chapters = [];
  for (const page of pages) {
    const blocks = cleanWikitext(page.raw, page.opts || {});
    if (!blocks.length) continue;
    const firstH = blocks.findIndex((b) => b.type === 'h');
    const title = firstH >= 0 ? blocks[firstH].text : page.label;
    let rest = blocks;
    if (firstH >= 0 && firstH <= 1) rest = blocks.filter((_, i) => i !== firstH);
    chapters.push({ title, blocks: rest });
  }
  return chapters;
}

// ---------- inline markers → format specific ----------

const xmlEsc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function plainText(marked) {
  return marked.replace(/<\/?[bi]>/g, '').replace(/&nbsp;/g, ' ');
}

// ---------- FB2 ----------

function fb2Inline(marked) {
  const out = [];
  const stack = [];
  const re = /<(\/?)([bi])>/g;
  let last = 0;
  let m;
  const pushText = (chunk) => {
    if (!chunk) return;
    let html = xmlEsc(chunk);
    for (let k = stack.length - 1; k >= 0; k--) {
      html = stack[k] === 'b' ? `<strong>${html}</strong>` : `<emphasis>${html}</emphasis>`;
    }
    out.push(html);
  };
  while ((m = re.exec(marked))) {
    pushText(marked.slice(last, m.index));
    if (m[1]) stack.pop(); else stack.push(m[2]);
    last = re.lastIndex;
  }
  pushText(marked.slice(last));
  return out.join('');
}

function epubInline(marked) {
  return marked
    .replace(/<b>/g, '<strong>').replace(/<\/b>/g, '</strong>')
    .replace(/<i>/g, '<em>').replace(/<\/i>/g, '</em>')
    .replace(/&(?!(?:amp|lt|gt|quot|#\d+|#x[0-9a-f]+);)/gi, '&amp;');
}

function buildFb2(meta, chapters) {
  const lines = [];
  lines.push('<?xml version="1.0" encoding="utf-8"?>');
  lines.push('<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">');
  lines.push('<description><title-info>');
  lines.push('<genre>prose_classic</genre>');
  lines.push(`<author><first-name>${xmlEsc(meta.firstName)}</first-name><middle-name>${xmlEsc(meta.middleName)}</middle-name><last-name>${xmlEsc(meta.lastName)}</last-name></author>`);
  lines.push(`<book-title>${xmlEsc(meta.title)}</book-title><lang>${meta.lang}</lang>`);
  lines.push('</title-info><document-info>');
  lines.push(`<program-used>MiniReader make-seed</program-used><date value="${meta.date}">${meta.date}</date><id>${xmlEsc(meta.id)}</id><version>1.0</version>`);
  lines.push('</document-info></description>');
  lines.push('<body>');
  lines.push(`<title><p>${xmlEsc(meta.title)}</p></title>`);
  for (const ch of chapters) {
    lines.push('<section>');
    lines.push(`<title><p>${xmlEsc(ch.title)}</p></title>`);
    let i = 0;
    while (i < ch.blocks.length) {
      const b = ch.blocks[i];
      if (b.type === 'h') { lines.push(`<subtitle>${fb2Inline(b.text)}</subtitle>`); i++; continue; }
      if (b.type === 'epigraph') {
        const ep = [];
        while (i < ch.blocks.length && ch.blocks[i].type === 'epigraph') { ep.push(ch.blocks[i].text); i++; }
        let src = '';
        if (i < ch.blocks.length && ch.blocks[i].type === 'src') { src = ch.blocks[i].text; i++; }
        lines.push('<epigraph>' + ep.map((t) => `<p>${fb2Inline(t)}</p>`).join('') + (src ? `<text-author>${fb2Inline(src)}</text-author>` : '') + '</epigraph>');
        continue;
      }
      if (b.type === 'v') {
        const vs = [];
        while (i < ch.blocks.length && ch.blocks[i].type === 'v') { vs.push(ch.blocks[i].text); i++; }
        lines.push('<poem><stanza>' + vs.map((t) => `<v>${fb2Inline(t)}</v>`).join('') + '</stanza></poem>');
        continue;
      }
      if (b.type === 'src') { lines.push(`<p>${fb2Inline(b.text)}</p>`); i++; continue; }
      lines.push(`<p>${fb2Inline(b.text)}</p>`);
      i++;
    }
    lines.push('</section>');
  }
  lines.push('</body></FictionBook>');
  return lines.join('\n') + '\n';
}

// ---------- EPUB ----------

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function makeZip(files) {
  const chunks = [];
  const central = [];
  let offset = 0;
  for (const f of files) {
    const name = Buffer.from(f.name, 'utf8');
    const data = Buffer.isBuffer(f.data) ? f.data : Buffer.from(f.data, 'utf8');
    const crc = crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x800, 6);
    local.writeUInt16LE(0, 8);
    local.writeUInt16LE(0, 10);
    local.writeUInt16LE(0x21, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(0, 28);
    chunks.push(local, name, data);

    const cd = Buffer.alloc(46);
    cd.writeUInt32LE(0x02014b50, 0);
    cd.writeUInt16LE(20, 4);
    cd.writeUInt16LE(20, 6);
    cd.writeUInt16LE(0x800, 8);
    cd.writeUInt16LE(0, 10);
    cd.writeUInt16LE(0, 12);
    cd.writeUInt16LE(0x21, 14);
    cd.writeUInt32LE(crc, 16);
    cd.writeUInt32LE(data.length, 20);
    cd.writeUInt32LE(data.length, 24);
    cd.writeUInt16LE(name.length, 28);
    cd.writeUInt16LE(0, 30);
    cd.writeUInt16LE(0, 32);
    cd.writeUInt16LE(0, 34);
    cd.writeUInt16LE(0, 36);
    cd.writeUInt32LE(0, 38);
    cd.writeUInt32LE(offset, 42);
    central.push(cd, name);
    offset += local.length + name.length + data.length;
  }
  const centralBuf = Buffer.concat(central);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(files.length, 8);
  eocd.writeUInt16LE(files.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);
  return Buffer.concat([...chunks, centralBuf, eocd]);
}

function xhtmlPage(title, bodyHtml, cssHref) {
  return `<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ru" lang="ru">
<head><meta charset="utf-8"/><title>${xmlEsc(title)}</title>${cssHref ? `<link rel="stylesheet" type="text/css" href="${cssHref}"/>` : ''}</head>
<body>
${bodyHtml}
</body>
</html>
`;
}

function buildEpub(meta, chapters) {
  const chapterFiles = chapters.map((ch, idx) => {
    const parts = [`<h2>${epubInline(ch.title)}</h2>`];
    let i = 0;
    while (i < ch.blocks.length) {
      const b = ch.blocks[i];
      if (b.type === 'h') { parts.push(`<h3>${epubInline(b.text)}</h3>`); i++; continue; }
      if (b.type === 'epigraph') {
        const ep = [];
        while (i < ch.blocks.length && ch.blocks[i].type === 'epigraph') { ep.push(ch.blocks[i].text); i++; }
        let src = '';
        if (i < ch.blocks.length && ch.blocks[i].type === 'src') { src = ch.blocks[i].text; i++; }
        parts.push('<blockquote class="epigraph">' + ep.map((t) => `<p>${epubInline(t)}</p>`).join('') + (src ? `<p class="src">${epubInline(src)}</p>` : '') + '</blockquote>');
        continue;
      }
      if (b.type === 'v') { parts.push(`<p class="v">${epubInline(b.text)}</p>`); i++; continue; }
      if (b.type === 'src') { parts.push(`<p class="src">${epubInline(b.text)}</p>`); i++; continue; }
      parts.push(`<p>${epubInline(b.text)}</p>`);
      i++;
    }
    const file = `text/ch${idx + 1}.xhtml`;
    return { file, body: xhtmlPage(ch.title, parts.join('\n'), '../style.css') };
  });

  const nav = xhtmlPage('Оглавление',
    `<nav epub:type="toc" id="toc"><h1>Оглавление</h1><ol>\n${chapterFiles.map((c, i) => `<li><a href="${c.file}">${epubInline(chapters[i].title)}</a></li>`).join('\n')}\n</ol></nav>`,
    'style.css').replace('<html xmlns="http://www.w3.org/1999/xhtml"', '<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"');

  const manifest = [
    '<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>',
    '<item id="css" href="style.css" media-type="text/css"/>',
    ...chapterFiles.map((c, i) => `<item id="ch${i + 1}" href="${c.file}" media-type="application/xhtml+xml"/>`),
  ].join('\n');

  const opf = `<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid" xml:lang="${meta.lang}">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="bookid">${xmlEsc(meta.id)}</dc:identifier>
<dc:title>${xmlEsc(meta.title)}</dc:title>
<dc:creator>${xmlEsc(meta.author)}</dc:creator>
<dc:language>${meta.lang}</dc:language>
<meta property="dcterms:modified">${meta.modified}</meta>
</metadata>
<manifest>
${manifest}
</manifest>
<spine>
${chapterFiles.map((c, i) => `<itemref idref="ch${i + 1}"/>`).join('\n')}
</spine>
</package>
`;

  const css = `body { font-family: serif; line-height: 1.5; }
h2 { text-align: center; margin: 1.5em 0 1em; }
p { margin: 0; text-indent: 1.5em; text-align: justify; }
blockquote.epigraph { margin: 1em 0 1.5em 15%; font-style: italic; }
blockquote.epigraph p { text-align: left; text-indent: 0; }
p.src { text-align: right; text-indent: 0; font-style: italic; }
p.v { text-indent: 0; text-align: left; margin-left: 15%; }
`;

  const container = `<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>
`;

  const files = [
    { name: 'mimetype', data: 'application/epub+zip' },
    { name: 'META-INF/container.xml', data: container },
    { name: 'OEBPS/content.opf', data: opf },
    { name: 'OEBPS/nav.xhtml', data: nav },
    { name: 'OEBPS/style.css', data: css },
    ...chapterFiles.map((c) => ({ name: 'OEBPS/' + c.file, data: c.body })),
  ];
  return makeZip(files);
}

// ---------- TXT (windows-1251) ----------

const CP1251_EXTRA = {
  0x0402: 0x80, 0x0403: 0x81, 0x201a: 0x82, 0x0453: 0x83, 0x201e: 0x84, 0x2026: 0x85, 0x2020: 0x86, 0x2021: 0x87,
  0x20ac: 0x88, 0x2030: 0x89, 0x0409: 0x8a, 0x2039: 0x8b, 0x040a: 0x8c, 0x040c: 0x8d, 0x040b: 0x8e, 0x040f: 0x8f,
  0x0452: 0x90, 0x2018: 0x91, 0x2019: 0x92, 0x201c: 0x93, 0x201d: 0x94, 0x2022: 0x95, 0x2013: 0x96, 0x2014: 0x97,
  0x2122: 0x99, 0x0459: 0x9a, 0x203a: 0x9b, 0x045a: 0x9c, 0x045c: 0x9d, 0x045b: 0x9e, 0x045f: 0x9f, 0x00a0: 0xa0,
  0x040e: 0xa1, 0x045e: 0xa2, 0x0408: 0xa3, 0x00a4: 0xa4, 0x0490: 0xa5, 0x00a6: 0xa6, 0x00a7: 0xa7, 0x0401: 0xa8,
  0x00a9: 0xa9, 0x0404: 0xaa, 0x00ab: 0xab, 0x00ac: 0xac, 0x00ad: 0xad, 0x00ae: 0xae, 0x0407: 0xaf, 0x00b0: 0xb0,
  0x00b1: 0xb1, 0x0406: 0xb2, 0x0456: 0xb3, 0x0491: 0xb4, 0x00b5: 0xb5, 0x00b6: 0xb6, 0x00b7: 0xb7, 0x0451: 0xb8,
  0x2116: 0xb9, 0x0454: 0xba, 0x00bb: 0xbb, 0x0458: 0xbc, 0x0405: 0xbd, 0x0455: 0xbe, 0x0457: 0xbf,
};

function encodeCp1251(str) {
  const out = [];
  for (const ch of str) {
    const code = ch.codePointAt(0);
    if (code === 0x0a) { out.push(0x0a); continue; }
    if (code < 0x80) { out.push(code); continue; }
    if (code >= 0x0410 && code <= 0x044f) { out.push(code - 0x0410 + 0xc0); continue; }
    if (CP1251_EXTRA[code] != null) { out.push(CP1251_EXTRA[code]); continue; }
    out.push(0x3f);
  }
  return Buffer.from(out);
}

function buildTxt(chapters) {
  const lines = [];
  for (const ch of chapters) {
    lines.push(ch.title);
    lines.push('');
    for (const b of ch.blocks) {
      if (b.type === 'h') continue;
      const t = plainText(b.text).trim();
      if (!t) continue;
      lines.push(b.type === 'src' || b.type === 'v' ? t : t);
      lines.push('');
    }
  }
  return encodeCp1251(lines.join('\n').replace(/\n{3,}/g, '\n\n'));
}

// ---------- main ----------

async function main() {
  fs.mkdirSync(outDir, { recursive: true });
  const manifest = [];

  const kdRoman = ['I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X', 'XI', 'XII', 'XIII', 'XIV'];
  const kdPages = kdRoman.map((r) => ({ title: `Капитанская дочка (Пушкин)/1960 (СО)/Глава ${r}`, label: `Глава ${r}` }));
  kdPages.push({ title: 'Капитанская дочка (Пушкин)/1960 (СО)/Приложение. Пропущенная глава', label: 'Пропущенная глава' });
  const kdRaw = [];
  for (const p of kdPages) kdRaw.push({ raw: await fetchRaw(p.title), label: p.label });

  const kd = buildFb2(
    { title: 'Капитанская дочка', firstName: 'Александр', middleName: 'Сергеевич', lastName: 'Пушкин', lang: 'ru', date: '2026-12-16', id: 'minireader-seed-kapitanskaya-dochka' },
    blocksToChapters(kdRaw),
  );
  fs.writeFileSync(path.join(outDir, 'kapitanskaya-dochka.fb2'), kd, 'utf8');
  manifest.push({ file: 'kapitanskaya-dochka.fb2', format: 'fb2', title: 'Капитанская дочка', author: 'Александр Сергеевич Пушкин' });

  const shinel = buildEpub(
    { title: 'Шинель', author: 'Николай Васильевич Гоголь', lang: 'ru', id: 'minireader-seed-shinel', modified: '2026-12-16T10:00:00Z' },
    blocksToChapters([{ raw: await fetchRaw('Шинель (Гоголь)/ПСС 1938 (СО)'), label: 'Шинель' }]),
  );
  fs.writeFileSync(path.join(outDir, 'shinel.epub'), shinel);
  manifest.push({ file: 'shinel.epub', format: 'epub', title: 'Шинель', author: 'Николай Васильевич Гоголь' });

  const mumu = buildTxt(blocksToChapters([{ raw: await fetchRaw('Муму (Тургенев)/Версия 2'), label: 'Муму', opts: { dropLeadingShort: true } }]));
  fs.writeFileSync(path.join(outDir, 'mumu.txt'), mumu);
  manifest.push({ file: 'mumu.txt', format: 'txt', title: 'Муму', author: 'Иван Сергеевич Тургенев' });

  fs.writeFileSync(path.join(root, 'seed', 'books.json'), JSON.stringify({ books: manifest }, null, 2) + '\n', 'utf8');
  for (const m of manifest) console.log(m.file, fs.statSync(path.join(outDir, m.file)).size, 'bytes');
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
