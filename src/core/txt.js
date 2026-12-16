import { decodeBytes } from './text.js';
import { cleanTitle } from './model.js';

const HEADING_RE = /^(глава|часть|отдел|книга|пролог|эпилог|chapter|part|book)(?=$|[\s\d.:—–-])/i;

function looksLikeHeading(line) {
  if (/[.!?…,:;]$/.test(line)) return false;
  if (HEADING_RE.test(line) && line.length <= 70) return true;
  if (line.length <= 48 && /[A-Za-zА-Яа-яЁё]/.test(line) && line === line.toUpperCase() && /^[A-ZА-ЯЁ0-9 IVXLCDM.,:—\-–]+$/.test(line)) {
    return line.split(/\s+/).length <= 6;
  }
  return false;
}

export function parseTxt(input, opts = {}) {
  let text = typeof input === 'string' ? input : decodeBytes(input);
  text = text.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').replace(/\f/g, '\n\n');

  const chapters = [];
  let current = { title: '', blocks: [] };
  let paragraph = [];

  const flushParagraph = () => {
    const joined = cleanTitle(paragraph.join(' '));
    paragraph = [];
    if (joined) current.blocks.push({ tag: 'p', children: [joined] });
  };
  const closeChapter = () => {
    flushParagraph();
    if (current.blocks.length) chapters.push(current);
  };

  for (const raw of text.split('\n')) {
    const line = raw.replace(/[ \t\u00a0]+/g, ' ').trim();
    if (!line) { flushParagraph(); continue; }
    if (looksLikeHeading(line)) {
      closeChapter();
      current = { title: line, blocks: [{ tag: 'h2', children: [line] }] };
      continue;
    }
    paragraph.push(line);
  }
  closeChapter();

  if (!chapters.length) throw new Error('В текстовом файле нет содержимого');
  return {
    title: opts.title || 'Без названия',
    author: opts.author || null,
    language: 'ru',
    format: 'txt',
    chapters,
    cover: null,
  };
}
