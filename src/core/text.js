// Decoding of plain bytes into text with Russian-library friendly guesses:
// BOM → UTF-8 → XML/HTML declared charset → windows-1251 / cp866.

export function stripControlChars(s) {
  return s.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\ufffe\uffff]/g, '');
}

function tryDecode(bytes, encoding, fatal) {
  try {
    return new TextDecoder(encoding, { fatal: !!fatal }).decode(bytes);
  } catch {
    return null;
  }
}

function sniffDeclaredEncoding(bytes) {
  const head = new TextDecoder('latin1').decode(bytes.subarray(0, 2048));
  const xml = /<\?xml[^>]*encoding\s*=\s*["']([\w.:-]+)["']/i.exec(head);
  if (xml) return xml[1];
  const meta = /<meta[^>]+charset\s*=\s*["']?([\w.:-]+)/i.exec(head);
  if (meta) return meta[1];
  return null;
}

export function decodeBytes(input) {
  const bytes = input instanceof Uint8Array ? input : new Uint8Array(input);
  if (bytes.length >= 3 && bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf) {
    return stripControlChars(new TextDecoder('utf-8').decode(bytes.subarray(3)));
  }
  if (bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe) {
    return stripControlChars(new TextDecoder('utf-16le').decode(bytes.subarray(2)));
  }
  if (bytes.length >= 2 && bytes[0] === 0xfe && bytes[1] === 0xff) {
    return stripControlChars(new TextDecoder('utf-16be').decode(bytes.subarray(2)));
  }
  const utf8 = tryDecode(bytes, 'utf-8', true);
  if (utf8 != null) return stripControlChars(utf8);

  const declared = sniffDeclaredEncoding(bytes);
  if (declared) {
    const decoded = tryDecode(bytes, declared, false);
    if (decoded != null) return stripControlChars(decoded);
  }
  return stripControlChars(tryDecode(bytes, 'windows-1251', false) ?? new TextDecoder('latin1').decode(bytes));
}
