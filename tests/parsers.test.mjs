import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

import { parseMarkup, decodeEntities, findFirst, findAll, textOf, localName } from '../src/core/xml.js';
import { decodeBytes } from '../src/core/text.js';
import { readZip } from '../src/core/zip.js';
import { parseFb2 } from '../src/core/fb2.js';
import { parseEpub, resolvePath } from '../src/core/epub.js';
import { parseTxt } from '../src/core/txt.js';
import { detectFormat, parseBook, baseName, SUPPORTED_EXTENSIONS } from '../src/core/formats.js';
import { blockText, inlineText, normalizeInline } from '../src/core/model.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const seedDir = path.join(here, '..', 'seed', 'books');
const seedBook = (name) => new Uint8Array(fs.readFileSync(path.join(seedDir, name)));
const enc = (s) => new TextEncoder().encode(s);

function crc32(bytes) {
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) {
    crc ^= bytes[i];
    for (let k = 0; k < 8; k++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }
  return (crc ^ 0xffffffff) >>> 0;
}

// Builds a tiny ZIP archive in memory; `deflate` selects store (0) or deflate (8) per entry.
function makeZip(entries) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const { name, data, deflate } of entries) {
    const raw = typeof data === 'string' ? enc(data) : data;
    const nameBytes = enc(name);
    const method = deflate ? 8 : 0;
    const body = deflate ? zlib.deflateRawSync(raw) : raw;
    const crc = crc32(raw);

    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x800, 6);
    local.writeUInt16LE(method, 8);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(body.length, 18);
    local.writeUInt32LE(raw.length, 22);
    local.writeUInt16LE(nameBytes.length, 26);
    local.writeUInt16LE(0, 28);
    locals.push(local, Buffer.from(nameBytes), Buffer.from(body));

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x800, 8);
    central.writeUInt16LE(method, 10);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(body.length, 20);
    central.writeUInt32LE(raw.length, 24);
    central.writeUInt16LE(nameBytes.length, 28);
    central.writeUInt32LE(offset, 42);
    centrals.push(central, Buffer.from(nameBytes));

    offset += 30 + nameBytes.length + body.length;
  }
  const cd = Buffer.concat(centrals);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(cd.length, 12);
  eocd.writeUInt32LE(offset, 16);
  return new Uint8Array(Buffer.concat([...locals, cd, eocd]));
}

test('xml: attributes, entities, comments, CDATA and self-closing tags', () => {
  const src = '<root a="1 &amp; 2" b=\'x>y\'><p>Привет &laquo;мир&raquo; &#8212; &#x2116;<!-- c --><![CDATA[<raw>&]]></p><br/><empty /></root>';
  const tree = parseMarkup(src);
  const root = findFirst(tree, 'root');
  assert.equal(root.attrs.a, '1 & 2');
  assert.equal(root.attrs.b, 'x>y');
  const p = findFirst(root, 'p');
  assert.equal(textOf(p), 'Привет «мир» — №<raw>&');
  assert.equal(findAll(root, 'br').length, 1);
  assert.equal(findAll(root, 'empty').length, 1);
  assert.equal(decodeEntities('&nbsp;&mdash;&#33;&unknown;'), '\u00a0\u2014!&unknown;');
});

test('xml: namespaced tags match by local name and broken markup does not hang', () => {
  const tree = parseMarkup('<fb:section><fb:title>Глава <emphasis>1</emphasis></fb:title><p>Текст');
  const title = findFirst(tree, 'title');
  assert.ok(title);
  assert.equal(localName(title.tag), 'title');
  assert.equal(textOf(title).replace(/\s+/g, ' ').trim(), 'Глава 1');
  assert.equal(textOf(tree), 'Глава 1Текст');
  assert.equal(textOf(parseMarkup('<p>a < b и c > d</p>').children[0]).includes('a'), true);
});

