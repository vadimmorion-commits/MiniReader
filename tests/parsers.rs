use std::fs;
use std::path::PathBuf;

use minireader::encoding::decode_bytes;
use minireader::epub::{parse_epub, resolve_path};
use minireader::fb2::parse_fb2;
use minireader::formats::{base_name, detect_format, parse_book, SUPPORTED_EXTENSIONS};
use minireader::inflate::inflate_raw;
use minireader::model::{Block, BlockKind, Inline};
use minireader::txt::parse_txt;
use minireader::xml::{decode_entities, find_all, find_first, local_name, parse_markup, text_of};
use minireader::zip::read_zip;

fn seed_book(name: &str) -> Vec<u8> {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("seed");
    p.push("books");
    p.push(name);
    fs::read(&p).unwrap_or_else(|e| panic!("cannot read {:?}: {}", p, e))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

fn stored_deflate_block(data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= 65535);
    let len = data.len() as u16;
    let nlen = !len;
    let mut out = vec![0x01];
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&nlen.to_le_bytes());
    out.extend_from_slice(data);
    out
}

struct ZipEntryInput<'a> {
    name: &'a str,
    data: &'a [u8],
    deflate: bool,
}

fn make_zip(entries: &[ZipEntryInput]) -> Vec<u8> {
    let mut locals: Vec<u8> = Vec::new();
    let mut centrals: Vec<u8> = Vec::new();
    let mut offset = 0u32;
    for e in entries {
        let name = e.name.as_bytes();
        let method: u16 = if e.deflate { 8 } else { 0 };
        let body: Vec<u8> = if e.deflate {
            stored_deflate_block(e.data)
        } else {
            e.data.to_vec()
        };
        let crc = crc32(e.data);

        let local_off = locals.len();
        let mut local = vec![0u8; 30];
        local[0..4].copy_from_slice(&0x0403_4b50u32.to_le_bytes());
        local[4..6].copy_from_slice(&20u16.to_le_bytes());
        local[6..8].copy_from_slice(&0x800u16.to_le_bytes());
        local[8..10].copy_from_slice(&method.to_le_bytes());
        local[14..18].copy_from_slice(&crc.to_le_bytes());
        local[18..22].copy_from_slice(&(body.len() as u32).to_le_bytes());
        local[22..26].copy_from_slice(&(e.data.len() as u32).to_le_bytes());
        local[26..28].copy_from_slice(&(name.len() as u16).to_le_bytes());
        locals.extend_from_slice(&local);
        locals.extend_from_slice(name);
        locals.extend_from_slice(&body);

        let mut central = vec![0u8; 46];
        central[0..4].copy_from_slice(&0x0201_4b50u32.to_le_bytes());
        central[4..6].copy_from_slice(&20u16.to_le_bytes());
        central[6..8].copy_from_slice(&20u16.to_le_bytes());
        central[8..10].copy_from_slice(&0x800u16.to_le_bytes());
        central[10..12].copy_from_slice(&method.to_le_bytes());
        central[16..20].copy_from_slice(&crc.to_le_bytes());
        central[20..24].copy_from_slice(&(body.len() as u32).to_le_bytes());
        central[24..28].copy_from_slice(&(e.data.len() as u32).to_le_bytes());
        central[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
        central[42..46].copy_from_slice(&offset.to_le_bytes());
        centrals.extend_from_slice(&central);
        centrals.extend_from_slice(name);

        offset = (local_off + 30 + name.len() + body.len()) as u32;
    }
    let cd_len = centrals.len() as u32;
    let mut out = locals;
    out.extend_from_slice(&centrals);
    let mut eocd = vec![0u8; 22];
    eocd[0..4].copy_from_slice(&0x0605_4b50u32.to_le_bytes());
    eocd[8..10].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    eocd[10..12].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    eocd[12..16].copy_from_slice(&cd_len.to_le_bytes());
    eocd[16..20].copy_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&eocd);
    out
}

