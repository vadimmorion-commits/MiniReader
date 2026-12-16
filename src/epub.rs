// Парсер EPUB: контейнер, OPF, манифест, обложка, TOC (nav/ncx) и spine.

use std::collections::HashMap;

use crate::model::{base64_decode, clean_title, Block, BlockKind, Book, Chapter, Inline, Style};
use crate::xml::{
    child_elements, find_all, find_first, local_name, parse_markup, parse_markup_html, text_of, Node,
    NodeChild,
};
use crate::zip::read_zip;

const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;

fn is_ws(c: char) -> bool {
    c.is_whitespace()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn resolve_path(base: &str, href: &str) -> String {
    if href.is_empty() {
        return String::new();
    }
    let no_frag = href.split('#').next().unwrap_or("");
    let clean_raw = no_frag.split('?').next().unwrap_or("");
    let clean = percent_decode(clean_raw).unwrap_or_else(|| clean_raw.to_string());
    if let Some(rest) = clean.strip_prefix('/') {
        return rest.strip_prefix("./").unwrap_or(rest).to_string();
    }
    let dir = match base.rfind('/') {
        Some(idx) => &base[..idx],
        None => "",
    };
    let joined = if dir.is_empty() {
        clean.clone()
    } else {
        format!("{}/{}", dir, clean)
    };
    let mut out: Vec<&str> = Vec::new();
    for p in joined.split('/') {
        if p.is_empty() || p == "." {
            continue;
        }
        if p == ".." {
            out.pop();
        } else {
            out.push(p);
        }
    }
    out.join("/")
}

#[derive(Clone)]
struct ManifestItem {
    path: String,
    media_type: String,
    properties: String,
}

struct Asset {
    images: HashMap<String, Vec<u8>>,
    chapter_path: String,
}

impl Asset {
    fn lookup(&self, href: &str) -> Option<&Vec<u8>> {
        let path = resolve_path(&self.chapter_path, href).to_lowercase();
        self.images.get(&path)
    }
}

fn finish_inlines(raw: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut carry = false;
    for item in raw {
        match item {
            Inline::Text { text, style } => {
                if text.chars().all(|c| c.is_whitespace()) {
                    if !text.is_empty() {
                        carry = true;
                    }
                    continue;
                }
                let trimmed = text.trim_end_matches(is_ws).to_string();
                let had_trailing = trimmed.len() != text.len();
                let final_text = if carry {
                    format!(" {}", trimmed)
                } else {
                    trimmed
                };
                carry = had_trailing;
                out.push(Inline::Text { text: final_text, style });
            }
            other => out.push(other),
        }
    }
    out
}

fn data_uri_bytes(src: &str) -> Option<Vec<u8>> {
    if src.len() < 5 || !src[..5].eq_ignore_ascii_case("data:") {
        return None;
    }
    let comma = src.find(',')?;
    let head = &src[5..comma];
    let payload = &src[comma + 1..];
    if head.to_ascii_lowercase().contains(";base64") {
        base64_decode(payload.trim())
    } else {
        percent_decode(payload).map(|s| s.into_bytes())
    }
}

fn resolve_img(node: &Node, ctx: &Asset) -> Option<Inline> {
    let src = node.attr("src").unwrap_or("");
    if src.is_empty() {
        return None;
    }
    let alt = node.attr("alt").unwrap_or("").to_string();
    if src.len() >= 5 && src[..5].eq_ignore_ascii_case("data:") {
        let data = data_uri_bytes(src)?;
        return Some(Inline::Image { data, alt });
    }
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("http:") || lower.starts_with("https:") || lower.starts_with("//") {
        return None;
    }
    let data = ctx.lookup(src)?;
    Some(Inline::Image { data: data.clone(), alt })
}

fn inline_from_html(node: &Node, ctx: &Asset, style: Style) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for child in &node.children {
        match child {
            NodeChild::Text(s) => out.push(Inline::Text { text: s.clone(), style }),
            NodeChild::Element(e) => {
                let tag = local_name(&e.tag).to_lowercase();
                match tag.as_str() {
                    "br" => out.push(Inline::Break),
                    "img" => {
                        if let Some(img) = resolve_img(e, ctx) {
                            out.push(img);
                        }
                    }
                    "em" | "i" | "dfn" => {
                        let mut st = style;
                        st.italic = true;
                        out.extend(inline_from_html(e, ctx, st));
                    }
                    "strong" | "b" => {
                        let mut st = style;
                        st.bold = true;
                        out.extend(inline_from_html(e, ctx, st));
                    }
                    "s" | "del" | "strike" => {
                        let mut st = style;
                        st.strike = true;
                        out.extend(inline_from_html(e, ctx, st));
                    }
                    "sup" => {
                        let mut st = style;
                        st.sup = true;
                        out.extend(inline_from_html(e, ctx, st));
                    }
                    "sub" => {
                        let mut st = style;
                        st.sub = true;
                        out.extend(inline_from_html(e, ctx, st));
                    }
                    "code" | "kbd" | "samp" | "tt" => {
                        let mut st = style;
                        st.code = true;
                        out.extend(inline_from_html(e, ctx, st));
                    }
                    "a" => {
                        let href = e.attr("href").unwrap_or("");
                        if href.starts_with('#') {
                            let mut st = style;
                            st.underline = true;
                            out.extend(inline_from_html(e, ctx, st));
                        } else {
                            out.extend(inline_from_html(e, ctx, style));
                        }
                    }
                    "script" | "style" | "svg" | "template" => {}
                    "p" | "div" | "li" => {
                        out.push(Inline::Text { text: " ".into(), style });
                        out.extend(inline_from_html(e, ctx, style));
                        out.push(Inline::Text { text: " ".into(), style });
                    }
                    _ => out.extend(inline_from_html(e, ctx, style)),
                }
            }
        }
    }
    out
}

