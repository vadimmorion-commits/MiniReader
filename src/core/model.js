// Book model shared by all format parsers:
// Book   = { title, author, language, format, chapters, cover }
// Chapter= { title, blocks }
// Block  = { tag, children }  tag: h1..h3 | p | subtitle | epigraph | epigraph-src |
//                                cite | v | empty | pre
// Inline = string | { tag: 'i'|'b'|'s'|'sup'|'sub'|'code'|'a'|'img'|'br', ... }

export const HEADING_TAGS = ['h1', 'h2', 'h3', 'h4', 'h5', 'h6'];

export function isHeading(block) {
  return block && HEADING_TAGS.includes(block.tag);
}

export function normalizeInline(list) {
  const out = [];
  const push = (item) => {
    if (item == null || item === '') return;
    if (Array.isArray(item)) { item.forEach(push); return; }
    if (typeof item === 'string') {
      if (out.length && typeof out[out.length - 1] === 'string') out[out.length - 1] += item;
      else out.push(item);
      return;
    }
    if (item.children) item = { ...item, children: normalizeInline(item.children) };
    out.push(item);
  };
  push(list);
  return out;
}

export function inlineText(children) {
  let out = '';
  for (const c of children || []) {
    if (typeof c === 'string') out += c;
    else if (c.tag === 'img') continue;
    else if (c.tag === 'br') out += ' ';
    else out += inlineText(c.children);
  }
  return out;
}

export function blockText(block) {
  return inlineText(block.children).replace(/\s+/g, ' ').trim();
}

export function hasImage(children) {
  for (const c of children || []) {
    if (typeof c === 'string') continue;
    if (c.tag === 'img') return true;
    if (c.children && hasImage(c.children)) return true;
  }
  return false;
}

export function cleanTitle(text) {
  return (text || '').replace(/\s+/g, ' ').trim();
}
