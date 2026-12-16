#!/usr/bin/env node
// Draws the MiniReader app icon (open book on terracotta) as PNG without any
// image library, and writes the SVG favicon. Usage: node tools/make-icons.mjs

import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const outDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', 'assets', 'icons');
fs.mkdirSync(outDir, { recursive: true });

const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([len, body, crc]);
}
function encodePng(w, h, rgba) {
  const stride = w * 4 + 1;
  const raw = Buffer.alloc(stride * h);
  for (let y = 0; y < h; y++) {
    raw[y * stride] = 0;
    Buffer.from(rgba.buffer, rgba.byteOffset + y * w * 4, w * 4).copy(raw, y * stride + 1);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const hex = (s) => [parseInt(s.slice(1, 3), 16), parseInt(s.slice(3, 5), 16), parseInt(s.slice(5, 7), 16)];
const ACCENT = hex('#9a3b22');
const ACCENT_DARK = hex('#7d2f1b');
const PAPER = hex('#fbf6ec');
const INK = hex('#d9c9b4');

// Signed-distance helpers in 512-space; return 1 inside.
function insideRoundRect(x, y, cx, cy, hw, hh, r) {
  const dx = Math.abs(x - cx) - (hw - r);
  const dy = Math.abs(y - cy) - (hh - r);
  const outside = Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) + Math.min(Math.max(dx, dy), 0);
  return outside <= r;
}
function rotate(x, y, cx, cy, deg) {
  const a = (deg * Math.PI) / 180;
  const dx = x - cx, dy = y - cy;
  return [cx + dx * Math.cos(a) - dy * Math.sin(a), cy + dx * Math.sin(a) + dy * Math.cos(a)];
}

function sample(x, y, pad) {
  const scale = 1 - pad;
  const px = 256 + (x - 256) / scale;
  const py = 256 + (y - 256) / scale;
  if (!insideRoundRect(px, py, 256, 256, 256, 256, pad ? 256 : 112)) return null;
  const bg = py > 320 ? ACCENT_DARK : ACCENT;
  const page = pageColor(px, py, 160, 5) ?? pageColor(px, py, 352, -5);
  return page ?? bg;
}

// Text lines on a page: the last line of a paragraph is shorter.
const PAGE_LINES = [58, 58, 58, 38];

function pageColor(px, py, cx, angle) {
  const [rx, ry] = rotate(px, py, cx, 262, angle);
  if (!insideRoundRect(rx, ry, cx, 262, 92, 118, 14)) return null;
  for (let i = 0; i < PAGE_LINES.length; i++) {
    const ly = 196 + i * 34;
    if (insideRoundRect(rx, ry, cx, ly, PAGE_LINES[i], 5, 5)) return INK;
  }
  return PAPER;
}

function render(size, pad) {
  const rgba = new Uint8Array(size * size * 4);
  const ss = 3;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let sy = 0; sy < ss; sy++) {
        for (let sx = 0; sx < ss; sx++) {
          const u = ((x + (sx + 0.5) / ss) / size) * 512;
          const v = ((y + (sy + 0.5) / ss) / size) * 512;
          const c = sample(u, v, pad);
          if (c) { r += c[0]; g += c[1]; b += c[2]; a += 1; }
        }
      }
      const total = ss * ss;
      const i = (y * size + x) * 4;
      if (a) { rgba[i] = Math.round(r / a); rgba[i + 1] = Math.round(g / a); rgba[i + 2] = Math.round(b / a); rgba[i + 3] = Math.round((a / total) * 255); }
    }
  }
  return encodePng(size, size, rgba);
}

fs.writeFileSync(path.join(outDir, 'icon-192.png'), render(192, 0.08));
fs.writeFileSync(path.join(outDir, 'icon-512.png'), render(512, 0.08));
fs.writeFileSync(path.join(outDir, 'icon-maskable-512.png'), render(512, 0.2));
fs.writeFileSync(path.join(outDir, 'favicon.svg'), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
  <rect width="512" height="512" rx="112" fill="#9a3b22"/>
  <g transform="rotate(5 160 262)"><rect x="68" y="144" width="184" height="236" rx="14" fill="#fbf6ec"/>
    <rect x="102" y="191" width="116" height="10" rx="5" fill="#d9c9b4"/><rect x="102" y="225" width="116" height="10" rx="5" fill="#d9c9b4"/>
    <rect x="102" y="259" width="116" height="10" rx="5" fill="#d9c9b4"/><rect x="102" y="293" width="76" height="10" rx="5" fill="#d9c9b4"/></g>
  <g transform="rotate(-5 352 262)"><rect x="260" y="144" width="184" height="236" rx="14" fill="#fbf6ec"/>
    <rect x="294" y="191" width="116" height="10" rx="5" fill="#d9c9b4"/><rect x="294" y="225" width="116" height="10" rx="5" fill="#d9c9b4"/>
    <rect x="294" y="259" width="116" height="10" rx="5" fill="#d9c9b4"/><rect x="294" y="293" width="76" height="10" rx="5" fill="#d9c9b4"/></g>
</svg>
`, 'utf8');
console.log('icons written to', outDir);