test('decodeBytes: cp1251, UTF-8 BOM, UTF-16LE BOM and declared windows-1251', () => {
  const cp1251 = new Uint8Array([0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2, 0x2C, 0x20, 0xEC, 0xE8, 0xF0, 0x21]);
  assert.equal(decodeBytes(cp1251), 'Привет, мир!');

  const utf8Bom = new Uint8Array([0xEF, 0xBB, 0xBF, ...enc('Ёлка')]);
  assert.equal(decodeBytes(utf8Bom), 'Ёлка');

  const utf16le = new Uint8Array([0xFF, 0xFE, 0x14, 0x04, 0x30, 0x04]);
  assert.equal(decodeBytes(utf16le), 'Да');

  const xmlHead = enc('<?xml version="1.0" encoding="windows-1251"?><p>');
  const declared = new Uint8Array([...xmlHead, 0xC4, 0xE0, ...enc('</p>')]);
  assert.equal(decodeBytes(declared), '<?xml version="1.0" encoding="windows-1251"?><p>Да</p>');

  assert.equal(decodeBytes(enc('Просто UTF-8')), 'Просто UTF-8');
});

test('zip: reads stored and deflated entries by name, case-insensitively', async () => {
  const zip = await readZip(makeZip([
    { name: 'mimetype', data: 'application/epub+zip' },
    { name: 'OEBPS/Text/ch1.xhtml', data: '<html><body><p>Сжатый текст</p></body></html>', deflate: true },
  ]));
  assert.equal(zip.names().sort().join('|'), 'OEBPS/Text/ch1.xhtml|mimetype');
  assert.equal(await zip.text('mimetype'), 'application/epub+zip');
  assert.equal(zip.canonical('oebps/text/CH1.xhtml'), 'OEBPS/Text/ch1.xhtml');
  assert.equal(await zip.text('oebps/text/ch1.xhtml'), '<html><body><p>Сжатый текст</p></body></html>');
  assert.equal(zip.has('missing.txt'), false);
  assert.equal(await zip.bytes('missing.txt'), null);
  await assert.rejects(() => readZip(enc('not a zip at all, definitely not one')));
  await assert.rejects(() => readZip(new Uint8Array(0)));
});

test('fb2 synthetic: title, author, emphasis, poem, epigraph and notes are mapped', () => {
  const xml = `<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
  <description>
    <title-info>
      <genre>prose_classic</genre>
      <author><first-name>Иван</first-name><last-name>Тестов</last-name></author>
      <book-title>Проба пера</book-title>
      <lang>ru</lang>
    </title-info>
  </description>
  <body>
    <title><p>Проба пера</p></title>
    <section>
      <title><p>Глава первая</p></title>
      <epigraph><p>Строки эпиграфа</p><text-author>Некий автор</text-author></epigraph>
      <p>Начало <emphasis>важного</emphasis> текста.</p>
      <poem><stanza><v>Первая строка</v><v>Вторая строка</v></stanza></poem>
    </section>
  </body>
  <body name="notes">
    <section id="n1"><title><p>1</p></title><p>Текст примечания.</p></section>
  </body>
</FictionBook>`;
  const book = parseFb2(enc(xml));
  assert.equal(book.title, 'Проба пера');
  assert.equal(book.author, 'Иван Тестов');
  assert.equal(book.language, 'ru');
  assert.equal(book.format, 'fb2');
  // Main body + FB2 notes body, which readers show as the last chapter.
  assert.equal(book.chapters.length, 2);

  const chapter = book.chapters[0];
  assert.equal(chapter.title, 'Глава первая');
  const tags = chapter.blocks.map((b) => b.tag);
  assert.ok(tags.includes('h1'));
  assert.ok(tags.includes('epigraph'));
  assert.ok(tags.includes('epigraph-src'));
  assert.equal(tags.filter((t) => t === 'v').length, 2);

  const para = chapter.blocks.find((b) => b.tag === 'p' && blockText(b).startsWith('Начало'));
  assert.equal(blockText(para), 'Начало важного текста.');
  assert.equal(inlineText(para.children), 'Начало важного текста.');
  assert.ok(para.children.some((c) => typeof c === 'object' && c.tag === 'i' && inlineText(c.children) === 'важного'), 'emphasis keeps inline markup');
  assert.equal(chapter.blocks.find((b) => b.tag === 'epigraph-src').children.join(''), 'Некий автор');

  const notes = book.chapters[1];
  assert.equal(notes.title, '1');
  assert.ok(notes.blocks.some((b) => b.tag === 'p' && blockText(b) === 'Текст примечания.'));
});

