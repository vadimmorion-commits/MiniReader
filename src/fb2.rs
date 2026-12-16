// Парсер FB2: описание, обложка, бинарные картинки, тела и секции.

use std::collections::HashMap;

use crate::encoding::decode_bytes;
use crate::model::{base64_decode, clean_title, Block, BlockKind, Book, Chapter, Inline, Style};
use crate::xml::{child_elements, find_all, find_first, local_name, parse_markup, text_of, Node, NodeChild};

fn inline_text(text: &str) -> Inline {
    Inline::Text { text: text.to_string(), style: Style::default() }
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
                let trimmed = text.trim_end_matches(|c: char| c.is_whitespace()).to_string();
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

pub fn parse_fb2(bytes: &[u8], fallback_title: Option<&str>) -> Result<Book, String> {
    let source = decode_bytes(bytes);
    let root = parse_markup(&source);
    let fb = match find_first(&root, "FictionBook") {
        Some(f) => f,
        None => return Err("Файл не похож на FB2: не найден элемент FictionBook".into()),
    };

    let mut images: HashMap<String, Vec<u8>> = HashMap::new();
    for bin in find_all(fb, "binary") {
        let id = match bin.attr("id") {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => continue,
        };
        let b64: String = text_of(bin).chars().filter(|c| !c.is_whitespace()).collect();
        if b64.is_empty() {
            continue;
        }
        if let Some(data) = base64_decode(&b64) {
            images.insert(id, data);
        }
    }

    let desc = find_first(fb, "description");
    let title_info = desc.and_then(|d| find_first(d, "title-info"));
    let book_title = title_info
        .and_then(|ti| find_first(ti, "book-title"))
        .map(text_of)
        .unwrap_or_default();
    let mut title = clean_title(&book_title);
    if title.is_empty() {
        if let Some(t) = fallback_title {
            if !t.is_empty() {
                title = t.to_string();
            }
        }
    }
    if title.is_empty() {
        title = "Без названия".to_string();
    }

    let mut author_parts: Vec<String> = Vec::new();
    if let Some(ti) = title_info {
        for a in child_elements(ti, "author") {
            let name = ["first-name", "middle-name", "last-name"]
                .iter()
                .map(|t| {
                    clean_title(
                        &find_first(a, t).map(text_of).unwrap_or_default(),
                    )
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let nick = clean_title(
                &find_first(a, "nickname").map(text_of).unwrap_or_default(),
            );
            if !name.is_empty() {
                author_parts.push(name);
            } else if !nick.is_empty() {
                author_parts.push(nick);
            }
        }
    }
    let author = {
        let joined = author_parts.join(", ");
        if joined.is_empty() {
            None
        } else {
            Some(joined)
        }
    };

    let language = {
        let lang = clean_title(
            &title_info
                .and_then(|ti| find_first(ti, "lang"))
                .map(text_of)
                .unwrap_or_default(),
        );
        if lang.is_empty() {
            "ru".to_string()
        } else {
            lang
        }
    };

    let mut cover: Option<Vec<u8>> = None;
    if let Some(ti) = title_info {
        if let Some(coverpage) = find_first(ti, "coverpage") {
            if let Some(img) = find_first(coverpage, "image") {
                let href = img
                    .attr("l:href")
                    .or_else(|| img.attr("href"))
                    .unwrap_or("");
                let id = href.strip_prefix('#').unwrap_or(href);
                if let Some(data) = images.get(id) {
                    cover = Some(data.clone());
                }
            }
        }
    }

    let mut chapters: Vec<Chapter> = Vec::new();
    let mut notes: Vec<(String, String)> = Vec::new();
    for body in child_elements(fb, "body") {
        if body.attr("name").map(|n| n.eq_ignore_ascii_case("notes")).unwrap_or(false) {
            for section in child_elements(body, "section") {
                let id = section.attr("id").unwrap_or("").trim().to_string();
                let mut nblocks: Vec<Block> = Vec::new();
                blocks_from_section(section, 1, &mut nblocks, &images);
                let mut parts: Vec<String> = Vec::new();
                for blk in &nblocks {
                    if !blk.kind.is_heading() {
                        let t = blk.text();
                        if !t.is_empty() {
                            parts.push(t);
                        }
                    }
                }
                if parts.is_empty() {
                    for blk in &nblocks {
                        let t = blk.text();
                        if !t.is_empty() {
                            parts.push(t);
                        }
                    }
                }
                if !parts.is_empty() {
                    let key = if id.is_empty() { (notes.len() + 1).to_string() } else { id };
                    notes.push((key, parts.join(" ")));
                }
            }
            continue;
        }
        let body_title_node = child_elements(body, "title").into_iter().next();
        let body_title = body_title_node.map(title_text).unwrap_or_default();
        let sections = child_elements(body, "section");

        if sections.is_empty() {
            let mut blocks: Vec<Block> = Vec::new();
            for child in &body.children {
                if let NodeChild::Element(e) = child {
                    let tag = local_name(&e.tag).to_lowercase();
                    if tag == "title" {
                        continue;
                    }
                    push_block_from_node(e, 1, &mut blocks, &images);
                }
            }
            if !blocks.is_empty() {
                let ch_title = if !body_title.is_empty() {
                    body_title.clone()
                } else {
                    title.clone()
                };
                chapters.push(Chapter { title: ch_title, blocks });
            }
            continue;
        }

        for section in sections {
            let mut blocks: Vec<Block> = Vec::new();
            blocks_from_section(section, 1, &mut blocks, &images);
            if blocks.is_empty() {
                continue;
            }
            let first_heading = blocks.iter().find(|b| b.kind.is_heading());
            let heading_text = first_heading.map(|b| b.text()).unwrap_or_default();
            let chapter_title = if !heading_text.is_empty() {
                heading_text
            } else if !body_title.is_empty() {
                body_title.clone()
            } else {
                String::new()
            };
            chapters.push(Chapter { title: chapter_title, blocks });
        }
    }

    if chapters.is_empty() {
        return Err("В файле FB2 не найден текст книги".into());
    }

    Ok(Book {
        title,
        author,
        language,
        format: "fb2".to_string(),
        chapters,
        cover,
        notes,
    })
}

fn title_text(node: &Node) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in child_elements(node, "") {
        let t = clean_title(&text_of(c));
        if !t.is_empty() {
            parts.push(t);
        }
    }
    if !parts.is_empty() {
        parts.join(" ")
    } else {
        clean_title(&text_of(node))
    }
}

fn blocks_from_section(
    section: &Node,
    depth: usize,
    out: &mut Vec<Block>,
    images: &HashMap<String, Vec<u8>>,
) {
    if let Some(title_node) = child_elements(section, "title").into_iter().next() {
        let t = title_text(title_node);
        if !t.is_empty() {
            let tag = format!("h{}", depth.min(3));
            out.push(Block::new(
                BlockKind::from_tag(&tag),
                vec![inline_text(&t)],
            ));
        }
    }
    for child in &section.children {
        if let NodeChild::Element(e) = child {
            push_block_from_node(e, depth, out, images);
        }
    }
}

fn push_text_block(tag: &str, text: &str, out: &mut Vec<Block>) {
    let t = clean_title(text);
    if !t.is_empty() {
        out.push(Block::new(BlockKind::from_tag(tag), vec![inline_text(&t)]));
    }
}

fn push_paragraph(
    tag: &str,
    node: &Node,
    out: &mut Vec<Block>,
    images: &HashMap<String, Vec<u8>>,
) {
    let raw = inline_from(node, images, Style::default());
    let inlines = finish_inlines(raw);
    let block = Block::new(BlockKind::from_tag(tag), inlines);
    if !block.text().is_empty() || block.has_image() {
        out.push(block);
    }
}

fn push_container_paragraphs(
    node: &Node,
    tag: &str,
    out: &mut Vec<Block>,
    images: &HashMap<String, Vec<u8>>,
) {
    for child in &node.children {
        let e = match child {
            NodeChild::Element(e) => e,
            NodeChild::Text(_) => continue,
        };
        let ct = local_name(&e.tag).to_lowercase();
        match ct.as_str() {
            "p" | "v" => push_paragraph(tag, e, out, images),
            "poem" | "stanza" => {
                for line in find_all(e, "v") {
                    push_paragraph(tag, line, out, images);
                }
            }
            "text-author" | "date" => push_text_block("epigraph-src", &text_of(e), out),
            "subtitle" => push_text_block("subtitle", &text_of(e), out),
            _ => push_container_paragraphs(e, tag, out, images),
        }
    }
}

fn push_block_from_node(
    node: &Node,
    depth: usize,
    out: &mut Vec<Block>,
    images: &HashMap<String, Vec<u8>>,
) {
    let tag = local_name(&node.tag).to_lowercase();
    match tag.as_str() {
        "title" | "annotation" => {}
        "section" => blocks_from_section(node, depth + 1, out, images),
        "p" => push_paragraph("p", node, out, images),
        "subtitle" => push_text_block("subtitle", &text_of(node), out),
        "empty-line" => {
            let last_empty = out.last().map(|b| b.kind == BlockKind::Empty).unwrap_or(false);
            if !last_empty {
                out.push(Block::new(BlockKind::Empty, Vec::new()));
            }
        }
        "epigraph" | "cite" => push_container_paragraphs(node, &tag, out, images),
        "poem" => {
            for child in &node.children {
                let e = match child {
                    NodeChild::Element(e) => e,
                    NodeChild::Text(_) => continue,
                };
                let ct = local_name(&e.tag).to_lowercase();
                if ct == "stanza" {
                    for line in &e.children {
                        let l = match line {
                            NodeChild::Element(x) => x,
                            NodeChild::Text(_) => continue,
                        };
                        let lt = local_name(&l.tag).to_lowercase();
                        if lt == "v" || lt == "l" || lt == "p" {
                            push_paragraph("v", l, out, images);
                        } else if lt == "title" {
                            push_text_block("subtitle", &text_of(l), out);
                        }
                    }
                } else if ct == "title" {
                    push_text_block("subtitle", &text_of(e), out);
                } else if ct == "text-author" || ct == "date" {
                    push_text_block("epigraph-src", &text_of(e), out);
                } else if ct == "epigraph" {
                    push_container_paragraphs(e, "epigraph", out, images);
                }
            }
        }
        "text-author" | "date" => push_text_block("epigraph-src", &text_of(node), out),
        "table" => {
            for tr in find_all(node, "tr") {
                let cells: Vec<String> = child_elements(tr, "")
                    .iter()
                    .map(|td| clean_title(&text_of(td)))
                    .filter(|s| !s.is_empty())
                    .collect();
                if !cells.is_empty() {
                    out.push(Block::new(
                        BlockKind::P,
                        vec![inline_text(&cells.join(" · "))],
                    ));
                }
            }
        }
        "image" => {
            if let Some(img) = inline_image(node, images) {
                out.push(Block::new(BlockKind::P, vec![img]));
            }
        }
        _ => {
            for child in &node.children {
                if let NodeChild::Element(e) = child {
                    push_block_from_node(e, depth, out, images);
                }
            }
        }
    }
}

fn inline_image(node: &Node, images: &HashMap<String, Vec<u8>>) -> Option<Inline> {
    let href = node
        .attr("l:href")
        .or_else(|| node.attr("href"))
        .unwrap_or("");
    let id = href.strip_prefix('#').unwrap_or(href);
    let data = images.get(id)?;
    Some(Inline::Image {
        data: data.clone(),
        alt: node.attr("alt").unwrap_or("").to_string(),
    })
}

fn inline_from(node: &Node, images: &HashMap<String, Vec<u8>>, style: Style) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for child in &node.children {
        match child {
            NodeChild::Text(s) => out.push(Inline::Text { text: s.clone(), style }),
            NodeChild::Element(e) => {
                let tag = local_name(&e.tag).to_lowercase();
                match tag.as_str() {
                    "strong" | "b" => {
                        let mut st = style;
                        st.bold = true;
                        out.extend(inline_from(e, images, st));
                    }
                    "emphasis" | "em" | "i" => {
                        let mut st = style;
                        st.italic = true;
                        out.extend(inline_from(e, images, st));
                    }
                    "strikethrough" | "strike" | "s" => {
                        let mut st = style;
                        st.strike = true;
                        out.extend(inline_from(e, images, st));
                    }
                    "sub" => {
                        let mut st = style;
                        st.sub = true;
                        out.extend(inline_from(e, images, st));
                    }
                    "sup" => {
                        let mut st = style;
                        st.sup = true;
                        out.extend(inline_from(e, images, st));
                    }
                    "code" => {
                        let mut st = style;
                        st.code = true;
                        out.extend(inline_from(e, images, st));
                    }
                    "a" => {
                        let href = e
                            .attr("l:href")
                            .or_else(|| e.attr("href"))
                            .unwrap_or("");
                        if href.starts_with('#') {
                            let mut st = style;
                            st.underline = true;
                            out.extend(inline_from(e, images, st));
                        } else {
                            out.extend(inline_from(e, images, style));
                        }
                    }
                    "image" => {
                        if let Some(img) = inline_image(e, images) {
                            out.push(img);
                        }
                    }
                    "br" => out.push(Inline::Break),
                    _ => out.extend(inline_from(e, images, style)),
                }
            }
        }
    }
    out
}
