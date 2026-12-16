#!/usr/bin/env node
// Rasterizes the 18 MiniReader UI icons from the AI Studio template (24x24 viewBox,
// stroke 1.9, round caps/joins) to white-on-transparent 512x512 PNGs in assets/icons.
// Usage: node tools/make-ui-icons.mjs

import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const outDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', 'assets', 'icons');
fs.mkdirSync(outDir, { recursive: true });

const SIZE = 256;
const VB = 24;
const STROKE = 1.9;
const S = SIZE / VB;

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

function arcToPoints(x1, y1, rx, ry, phiDeg, largeArc, sweep, x2, y2) {
  if (rx === 0 || ry === 0) return [[x2, y2]];
  const phi = (phiDeg * Math.PI) / 180;
  const cosP = Math.cos(phi), sinP = Math.sin(phi);
  const dx = (x1 - x2) / 2, dy = (y1 - y2) / 2;
  const x1p = cosP * dx + sinP * dy;
  const y1p = -sinP * dx + cosP * dy;
  rx = Math.abs(rx); ry = Math.abs(ry);
  const lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
  if (lam > 1) { const k = Math.sqrt(lam); rx *= k; ry *= k; }
  const sign = largeArc !== sweep ? 1 : -1;
  let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
  if (num < 0) num = 0;
  const den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
  const coef = sign * Math.sqrt(num / den);
  const cxp = (coef * rx * y1p) / ry;
  const cyp = (-coef * ry * x1p) / rx;
  const cx = cosP * cxp - sinP * cyp + (x1 + x2) / 2;
  const cy = sinP * cxp + cosP * cyp + (y1 + y2) / 2;
  const ang = (ux, uy, vx, vy) => {
    const a = Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
    return a;
  };
  const theta1 = ang(1, 0, (x1p - cxp) / rx, (y1p - cyp) / ry);
  let dTheta = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
  if (!sweep && dTheta > 0) dTheta -= 2 * Math.PI;
  if (sweep && dTheta < 0) dTheta += 2 * Math.PI;
  const n = Math.max(8, Math.ceil(Math.abs(dTheta) / 0.04));
  const pts = [];
  for (let i = 1; i <= n; i++) {
    const t = theta1 + (dTheta * i) / n;
    const ex = rx * Math.cos(t), ey = ry * Math.sin(t);
    pts.push([cosP * ex - sinP * ey + cx, sinP * ex + cosP * ey + cy]);
  }
  pts[pts.length - 1] = [x2, y2];
  return pts;
}

// Parses an SVG path into subpaths: [{ pts: [[x,y],...], closed }].
function parsePath(d) {
  const re = /([MmLlHhVvAaZz])|(-?\d*\.?\d+(?:e[-+]?\d+)?)/gi;
  const toks = [];
  let m;
  while ((m = re.exec(d))) toks.push(m[1] ? m[1] : parseFloat(m[2]));
  let i = 0;
  let cmd = '';
  let cx = 0, cy = 0, sx = 0, sy = 0;
  const subs = [];
  let cur = null;
  const num = () => toks[i++];
  const isNum = () => i < toks.length && typeof toks[i] === 'number';
  const ensure = () => { if (!cur) { cur = { pts: [[cx, cy]], closed: false }; subs.push(cur); } };
  while (i < toks.length) {
    if (typeof toks[i] === 'string') cmd = toks[i++];
    const rel = cmd === cmd.toLowerCase();
    const C = cmd.toUpperCase();
    if (C === 'M') {
      const x = num() + (rel ? cx : 0), y = num() + (rel ? cy : 0);
      cx = x; cy = y; sx = x; sy = y;
      cur = { pts: [[x, y]], closed: false };
      subs.push(cur);
      cmd = rel ? 'l' : 'L';
    } else if (C === 'L') {
      ensure();
      const x = num() + (rel ? cx : 0), y = num() + (rel ? cy : 0);
      cx = x; cy = y;
      cur.pts.push([x, y]);
    } else if (C === 'H') {
      ensure();
      const x = num() + (rel ? cx : 0);
      cx = x;
      cur.pts.push([x, cy]);
    } else if (C === 'V') {
      ensure();
      const y = num() + (rel ? cy : 0);
      cy = y;
      cur.pts.push([cx, y]);
    } else if (C === 'A') {
      ensure();
      const rx = num(), ry = num(), rot = num(), la = num(), sw = num();
      const x = num() + (rel ? cx : 0), y = num() + (rel ? cy : 0);
      for (const p of arcToPoints(cx, cy, rx, ry, rot, la !== 0, sw !== 0, x, y)) cur.pts.push(p);
      cx = x; cy = y;
    } else if (C === 'Z') {
      if (cur) {
        cur.closed = true;
        cur.pts.push([sx, sy]);
      }
      cx = sx; cy = sy;
    } else {
      throw new Error('unsupported path command ' + cmd + ' in ' + d);
    }
  }
  return subs;
}