test('fb2 seed book "Капитанская дочка" parses into readable chapters', () => {
  const book = parseFb2(seedBook('kapitanskaya-dochka.fb2'));
  assert.equal(book.format, 'fb2');
  assert.equal(book.title, 'Капитанская дочка');
  assert.match(book.author, /Пушкин/);
  assert.equal(book.chapters.length, 15);
  assert.match(book.chapters[0].title, /^Глава I\./);
  assert.match(book.chapters[0].blocks[0].children.join(''), /Сержант гвардии/);
  assert.ok(book.chapters.some((c) => /Пропущенная глава/.test(c.title)));

  let paragraphs = 0;
  let epigraphs = 0;
  for (const c of book.chapters) {
    for (const b of c.blocks) {
      if (b.tag === 'p') {
        paragraphs++;
        const text = blockText(b);
        assert.ok(text.length > 0, 'no empty paragraphs');
        assert.ok(!/\{\{|\}\}|\[\[|\]\]|§H§/.test(text), `wiki leftovers in: ${text.slice(0, 80)}`);
        assert.ok(!/<[a-z/]/i.test(text), `html leftovers in: ${text.slice(0, 80)}`);
      }
      if (b.tag === 'epigraph') epigraphs++;
    }
  }
  assert.ok(paragraphs > 500, `paragraphs: ${paragraphs}`);
  assert.ok(epigraphs > 0);
});

test('epub seed book "Шинель" parses through OPF, spine and XHTML', async () => {
  const book = await parseEpub(seedBook('shinel.epub'));
  assert.equal(book.format, 'epub');
  assert.equal(book.title, 'Шинель');
  assert.match(book.author, /Гоголь/);
  assert.equal(book.chapters.length, 1);
  assert.equal(book.chapters[0].title, 'Шинель');
  const blocks = book.chapters[0].blocks;
  assert.ok(blocks.length >= 20, `blocks: ${blocks.length}`);
  assert.ok(/В департаменте/.test(blockText(blocks.find((b) => b.tag === 'p'))));
  for (const b of blocks) {
    if (b.tag !== 'p' && b.tag !== 'h2') continue;
    const text = blockText(b);
    assert.ok(!/<\/?(p|i|em|strong|span|div|br)\b/i.test(text), `html leftovers in: ${text.slice(0, 80)}`);
    assert.ok(!/[<>]/.test(text), `angle brackets in: ${text.slice(0, 80)}`);
  }
});

test('resolvePath handles relative and rooted hrefs', () => {
  assert.equal(resolvePath('OEBPS/content.opf', 'Text/ch1.xhtml'), 'OEBPS/Text/ch1.xhtml');
  assert.equal(resolvePath('OEBPS/Text/ch1.xhtml', '../Images/pic.png'), 'OEBPS/Images/pic.png');
  assert.equal(resolvePath('OEBPS/content.opf', '/OEBPS/Text/ch1.xhtml'), 'OEBPS/Text/ch1.xhtml');
  assert.equal(resolvePath('content.opf', './ch1.xhtml'), 'ch1.xhtml');
});

test('epub synthetic: chapters from navigation and inline markup survive', async () => {
  const zip = makeZip([
    { name: 'mimetype', data: 'application/epub+zip' },
    { name: 'META-INF/container.xml', data: '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>' },
    { name: 'OEBPS/content.opf', data: `<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Тестовая книга</dc:title><dc:creator>Автор Тестов</dc:creator><dc:language>ru</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="Text/ch1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="Text/ch2.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>`, deflate: true },
    { name: 'OEBPS/nav.xhtml', data: `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="Text/ch1.xhtml">Первая</a></li><li><a href="Text/ch2.xhtml">Вторая</a></li></ol></nav></body></html>`, deflate: true },
    { name: 'OEBPS/Text/ch1.xhtml', data: `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Первая</title></head><body><h1>Первая</h1><p>Абзац с <em>курсивом</em> и <strong>жирным</strong>.</p></body></html>`, deflate: true },
    { name: 'OEBPS/Text/ch2.xhtml', data: `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Вторая</title></head><body><h1>Вторая</h1><p>Ещё один абзац.</p></body></html>` },
  ]);
  const book = await parseEpub(zip);
  assert.equal(book.title, 'Тестовая книга');
  assert.equal(book.author, 'Автор Тестов');
  assert.equal(book.chapters.length, 2);
  assert.equal(book.chapters[0].title, 'Первая');
  assert.equal(book.chapters[1].title, 'Вторая');
  const firstPara = book.chapters[0].blocks.find((b) => b.tag === 'p');
  assert.equal(blockText(firstPara), 'Абзац с курсивом и жирным.');
  const tags = [];
  const walk = (items) => { for (const it of items) { if (it && typeof it === 'object') { tags.push(it.tag); if (it.children) walk(it.children); } } };
  walk(firstPara.children);
  assert.ok(tags.includes('i') && tags.includes('b'), `inline tags: ${tags.join(',')}`);
});

