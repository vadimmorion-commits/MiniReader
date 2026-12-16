// Small tolerant XML/HTML reader that produces a plain tree usable both in the
// browser and in Node tests. Element: { tag, attrs, children }, text: string.

const NAMED = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0',
  mdash: '\u2014', ndash: '\u2013', laquo: '\u00ab', raquo: '\u00bb',
  hellip: '\u2026', copy: '\u00a9', reg: '\u00ae', trade: '\u2122',
  times: '\u00d7', deg: '\u00b0', shy: '\u00ad', rsquo: '\u2019',
  lsquo: '\u2018', ldquo: '\u201c', rdquo: '\u201d', bull: '\u2022',
  middot: '\u00b7', sect: '\u00a7', para: '\u00b6', thinsp: '\u2009',
  ensp: '\u2002', emsp: '\u2003', zwnj: '\u200c', zwj: '\u200d',
  minus: '\u2212', prime: '\u2032', Prime: '\u2033', dagger: '\u2020',
  laquo_: '\u00ab', bdquo: '\u201e', permil: '\u2030', euro: '\u20ac',
};

export function decodeEntities(text) {
  if (text.indexOf('&') < 0) return text;
  return text.replace(/&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z][a-zA-Z0-9]*);/g, (match, body) => {
    if (body[0] === '#') {
      const code = body[1] === 'x' || body[1] === 'X'
        ? parseInt(body.slice(2), 16)
        : parseInt(body.slice(1), 10);
      if (!Number.isFinite(code) || code <= 0 || code > 0x10ffff) return match;
      try { return String.fromCodePoint(code); } catch { return match; }
    }
    if (Object.prototype.hasOwnProperty.call(NAMED, body)) return NAMED[body];
    const lower = body.toLowerCase();
    if (Object.prototype.hasOwnProperty.call(NAMED, lower)) return NAMED[lower];
    return match;
  });
}

const VOID_TAGS = new Set(['br', 'img', 'hr', 'meta', 'link', 'input', 'area', 'base', 'col', 'embed', 'source', 'track', 'wbr']);

export function parseMarkup(src, opts = {}) {
  const html = !!opts.html;
  const root = { tag: '#root', attrs: {}, children: [] };
  const stack = [root];
  const top = () => stack[stack.length - 1];
  const addText = (s) => { if (s) top().children.push(s); };
  const n = src.length;
  let i = 0;

  while (i < n) {
    const lt = src.indexOf('<', i);
    if (lt < 0) { addText(decodeEntities(src.slice(i))); break; }
    if (lt > i) addText(decodeEntities(src.slice(i, lt)));

    if (src.startsWith('<!--', lt)) {
      const end = src.indexOf('-->', lt + 4);
      i = end < 0 ? n : end + 3;
      continue;
    }
    if (src.startsWith('<![CDATA[', lt)) {
      const end = src.indexOf(']]>', lt + 9);
      top().children.push(src.slice(lt + 9, end < 0 ? n : end));
      i = end < 0 ? n : end + 3;
      continue;
    }
    if (src.startsWith('<!', lt) || src.startsWith('<?', lt)) {
      const end = src.indexOf('>', lt);
      i = end < 0 ? n : end + 1;
      continue;
    }

    const head = /^<\s*(\/?)\s*([A-Za-z][\w:.-]*)/.exec(src.slice(lt, lt + 96));
    if (!head) { addText('<'); i = lt + 1; continue; }

    const closing = head[1] === '/';
    let name = head[2];
    if (html) name = name.toLowerCase();

    let j = lt + head[0].length;
    let quote = null;
    while (j < n) {
      const ch = src[j];
      if (quote) { if (ch === quote) quote = null; }
      else if (ch === '"' || ch === "'") quote = ch;
      else if (ch === '>') break;
      j++;
    }
    const raw = src.slice(lt + head[0].length, j);
    i = j < n ? j + 1 : n;

    if (closing) {
      for (let k = stack.length - 1; k > 0; k--) {
        const same = stack[k].tag === name || (html && stack[k].tag.toLowerCase() === name.toLowerCase());
        if (same) { stack.length = k; break; }
      }
      continue;
    }

    const selfClose = /\/\s*$/.test(raw) || (html && VOID_TAGS.has(name));
    const attrs = {};
    const attrSrc = raw.replace(/\/\s*$/, '');
    const attrRe = /([^\s=\/<>"']+)\s*(?:=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+)))?/g;
    let am;
    while ((am = attrRe.exec(attrSrc)) !== null) {
      const key = html ? am[1].toLowerCase() : am[1];
      const val = am[2] ?? am[3] ?? am[4] ?? '';
      attrs[key] = decodeEntities(val);
    }

    const el = { tag: name, attrs, children: [] };
    top().children.push(el);
    if (!selfClose) stack.push(el);
  }
  return root;
}

export function localName(tag) {
  const idx = tag.indexOf(':');
  return idx >= 0 ? tag.slice(idx + 1) : tag;
}

export function childElements(node, name) {
  const out = [];
  if (!node || !node.children) return out;
  for (const c of node.children) {
    if (typeof c === 'string') continue;
    if (!name || c.tag === name || localName(c.tag).toLowerCase() === name.toLowerCase()) out.push(c);
  }
  return out;
}

export function findFirst(node, name) {
  if (!node || !node.children) return null;
  for (const c of node.children) {
    if (typeof c === 'string') continue;
    if (c.tag === name || localName(c.tag).toLowerCase() === name.toLowerCase()) return c;
    const deep = findFirst(c, name);
    if (deep) return deep;
  }
  return null;
}

export function findAll(node, name, out = []) {
  if (!node || !node.children) return out;
  for (const c of node.children) {
    if (typeof c === 'string') continue;
    if (c.tag === name || localName(c.tag).toLowerCase() === name.toLowerCase()) out.push(c);
    findAll(c, name, out);
  }
  return out;
}

export function textOf(node) {
  if (node == null) return '';
  if (typeof node === 'string') return node;
  let out = '';
  for (const c of node.children || []) out += textOf(c);
  return out;
}