function circlePts(cx, cy, r) {
  const pts = [];
  const n = 64;
  for (let i = 0; i <= n; i++) {
    const t = (i / n) * Math.PI * 2;
    pts.push([cx + r * Math.cos(t), cy + r * Math.sin(t)]);
  }
  return pts;
}

function roundRectPts(x, y, w, h, r) {
  const d = `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${-r}v${-(h - 2 * r)}a${r} ${r} 0 0 1 ${r} ${-r}Z`;
  return parsePath(d)[0].pts;
}

// y-in-svg trims so wide strokes stay inside the 512 box (automatic margins).
const box = { x0: 1e9, y0: 1e9, x1: -1e9, y1: -1e9 };
const hit = (p, r) => {
  if (p[0] - r < box.x0) box.x0 = p[0] - r;
  if (p[1] - r < box.y0) box.y0 = p[1] - r;
  if (p[0] + r > box.x1) box.x1 = p[0] + r;
  if (p[1] + r > box.y1) box.y1 = p[1] + r;
};

const ICONS = {
  'add-book': {
    strokes: ['M5 4.5h9.5a2 2 0 0 1 2 2V19a1.5 1.5 0 0 1-1.5 1.5H5.5A1.5 1.5 0 0 1 4 19V5.5a1 1 0 0 1 1-1Z', 'M12 12h6M15 9v6'],
  },
  delete: {
    strokes: ['M5.5 7h13', 'M9.5 7V5.2a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1V7', 'M7.5 7l.8 11.4a1.5 1.5 0 0 0 1.5 1.4h4.4a1.5 1.5 0 0 0 1.5-1.4L16.5 7', 'M10.5 11v5M13.5 11v5'],
  },
  'back-library': { strokes: ['M19 12H5.5', 'M10.5 6.5 5 12l5.5 5.5'] },
  toc: { strokes: ['M5 7h14', 'M5 12h14', 'M5 17h9.5'] },
  bookmarks: { strokes: ['M7 4.5h10a1 1 0 0 1 1 1v14.2l-6-3.8-6 3.8V5.5a1 1 0 0 1 1-1Z'] },
  'bookmark-add': { strokes: ['M7 4.5h8.5a1 1 0 0 1 1 1v4', 'M16.5 15.5v4.2l-4.75-3-4.75 3V5.5a1 1 0 0 1 1-1', 'M15.5 11.5h5M18 9v5'] },
  settings: {
    strokes: ['M4.5 7h15M4.5 12h15M4.5 17h15'],
    fills: [[9, 7, 2], [15, 12, 2], [10.5, 17, 2]],
    fillAndStroke: true,
  },
  'close-book': { strokes: ['M6.5 6.5 17.5 17.5M17.5 6.5 6.5 17.5'] },
  prev: { strokes: ['M14.5 5.5 8 12l6.5 6.5'] },
  next: { strokes: ['M9.5 5.5 16 12l-6.5 6.5'] },
  'font-minus': { strokes: ['M6 12h12'] },
  'font-plus': { strokes: ['M6 12h12M12 6v12'] },
  theme: {
    strokes: ['M12 4.5a7.5 7.5 0 1 1 0 15a7.5 7.5 0 1 1 0-15Z'],
    fillPaths: ['M12 4.5a7.5 7.5 0 0 1 0 15V4.5Z'],
  },
  margins: {
    strokes: ['M8.5 8.5h7M8.5 12h7M8.5 15.5h5'],
    rects: [[4.5, 4.5, 15, 15, 2]],
  },
  autoformat: { strokes: ['M5 7h14M5 12h10M5 17h12', 'M17.5 10.5 19 12l-1.5 1.5'] },
  confirm: { strokes: ['M5.5 12.5 10 17l8.5-9.5'] },
  library: {
    strokes: [
      'M4.5 6a1.5 1.5 0 0 1 1.5-1.5h4.5A2.5 2.5 0 0 1 13 7v12.5a2 2 0 0 0-2-2H6A1.5 1.5 0 0 1 4.5 16V6Z',
      'M19.5 6a1.5 1.5 0 0 0-1.5-1.5h-4.5A2.5 2.5 0 0 0 11 7v12.5a2 2 0 0 1 2-2h5a1.5 1.5 0 0 0 1.5-1.5V6Z',
    ],
  },
  search: { strokes: ['m15.3 15.3 4.2 4.2'], circles: [[10.8, 10.8, 6]] },
  fullscreen: { strokes: ['M13 4.5h6.5V11', 'M19.5 4.5 13.5 10.5', 'M11 19.5H4.5V13', 'M4.5 19.5 10.5 13'] },
};

