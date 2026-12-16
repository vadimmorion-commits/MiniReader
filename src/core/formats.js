import { parseFb2 } from './fb2.js';
import { parseEpub } from './epub.js';
import { parseTxt } from './txt.js';

export const SUPPORTED_EXTENSIONS = ['fb2', 'epub', 'txt'];

export function baseName(name) {
  const file = String(name || '').replace(/\\/g, '/').split('/').pop() || '';
  return file.replace(/\.[^.]+$/, '').trim();
}

export function detectFormat(name, bytes) {
  const ext = (String(name || '').split('.').pop() || '').toLowerCase();
  if (ext === 'fb2') return 'fb2';
  if (ext === 'epub') return 'epub';
  if (ext === 'txt' || ext === 'text') return 'txt';
  if (bytes && bytes.length >= 2 && bytes[0] === 0x50 && bytes[1] === 0x4b) return 'epub';
  if (bytes) {
    const head = new TextDecoder('latin1').decode(bytes.subarray(0, 4096));
    if (/<FictionBook[\s>]/i.test(head)) return 'fb2';
  }
  return 'txt';
}

export async function parseBook({ name, bytes, title, author }) {
  const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const format = detectFormat(name, data);
  if (format === 'fb2') return parseFb2(data, { title });
  if (format === 'epub') return parseEpub(data, { title });
  return parseTxt(data, { title: title || baseName(name) || 'Без названия', author });
}
