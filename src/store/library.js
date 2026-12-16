import { dbGet, dbPut, dbDelete, dbGetAll, dbGetAllByIndex } from './db.js';
import { parseBook } from '../core/formats.js';

export function hashBytes(bytes) {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) {
    h ^= bytes[i];
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(36);
}

export function bookIdFor(bytes) {
  return `b_${hashBytes(bytes)}_${bytes.length.toString(36)}`;
}

function uid(prefix) {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') return `${prefix}_${crypto.randomUUID()}`;
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

export async function importBook({ name, bytes, title, author }) {
  const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const parsed = await parseBook({ name, bytes: data, title, author });
  if (author && !parsed.author) parsed.author = author;
  const id = bookIdFor(data);
  const existing = await dbGet('books', id);
  const record = {
    id,
    title: parsed.title || title || 'Без названия',
    author: parsed.author || author || null,
    language: parsed.language || 'ru',
    format: parsed.format,
    chapters: parsed.chapters,
    cover: parsed.cover || null,
    sourceName: name || null,
    size: data.length,
    addedAt: existing ? existing.addedAt : Date.now(),
  };
  await dbPut('books', record);
  return record;
}

export async function listBooks() {
  const [books, progress] = await Promise.all([dbGetAll('books'), dbGetAll('progress')]);
  const byBook = new Map(progress.map((p) => [p.bookId, p]));
  return books
    .map((b) => {
      const p = byBook.get(b.id);
      return {
        id: b.id,
        title: b.title,
        author: b.author,
        format: b.format,
        cover: b.cover || null,
        size: b.size,
        addedAt: b.addedAt,
        chapters: b.chapters.length,
        percent: p ? p.percent || 0 : 0,
        started: !!p,
        updatedAt: p ? p.updatedAt : 0,
      };
    })
    .sort((a, b) => (b.updatedAt || b.addedAt) - (a.updatedAt || a.addedAt));
}

export async function getBook(id) {
  return dbGet('books', id);
}

export async function deleteBook(id) {
  const marks = await dbGetAllByIndex('bookmarks', 'byBook', id);
  await Promise.all(marks.map((m) => dbDelete('bookmarks', m.id)));
  await dbDelete('progress', id);
  await dbDelete('books', id);
}

export async function getProgress(bookId) {
  return dbGet('progress', bookId);
}

export async function saveProgress(bookId, anchor, percent) {
  return dbPut('progress', { bookId, anchor, percent, updatedAt: Date.now() });
}

export async function listBookmarks(bookId) {
  const list = await dbGetAllByIndex('bookmarks', 'byBook', bookId);
  return list.sort((a, b) => a.createdAt - b.createdAt);
}

export async function addBookmark({ bookId, anchor, chapterTitle, snippet }) {
  const record = {
    id: uid('bm'),
    bookId,
    anchor,
    chapterTitle: chapterTitle || '',
    snippet: snippet || '',
    createdAt: Date.now(),
  };
  await dbPut('bookmarks', record);
  return record;
}

export async function deleteBookmark(id) {
  return dbDelete('bookmarks', id);
}

// First launch on a fresh device: fill the shelf with the bundled demo books.
export async function seedIfNeeded() {
  const flag = await dbGet('meta', 'seeded');
  const books = await dbGetAll('books');
  if (flag || books.length) return 0;
  let manifest;
  try {
    const res = await fetch('seed/books.json', { cache: 'no-cache' });
    if (!res.ok) return 0;
    manifest = await res.json();
  } catch {
    return 0;
  }
  let count = 0;
  for (const entry of manifest.books || []) {
    try {
      const res = await fetch('seed/books/' + encodeURIComponent(entry.file));
      if (!res.ok) continue;
      const bytes = new Uint8Array(await res.arrayBuffer());
      await importBook({ name: entry.file, bytes, title: entry.title, author: entry.author });
      count++;
    } catch (err) {
      console.warn('MiniReader: не удалось загрузить демо-книгу', entry.file, err);
    }
  }
  if (count > 0) await dbPut('meta', { key: 'seeded', value: true, at: Date.now() });
  return count;
}