fn u16le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn u32le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn find_deflated_entry(bytes: &[u8]) -> Option<(String, Vec<u8>, usize)> {
    let mut eocd = None;
    let min_pos = bytes.len().saturating_sub(65558);
    let mut i = bytes.len() - 22;
    loop {
        if u32le(bytes, i) == 0x0605_4b50 {
            eocd = Some(i);
            break;
        }
        if i == min_pos {
            break;
        }
        i -= 1;
    }
    let eocd = eocd?;
    let count = u16le(bytes, eocd + 10) as usize;
    let mut cd = u32le(bytes, eocd + 16) as usize;
    for _ in 0..count {
        if u32le(bytes, cd) != 0x0201_4b50 {
            return None;
        }
        let method = u16le(bytes, cd + 10);
        let comp_size = u32le(bytes, cd + 20) as usize;
        let uncomp_size = u32le(bytes, cd + 24) as usize;
        let name_len = u16le(bytes, cd + 28) as usize;
        let extra_len = u16le(bytes, cd + 30) as usize;
        let comment_len = u16le(bytes, cd + 32) as usize;
        let local_off = u32le(bytes, cd + 42) as usize;
        let name = String::from_utf8_lossy(&bytes[cd + 46..cd + 46 + name_len]).into_owned();
        if method == 8 {
            let l_name_len = u16le(bytes, local_off + 26) as usize;
            let l_extra_len = u16le(bytes, local_off + 28) as usize;
            let start = local_off + 30 + l_name_len + l_extra_len;
            return Some((name, bytes[start..start + comp_size].to_vec(), uncomp_size));
        }
        cd += 46 + name_len + extra_len + comment_len;
    }
    None
}

fn kinds(blocks: &[Block]) -> Vec<BlockKind> {
    blocks.iter().map(|b| b.kind).collect()
}

fn has_text_inline(block: &Block, text: &str, italic: bool) -> bool {
    block.inlines.iter().any(|i| match i {
        Inline::Text { text: t, style } => t.trim() == text && style.italic == italic,
        _ => false,
    })
}

#[test]
fn xml_attributes_entities_comments_cdata_self_closing() {
    let src = "<root a=\"1 &amp; 2\" b='x>y'><p>Привет &laquo;мир&raquo; &#8212; &#x2116;<!-- c --><![CDATA[<raw>&]]></p><br/><empty /></root>";
    let tree = parse_markup(src);
    let root = find_first(&tree, "root").unwrap();
    assert_eq!(root.attr("a"), Some("1 & 2"));
    assert_eq!(root.attr("b"), Some("x>y"));
    let p = find_first(root, "p").unwrap();
    assert_eq!(text_of(p), "Привет «мир» — №<raw>&");
    assert_eq!(find_all(root, "br").len(), 1);
    assert_eq!(find_all(root, "empty").len(), 1);
    assert_eq!(
        decode_entities("&nbsp;&mdash;&#33;&unknown;"),
        "\u{00a0}\u{2014}!&unknown;"
    );
}

#[test]
fn xml_namespaced_tags_and_broken_markup() {
    let tree = parse_markup("<fb:section><fb:title>Глава <emphasis>1</emphasis></fb:title><p>Текст");
    let title = find_first(&tree, "title").unwrap();
    assert_eq!(local_name(&title.tag), "title");
    let norm: String = text_of(title).split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(norm, "Глава 1");
    assert_eq!(text_of(&tree), "Глава 1Текст");
    let broken = parse_markup("<p>a < b и c > d</p>");
    if let minireader::xml::NodeChild::Element(p) = &broken.children[0] {
        assert!(text_of(p).contains('a'));
    } else {
        panic!("expected p element");
    }
}

#[test]
fn decode_bytes_cp1251_utf8_bom_utf16le_declared_and_cp866() {
    let cp1251: Vec<u8> = vec![
        0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2, 0x2C, 0x20, 0xEC, 0xE8, 0xF0, 0x21,
    ];
    assert_eq!(decode_bytes(&cp1251), "Привет, мир!");

    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice("Ёлка".as_bytes());
    assert_eq!(decode_bytes(&utf8_bom), "Ёлка");

    let utf16le = vec![0xFF, 0xFE, 0x14, 0x04, 0x30, 0x04];
    assert_eq!(decode_bytes(&utf16le), "Да");

    let mut declared = "<?xml version=\"1.0\" encoding=\"windows-1251\"?><p>".as_bytes().to_vec();
    declared.push(0xC4);
    declared.push(0xE0);
    declared.extend_from_slice("</p>".as_bytes());
    assert_eq!(
        decode_bytes(&declared),
        "<?xml version=\"1.0\" encoding=\"windows-1251\"?><p>Да</p>"
    );

    assert_eq!(decode_bytes("Просто UTF-8".as_bytes()), "Просто UTF-8");

    // cp866: "Привет" (без объявления кодировки такой поток трактуется как windows-1251,
    // как в JS, поэтому проверяем через <meta charset>)
    let cp866: Vec<u8> = vec![0x8F, 0xE0, 0xA8, 0xA2, 0xA5, 0xE2];
    let mut declared866 = "<html><head><meta charset=\"cp866\"></head><body>".as_bytes().to_vec();
    declared866.extend_from_slice(&cp866);
    declared866.extend_from_slice("</body></html>".as_bytes());
    let decoded = decode_bytes(&declared866);
    assert!(decoded.ends_with("Привет</body></html>"), "decoded: {}", decoded);
    assert!(!decoded.contains('\u{FFFD}'));
}

