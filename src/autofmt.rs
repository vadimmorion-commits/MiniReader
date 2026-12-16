// Автоформатирование текста книги: склейка мягко разорванных строк в абзацы
// и базовая типографика (пробелы, тире, многоточие, кавычки-ёлочки).
// Применяется при открытии книги, если включена настройка autoformat.

use crate::model::{Block, BlockKind, Book, Inline};

pub fn format_book(book: &mut Book) {
    for chapter in &mut book.chapters {
        format_blocks(&mut chapter.blocks);
    }
}

fn ends_sentence(s: &str) -> bool {
    let t = s.trim_end();
    match t.chars().last() {
        Some(c) => matches!(c, '.' | '!' | '?' | '…' | ':' | ';' | '*' | '»' | '"'),
        None => true,
    }
}

fn starts_lowercase(s: &str) -> bool {
    match s.trim_start().chars().next() {
        Some(c) => c.is_lowercase(),
        None => false,
    }
}

fn block_text(b: &Block) -> String {
    b.text()
}

/// Строка — продолжение предыдущего абзаца (перенос строки внутри абзаца)?
fn is_continuation(prev: &Block, cur: &Block) -> bool {
    if prev.kind != BlockKind::P || cur.kind != BlockKind::P {
        return false;
    }
    let a = block_text(prev);
    let b = block_text(cur);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if ends_sentence(&a) {
        // Склеиваем только перенос по дефису: «слово-» + «продолжение».
        return a.ends_with('-') && starts_lowercase(&b);
    }
    if a.ends_with('-') {
        return starts_lowercase(&b) || b.chars().next().map(|c| c.is_alphabetic()).unwrap_or(false);
    }
    // Предыдущая строка оборвана на середине предложения.
    starts_lowercase(&b) || b.starts_with(',') || b.starts_with(';') || b.starts_with(')')
}

fn join_into(prev: &mut Block, cur: &Block) {
    let a = block_text(prev);
    let b = block_text(cur);
    if a.ends_with('-') && starts_lowercase(&b) {
        // Убираем дефис переноса и склеиваем слово напрямую.
        strip_trailing_dash(prev);
    }
    // Стиль первого фрагмента следующей строки сохраняем.
    let mut next = cur.inlines.clone();
    // Пробел добавляем в начало следующей строки: хвостовой пробел фрагмента
    // схлопывается в normalize_inlines.
    if !a.ends_with(' ') && !a.ends_with('-') {
        if let Some(Inline::Text { text, .. }) = next.first_mut() {
            if !text.starts_with(' ') {
                text.insert(0, ' ');
            }
        }
    }
    prev.inlines.extend(next);
    let merged = std::mem::take(&mut prev.inlines);
    prev.inlines = crate::model::normalize_inlines(merged);
}

fn strip_trailing_dash(block: &mut Block) {
    for item in block.inlines.iter_mut().rev() {
        if let Inline::Text { text, .. } = item {
            if !text.is_empty() {
                if let Some(stripped) = text.strip_suffix('-') {
                    *text = stripped.to_string();
                }
                return;
            }
        }
    }
}

fn format_blocks(blocks: &mut Vec<Block>) {
    // 1. Склейка мягких переносов.
    let mut merged: Vec<Block> = Vec::with_capacity(blocks.len());
    for b in blocks.iter() {
        if let Some(prev) = merged.last_mut() {
            if is_continuation(prev, b) {
                join_into(prev, b);
                continue;
            }
        }
        merged.push(b.clone());
    }

    // 2. Типографика.
    for b in merged.iter_mut() {
        typography_block(b);
    }
    *blocks = merged;
}

fn typography_block(block: &mut Block) {
    let mut quote_open = true;
    for item in block.inlines.iter_mut() {
        if let Inline::Text { text, .. } = item {
            let mut s = text.clone();

            // Пробелы перед знаками препинания.
            for p in [",", ".", "!", "?", ";", ":", "…"] {
                let pat = format!(" {}", p);
                while s.contains(&pat) {
                    s = s.replace(&pat, p);
                }
            }

            // Многоточие.
            while s.contains("...") {
                s = s.replace("...", "…");
            }

            // Тире: « - ».
            s = s.replace(" - ", " — ");

            // Пробел после знаков препинания, если его нет: «привет,как» → «привет, как».
            s = space_after_punct(&s);

            // Прямые кавычки → ёлочки (поочерёдно открывающая/закрывающая).
            if s.contains('"') {
                let mut out = String::with_capacity(s.len());
                for ch in s.chars() {
                    if ch == '"' {
                        if quote_open {
                            out.push('«');
                        } else {
                            out.push('»');
                        }
                        quote_open = !quote_open;
                    } else {
                        out.push(ch);
                    }
                }
                s = out;
            }

            // Пробелы внутри кавычек: « слово » → «слово».
            s = s.replace("« ", "«").replace(" »", "»");

            *text = s;
        }
    }
    trim_block_spaces(block);
    // Схлопнуть двойные пробелы.
    let inlines = std::mem::take(&mut block.inlines);
    block.inlines = crate::model::normalize_inlines(inlines);
    // Дефис в начале абзаца (диалог) → тире.
    if let Some(Inline::Text { text, .. }) = block.inlines.first_mut() {
        if text.starts_with("- ") {
            *text = format!("— {}", &text[2..]);
        } else if text == "-" {
            *text = "—".into();
        }
    }
}

