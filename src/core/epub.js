import { parseMarkup, childElements, findFirst, findAll, localName, textOf } from './xml.js';
import { readZip } from './zip.js';
import { dataUrl } from './bytes.js';
import { normalizeInline, blockText, hasImage, cleanTitle } from './model.js';

const HTML_TYPES = /(x?html|xml)$/i;
const BLOCK_CHILDREN = new Set(['p', 'div', 'section', 'article', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'ul', 'ol', 'dl', 'blockquote', 'table', 'figure', 'pre', 'hr', 'header', 'footer', 'aside', 'main', 'nav', 'li']);
const MAX_IMAGE_BYTES = 2 * 1024 * 1024;

export function resolvePath(base, href) {
  if (!href) return '';
  let clean = href.split('#')[0].split('?')[0];
  try { clean = decodeURIComponent(clean); } catch { /* keep as is */ }
  if (clean.startsWith('/')) return clean.slice(1).replace(/^\.\//, '');
  const dir = base.includes('/') ? base.slice(0, base.lastIndexOf('/')) : '';
  const parts = (dir ? dir + '/' + clean : clean).split('/');
  const out = [];
  for (const p of parts) {
    if (!p || p === '.') continue;
    if (p === '..') out.pop();
    else out.push(p);
  }
  return out.join('/');
}

function mimeFor(path) {
  const ext = (path.split('.').pop() || '').toLowerCase();
  return { jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', gif: 'image/gif', webp: 'image/webp', svg: 'image/svg+xml', bmp: 'image/bmp' }[ext] || 'image/jpeg';
}

export async function parseEpub(input, opts = {}) {
  const zip = await readZip(input);

  const containerText = await zip.text('META-INF/container.xml');
  if (!containerText) throw new Error('EPUB повреждён: нет META-INF/container.xml');
  const container = parseMarkup(containerText);
  const rootfile = findFirst(container, 'rootfile');
  const opfPath = rootfile && rootfile.attrs['full-path'];
  if (!opfPath) throw new Error('EPUB повреждён: не указан файл OPF');
  const opfText = await zip.text(opfPath);
  if (!opfText) throw new Error(`EPUB повреждён: не найден ${opfPath}`);

  const opf = parseMarkup(opfText);
  const metadata = findFirst(opf, 'metadata');
  const title = cleanTitle(metadata ? textOf(findFirst(metadata, 'title')) : '') || opts.title || 'Без названия';
  const creators = metadata ? findAll(metadata, 'creator').map((n) => cleanTitle(textOf(n))).filter(Boolean) : [];
  const language = metadata ? cleanTitle(textOf(findFirst(metadata, 'language'))) || 'ru' : 'ru';

  const manifest = new Map();
  const manifestNode = findFirst(opf, 'manifest');
  for (const item of manifestNode ? childElements(manifestNode, 'item') : []) {
    if (!item.attrs.id || !item.attrs.href) continue;
    manifest.set(item.attrs.id, {
      path: resolvePath(opfPath, item.attrs.href),
      mediaType: item.attrs['media-type'] || '',
      properties: item.attrs.properties || '',
    });
  }

  let cover = null;
  const coverItem = [...manifest.values()].find((i) => i.properties.split(/\s+/).includes('cover-image'));
  let coverPath = coverItem ? coverItem.path : null;
  if (!coverPath && metadata) {
    for (const meta of findAll(metadata, 'meta')) {
      if (meta.attrs.name === 'cover' && manifest.has(meta.attrs.content)) {
        coverPath = manifest.get(meta.attrs.content).path;
        break;
      }
    }
  }

  const labelByPath = new Map();
  const navItem = [...manifest.values()].find((i) => i.properties.split(/\s+/).includes('nav'));
  if (navItem) {
    try {
      const navDoc = parseMarkup((await zip.text(navItem.path)) || '', { html: true });
      const navs = findAll(navDoc, 'nav');
      const toc = navs.find((n) => (n.attrs['epub:type'] || n.attrs.type || '').includes('toc')) || navs[0];
      if (toc) {
        for (const a of findAll(toc, 'a')) {
          const href = a.attrs.href || '';
          const path = resolvePath(navItem.path, href);
          const label = cleanTitle(textOf(a));
          if (path && label && !labelByPath.has(path)) labelByPath.set(path, label);
        }
      }
    } catch { /* nav is optional */ }
  }
  if (!labelByPath.size) {
    const ncxItem = [...manifest.values()].find((i) => i.mediaType === 'application/x-dtbncx+xml');
    if (ncxItem) {
      try {
        const ncx = parseMarkup((await zip.text(ncxItem.path)) || '');
        for (const point of findAll(ncx, 'navpoint')) {
          const label = cleanTitle(textOf(findFirst(point, 'navLabel') || findFirst(point, 'text')));
          const src = (findFirst(point, 'content') || { attrs: {} }).attrs.src || '';
          const path = resolvePath(ncxItem.path, src);
          if (path && label && !labelByPath.has(path)) labelByPath.set(path, label);
        }
      } catch { /* ncx is optional */ }
    }
  }

  const spineNode = findFirst(opf, 'spine');
  const spineItems = [];
  for (const ref of spineNode ? childElements(spineNode, 'itemref') : []) {
    if (ref.attrs.linear === 'no') continue;
    const item = manifest.get(ref.attrs.idref);
    if (!item) continue;
    if (!HTML_TYPES.test(item.mediaType) && !/\.x?html?$/i.test(item.path)) continue;
    spineItems.push(item);
  }
  if (!spineItems.length) throw new Error('EPUB повреждён: пустой список глав (spine)');

  // Preload only the images that spine documents reference.
  const assets = {};
  const neededPaths = new Set();
  const chapterTexts = [];
  for (const item of spineItems) {
    const text = (await zip.text(item.path)) || '';
    chapterTexts.push(text);
    const re = /(?:src|xlink:href|href)\s*=\s*["']([^"']+)["']/gi;
    let m;
    while ((m = re.exec(text)) !== null) {
      const ref = m[1];
      if (/^(https?:|data:|mailto:)/i.test(ref)) continue;
      const p = resolvePath(item.path, ref);
      if (p) neededPaths.add(p);
    }
  }
  for (const path of neededPaths) {
    const raw = await zip.bytes(path);
    if (raw && raw.length > 0 && raw.length <= MAX_IMAGE_BYTES && !/\.(css|js|ttf|otf|woff2?)$/i.test(path)) {
      assets[path.toLowerCase()] = dataUrl(mimeFor(path), raw);
    }
  }

  const ctx = { assets, chapterPath: '' };
  const chapters = [];
  for (let idx = 0; idx < spineItems.length; idx++) {
    const item = spineItems[idx];
    ctx.chapterPath = item.path;
    const doc = parseMarkup(chapterTexts[idx], { html: true });
    const body = findFirst(doc, 'body') || doc;
    const blocks = [];
    walkBlocks(body, blocks, ctx, 'p');
    const cleaned = tidyBlocks(blocks);
    if (!cleaned.length) continue;
    const firstHeading = cleaned.find((b) => /^h[1-6]$/.test(b.tag));
    const chapterTitle = labelByPath.get(item.path) || (firstHeading ? blockText(firstHeading) : '') || '';
    chapters.push({ title: chapterTitle, blocks: cleaned });
  }
  if (!chapters.length) throw new Error('EPUB не содержит читаемого текста');

  if (coverPath) {
    const raw = await zip.bytes(coverPath);
    if (raw && raw.length && raw.length <= MAX_IMAGE_BYTES) cover = dataUrl(mimeFor(coverPath), raw);
  }

  return { title, author: creators.join(', ') || null, language, format: 'epub', chapters, cover };
}

function tidyBlocks(blocks) {
  const out = [];
  for (const b of blocks) {
    if (b.tag === 'empty' && (!out.length || out[out.length - 1].tag === 'empty')) continue;
    if (b.tag === 'p' || b.tag === 'v' || b.tag === 'cite') {
      const txt = blockText(b);
      if (!txt && !hasImage(b.children)) continue;
    }
    out.push(b);
  }
  while (out.length && out[out.length - 1].tag === 'empty') out.pop();
  return out;
}

function hasBlockChild(node) {
  for (const c of node.children || []) {
    if (typeof c === 'string') continue;
    if (BLOCK_CHILDREN.has(localName(c.tag).toLowerCase())) return true;
  }
  return false;
}

function pushInlineBlock(tag, node, out, ctx, prefix) {
  let children = normalizeInline(inlineFromHtml(node, ctx));
  if (prefix) children = normalizeInline([prefix, ...children]);
  const text = blockText({ children });
  if (!text && !hasImage(children)) return;
  out.push({ tag, children });
}

function walkBlocks(node, out, ctx, paraTag) {
  for (const child of node.children || []) {
    if (typeof child === 'string') {
      if (child.trim()) {
        const text = cleanTitle(child);
        if (text) out.push({ tag: paraTag, children: [text] });
      }
      continue;
    }
    const tag = localName(child.tag).toLowerCase();
    switch (tag) {
      case 'h1': case 'h2': case 'h3': case 'h4': case 'h5': case 'h6': {
        const children = normalizeInline(inlineFromHtml(child, ctx));
        if (blockText({ children })) out.push({ tag: tag === 'h1' ? 'h1' : tag === 'h2' ? 'h2' : 'h3', children });
        break;
      }
      case 'p':
        pushInlineBlock(paraTag, child, out, ctx);
        break;
      case 'blockquote':
        walkBlocks(child, out, ctx, 'cite');
        break;
      case 'div': case 'section': case 'article': case 'main': case 'header': case 'footer':
      case 'aside': case 'figure': case 'figcaption': case 'center': case 'address': case 'details':
        walkBlocks(child, out, ctx, paraTag);
        break;
      case 'ul': case 'ol': case 'dl':
        walkBlocks(child, out, ctx, paraTag);
        break;
      case 'li': case 'dd': case 'dt':
        if (hasBlockChild(child)) walkBlocks(child, out, ctx, paraTag);
        else pushInlineBlock(paraTag === 'p' ? 'p' : paraTag, child, out, ctx, paraTag === 'p' ? '• ' : '');
        break;
      case 'pre': {
        const text = textOf(child).replace(/\r/g, '');
        if (text.trim()) out.push({ tag: 'pre', children: [text.replace(/\n+$/, '')] });
        break;
      }
      case 'hr':
        out.push({ tag: 'empty', children: [] });
        break;
      case 'table': {
        for (const tr of findAll(child, 'tr')) {
          const cells = childElements(tr).map((td) => cleanTitle(textOf(td))).filter(Boolean);
          if (cells.length) out.push({ tag: 'p', children: [cells.join(' · ')] });
        }
        break;
      }
      case 'img': {
        const img = resolveImg(child, ctx);
        if (img) out.push({ tag: 'p', children: [img] });
        break;
      }
      case 'svg': {
        const imgNode = findFirst(child, 'image');
        const href = imgNode ? (imgNode.attrs['xlink:href'] || imgNode.attrs.href || '') : '';
        const src = href ? ctx.assets[resolvePath(ctx.chapterPath, href).toLowerCase()] : null;
        if (src) out.push({ tag: 'p', children: [{ tag: 'img', attrs: { src, alt: '' } }] });
        break;
      }
      case 'nav': case 'script': case 'style': case 'head': case 'template': case 'noscript': case 'title':
        break;
      default:
        if (hasBlockChild(child)) walkBlocks(child, out, ctx, paraTag);
        else pushInlineBlock(paraTag, child, out, ctx);
    }
  }
}

function inlineFromHtml(node, ctx) {
  const out = [];
  for (const child of node.children || []) {
    if (typeof child === 'string') { out.push(child); continue; }
    const tag = localName(child.tag).toLowerCase();
    switch (tag) {
      case 'br': out.push({ tag: 'br' }); break;
      case 'img': { const img = resolveImg(child, ctx); if (img) out.push(img); break; }
      case 'em': case 'i': case 'dfn':
        out.push({ tag: 'i', children: inlineFromHtml(child, ctx) });
        break;
      case 'strong': case 'b':
        out.push({ tag: 'b', children: inlineFromHtml(child, ctx) });
        break;
      case 's': case 'del': case 'strike':
        out.push({ tag: 's', children: inlineFromHtml(child, ctx) });
        break;
      case 'sup': case 'sub': case 'code': case 'kbd': case 'samp': case 'tt':
        out.push({ tag: tag === 'kbd' || tag === 'samp' || tag === 'tt' ? 'code' : tag, children: inlineFromHtml(child, ctx) });
        break;
      case 'a': {
        const href = child.attrs.href || '';
        if (href.startsWith('#')) out.push({ tag: 'a', attrs: { href }, children: inlineFromHtml(child, ctx) });
        else out.push(...inlineFromHtml(child, ctx));
        break;
      }
      case 'script': case 'style': case 'svg': case 'template':
        break;
      case 'p': case 'div': case 'li':
        out.push(' ', ...inlineFromHtml(child, ctx), ' ');
        break;
      default:
        out.push(...inlineFromHtml(child, ctx));
    }
  }
  return out;
}

function resolveImg(node, ctx) {
  const src = node.attrs.src || '';
  if (!src || /^data:/i.test(src)) return node.attrs.src ? { tag: 'img', attrs: { src, alt: node.attrs.alt || '' } } : null;
  if (/^(https?:)?\/\//i.test(src)) return null;
  const path = resolvePath(ctx.chapterPath, src).toLowerCase();
  const asset = ctx.assets[path];
  if (!asset) return null;
  return { tag: 'img', attrs: { src: asset, alt: node.attrs.alt || '' } };
}
