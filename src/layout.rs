// Вёрстка книги в строки: ширина колонки, кегль, интерлиньяж, переносы,
// выравнивание. Чистая логика с замером через trait Metrics, поэтому
// тестируется без GDI.

use crate::model::{Block, BlockKind, Book, Inline, Style};

pub const FAMILY_SERIF: u8 = 0;
pub const FAMILY_SANS: u8 = 1;
pub const FAMILY_LITERATA: u8 = 2;
pub const FAMILY_GEORGIA: u8 = 3;
pub const FAMILY_SEGOE: u8 = 4;
pub const FAMILY_LORA: u8 = 5;
pub const FAMILY_MERRIWEATHER: u8 = 6;
pub const FAMILY_PLEX: u8 = 7;
/// Пользовательские TTF/OTF шрифты из %APPDATA%\MiniReader\fonts\ начинаются с FAMILY_CUSTOM_BASE.
pub const FAMILY_CUSTOM_BASE: u8 = 16;

pub trait Metrics {
    fn width(&self, text: &str, style: Style, px: i32, family: u8) -> i32;
    fn line_metrics(&self, style: Style, px: i32, family: u8) -> (i32, i32);
}

pub fn glyph_px(style: Style, px: i32) -> i32 {
    if style.sub || style.sup {
        ((px as f32) * 0.68).round().max(6.0) as i32
    } else {
        px
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Anchor {
    pub chapter: usize,
    pub block: usize,
    pub offset: usize,
}

#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub style: Style,
    pub px: i32,
    pub x: i32,
    pub w: i32,
    pub offset: usize,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub chapter: usize,
    pub block: usize,
    pub start_offset: usize,
    pub y: i32,
    pub h: i32,
    pub baseline: i32,
    pub words: Vec<Word>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutParams {
    pub width: i32,
    pub font_size: f64,
    pub line_height: f64,
    pub family: u8,
    pub justify: bool,
    pub hyphens: bool,
}

#[derive(Clone, Debug)]
pub struct DocLayout {
    /// Уникальный номер раскладки: меняется при каждой пересборке (ключ кэша полотна).
    pub id: u64,
    pub lines: Vec<Line>,
    pub height: i32,
    pub params: LayoutParams,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Align {
    Left,
    Center,
    Right,
}

struct BlockFmt {
    px: i32,
    bold: bool,
    italic: bool,
    align: Align,
    before: i32,
    after: i32,
    left: i32,
    right: i32,
    first_indent: i32,
    lh_factor: f64,
    justify: bool,
    force_italic_block: bool,
}

fn block_fmt(kind: BlockKind, p: &LayoutParams) -> BlockFmt {
    let base = p.font_size.round().max(8.0) as i32;
    let lh = p.line_height;
    let mut f = BlockFmt {
        px: base,
        bold: false,
        italic: false,
        align: if p.justify { Align::Left } else { Align::Left },
        before: 0,
        after: 0,
        left: 0,
        right: 0,
        first_indent: 0,
        lh_factor: lh,
        justify: p.justify,
        force_italic_block: false,
    };
    match kind {
        BlockKind::H1 => {
            f.px = (base as f64 * 1.5).round() as i32;
            f.bold = true;
            f.align = Align::Center;
            f.before = (base as f64 * 1.3) as i32;
            f.after = (base as f64 * 0.8) as i32;
            f.lh_factor = 1.3;
            f.justify = false;
        }
        BlockKind::H2 => {
            f.px = (base as f64 * 1.3).round() as i32;
            f.bold = true;
            f.align = Align::Center;
            f.before = (base as f64 * 1.1) as i32;
            f.after = (base as f64 * 0.6) as i32;
            f.lh_factor = 1.3;
            f.justify = false;
        }
        BlockKind::H3 => {
            f.px = (base as f64 * 1.15).round() as i32;
            f.bold = true;
            f.before = (base as f64 * 0.9) as i32;
            f.after = (base as f64 * 0.45) as i32;
            f.lh_factor = 1.3;
            f.justify = false;
        }
        BlockKind::Subtitle => {
            f.px = (base as f64 * 1.05).round() as i32;
            f.italic = true;
            f.align = Align::Center;
            f.before = (base as f64 * 0.4) as i32;
            f.after = (base as f64 * 0.4) as i32;
            f.justify = false;
        }
        BlockKind::P => {
            f.first_indent = (base as f64 * 1.5).round() as i32;
            f.after = (base as f64 * 0.45) as i32;
        }
        BlockKind::Cite => {
            f.left = (base as f64 * 2.0) as i32;
            f.right = (base as f64 * 1.5) as i32;
            f.after = (base as f64 * 0.5) as i32;
            f.force_italic_block = true;
        }
        BlockKind::Epigraph => {
            f.left = (base as f64 * 1.5) as i32;
            f.after = (base as f64 * 0.3) as i32;
            f.force_italic_block = true;
        }
        BlockKind::EpigraphSrc => {
            f.left = (base as f64 * 1.5) as i32;
            f.align = Align::Right;
            f.after = (base as f64 * 0.6) as i32;
            f.justify = false;
            f.force_italic_block = true;
        }
        BlockKind::V => {
            f.left = (base as f64 * 2.2) as i32;
            f.after = (base as f64 * 0.15) as i32;
            f.justify = false;
        }
        BlockKind::Pre => {
            f.left = base as i32;
            f.after = (base as f64 * 0.4) as i32;
            f.justify = false;
        }
        BlockKind::Empty => {
            f.after = (base as f64 * 0.5) as i32;
            f.justify = false;
        }
    }
    f
}

struct Tok {
    text: String,
    style: Style,
    offset: usize,
}

enum Piece {
    Word(Tok),
    Break,
}

fn merge_style(style: Style, fmt: &BlockFmt) -> Style {
    let mut s = style;
    if fmt.bold {
        s.bold = true;
    }
    if fmt.italic || fmt.force_italic_block {
        s.italic = true;
    }
    s
}

fn tokenize(inlines: &[Inline], fmt: &BlockFmt) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut cursor: usize = 0;
    let mut word = String::new();
    let mut word_start: usize = 0;
    let mut word_style = Style::default();
    let flush = |word: &mut String, pieces: &mut Vec<Piece>, start: usize, style: Style| {
        if !word.is_empty() {
            pieces.push(Piece::Word(Tok { text: std::mem::take(word), style, offset: start }));
        }
    };
    for inl in inlines {
        match inl {
            Inline::Text { text, style } => {
                let st = merge_style(*style, fmt);
                for ch in text.chars() {
                    if ch.is_whitespace() {
                        flush(&mut word, &mut pieces, word_start, word_style);
                        cursor += 1;
                    } else {
                        if word.is_empty() {
                            word_start = cursor;
                            word_style = st;
                        }
                        word.push(ch);
                        cursor += 1;
                    }
                }
            }
            Inline::Break => {
                flush(&mut word, &mut pieces, word_start, word_style);
                pieces.push(Piece::Break);
                cursor += 1;
            }
            Inline::Image { .. } => {}
        }
    }
    flush(&mut word, &mut pieces, word_start, word_style);
    pieces
}

/// Возможные места переноса слова (индекс символа, с которого начинается
/// правая часть). Эвристика для русского: после гласной перед согласной и
/// между согласными после гласной; не рвём после й/ь/ъ и перед й/ь/ъ.
pub fn hyphen_points(chars: &[char]) -> Vec<usize> {
    let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let is_vowel = |c: char| matches!(c, 'а' | 'е' | 'ё' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я' | 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
    let n = chars.len();
    let mut pts = Vec::new();
    if n < 5 {
        return pts;
    }
    for p in 2..n {
        if n - p < 2 {
            continue;
        }
        let l = lower[p - 1];
        let r = lower[p];
        if matches!(l, 'й' | 'ь' | 'ъ') || matches!(r, 'й' | 'ь' | 'ъ') {
            continue;
        }
        if is_vowel(l) && is_vowel(r) {
            continue;
        }
        let ok = if is_vowel(l) && !is_vowel(r) {
            true
        } else if !is_vowel(l) && !is_vowel(r) && p >= 3 {
            is_vowel(lower[p - 2])
        } else {
            false
        };
        if ok {
            pts.push(p);
        }
    }
    pts
}

struct PendingLine {
    words: Vec<Word>,
    last: bool,
    first: bool,
}

pub fn layout_book(book: &Book, params: &LayoutParams, metrics: &dyn Metrics) -> DocLayout {
    let mut lines: Vec<Line> = Vec::new();
    let mut doc_y: i32 = 0;
    let width = params.width.max(80);
    let fam = params.family;

    for (ci, chapter) in book.chapters.iter().enumerate() {
        for (bi, block) in chapter.blocks.iter().enumerate() {
            layout_block(ci, bi, block, params, metrics, width, fam, &mut doc_y, &mut lines);
        }
    }

    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    DocLayout { id, lines, height: doc_y, params: params.clone() }
}

#[allow(clippy::too_many_arguments)]
fn layout_block(
    ci: usize,
    bi: usize,
    block: &Block,
    params: &LayoutParams,
    metrics: &dyn Metrics,
    width: i32,
    fam: u8,
    doc_y: &mut i32,
    lines: &mut Vec<Line>,
) {
    let fmt = block_fmt(block.kind, params);
    let base_style = Style::default();
    let (asc, desc) = metrics.line_metrics(base_style, fmt.px, fam);
    let pitch = ((fmt.px as f64) * fmt.lh_factor).round().max((asc + desc) as f64) as i32;

    let pieces = tokenize(&block.inlines, &fmt);
    let has_words = pieces.iter().any(|p| matches!(p, Piece::Word(_)));

    if !has_words {
        if block.kind == BlockKind::Empty {
            if *doc_y > 0 {
                *doc_y += fmt.before;
            }
            let h = ((fmt.px as f64) * 0.6 * params.line_height).round().max(4.0) as i32;
            lines.push(Line { chapter: ci, block: bi, start_offset: 0, y: *doc_y, h, baseline: *doc_y + asc, words: Vec::new() });
            *doc_y += h + fmt.after;
        }
        return;
    }

    if *doc_y > 0 {
        *doc_y += fmt.before;
    }

    let max_w = (width - fmt.left - fmt.right).max(40);
    let right_edge = fmt.left + max_w;
    let line_left = |first: bool| fmt.left + if first { fmt.first_indent } else { 0 };

    let mut out: Vec<PendingLine> = Vec::new();
    let mut cur: Vec<Word> = Vec::new();
    let mut cur_end: i32 = 0;
    let mut first_line = true;

    macro_rules! flush_line {
        ($last:expr) => {{
            out.push(PendingLine { words: std::mem::take(&mut cur), last: $last, first: first_line });
        #[allow(unused_assignments)]
        {
            first_line = false;
            cur_end = 0;
        }
    }};
    }

    let hard_split = |tok: &Tok, cur: &mut Vec<Word>, cur_end: &mut i32, first_line: &mut bool, out: &mut Vec<PendingLine>| {
        let chars: Vec<char> = tok.text.chars().collect();
        let mut consumed = 0usize;
        let mut new_first = *first_line;
        loop {
            let left = line_left(new_first);
            if cur.is_empty() {
                *cur_end = left;
            }
            let space = if cur.is_empty() { 0 } else { metrics.width(" ", tok.style, glyph_px(tok.style, fmt.px), fam) };
            let remaining: String = chars[consumed..].iter().collect();
            let w_all = metrics.width(&remaining, tok.style, glyph_px(tok.style, fmt.px), fam);
            if *cur_end + space + w_all <= right_edge || chars.len() - consumed <= 1 {
                let x = *cur_end + space;
                cur.push(Word {
                    text: remaining,
                    style: tok.style,
                    px: glyph_px(tok.style, fmt.px),
                    x,
                    w: w_all,
                    offset: tok.offset + consumed,
                });
                *cur_end = x + w_all;
                *first_line = new_first;
                return;
            }
            // максимальный префикс, влезающий в остаток строки
            let avail = right_edge - (*cur_end + space);
            let mut best = 0usize;
            let mut acc = String::new();
            for c in &chars[consumed..] {
                acc.push(*c);
                if metrics.width(&acc, tok.style, glyph_px(tok.style, fmt.px), fam) <= avail {
                    best += 1;
                } else {
                    break;
                }
            }
            if best == 0 {
                best = 1;
            }
            let part: String = chars[consumed..consumed + best].iter().collect();
            let pwid = metrics.width(&part, tok.style, glyph_px(tok.style, fmt.px), fam);
            let x = *cur_end + space;
            cur.push(Word {
                text: part,
                style: tok.style,
                px: glyph_px(tok.style, fmt.px),
                x,
                w: pwid,
                offset: tok.offset + consumed,
            });
            consumed += best;
            out.push(PendingLine { words: std::mem::take(cur), last: false, first: new_first });
            new_first = false;
            *cur_end = 0;
        }
    };

    for piece in &pieces {
        match piece {
            Piece::Break => {
                flush_line!(true);
            }
            Piece::Word(tok) => {
                let px = glyph_px(tok.style, fmt.px);
                let w = metrics.width(&tok.text, tok.style, px, fam);
                if cur.is_empty() {
                    let left = line_left(first_line);
                    if left + w <= right_edge {
                        cur.push(Word { text: tok.text.clone(), style: tok.style, px, x: left, w, offset: tok.offset });
                        cur_end = left + w;
                    } else {
                        hard_split(tok, &mut cur, &mut cur_end, &mut first_line, &mut out);
                    }
                } else {
                    let last_style = cur.last().map(|wd| wd.style).unwrap_or(tok.style);
                    let last_px = cur.last().map(|wd| wd.px).unwrap_or(px);
                    let space = metrics.width(" ", last_style, last_px, fam);
                    if cur_end + space + w <= right_edge {
                        let x = cur_end + space;
                        cur.push(Word { text: tok.text.clone(), style: tok.style, px, x, w, offset: tok.offset });
                        cur_end = x + w;
                    } else {
                        let mut done = false;
                        if params.hyphens {
                            let chars: Vec<char> = tok.text.chars().collect();
                            let pts = hyphen_points(&chars);
                            for &p in pts.iter().rev() {
                                let left_part: String = chars[..p].iter().collect();
                                let right_part: String = chars[p..].iter().collect();
                                let hyphenated = format!("{}-", left_part);
                                let lw = metrics.width(&hyphenated, tok.style, px, fam);
                                if cur_end + space + lw <= right_edge {
                                    cur.push(Word {
                                        text: hyphenated,
                                        style: tok.style,
                                        px,
                                        x: cur_end + space,
                                        w: lw,
                                        offset: tok.offset,
                                    });
                                    flush_line!(false);
                                    let rw = metrics.width(&right_part, tok.style, px, fam);
                                    let left = line_left(first_line);
                                    let rem = Tok { text: right_part.clone(), style: tok.style, offset: tok.offset + p };
                                    if left + rw <= right_edge {
                                        cur.push(Word { text: right_part, style: tok.style, px, x: left, w: rw, offset: tok.offset + p });
                                        cur_end = left + rw;
                                    } else {
                                        hard_split(&rem, &mut cur, &mut cur_end, &mut first_line, &mut out);
                                    }
                                    done = true;
                                    break;
                                }
                            }
                        }
                        if !done {
                            flush_line!(false);
                            let left = line_left(first_line);
                            if left + w <= right_edge {
                                cur.push(Word { text: tok.text.clone(), style: tok.style, px, x: left, w, offset: tok.offset });
                                cur_end = left + w;
                            } else {
                                hard_split(tok, &mut cur, &mut cur_end, &mut first_line, &mut out);
                            }
                        }
                    }
                }
            }
        }
    }
    if !cur.is_empty() || out.is_empty() {
        flush_line!(true);
    } else if let Some(last) = out.last_mut() {
        last.last = true;
    }

    // Горизонтальное выравнивание и распределение пробелов.
    for pl in out.iter_mut() {
        let ll = line_left(pl.first);
        let avail = right_edge - ll;
        if pl.words.is_empty() {
            continue;
        }
        let line_w = pl.words.last().unwrap().x + pl.words.last().unwrap().w - pl.words[0].x;
        if fmt.justify && !pl.last && pl.words.len() >= 2 {
            let extra = right_edge - (pl.words.last().unwrap().x + pl.words.last().unwrap().w);
            if extra > 0 {
                let gaps = (pl.words.len() - 1) as i32;
                for (i, wd) in pl.words.iter_mut().enumerate().skip(1) {
                    wd.x += extra * i as i32 / gaps;
                }
            }
        } else {
            let shift = match fmt.align {
                Align::Left => 0,
                Align::Center => (avail - line_w) / 2,
                Align::Right => avail - line_w,
            };
            if shift > 0 {
                for wd in pl.words.iter_mut() {
                    wd.x += shift;
                }
            }
        }
    }

    for pl in out {
        let start_offset = pl.words.first().map(|w| w.offset).unwrap_or(0);
        let baseline = *doc_y + (pitch - (asc + desc)).max(0) / 2 + asc;
        lines.push(Line { chapter: ci, block: bi, start_offset, y: *doc_y, h: pitch, baseline, words: pl.words });
        *doc_y += pitch;
    }
    *doc_y += fmt.after;
}

impl DocLayout {
    /// Индекс первой строки, которая ещё видна при данном scroll.
    pub fn top_line_index(&self, scroll: f64) -> usize {
        let s = scroll as i32;
        let mut lo = 0usize;
        let mut hi = self.lines.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            let l = &self.lines[mid];
            if l.y + l.h > s {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    }

    /// Приводит scroll к верхней границе целой строки, чтобы верхняя строка
    /// страницы не рисовалась «обрезком» под шапкой.
    pub fn snap_scroll_to_line(&self, scroll: f64) -> f64 {
        let idx = self.top_line_index(scroll);
        if let Some(l) = self.lines.get(idx) {
            let y = l.y as f64;
            if y < scroll {
                return y;
            }
        }
        scroll
    }

    pub fn anchor_at(&self, scroll: f64) -> Anchor {
        let idx = self.top_line_index(scroll);
        if let Some(l) = self.lines.get(idx) {
            Anchor { chapter: l.chapter, block: l.block, offset: l.start_offset }
        } else if let Some(l) = self.lines.last() {
            Anchor { chapter: l.chapter, block: l.block, offset: l.start_offset }
        } else {
            Anchor::default()
        }
    }

    /// Куда поставить scroll, чтобы строка с якорем снова оказалась сверху.
    pub fn scroll_for_anchor(&self, a: &Anchor) -> f64 {
        let mut best_same: Option<&Line> = None;
        let mut first_in_block: Option<&Line> = None;
        let mut first_in_chapter: Option<&Line> = None;
        let mut first_after: Option<&Line> = None;
        for l in &self.lines {
            if l.chapter == a.chapter && l.block == a.block {
                if first_in_block.is_none() {
                    first_in_block = Some(l);
                }
                if l.start_offset <= a.offset {
                    best_same = Some(l);
                }
            } else if l.chapter == a.chapter && l.block > a.block && first_after.is_none() {
                first_after = Some(l);
            }
            if l.chapter == a.chapter && first_in_chapter.is_none() {
                first_in_chapter = Some(l);
            }
            if l.chapter > a.chapter && first_after.is_none() {
                first_after = Some(l);
            }
        }
        let line = best_same.or(first_in_block).or(first_in_chapter).or(first_after);
        match line {
            Some(l) => l.y.max(0) as f64,
            None => 0.0,
        }
    }

    /// Текст верхней строки — цитата для закладки.
    pub fn line_text(&self, idx: usize) -> String {
        let Some(l) = self.lines.get(idx) else { return String::new() };
        let mut out = String::new();
        for w in &l.words {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&w.text);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Chapter;

    struct Fake;
    impl Metrics for Fake {
        fn width(&self, text: &str, style: Style, px: i32, _fam: u8) -> i32 {
            let scale = if style.bold { 0.56 } else { 0.5 };
            (text.chars().count() as f32 * px as f32 * scale).round() as i32
        }
        fn line_metrics(&self, _style: Style, px: i32, _fam: u8) -> (i32, i32) {
            ((px as f32 * 0.8) as i32, (px as f32 * 0.2) as i32)
        }
    }

    fn params(width: i32) -> LayoutParams {
        LayoutParams { width, font_size: 20.0, line_height: 1.5, family: FAMILY_SERIF, justify: true, hyphens: true }
    }

    fn simple_book(text: &str) -> Book {
        Book {
            title: "T".into(),
            author: None,
            language: "ru".into(),
            format: "txt".into(),
            chapters: vec![Chapter {
                title: "Глава 1".into(),
                blocks: vec![Block::new(BlockKind::P, vec![Inline::Text { text: text.into(), style: Style::default() }])],
            }],
            cover: None,
            notes: Vec::new(),
        }
    }

    #[test]
    fn wraps_and_justifies() {
        let book = simple_book(&"слово ".repeat(80));
        let p = params(300);
        let doc = layout_book(&book, &p, &Fake);
        assert!(doc.lines.len() > 3);
        // все строки, кроме последней, не выходят за правый край
        for l in &doc.lines[..doc.lines.len() - 1] {
            let last = l.words.last().unwrap();
            assert!(last.x + last.w <= 300, "line overflows: {} > 300", last.x + last.w);
        }
        // первая строка абзаца с отступом
        assert_eq!(doc.lines[0].words[0].x, 30);
        // выравнивание по ширине: предпоследняя строка доходит до края
        let l = &doc.lines[0];
        let last = l.words.last().unwrap();
        assert!((last.x + last.w - 300).abs() <= 1);
        assert!(doc.height > 0);
    }

    #[test]
    fn anchor_roundtrip_after_relayout() {
        let book = simple_book(&"длинный текст для проверки якоря ".repeat(60));
        let p1 = params(300);
        let d1 = layout_book(&book, &p1, &Fake);
        let scroll = 250.0;
        let a = d1.anchor_at(scroll);
        assert!(a.block == 0);
        let d2 = layout_book(&book, &params(180), &Fake);
        let s2 = d2.scroll_for_anchor(&a);
        let a2 = d2.anchor_at(s2);
        assert_eq!(a2.chapter, a.chapter);
        assert_eq!(a2.block, a.block);
        // якорь снова наверху: его строка содержит тот же offset
        let idx = d2.top_line_index(s2);
        let line = &d2.lines[idx];
        assert!(line.start_offset <= a.offset);
    }

    #[test]
    fn hyphenates_long_words() {
        let w: Vec<char> = "государственный".chars().collect();
        let pts = hyphen_points(&w);
        assert!(!pts.is_empty());
        for p in pts {
            assert!(p >= 2 && w.len() - p >= 2);
        }
    }

    #[test]
    fn headings_are_centered_and_bold() {
        let book = Book {
            title: "T".into(),
            author: None,
            language: "ru".into(),
            format: "txt".into(),
            chapters: vec![Chapter {
                title: "Глава".into(),
                blocks: vec![
                    Block::new(BlockKind::H1, vec![Inline::Text { text: "Заголовок".into(), style: Style::default() }]),
                    Block::new(BlockKind::Empty, vec![]),
                ],
            }],
            cover: None,
            notes: Vec::new(),
        };
        let doc = layout_book(&book, &params(400), &Fake);
        let l = &doc.lines[0];
        assert!(l.words[0].style.bold);
        assert!(l.words[0].px > 20);
        // центрирование: слева и справа примерно равные поля
        let left = l.words[0].x;
        let right = 400 - (l.words.last().unwrap().x + l.words.last().unwrap().w);
        assert!((left - right).abs() <= 1);
        assert!(doc.lines.iter().any(|ln| ln.words.is_empty()));
    }

    #[test]
    fn hard_splits_word_wider_than_line() {
        let book = simple_book(&"а".repeat(120));
        let doc = layout_book(&book, &params(200), &Fake);
        assert!(doc.lines.len() >= 3);
        for l in &doc.lines {
            let last = l.words.last().unwrap();
            assert!(last.x + last.w <= 200);
        }
    }
}