#[test]
fn inflate_raw_stored_block() {
    let data = b"hello deflate stored";
    let block = stored_deflate_block(data);
    assert_eq!(inflate_raw(&block).unwrap(), data);
}

fn hex_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 2);
    let mut i = 0;
    while i + 1 < b.len() {
        let hi = (b[i] as char).to_digit(16).unwrap() as u8;
        let lo = (b[i + 1] as char).to_digit(16).unwrap() as u8;
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

#[test]
fn inflate_raw_real_epub_deflate() {
    // seed/books/shinel.epub хранится без сжатия; берём его реальный текст
    // (первые 600 байт главы) и распаковываем динамический deflate-поток.
    let epub = seed_book("shinel.epub");
    let zip = read_zip(&epub).unwrap();
    let ch1 = zip.bytes("OEBPS/text/ch1.xhtml").unwrap().unwrap();
    let expected = &ch1[..600];
    let compressed = hex_decode(
        "7d8fb14ec3301086f73ec5e1b9c414168a927400661858184b6b48459a548921ed568aa048ad54899d850131568142a034bcc2f9157812ee82604082c5f6fdfeffefeeec5ab7edc3a98ae2561838a262ad085041236cb68223479ce8c3e57551734bf6d2d6cee6defeee3678baed53cd175034881de169ddd9903249122b59b3c2e84856aad5aaecb247b069c3af332d3a11f0f36286aa375dbbad741d1a5e3d8a95feee285d5bb7b4af5cbcc70c1738c3b919dbf24bb3fd56700c91f21d11eb9eaf624f292d40f73aca115a75b56cc4b1002f52878eb02c59982cd6082b8ba625fb206cf67884d55f2d4828d91d17af011f497bc7a9e99b014ef18daa05bd661ffd3b207f0e14383743738533ae8b638acf6684298506660c9802be92f68a39befdc9b3006f303343aa1f984a2833007346579f32197b989e9a333329586ca3bf9c7ea77f61734ccb407a8ef322c315cfb23097c5aa130264f8029895b9d79c2d3c66f9bf460c7be2ddc93120d4c85c7038ff011091d6b9c5197e02",
    );
    let inflated = inflate_raw(&compressed).unwrap();
    assert_eq!(inflated, expected);

    // Если в архиве окажется и реальная deflate-запись — проверим и её.
    if let Some((name, raw_deflate, uncomp_size)) = find_deflated_entry(&epub) {
        let inflated = inflate_raw(&raw_deflate).unwrap();
        assert_eq!(inflated.len(), uncomp_size);
        assert_eq!(inflated, zip.bytes(&name).unwrap().unwrap());
    }
}

#[test]
fn zip_reads_stored_and_deflated_entries_case_insensitively() {
    let zip_bytes = make_zip(&[
        ZipEntryInput { name: "mimetype", data: b"application/epub+zip", deflate: false },
        ZipEntryInput {
            name: "OEBPS/Text/ch1.xhtml",
            data: "<html><body><p>Сжатый текст</p></body></html>".as_bytes(),
            deflate: true,
        },
    ]);
    let zip = read_zip(&zip_bytes).unwrap();
    let mut names = zip.names();
    names.sort();
    assert_eq!(names.join("|"), "OEBPS/Text/ch1.xhtml|mimetype");
    assert_eq!(zip.text("mimetype").unwrap().as_deref(), Some("application/epub+zip"));
    assert_eq!(zip.canonical("oebps/text/CH1.xhtml"), Some("OEBPS/Text/ch1.xhtml"));
    assert_eq!(
        zip.text("oebps/text/ch1.xhtml").unwrap().as_deref(),
        Some("<html><body><p>Сжатый текст</p></body></html>")
    );
    assert!(!zip.has("missing.txt"));
    assert_eq!(zip.bytes("missing.txt").unwrap(), None);

    assert!(read_zip(b"not a zip at all, definitely not one").is_err());
    assert!(read_zip(&[]).is_err());
}

#[test]
fn fb2_synthetic() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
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
</FictionBook>"#;
    let book = parse_fb2(xml.as_bytes(), None).unwrap();
    assert_eq!(book.title, "Проба пера");
    assert_eq!(book.author.as_deref(), Some("Иван Тестов"));
    assert_eq!(book.language, "ru");
    assert_eq!(book.format, "fb2");
    assert_eq!(book.chapters.len(), 1);
    assert_eq!(book.notes.len(), 1);
    assert_eq!(book.notes[0].0, "n1");
    assert!(book.notes[0].1.contains("Текст примечания."));

    let chapter = &book.chapters[0];
    assert_eq!(chapter.title, "Глава первая");
    let ks = kinds(&chapter.blocks);
    assert!(ks.contains(&BlockKind::H1));
    assert!(ks.contains(&BlockKind::Epigraph));
    assert!(ks.contains(&BlockKind::EpigraphSrc));
    assert_eq!(ks.iter().filter(|k| **k == BlockKind::V).count(), 2);

    let para = chapter
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::P && b.text().starts_with("Начало"))
        .expect("paragraph");
    assert_eq!(para.text(), "Начало важного текста.");
    assert!(has_text_inline(para, "важного", true), "emphasis keeps inline markup");

    let src = chapter
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::EpigraphSrc)
        .unwrap();
    assert_eq!(src.text(), "Некий автор");

    // Примечания из <body name="notes"> хранятся отдельно от глав (Book.notes),
    // а не отдельной главой в оглавлении.
}