test('txt seed book "Муму" in cp1251 is decoded and split into paragraphs', () => {
  const bytes = seedBook('mumu.txt');
  const raw = decodeBytes(bytes);
  assert.ok(raw.includes('Герасим'));
  assert.ok(!raw.includes('\uFFFD'), 'no replacement characters after cp1251 decoding');

  const book = parseTxt(bytes, { title: 'Муму', author: 'Иван Тургенев' });
  assert.equal(book.title, 'Муму');
  assert.equal(book.author, 'Иван Тургенев');
  assert.equal(book.format, 'txt');
  assert.equal(book.chapters.length, 1);
  const blocks = book.chapters[0].blocks;
  assert.ok(blocks.filter((b) => b.tag === 'p').length > 30);
  assert.equal(blockText(blocks[0]), 'Муму');
  assert.ok(/В одной из отдаленных улиц Москвы/.test(blockText(blocks[1])));
});

test('txt synthetic: heading lines start chapters and soft-wrapped lines join', () => {
  const text = 'Глава 1\nПервая строка\nвторая строка.\n\nНовый абзац.\n\nГлава 2\nЕщё текст.\n';
  const book = parseTxt(text, { title: 'Книга' });
  assert.equal(book.chapters.length, 2);
  assert.equal(book.chapters[0].title, 'Глава 1');
  assert.equal(book.chapters[1].title, 'Глава 2');
  const p = book.chapters[0].blocks.find((b) => b.tag === 'p');
  assert.equal(blockText(p), 'Первая строка вторая строка.');
});

test('format detection and parseBook dispatch', async () => {
  assert.deepEqual(SUPPORTED_EXTENSIONS, ['fb2', 'epub', 'txt']);
  assert.equal(baseName('C:\\Books\\Моя книга.fb2'), 'Моя книга');
  assert.equal(baseName('a/b/shinel.epub'), 'shinel');

  assert.equal(detectFormat('book.fb2', new Uint8Array()), 'fb2');
  assert.equal(detectFormat('book.EPUB', new Uint8Array()), 'epub');
  assert.equal(detectFormat('book.txt', new Uint8Array()), 'txt');
  assert.equal(detectFormat('noext', new Uint8Array([0x50, 0x4b, 0x03, 0x04])), 'epub');
  assert.equal(detectFormat('noext', enc('<?xml version="1.0"?><FictionBook xmlns="x">')), 'fb2');
  assert.equal(detectFormat('noext', enc('Просто текст')), 'txt');

  const book = await parseBook({ name: 'x.txt', bytes: enc('Привет, это текст.') });
  assert.equal(book.format, 'txt');
  assert.equal(book.title, 'x');
  assert.equal(blockText(book.chapters[0].blocks[0]), 'Привет, это текст.');

  const fb2 = await parseBook({ name: 'kapitanskaya-dochka.fb2', bytes: seedBook('kapitanskaya-dochka.fb2') });
  assert.equal(fb2.format, 'fb2');
  assert.equal(fb2.title, 'Капитанская дочка');
});

test('model helpers: normalizeInline merges strings and keeps nested markup', () => {
  const out = normalizeInline(['a', 'b', null, ['c', { tag: 'i', children: ['d', 'e'] }], { tag: 'br' }]);
  assert.equal(out.length, 3);
  assert.equal(out[0], 'abc');
  assert.deepEqual(out[1], { tag: 'i', children: ['de'] });
  assert.equal(inlineText(out), 'abcde ');
});