fn trim_block_spaces(block: &mut Block) {
    if let Some(Inline::Text { text, .. }) = block.inlines.first_mut() {
        *text = text.trim_start().to_string();
    }
    if let Some(Inline::Text { text, .. }) = block.inlines.last_mut() {
        *text = text.trim_end().to_string();
    }
    block.inlines.retain(|i| !matches!(i, Inline::Text { text, .. } if text.is_empty()));
}

fn is_letter(c: char) -> bool {
    c.is_alphabetic()
}

fn space_after_punct(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(s.len() + 8);
    for i in 0..n {
        let c = chars[i];
        out.push(c);
        if i + 1 < n {
            let next = chars[i + 1];
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            let need_space = match c {
                '.' => {
                    // Не трогаем числа (1.5), аббревиатуры вида «т.е.» и инициалы.
                    let digit_neighbors = prev.map(|p| p.is_ascii_digit()).unwrap_or(false) && next.is_ascii_digit();
                    let single_letter_abbr = prev
                        .map(|p| is_letter(p) && (i < 2 || chars[i - 2] == ' ' || chars[i - 2] == '('))
                        .unwrap_or(false)
                        && is_letter(next);
                    is_letter(next) && !digit_neighbors && !single_letter_abbr
                }
                ',' | ';' | ':' => is_letter(next) || next.is_ascii_digit() || next == '"' || next == '«',
                '!' | '?' => is_letter(next) || next.is_ascii_digit() || next == '«',
                '…' => is_letter(next),
                _ => false,
            };
            if need_space && next != ' ' {
                out.push(' ');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Chapter, Style};

    fn p(text: &str) -> Block {
        Block::new(BlockKind::P, vec![Inline::Text { text: text.into(), style: Style::default() }])
    }

    fn book_with(blocks: Vec<Block>) -> Book {
        Book {
            title: "T".into(),
            author: None,
            language: "ru".into(),
            format: "txt".into(),
            chapters: vec![Chapter { title: "Глава".into(), blocks }],
            cover: None,
            notes: Vec::new(),
        }
    }

    #[test]
    fn joins_soft_wrapped_lines() {
        let mut b = book_with(vec![p("Однажды вечером, когда"), p("все уже спали, он"), p("вышел из дома."), p("Новая строка.")]);
        format_book(&mut b);
        let blocks = &b.chapters[0].blocks;
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text(), "Однажды вечером, когда все уже спали, он вышел из дома.");
        assert_eq!(blocks[1].text(), "Новая строка.");
    }

    #[test]
    fn joins_hyphenated_wrap() {
        let mut b = book_with(vec![p("Это было необыкно-"), p("венное событие.")]);
        format_book(&mut b);
        assert_eq!(b.chapters[0].blocks.len(), 1);
        assert_eq!(b.chapters[0].blocks[0].text(), "Это было необыкновенное событие.");
    }

    #[test]
    fn typography_spaces_dots_dashes_quotes() {
        let mut b = book_with(vec![p("Он сказал:\"привет ,как дела ?\" - и ушёл...")]);
        format_book(&mut b);
        assert_eq!(b.chapters[0].blocks[0].text(), "Он сказал: «привет, как дела?» — и ушёл…");
    }

    #[test]
    fn keeps_numbers_and_abbreviations() {
        let mut b = book_with(vec![p("Цена 1.5 рубля, т.е. около того.Всё ясно.")]);
        format_book(&mut b);
        let t = b.chapters[0].blocks[0].text();
        assert!(t.contains("1.5"), "{}", t);
        assert!(t.contains("т.е."), "{}", t);
        assert!(t.contains(". Всё"), "{}", t);
    }

    #[test]
    fn dialogue_dash() {
        let mut b = book_with(vec![p("- Привет!"), p("- Здравствуй.")]);
        format_book(&mut b);
        assert_eq!(b.chapters[0].blocks[0].text(), "— Привет!");
        assert_eq!(b.chapters[0].blocks[1].text(), "— Здравствуй.");
    }
}