#[test]
fn fb2_seed_kapitanskaya_dochka() {
    let bytes = seed_book("kapitanskaya-dochka.fb2");
    let book = parse_fb2(&bytes, None).unwrap();
    assert_eq!(book.format, "fb2");
    assert_eq!(book.title, "Капитанская дочка");
    assert!(book.author.as_deref().unwrap_or("").contains("Пушкин"));
    assert_eq!(book.chapters.len(), 15);
    assert!(book.chapters[0].title.starts_with("Глава I."));
    assert!(book.chapters[0].blocks[0].text().contains("Сержант гвардии"));
    assert!(book.chapters.iter().any(|c| c.title.contains("Пропущенная глава")));

    let mut paragraphs = 0usize;
    let mut epigraphs = 0usize;
    for c in &book.chapters {
        for b in &c.blocks {
            if b.kind == BlockKind::P {
                paragraphs += 1;
                let text = b.text();
                assert!(!text.is_empty(), "no empty paragraphs");
                assert!(!text.contains("{{") && !text.contains("}}") && !text.contains("[[") && !text.contains("]]") && !text.contains("§H§"), "wiki leftovers in: {}", text);
                let lower = text.to_ascii_lowercase();
                assert!(!lower.contains("<p") && !lower.contains("</"), "html leftovers in: {}", text);
            }
            if b.kind == BlockKind::Epigraph {
                epigraphs += 1;
            }
        }
    }
    assert!(paragraphs > 500, "paragraphs: {}", paragraphs);
    assert!(epigraphs > 0);
}

#[test]
fn epub_seed_shinel() {
    let bytes = seed_book("shinel.epub");
    let book = parse_epub(&bytes, None).unwrap();
    assert_eq!(book.format, "epub");
    assert_eq!(book.title, "Шинель");
    assert!(book.author.as_deref().unwrap_or("").contains("Гоголь"));
    assert_eq!(book.chapters.len(), 1);
    assert_eq!(book.chapters[0].title, "Шинель");
    let blocks = &book.chapters[0].blocks;
    assert!(blocks.len() >= 20, "blocks: {}", blocks.len());
    let first_p = blocks.iter().find(|b| b.kind == BlockKind::P).expect("p block");
    assert!(first_p.text().contains("В департаменте"), "text: {}", first_p.text());
    for b in blocks {
        if b.kind != BlockKind::P && b.kind != BlockKind::H2 {
            continue;
        }
        let text = b.text();
        let lower = text.to_ascii_lowercase();
        for needle in ["<p", "</p", "<i", "</i", "<em", "</em", "<strong", "</strong", "<span", "</span", "<div", "</div", "<br"] {
            assert!(!lower.contains(needle), "html leftovers in: {}", &text[..text.len().min(80)]);
        }
        assert!(!text.contains('<') && !text.contains('>'));
    }
}