fn push_inline_block(
    tag: &str,
    node: &Node,
    out: &mut Vec<Block>,
    ctx: &Asset,
    prefix: Option<&str>,
) {
    let mut inlines = inline_from_html(node, ctx, Style::default());
    if let Some(p) = prefix {
        if !p.is_empty() {
            let mut placed = false;
            for item in inlines.iter_mut() {
                if let Inline::Text { text, .. } = item {
                    text.insert_str(0, p);
                    placed = true;
                    break;
                }
            }
            if !placed {
                inlines.insert(
                    0,
                    Inline::Text { text: p.trim_end().to_string(), style: Style::default() },
                );
            }
        }
    }
    let inlines = finish_inlines(inlines);
    let block = Block::new(BlockKind::from_tag(tag), inlines);
    if !block.text().is_empty() || block.has_image() {
        out.push(block);
    }
}

fn has_block_child(node: &Node) -> bool {
    for c in &node.children {
        if let NodeChild::Element(e) = c {
            let tag = local_name(&e.tag).to_lowercase();
            if matches!(
                tag.as_str(),
                "p" | "div" | "section" | "article" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                    | "ul" | "ol" | "dl" | "blockquote" | "table" | "figure" | "pre" | "hr"
                    | "header" | "footer" | "aside" | "main" | "nav" | "li"
            ) {
                return true;
            }
        }
    }
    false
}

