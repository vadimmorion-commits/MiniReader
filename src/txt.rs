// Парсер обычного текста: абзацы по пустым строкам и эвристика заголовков.

use crate::encoding::decode_bytes;
use crate::model::{clean_title, Block, BlockKind, Book, Chapter, Inline, Style};

fn looks_like_heading(line: &str) -> bool {
    if line.ends_with('.') || line.ends_with('!') || line.ends_with('?') || line.ends_with('…')
        || line.ends_with(',') || line.ends_with(':') || line.ends_with(';')
    {
        return false;
    }
    let lower = line.to_lowercase();
    let first_word_end = lower
        .char_indices()
        .find(|(_, c)| c.is_whitespace() || c.is_ascii_digit() || matches!(c, '.' | ':' | '—' | '–' | '-'))
        .map(|(i, _)| i)
        .unwrap_or(lower.len());
    let first_word = &lower[..first_word_end];
    let keyword = ["глава", "часть", "отдел", "книга", "пролог", "эпилог", "chapter", "part", "book"];
    if keyword.contains(&first_word) {
        let next = lower[first_word_end..].chars().next();
        let ok_next = match next {
            None => true,
            Some(c) => c.is_whitespace() || c.is_ascii_digit() || matches!(c, '.' | ':' | '—' | '–' | '-'),
        };
        if ok_next && line.chars().count() <= 70 {
            return true;
        }
    }
    let len = line.chars().count();
    if len <= 48 {
        let has_letter = line.chars().any(|c| c.is_alphabetic());
        if has_letter {
            let upper: String = line.chars().map(|c| c.to_uppercase().next().unwrap_or(c)).collect();
            if upper == line {
                let allowed = line.chars().all(|c| {
                    c.is_ascii_uppercase()
                        || ('\u{0410}'..='\u{042f}').contains(&c)
                        || c == '\u{0401}'
                        || c.is_ascii_digit()
                        || matches!(c, ' ' | '.' | ',' | ':' | '—' | '-' | '–')
                });
                if allowed && line.split_whitespace().count() <= 6 {
                    return true;
                }
            }
        }
    }
    false
}

fn collapse_spaces(line: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for ch in line.chars() {
        if ch == ' ' || ch == '\t' || ch == '\u{00a0}' {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(ch);
        }
    }
    out.trim().to_string()
}

fn text_inline(text: &str) -> Inline {
    Inline::Text { text: text.to_string(), style: Style::default() }
}

pub fn parse_txt(
    bytes: &[u8],
    fallback_title: Option<&str>,
    author: Option<&str>,
) -> Result<Book, String> {
    let raw = decode_bytes(bytes);
    let text = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{0c}', "\n\n");

    let mut chapters: Vec<Chapter> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut chapter_title = String::new();

    let flush_paragraph = |paragraph: &mut Vec<String>, blocks: &mut Vec<Block>| {
        if paragraph.is_empty() {
            return;
        }
        let joined = paragraph.join(" ");
        paragraph.clear();
        let cleaned = clean_title(&joined);
        if !cleaned.is_empty() {
            blocks.push(Block::new(BlockKind::P, vec![text_inline(&cleaned)]));
        }
    };

    let flush_chapter = |blocks: &mut Vec<Block>, chapter_title: &mut String, chapters: &mut Vec<Chapter>| {
        if !blocks.is_empty() {
            chapters.push(Chapter {
                title: std::mem::take(chapter_title),
                blocks: std::mem::take(blocks),
            });
        } else {
            chapter_title.clear();
        }
    };

    for raw_line in text.split('\n') {
        let line = collapse_spaces(raw_line);
        if line.is_empty() {
            flush_paragraph(&mut paragraph, &mut blocks);
            continue;
        }
        if looks_like_heading(&line) {
            flush_paragraph(&mut paragraph, &mut blocks);
            flush_chapter(&mut blocks, &mut chapter_title, &mut chapters);
            chapter_title = line.clone();
            blocks.push(Block::new(BlockKind::H2, vec![text_inline(&line)]));
            continue;
        }
        paragraph.push(line);
    }
    flush_paragraph(&mut paragraph, &mut blocks);
    flush_chapter(&mut blocks, &mut chapter_title, &mut chapters);

    if chapters.is_empty() {
        return Err("В текстовом файле нет содержимого".into());
    }

    let title = {
        let t = fallback_title.map(clean_title).unwrap_or_default();
        if t.is_empty() {
            "Без названия".to_string()
        } else {
            t
        }
    };
    let author = author
        .map(|a| clean_title(a))
        .filter(|s| !s.is_empty());

    Ok(Book {
        title,
        author,
        language: "ru".to_string(),
        format: "txt".to_string(),
        chapters,
        cover: None,
        notes: Vec::new(),
    })
}