#[test]
fn resolve_path_relative_and_rooted_hrefs() {
    assert_eq!(resolve_path("OEBPS/content.opf", "Text/ch1.xhtml"), "OEBPS/Text/ch1.xhtml");
    assert_eq!(resolve_path("OEBPS/Text/ch1.xhtml", "../Images/pic.png"), "OEBPS/Images/pic.png");
    assert_eq!(resolve_path("OEBPS/content.opf", "/OEBPS/Text/ch1.xhtml"), "OEBPS/Text/ch1.xhtml");
    assert_eq!(resolve_path("content.opf", "./ch1.xhtml"), "ch1.xhtml");
}

#[test]
fn epub_synthetic_nav_and_inline_markup() {
    let container = "<?xml version=\"1.0\"?><container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>";
    let opf = "<?xml version=\"1.0\" encoding=\"utf-8\"?><package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>Тестовая книга</dc:title><dc:creator>Автор Тестов</dc:creator><dc:language>ru</dc:language></metadata><manifest><item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/><item id=\"c1\" href=\"Text/ch1.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"c2\" href=\"Text/ch2.xhtml\" media-type=\"application/xhtml+xml\"/></manifest><spine><itemref idref=\"c1\"/><itemref idref=\"c2\"/></spine></package>";
    let nav = "<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\"><body><nav epub:type=\"toc\"><ol><li><a href=\"Text/ch1.xhtml\">Первая</a></li><li><a href=\"Text/ch2.xhtml\">Вторая</a></li></ol></nav></body></html>";
    let ch1 = "<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>Первая</title></head><body><h1>Первая</h1><p>Абзац с <em>курсивом</em> и <strong>жирным</strong>.</p></body></html>";
    let ch2 = "<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>Вторая</title></head><body><h1>Вторая</h1><p>Ещё один абзац.</p></body></html>";
    let zip = make_zip(&[
        ZipEntryInput { name: "mimetype", data: b"application/epub+zip", deflate: false },
        ZipEntryInput { name: "META-INF/container.xml", data: container.as_bytes(), deflate: false },
        ZipEntryInput { name: "OEBPS/content.opf", data: opf.as_bytes(), deflate: true },
        ZipEntryInput { name: "OEBPS/nav.xhtml", data: nav.as_bytes(), deflate: true },
        ZipEntryInput { name: "OEBPS/Text/ch1.xhtml", data: ch1.as_bytes(), deflate: true },
        ZipEntryInput { name: "OEBPS/Text/ch2.xhtml", data: ch2.as_bytes(), deflate: false },
    ]);
    let book = parse_epub(&zip, None).unwrap();
    assert_eq!(book.title, "Тестовая книга");
    assert_eq!(book.author.as_deref(), Some("Автор Тестов"));
    assert_eq!(book.chapters.len(), 2);
    assert_eq!(book.chapters[0].title, "Первая");
    assert_eq!(book.chapters[1].title, "Вторая");
    let first_para = book.chapters[0]
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::P)
        .expect("p");
    assert_eq!(first_para.text(), "Абзац с курсивом и жирным.");
    assert!(has_text_inline(first_para, "курсивом", true));
    assert!(first_para.inlines.iter().any(|i| match i {
        Inline::Text { text, style } => text.trim() == "жирным" && style.bold && !style.italic,
        _ => false,
    }));
}

#[test]
fn txt_seed_mumu_cp1251() {
    let bytes = seed_book("mumu.txt");
    let raw = decode_bytes(&bytes);
    assert!(raw.contains("Герасим"));
    assert!(!raw.contains('\u{FFFD}'), "no replacement characters after cp1251 decoding");

    let book = parse_txt(&bytes, Some("Муму"), Some("Иван Тургенев")).unwrap();
    assert_eq!(book.title, "Муму");
    assert_eq!(book.author.as_deref(), Some("Иван Тургенев"));
    assert_eq!(book.format, "txt");
    assert_eq!(book.chapters.len(), 1);
    let blocks = &book.chapters[0].blocks;
    assert!(blocks.iter().filter(|b| b.kind == BlockKind::P).count() > 30);
    assert_eq!(blocks[0].text(), "Муму");
    assert!(blocks[1].text().contains("В одной из отдаленных улиц Москвы"));
}