fn walk_blocks(node: &Node, out: &mut Vec<Block>, ctx: &Asset, para_tag: &str) {
    for child in &node.children {
        match child {
            NodeChild::Text(s) => {
                if !s.trim().is_empty() {
                    let text = clean_title(s);
                    if !text.is_empty() {
                        let tag = para_tag;
                        out.push(Block::new(
                            BlockKind::from_tag(tag),
                            vec![Inline::Text { text, style: Style::default() }],
                        ));
                    }
                }
            }
            NodeChild::Element(e) => {
                let tag = local_name(&e.tag).to_lowercase();
                match tag.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let raw = inline_from_html(e, ctx, Style::default());
                        let inlines = finish_inlines(raw);
                        let mapped = match tag.as_str() {
                            "h1" => "h1",
                            "h2" => "h2",
                            _ => "h3",
                        };
                        let block = Block::new(BlockKind::from_tag(mapped), inlines);
                        if !block.text().is_empty() {
                            out.push(block);
                        }
                    }
                    "p" => push_inline_block(para_tag, e, out, ctx, None),
                    "blockquote" => walk_blocks(e, out, ctx, "cite"),
                    "div" | "section" | "article" | "main" | "header" | "footer" | "aside"
                    | "figure" | "figcaption" | "center" | "address" | "details" => {
                        walk_blocks(e, out, ctx, para_tag);
                    }
                    "ul" | "ol" | "dl" => walk_blocks(e, out, ctx, para_tag),
                    "li" | "dd" | "dt" => {
                        if has_block_child(e) {
                            walk_blocks(e, out, ctx, para_tag);
                        } else {
                            let prefix = if para_tag == "p" { Some("• ") } else { None };
                            push_inline_block(para_tag, e, out, ctx, prefix);
                        }
                    }
                    "pre" => {
                        let text = text_of(e).replace('\r', "");
                        if !text.trim().is_empty() {
                            let text = text.trim_end_matches('\n').to_string();
                            out.push(Block::new(
                                BlockKind::Pre,
                                vec![Inline::Text { text, style: Style::default() }],
                            ));
                        }
                    }
                    "hr" => out.push(Block::new(BlockKind::Empty, Vec::new())),
                    "table" => {
                        for tr in find_all(e, "tr") {
                            let cells: Vec<String> = child_elements(tr, "")
                                .iter()
                                .map(|td| clean_title(&text_of(td)))
                                .filter(|s| !s.is_empty())
                                .collect();
                            if !cells.is_empty() {
                                out.push(Block::new(
                                    BlockKind::P,
                                    vec![Inline::Text {
                                        text: cells.join(" · "),
                                        style: Style::default(),
                                    }],
                                ));
                            }
                        }
                    }
                    "img" => {
                        if let Some(img) = resolve_img(e, ctx) {
                            out.push(Block::new(BlockKind::P, vec![img]));
                        }
                    }
                    "svg" => {
                        if let Some(img_node) = find_first(e, "image") {
                            let href = img_node
                                .attr("xlink:href")
                                .or_else(|| img_node.attr("href"))
                                .unwrap_or("");
                            if !href.is_empty() {
                                if let Some(data) = ctx.lookup(href) {
                                    out.push(Block::new(
                                        BlockKind::P,
                                        vec![Inline::Image { data: data.clone(), alt: String::new() }],
                                    ));
                                }
                            }
                        }
                    }
                    "nav" | "script" | "style" | "head" | "template" | "noscript" | "title" => {}
                    _ => {
                        if has_block_child(e) {
                            walk_blocks(e, out, ctx, para_tag);
                        } else {
                            push_inline_block(para_tag, e, out, ctx, None);
                        }
                    }
                }
            }
        }
    }
}

fn tidy_blocks(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for b in blocks {
        if b.kind == BlockKind::Empty {
            if out.is_empty() || out.last().map(|x| x.kind == BlockKind::Empty).unwrap_or(false) {
                continue;
            }
            out.push(b);
            continue;
        }
        if matches!(b.kind, BlockKind::P | BlockKind::V | BlockKind::Cite) {
            if b.text().is_empty() && !b.has_image() {
                continue;
            }
        }
        out.push(b);
    }
    while out.last().map(|b| b.kind == BlockKind::Empty).unwrap_or(false) {
        out.pop();
    }
    out
}

