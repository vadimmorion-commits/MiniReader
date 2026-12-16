import { parseMarkup, childElements, findFirst, findAll, localName, textOf } from './xml.js';
import { decodeBytes } from './text.js';
import { normalizeInline, inlineText, blockText, hasImage, cleanTitle } from './model.js';

export function parseFb2(input, opts = {}) {
  const source = typeof input === 'string' ? input : decodeBytes(input);
  const root = parseMarkup(source);
  const fb = findFirst(root, 'FictionBook');
  if (!fb) throw new Error('Файл не похож на FB2: не найден элемент FictionBook');

  const images = {};
  for (const bin of findAll(fb, 'binary')) {
    const id = bin.attrs.id;
    if (!id) continue;
    const b64 = textOf(bin).replace(/\s+/g, '');
    if (!b64) continue;
    const mime = bin.attrs['content-type'] || 'image/jpeg';
    images[id] = `data:${mime};base64,${b64}`;
  }

  const desc = findFirst(fb, 'description');
  const titleInfo = desc ? findFirst(desc, 'title-info') : null;
  const title = cleanTitle(titleInfo ? textOf(findFirst(titleInfo, 'book-title')) : '') || opts.title || 'Без названия';
  const authorParts = [];
  if (titleInfo) {
    for (const a of childElements(titleInfo, 'author')) {
      const name = ['first-name', 'middle-name', 'last-name']
        .map((t) => cleanTitle(textOf(findFirst(a, t))))
        .filter(Boolean)
        .join(' ');
      const nick = cleanTitle(textOf(findFirst(a, 'nickname')));
      if (name) authorParts.push(name);
      else if (nick) authorParts.push(nick);
    }
  }
  const language = cleanTitle(textOf(titleInfo ? findFirst(titleInfo, 'lang') : '')) || 'ru';

  let cover = null;
  const coverpage = titleInfo ? findFirst(titleInfo, 'coverpage') : null;
  if (coverpage) {
    const img = findFirst(coverpage, 'image');
    const href = img ? (img.attrs['l:href'] || img.attrs.href || '') : '';
    const id = href.replace(/^#/, '');
    if (images[id]) cover = images[id];
  }

  const ctx = { images };
  const chapters = [];

  for (const body of childElements(fb, 'body')) {
    const bodyTitleNode = childElements(body, 'title')[0] || null;
    const bodyTitle = bodyTitleNode ? titleText(bodyTitleNode) : '';
    const sections = childElements(body, 'section');

    if (sections.length === 0) {
      const blocks = [];
      for (const child of body.children) {
        if (typeof child === 'string') continue;
        const tag = localName(child.tag).toLowerCase();
        if (tag === 'title') continue;
        pushBlockFromNode(child, 1, blocks, ctx);
      }
      if (blocks.length) chapters.push({ title: bodyTitle || title, blocks });
      continue;
    }

    for (const section of sections) {
      const blocks = [];
      blocksFromSection(section, 1, blocks, ctx);
      if (!blocks.length) continue;
      const firstHeading = blocks.find((b) => /^h[1-6]$/.test(b.tag));
      const headingText = firstHeading ? blockText(firstHeading) : '';
      const chapterTitle = headingText || bodyTitle || '';
      chapters.push({ title: chapterTitle, blocks });
    }
  }

  if (!chapters.length) throw new Error('В файле FB2 не найден текст книги');
  return { title, author: authorParts.join(', ') || null, language, format: 'fb2', chapters, cover };
}

function titleText(node) {
  const parts = [];
  for (const c of childElements(node)) {
    const t = cleanTitle(textOf(c));
    if (t) parts.push(t);
  }
  return parts.join(' ') || cleanTitle(textOf(node));
}

function blocksFromSection(section, depth, out, ctx) {
  const titleNode = childElements(section, 'title')[0] || null;
  if (titleNode) {
    const t = titleText(titleNode);
    if (t) out.push({ tag: `h${Math.min(depth, 3)}`, children: [t] });
  }
  for (const child of section.children) {
    if (typeof child === 'string') continue;
    pushBlockFromNode(child, depth, out, ctx);
  }
}

function pushParagraph(tag, node, out, ctx) {
  const children = normalizeInline(inlineFrom(node, ctx));
  if (blockText({ children }) || hasImage(children)) out.push({ tag, children });
}

function pushBlockFromNode(node, depth, out, ctx) {
  const tag = localName(node.tag).toLowerCase();
  switch (tag) {
    case 'title':
    case 'annotation':
      return;
    case 'section':
      blocksFromSection(node, depth + 1, out, ctx);
      return;
    case 'p':
      pushParagraph('p', node, out, ctx);
      return;
    case 'subtitle': {
      const t = cleanTitle(textOf(node));
      if (t) out.push({ tag: 'subtitle', children: [t] });
      return;
    }
    case 'empty-line':
      if (!out.length || out[out.length - 1].tag !== 'empty') out.push({ tag: 'empty', children: [] });
      return;
    case 'epigraph':
    case 'cite':
      pushContainerParagraphs(node, tag, out, ctx);
      return;
    case 'poem':
      for (const child of node.children) {
        if (typeof child === 'string') continue;
        const ct = localName(child.tag).toLowerCase();
        if (ct === 'stanza') {
          for (const line of child.children) {
            if (typeof line === 'string') continue;
            const lt = localName(line.tag).toLowerCase();
            if (lt === 'v' || lt === 'l' || lt === 'p') pushParagraph('v', line, out, ctx);
            else if (lt === 'title') { const t = cleanTitle(textOf(line)); if (t) out.push({ tag: 'subtitle', children: [t] }); }
          }
        } else if (ct === 'title') {
          const t = cleanTitle(textOf(child));
          if (t) out.push({ tag: 'subtitle', children: [t] });
        } else if (ct === 'text-author' || ct === 'date') {
          const t = cleanTitle(textOf(child));
          if (t) out.push({ tag: 'epigraph-src', children: [t] });
        } else if (ct === 'epigraph') {
          pushContainerParagraphs(child, 'epigraph', out, ctx);
        }
      }
      return;
    case 'text-author':
    case 'date': {
      const t = cleanTitle(textOf(node));
      if (t) out.push({ tag: 'epigraph-src', children: [t] });
      return;
    }
    case 'table': {
      for (const tr of findAll(node, 'tr')) {
        const cells = childElements(tr).map((td) => cleanTitle(textOf(td))).filter(Boolean);
        if (cells.length) out.push({ tag: 'p', children: [cells.join(' · ')] });
      }
      return;
    }
    case 'image': {
      const img = inlineImage(node, ctx);
      if (img) out.push({ tag: 'p', children: [img] });
      return;
    }
    default:
      for (const child of node.children) {
        if (typeof child === 'string') continue;
        pushBlockFromNode(child, depth, out, ctx);
      }
  }
}

function pushContainerParagraphs(node, tag, out, ctx) {
  for (const child of node.children) {
    if (typeof child === 'string') continue;
    const ct = localName(child.tag).toLowerCase();
    if (ct === 'p' || ct === 'v') pushParagraph(tag, child, out, ctx);
    else if (ct === 'poem' || ct === 'stanza') {
      for (const line of findAll(child, 'v')) pushParagraph(tag, line, out, ctx);
    } else if (ct === 'text-author' || ct === 'date') {
      const t = cleanTitle(textOf(child));
      if (t) out.push({ tag: 'epigraph-src', children: [t] });
    } else if (ct === 'subtitle') {
      const t = cleanTitle(textOf(child));
      if (t) out.push({ tag: 'subtitle', children: [t] });
    } else {
      pushContainerParagraphs(child, tag, out, ctx);
    }
  }
}

function inlineFrom(node, ctx) {
  const out = [];
  for (const child of node.children || []) {
    if (typeof child === 'string') { out.push(child); continue; }
    const tag = localName(child.tag).toLowerCase();
    switch (tag) {
      case 'strong':
      case 'b':
        out.push({ tag: 'b', children: inlineFrom(child, ctx) });
        break;
      case 'emphasis':
      case 'em':
      case 'i':
        out.push({ tag: 'i', children: inlineFrom(child, ctx) });
        break;
      case 'strikethrough':
      case 'strike':
      case 's':
        out.push({ tag: 's', children: inlineFrom(child, ctx) });
        break;
      case 'sub':
        out.push({ tag: 'sub', children: inlineFrom(child, ctx) });
        break;
      case 'sup':
        out.push({ tag: 'sup', children: inlineFrom(child, ctx) });
        break;
      case 'code':
        out.push({ tag: 'code', children: inlineFrom(child, ctx) });
        break;
      case 'a': {
        const href = child.attrs['l:href'] || child.attrs.href || '';
        if (href.startsWith('#')) out.push({ tag: 'a', attrs: { href }, children: inlineFrom(child, ctx) });
        else out.push(...inlineFrom(child, ctx));
        break;
      }
      case 'image': {
        const img = inlineImage(child, ctx);
        if (img) out.push(img);
        break;
      }
      case 'br':
        out.push({ tag: 'br' });
        break;
      default:
        out.push(...inlineFrom(child, ctx));
    }
  }
  return out;
}

function inlineImage(node, ctx) {
  const href = node.attrs['l:href'] || node.attrs.href || '';
  const id = href.replace(/^#/, '');
  const src = ctx.images[id];
  if (!src) return null;
  return { tag: 'img', attrs: { src, alt: node.attrs.alt || '' } };
}
