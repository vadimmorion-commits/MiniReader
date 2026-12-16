// Книжная модель, общая для всех парсеров форматов.

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub sub: bool,
    pub sup: bool,
    pub code: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text { text: String, style: Style },
    Image { data: Vec<u8>, alt: String },
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    P,
    H1,
    H2,
    H3,
    Subtitle,
    Empty,
    Cite,
    Epigraph,
    EpigraphSrc,
    V,
    Pre,
}

impl BlockKind {
    pub fn from_tag(tag: &str) -> BlockKind {
        match tag {
            "h1" | "h4" | "h5" | "h6" => BlockKind::H1,
            "h2" => BlockKind::H2,
            "h3" => BlockKind::H3,
            "subtitle" => BlockKind::Subtitle,
            "empty" => BlockKind::Empty,
            "cite" => BlockKind::Cite,
            "epigraph" => BlockKind::Epigraph,
            "epigraph-src" => BlockKind::EpigraphSrc,
            "v" => BlockKind::V,
            "pre" => BlockKind::Pre,
            _ => BlockKind::P,
        }
    }

    pub fn is_heading(self) -> bool {
        matches!(self, BlockKind::H1 | BlockKind::H2 | BlockKind::H3)
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: BlockKind,
    pub inlines: Vec<Inline>,
}

impl Block {
    pub fn new(kind: BlockKind, inlines: Vec<Inline>) -> Block {
        Block { kind, inlines: normalize_inlines(inlines) }
    }

    pub fn text(&self) -> String {
        let t: String = plain_text(&self.inlines);
        collapse_spaces(&t)
    }

    pub fn has_image(&self) -> bool {
        has_image(&self.inlines)
    }
}

#[derive(Clone, Debug)]
pub struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug)]
pub struct Book {
    pub title: String,
    pub author: Option<String>,
    pub language: String,
    pub format: String,
    pub chapters: Vec<Chapter>,
    pub cover: Option<Vec<u8>>,
    /// Сноски книги (id -> текст), например из <body name="notes"> в FB2.
    pub notes: Vec<(String, String)>,
}

pub fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            space = !out.is_empty();
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            if ch != '\u{feff}' && ch != '\u{fffe}' && ch != '\u{ffff}' {
                out.push(ch);
            }
        }
    }
    out
}

pub fn clean_title(text: &str) -> String {
    collapse_spaces(text)
}

/// Схлопывает пробелы в текстовых кусках, убирает пустые и склеивает соседние
/// куски с одинаковым стилем.
pub fn normalize_inlines(list: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(list.len());
    for item in list {
        match item {
            Inline::Text { text, style } => {
                let cleaned = collapse_inline_spaces(&text);
                if cleaned.is_empty() {
                    continue;
                }
                if let Some(Inline::Text { text: prev, style: ps }) = out.last_mut() {
                    if *ps == style {
                        prev.push_str(&cleaned);
                        continue;
                    }
                }
                out.push(Inline::Text { text: cleaned, style });
            }
            other => out.push(other),
        }
    }
    out
}

fn collapse_inline_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            space = true;
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            if ch != '\u{feff}' {
                out.push(ch);
            }
        }
    }
    out
}

pub fn plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for c in inlines {
        match c {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::Image { .. } => {}
            Inline::Break => out.push(' '),
        }
    }
    out
}

pub fn has_image(inlines: &[Inline]) -> bool {
    inlines.iter().any(|c| matches!(c, Inline::Image { .. }))
}

pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}