#[test]
fn txt_synthetic_headings_and_soft_wrap() {
    let text = "Глава 1\nПервая строка\nвторая строка.\n\nНовый абзац.\n\nГлава 2\nЕщё текст.\n";
    let book = parse_txt(text.as_bytes(), Some("Книга"), None).unwrap();
    assert_eq!(book.chapters.len(), 2);
    assert_eq!(book.chapters[0].title, "Глава 1");
    assert_eq!(book.chapters[1].title, "Глава 2");
    let p = book.chapters[0]
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::P)
        .unwrap();
    assert_eq!(p.text(), "Первая строка вторая строка.");
}

#[test]
fn format_detection_and_parse_book_dispatch() {
    assert_eq!(SUPPORTED_EXTENSIONS, ["fb2", "epub", "txt"]);
    assert_eq!(base_name("C:\\Books\\Моя книга.fb2"), "Моя книга");
    assert_eq!(base_name("a/b/shinel.epub"), "shinel");

    assert_eq!(detect_format("book.fb2", &[]), "fb2");
    assert_eq!(detect_format("book.EPUB", &[]), "epub");
    assert_eq!(detect_format("book.txt", &[]), "txt");
    assert_eq!(detect_format("noext", &[0x50, 0x4b, 0x03, 0x04]), "epub");
    assert_eq!(detect_format("noext", "<?xml version=\"1.0\"?><FictionBook xmlns=\"x\">".as_bytes()), "fb2");
    assert_eq!(detect_format("noext", "Просто текст".as_bytes()), "txt");

    let book = parse_book("x.txt", "Привет, это текст.".as_bytes(), None, None).unwrap();
    assert_eq!(book.format, "txt");
    assert_eq!(book.title, "x");
    assert_eq!(book.chapters[0].blocks[0].text(), "Привет, это текст.");

    let fb2_bytes = seed_book("kapitanskaya-dochka.fb2");
    let fb2 = parse_book("kapitanskaya-dochka.fb2", &fb2_bytes, None, None).unwrap();
    assert_eq!(fb2.format, "fb2");
    assert_eq!(fb2.title, "Капитанская дочка");
}

#[test]
fn staged_import_reads_in_background_and_finishes() {
    use minireader::store::{stage_import, Staged, Store};
    let base = std::env::temp_dir().join(format!("mr-stage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let src = base.join("kd.fb2");
    std::fs::write(&src, seed_book("kapitanskaya-dochka.fb2")).unwrap();
    let fake_pdf = base.join("x.pdf");
    std::fs::write(&fake_pdf, b"%PDF-1.4 fake").unwrap();

    let mut store = Store::open(base.join("data"));
    // Читаем «в фоне»: тот же код, что в рабочем потоке приложения.
    let dir = store.dir.clone();
    let (a, b, c) = {
        let d2 = dir.clone();
        let (p1, p2) = (src.to_string_lossy().to_string(), fake_pdf.to_string_lossy().to_string());
        std::thread::spawn(move || (stage_import(&d2, &p1, 0), stage_import(&d2, &p2, 1), stage_import(&d2, "Z:\\нет\\такого.fb2", 2))).join().unwrap()
    };
    assert!(matches!(a, Staged::Bytes { .. }));
    assert!(matches!(b, Staged::Paged { .. }));
    assert!(matches!(c, Staged::Err(_)), "недоступный файл — ошибка, а не зависание");
    let n0 = store.books.len();
    assert!(store.finish_import(a).is_ok());
    assert!(store.finish_import(b).is_ok());
    assert!(store.finish_import(c).is_err());
    assert_eq!(store.books.len(), n0 + 2);
    // Временных файлов не осталось.
    let left: Vec<_> = std::fs::read_dir(dir.join("books")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".import-")).collect();
    assert!(left.is_empty());
    // Повторное добавление того же файла — «уже есть».
    let again = stage_import(&dir, &src.to_string_lossy(), 3);
    assert!(store.finish_import(again).is_err());
    let _ = std::fs::remove_dir_all(&base);
}
