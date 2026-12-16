// Загружает нужные крейты с crates.io через Node (нативный TLS) и раскладывает в vendor/.
// Запуск: node tools/fetch-vendor.mjs
import { createHash } from 'node:crypto';
import { mkdirSync, writeFileSync, rmSync, readFileSync, readdirSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import path from 'node:path';

const CRATES = [
  ['windows-sys', '0.59.0'],
  ['windows-targets', '0.52.6'],
  ['windows_x86_64_msvc', '0.52.6'],
  ['windows_x86_64_gnu', '0.52.6'],
  ['windows_x86_64_gnullvm', '0.52.6'],
  ['windows_aarch64_msvc', '0.52.6'],
  ['windows_aarch64_gnullvm', '0.52.6'],
  ['windows_i686_msvc', '0.52.6'],
  ['windows_i686_gnu', '0.52.6'],
  ['windows_i686_gnullvm', '0.52.6'],
];

function untar(tgz, dest) {
  const buf = gunzipSync(tgz);
  let off = 0;
  while (off + 512 <= buf.length) {
    const name = buf.subarray(off, off + 100).toString('utf8').replace(/\0.*$/, '');
    if (!name) break;
    const size = parseInt(buf.subarray(off + 124, off + 136).toString('utf8').replace(/\0.*$/, '').trim() || '0', 8);
    const type = String.fromCharCode(buf[off + 156]);
    const data = buf.subarray(off + 512, off + 512 + size);
    const target = path.join(dest, name);
    if (type === '5') mkdirSync(target, { recursive: true });
    else if (type === '0' || type === '\0') {
      mkdirSync(path.dirname(target), { recursive: true });
      writeFileSync(target, data);
    }
    off += 512 + Math.ceil(size / 512) * 512;
  }
}

function walk(dir, base = dir, out = []) {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, base, out);
    else out.push(path.relative(base, p).replace(/\\/g, '/'));
  }
  return out;
}

const vendorDir = path.resolve('vendor');
rmSync(vendorDir, { recursive: true, force: true });
mkdirSync(vendorDir, { recursive: true });

for (const [name, version] of CRATES) {
  const url = `https://static.crates.io/crates/${name}/${name}-${version}.crate`;
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  const tgz = Buffer.from(await res.arrayBuffer());
  untar(tgz, vendorDir);
  const dir = path.join(vendorDir, `${name}-${version}`);
  const files = {};
  for (const rel of walk(dir)) {
    files[rel] = createHash('sha256').update(readFileSync(path.join(dir, rel))).digest('hex');
  }
  const pkg = createHash('sha256').update(tgz).digest('hex');
  writeFileSync(path.join(dir, '.cargo-checksum.json'), JSON.stringify({ files, package: pkg }));
  console.log('vendored', name, version);
}
