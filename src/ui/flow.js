import { blockText } from '../core/model.js';

// Book model → DOM flow. Every block carries data-b="chapter:block" (or
// "chapter:t" for a generated chapter title) so reading position can be
// expressed as chapter + block + character offset, independent of layout.

const TAG_MAP = {
  p: 'p', subtitle: 'p', epigraph: 'p', 'epigraph-src': 'p', cite: 'blockquote', v: 'p',
  h1: 'h2', h2: 'h2', h3: 'h3', h4: 'h3', h5: 'h3', h6: 'h3', pre: 'pre',
};

const CLASS_MAP = {
  p: 'blk-p', subtitle: 'blk-subtitle', epigraph: 'blk-epigraph', 'epigraph-src': 'blk-epigraph-src',
  cite: 'blk-cite', v: 'blk-v', h1: 'blk-h1', h2: 'blk-h2', h3: 'blk-h3', h4: 'blk-h3', h5: 'blk-h3', h6: 'blk-h3',
  pre: 'blk-pre', empty: 'blk-empty',
};

export function buildFlow(book) {
  const flow = document.createElement('article');
  flow.className = 'r-flow';
  flow.setAttribute('aria-label', book.title ? `Текст книги «${book.title}»` : 'Текст книги');

  book.chapters.forEach((chapter, ci) => {
    const section = document.createElement('section');
    section.className = 'r-chapter';
    section.dataset.chapter = String(ci);

    const titleText = (chapter.title || '').trim();
    const first = chapter.blocks && chapter.blocks[0];
    const firstIsSame = first && /^h[1-6]$/.test(first.tag) && titleText && blockText(first).toLowerCase() === titleText.toLowerCase();

    if (titleText && !firstIsSame) {
      const h = document.createElement('h2');
      h.className = 'blk blk-h1';
      h.id = `b-${ci}-t`;
      h.dataset.b = `${ci}:t`;
      h.textContent = titleText;
      section.append(h);
    }

    (chapter.blocks || []).forEach((block, bi) => {
      const node = document.createElement(TAG_MAP[block.tag] || 'p');
      node.className = `blk ${CLASS_MAP[block.tag] || 'blk-p'}`;
      node.id = `b-${ci}-${bi}`;
      node.dataset.b = `${ci}:${bi}`;
      if (block.tag === 'empty') node.setAttribute('aria-hidden', 'true');
      else appendInline(node, block.children || []);
      section.append(node);
    });

    if (section.childNodes.length) flow.append(section);
  });

  return flow;
}

function appendInline(parent, children) {
  for (const child of children) {
    if (typeof child === 'string') { parent.append(document.createTextNode(child)); continue; }
    switch (child.tag) {
      case 'i': appendInline(parent.appendChild(document.createElement('em')), child.children || []); break;
      case 'b': appendInline(parent.appendChild(document.createElement('strong')), child.children || []); break;
      case 's': appendInline(parent.appendChild(document.createElement('s')), child.children || []); break;
      case 'sup': appendInline(parent.appendChild(document.createElement('sup')), child.children || []); break;
      case 'sub': appendInline(parent.appendChild(document.createElement('sub')), child.children || []); break;
      case 'code': appendInline(parent.appendChild(document.createElement('code')), child.children || []); break;
      case 'br': parent.append(document.createElement('br')); break;
      case 'a': {
        const a = document.createElement('a');
        a.href = child.attrs && child.attrs.href ? child.attrs.href : '#';
        appendInline(a, child.children || []);
        parent.append(a);
        break;
      }
      case 'img': {
        const img = document.createElement('img');
        img.className = 'blk-img';
        img.src = child.attrs.src;
        img.alt = child.attrs.alt || '';
        img.loading = 'lazy';
        img.draggable = false;
        parent.append(img);
        break;
      }
      default:
        appendInline(parent, child.children || []);
    }
  }
}