fn extract_refs(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let lower: Vec<u8> = bytes.iter().map(|b| b.to_ascii_lowercase()).collect();
    let mut refs: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < lower.len() {
        let token_len = if lower[i..].starts_with(b"src") {
            Some(3usize)
        } else if lower[i..].starts_with(b"xlink:href") {
            Some(10)
        } else if lower[i..].starts_with(b"href") {
            Some(4)
        } else {
            None
        };
        let tl = match token_len {
            Some(t) => t,
            None => {
                i += 1;
                continue;
            }
        };
        let mut j = i + tl;
        while j < lower.len() && (lower[j] as char).is_ascii_whitespace() {
            j += 1;
        }
        if j >= lower.len() || lower[j] != b'=' {
            i += 1;
            continue;
        }
        j += 1;
        while j < lower.len() && (lower[j] as char).is_ascii_whitespace() {
            j += 1;
        }
        if j >= lower.len() || (lower[j] != b'"' && lower[j] != b'\'') {
            i += 1;
            continue;
        }
        let quote = lower[j];
        j += 1;
        let start = j;
        while j < lower.len() && lower[j] != quote {
            j += 1;
        }
        if j < lower.len() {
            if let Ok(s) = std::str::from_utf8(&bytes[start..j]) {
                refs.push(s.to_string());
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    refs
}

fn is_html_type(media_type: &str) -> bool {
    let lower = media_type.to_ascii_lowercase();
    lower.ends_with("html") || lower.ends_with("xhtml") || lower.ends_with("xml")
}

fn is_html_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    matches!(ext, "html" | "xhtml" | "htm" | "xhtm")
}

fn is_excluded_asset(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    matches!(ext, "css" | "js" | "ttf" | "otf" | "woff" | "woff2")
}

pub fn parse_epub(bytes: &[u8], fallback_title: Option<&str>) -> Result<Book, String> {
    let zip = read_zip(bytes)?;

    let container_text = zip
        .text("META-INF/container.xml")?
        .ok_or_else(|| "EPUB повреждён: нет META-INF/container.xml".to_string())?;
    let container = parse_markup(&container_text);
    let opf_path = find_first(&container, "rootfile")
        .and_then(|r| r.attr("full-path"))
        .unwrap_or("")
        .to_string();
    if opf_path.is_empty() {
        return Err("EPUB повреждён: не указан файл OPF".into());
    }
    let opf_text = zip
        .text(&opf_path)?
        .ok_or_else(|| format!("EPUB повреждён: не найден {}", opf_path))?;
    let opf = parse_markup(&opf_text);

    let metadata = find_first(&opf, "metadata");
    let meta_title = metadata
        .and_then(|m| find_first(m, "title"))
        .map(text_of)
        .map(|t| clean_title(&t))
        .unwrap_or_default();
    let title = if !meta_title.is_empty() {
        meta_title
    } else if let Some(t) = fallback_title {
        if !t.is_empty() {
            t.to_string()
        } else {
            "Без названия".to_string()
        }
    } else {
        "Без названия".to_string()
    };
    let creators: Vec<String> = metadata
        .map(|m| {
            find_all(m, "creator")
                .iter()
                .map(|n| clean_title(&text_of(n)))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let language = metadata
        .and_then(|m| find_first(m, "language"))
        .map(text_of)
        .map(|t| clean_title(&t))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ru".to_string());

    let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
    if let Some(manifest_node) = find_first(&opf, "manifest") {
        for item in child_elements(manifest_node, "item") {
            let id = item.attr("id").unwrap_or("");
            let href = item.attr("href").unwrap_or("");
            if id.is_empty() || href.is_empty() {
                continue;
            }
            manifest.insert(
                id.to_string(),
                ManifestItem {
                    path: resolve_path(&opf_path, href),
                    media_type: item.attr("media-type").unwrap_or("").to_string(),
                    properties: item.attr("properties").unwrap_or("").to_string(),
                },
            );
        }
    }

    let mut cover_path: Option<String> = manifest
        .values()
        .find(|i| i.properties.split_whitespace().any(|p| p == "cover-image"))
        .map(|i| i.path.clone());
    if cover_path.is_none() {
        if let Some(m) = metadata {
            for meta in find_all(m, "meta") {
                if meta.attr("name") == Some("cover") {
                    if let Some(content) = meta.attr("content") {
                        if let Some(item) = manifest.get(content) {
                            cover_path = Some(item.path.clone());
                            break;
                        }
                    }
                }
            }
        }
    }

    let mut label_by_path: HashMap<String, String> = HashMap::new();
    let nav_item = manifest
        .values()
        .find(|i| i.properties.split_whitespace().any(|p| p == "nav"));
    if let Some(nav) = nav_item {
        if let Ok(Some(nav_text)) = zip.text(&nav.path) {
            let nav_doc = parse_markup_html(&nav_text);
            let navs = find_all(&nav_doc, "nav");
            let toc = navs
                .iter()
                .find(|n| {
                    let ty = n.attr("epub:type").or_else(|| n.attr("type")).unwrap_or("");
                    ty.contains("toc")
                })
                .or_else(|| navs.first());
            if let Some(toc) = toc {
                for a in find_all(toc, "a") {
                    let href = a.attr("href").unwrap_or("");
                    let path = resolve_path(&nav.path, href);
                    let label = clean_title(&text_of(a));
                    if !path.is_empty() && !label.is_empty() {
                        let key = path.to_lowercase();
                        label_by_path.entry(key).or_insert(label);
                    }
                }
            }
        }
    }
    if label_by_path.is_empty() {
        let ncx_item = manifest
            .values()
            .find(|i| i.media_type == "application/x-dtbncx+xml");
        if let Some(ncx) = ncx_item {
            if let Ok(Some(ncx_text)) = zip.text(&ncx.path) {
                let ncx_doc = parse_markup(&ncx_text);
                for point in find_all(&ncx_doc, "navpoint") {
                    let label_node = find_first(point, "navLabel").or_else(|| find_first(point, "text"));
                    let label = clean_title(&label_node.map(text_of).unwrap_or_default());
                    let src = find_first(point, "content")
                        .and_then(|c| c.attr("src"))
                        .unwrap_or("");
                    let path = resolve_path(&ncx.path, src);
                    if !path.is_empty() && !label.is_empty() {
                        let key = path.to_lowercase();
                        label_by_path.entry(key).or_insert(label);
                    }
                }
            }
        }
    }

    let mut spine_paths: Vec<String> = Vec::new();
    if let Some(spine_node) = find_first(&opf, "spine") {
        for r in child_elements(spine_node, "itemref") {
            if r.attr("linear") == Some("no") {
                continue;
            }
            let idref = r.attr("idref").unwrap_or("");
            let item = match manifest.get(idref) {
                Some(i) => i,
                None => continue,
            };
            if !is_html_type(&item.media_type) && !is_html_path(&item.path) {
                continue;
            }
            spine_paths.push(item.path.clone());
        }
    }
    if spine_paths.is_empty() {
        return Err("EPUB повреждён: пустой список глав (spine)".into());
    }

    let mut assets: HashMap<String, Vec<u8>> = HashMap::new();
    let mut chapter_texts: Vec<String> = Vec::new();
    for path in &spine_paths {
        let text = zip.text(path)?.unwrap_or_default();
        for r in extract_refs(&text) {
            let lower = r.to_ascii_lowercase();
            if lower.starts_with("http:") || lower.starts_with("https:") || lower.starts_with("data:")
                || lower.starts_with("mailto:")
            {
                continue;
            }
            let p = resolve_path(path, &r);
            if !p.is_empty() {
                let key = p.to_lowercase();
                if assets.contains_key(&key) || is_excluded_asset(&p) {
                    continue;
                }
                if let Ok(Some(raw)) = zip.bytes(&p) {
                    if !raw.is_empty() && raw.len() <= MAX_IMAGE_BYTES {
                        assets.insert(key, raw);
                    }
                }
            }
        }
        chapter_texts.push(text);
    }

    let mut ctx = Asset { images: assets, chapter_path: String::new() };
    let mut chapters: Vec<Chapter> = Vec::new();
    for (idx, path) in spine_paths.iter().enumerate() {
        ctx.chapter_path = path.clone();
        let doc = parse_markup_html(&chapter_texts[idx]);
        let body = find_first(&doc, "body").unwrap_or(&doc);
        let mut blocks: Vec<Block> = Vec::new();
        walk_blocks(body, &mut blocks, &ctx, "p");
        let cleaned = tidy_blocks(blocks);
        if cleaned.is_empty() {
            continue;
        }
        let first_heading = cleaned
            .iter()
            .find(|b| matches!(b.kind, BlockKind::H1 | BlockKind::H2 | BlockKind::H3));
        let heading_text = first_heading.map(|b| b.text()).unwrap_or_default();
        let chapter_title = label_by_path
            .get(&path.to_lowercase())
            .cloned()
            .filter(|s| !s.is_empty())
            .or_else(|| if heading_text.is_empty() { None } else { Some(heading_text) })
            .unwrap_or_default();
        chapters.push(Chapter { title: chapter_title, blocks: cleaned });
    }
    if chapters.is_empty() {
        return Err("EPUB не содержит читаемого текста".into());
    }

    let mut cover: Option<Vec<u8>> = None;
    if let Some(cp) = cover_path {
        if let Ok(Some(raw)) = zip.bytes(&cp) {
            if !raw.is_empty() && raw.len() <= MAX_IMAGE_BYTES {
                cover = Some(raw);
            }
        }
    }

    let author = {
        let joined = creators.join(", ");
        if joined.is_empty() {
            None
        } else {
            Some(joined)
        }
    };

    Ok(Book {
        title,
        author,
        language,
        format: "epub".to_string(),
        chapters,
        cover,
        notes: Vec::new(),
    })
}
