import { inflateRaw } from './bytes.js';
import { decodeBytes } from './text.js';

// Minimal read-only ZIP reader: central directory + stored/deflate entries.

export async function readZip(input) {
  const bytes = input instanceof Uint8Array ? input : new Uint8Array(input);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

  let eocd = -1;
  const minPos = Math.max(0, bytes.length - 65558);
  for (let i = bytes.length - 22; i >= minPos; i--) {
    if (view.getUint32(i, true) === 0x06054b50) { eocd = i; break; }
  }
  if (eocd < 0) throw new Error('Файл не похож на EPUB: не найден ZIP-каталог');

  const count = view.getUint16(eocd + 10, true);
  let cd = view.getUint32(eocd + 16, true);
  const entries = new Map();

  for (let k = 0; k < count; k++) {
    if (cd + 46 > bytes.length || view.getUint32(cd, true) !== 0x02014b50) break;
    const flags = view.getUint16(cd + 8, true);
    const method = view.getUint16(cd + 10, true);
    const compSize = view.getUint32(cd + 20, true);
    const uncompSize = view.getUint32(cd + 24, true);
    const nameLen = view.getUint16(cd + 28, true);
    const extraLen = view.getUint16(cd + 30, true);
    const commentLen = view.getUint16(cd + 32, true);
    const localOff = view.getUint32(cd + 42, true);
    const nameBytes = bytes.subarray(cd + 46, cd + 46 + nameLen);
    let name = new TextDecoder('utf-8').decode(nameBytes);
    if (!(flags & 0x800) && name.includes('\uFFFD')) name = new TextDecoder('windows-1251').decode(nameBytes);
    entries.set(name.replace(/\\/g, '/'), { method, compSize, uncompSize, localOff });
    cd += 46 + nameLen + extraLen + commentLen;
  }
  if (!entries.size) throw new Error('ZIP-архив пуст или повреждён');

  const lowerIndex = new Map();
  for (const name of entries.keys()) lowerIndex.set(name.toLowerCase(), name);

  function canonical(name) {
    if (entries.has(name)) return name;
    const lower = name.toLowerCase();
    if (lowerIndex.has(lower)) return lowerIndex.get(lower);
    return null;
  }

  async function entryBytes(name) {
    const key = canonical(name);
    if (!key) return null;
    const e = entries.get(key);
    if (e.localOff + 30 > bytes.length || view.getUint32(e.localOff, true) !== 0x04034b50) {
      throw new Error(`ZIP: повреждён заголовок файла ${key}`);
    }
    const nameLen = view.getUint16(e.localOff + 26, true);
    const extraLen = view.getUint16(e.localOff + 28, true);
    const start = e.localOff + 30 + nameLen + extraLen;
    const raw = bytes.subarray(start, start + e.compSize);
    if (e.method === 0) return raw.slice();
    if (e.method === 8) return inflateRaw(raw);
    throw new Error(`ZIP: неподдерживаемый метод сжатия ${e.method} (${key})`);
  }

  return {
    names: () => [...entries.keys()],
    has: (name) => canonical(name) != null,
    canonical,
    bytes: entryBytes,
    text: async (name) => {
      const data = await entryBytes(name);
      return data == null ? null : decodeBytes(data);
    },
  };
}