function renderIcon(spec) {
  const alpha = new Float32Array(SIZE * SIZE);
  const segs = [];
  const polys = [];
  const halfW = (STROKE * S) / 2;
  for (const d of spec.strokes || []) {
    for (const sub of parsePath(d)) {
      const pts = sub.pts;
      for (let k = 0; k + 1 < pts.length; k++) segs.push([pts[k][0] * S, pts[k][1] * S, pts[k + 1][0] * S, pts[k + 1][1] * S]);
    }
  }
  for (const c of spec.circles || []) {
    const pts = circlePts(c[0], c[1], c[2]).map(([x, y]) => [x * S, y * S]);
    for (let k = 0; k + 1 < pts.length; k++) segs.push([pts[k][0], pts[k][1], pts[k + 1][0], pts[k + 1][1]]);
  }
  for (const r of spec.rects || []) {
    const pts = roundRectPts(...r).map(([x, y]) => [x * S, y * S]);
    for (let k = 0; k + 1 < pts.length; k++) segs.push([pts[k][0], pts[k][1], pts[k + 1][0], pts[k + 1][1]]);
  }
  for (const d of spec.fillPaths || []) {
    for (const sub of parsePath(d)) polys.push(sub.pts.map(([x, y]) => [x * S, y * S]));
  }
  for (const c of spec.fills || []) {
    polys.push(circlePts(c[0], c[1], c[2]).map(([x, y]) => [x * S, y * S]));
    if (!spec.fillAndStroke) continue;
    const pts = circlePts(c[0], c[1], c[2]).map(([x, y]) => [x * S, y * S]);
    for (let k = 0; k + 1 < pts.length; k++) segs.push([pts[k][0], pts[k][1], pts[k + 1][0], pts[k + 1][1]]);
  }
  // Strokes: union of capsules, analytic coverage.
  for (const [x1, y1, x2, y2] of segs) {
    const pad = halfW + 1.5;
    const ix0 = Math.max(0, Math.floor(Math.min(x1, x2) - pad));
    const ix1 = Math.min(SIZE - 1, Math.ceil(Math.max(x1, x2) + pad));
    const iy0 = Math.max(0, Math.floor(Math.min(y1, y2) - pad));
    const iy1 = Math.min(SIZE - 1, Math.ceil(Math.max(y1, y2) + pad));
    const dx = x2 - x1, dy = y2 - y1;
    const len2 = dx * dx + dy * dy || 1;
    for (let py = iy0; py <= iy1; py++) {
      const cy = py + 0.5;
      for (let px = ix0; px <= ix1; px++) {
        const cx = px + 0.5;
        let t = ((cx - x1) * dx + (cy - y1) * dy) / len2;
        t = t < 0 ? 0 : t > 1 ? 1 : t;
        const ex = cx - (x1 + dx * t), ey = cy - (y1 + dy * t);
        const dist = Math.sqrt(ex * ex + ey * ey);
        const cov = halfW + 0.5 - dist;
        if (cov <= 0) continue;
        const a = cov >= 1 ? 1 : cov;
        const idx = py * SIZE + px;
        if (a > alpha[idx]) alpha[idx] = a;
      }
    }
  }
  // Fills: 4x4 supersampled even-odd scanline test.
  for (const poly of polys) {
    let minY = 1e9, maxY = -1e9, minX = 1e9, maxX = -1e9;
    for (const [x, y] of poly) {
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
    }
    const iy0 = Math.max(0, Math.floor(minY)), iy1 = Math.min(SIZE - 1, Math.ceil(maxY));
    const ix0 = Math.max(0, Math.floor(minX)), ix1 = Math.min(SIZE - 1, Math.ceil(maxX));
    const SS = 4;
    for (let py = iy0; py <= iy1; py++) {
      for (let px = ix0; px <= ix1; px++) {
        let hits = 0;
        for (let sy = 0; sy < SS; sy++) {
          const y = py + (sy + 0.5) / SS;
          for (let sx = 0; sx < SS; sx++) {
            const x = px + (sx + 0.5) / SS;
            let inside = false;
            for (let k = 0, j = poly.length - 1; k < poly.length; j = k++) {
              const xi = poly[k][0], yi = poly[k][1], xj = poly[j][0], yj = poly[j][1];
              if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
            }
            if (inside) hits++;
          }
        }
        if (!hits) continue;
        const idx = py * SIZE + px;
        const a = hits / (SS * SS);
        if (a > alpha[idx]) alpha[idx] = a;
      }
    }
  }
  const rgba = Buffer.alloc(SIZE * SIZE * 4);
  for (let i = 0; i < SIZE * SIZE; i++) {
    rgba[i * 4] = 255;
    rgba[i * 4 + 1] = 255;
    rgba[i * 4 + 2] = 255;
    rgba[i * 4 + 3] = Math.round(alpha[i] * 255);
  }
  return encodePng(SIZE, SIZE, rgba);
}

const names = Object.keys(ICONS);
for (const name of names) {
  const png = renderIcon(ICONS[name]);
  fs.writeFileSync(path.join(outDir, `${name}.png`), png);
  process.stdout.write(`${name}.png ${png.length} bytes\n`);
}
process.stdout.write(`done: ${names.length} icons -> ${outDir}\n`);
