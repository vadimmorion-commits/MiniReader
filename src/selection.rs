// Выделение и копирование текста. Чистая логика без GDI: позиции в раскладке книги,
// поиск позиции под курсором, прямоугольники подсветки и извлечение текста.
// Измерение ширины символов передаётся замыканием (в программе — GDI, в тестах — фиксированное).

use crate::layout::{DocLayout, Word};

/// Позиция в тексте. Для книги: строка раскладки, слово и номер символа в слове (0..=длина).
/// Для PDF: `unit` — страница, `ch` — индекс символа на странице, `word` не используется.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SelPos {
    pub unit: usize,
    pub word: usize,
    pub ch: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: SelPos,
    pub focus: SelPos,
}

impl Selection {
    /// (начало, конец) в порядке следования в тексте.
    pub fn ordered(&self) -> (SelPos, SelPos) {
        if self.anchor <= self.focus { (self.anchor, self.focus) } else { (self.focus, self.anchor) }
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }
}

fn nchars(s: &str) -> usize {
    s.chars().count()
}

fn prefix(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Позиция под точкой: `rel_x` — от левого края колонки, `doc_y` — в координатах документа.
pub fn reflow_hit(layout: &DocLayout, rel_x: i32, doc_y: f64, measure: &dyn Fn(&Word, &str) -> i32) -> Option<SelPos> {
    if layout.lines.is_empty() {
        return None;
    }
    let li = layout.top_line_index(doc_y).min(layout.lines.len() - 1);
    let line = &layout.lines[li];
    if line.words.is_empty() {
        return Some(SelPos { unit: li, word: 0, ch: 0 });
    }
    // Слово под курсором или ближайшее.
    let mut wi = 0;
    for (i, w) in line.words.iter().enumerate() {
        if rel_x >= w.x {
            wi = i;
        }
    }
    let w = &line.words[wi];
    let n = nchars(&w.text);
    if rel_x <= w.x {
        return Some(SelPos { unit: li, word: wi, ch: 0 });
    }
    if rel_x >= w.x + w.w {
        return Some(SelPos { unit: li, word: wi, ch: n });
    }
    // Ближайшая граница символа.
    let mut best = (0usize, i32::MAX);
    for k in 0..=n {
        let pw = if k == 0 { 0 } else { measure(w, &prefix(&w.text, k)) };
        let d = (w.x + pw - rel_x).abs();
        if d < best.1 {
            best = (k, d);
        }
    }
    Some(SelPos { unit: li, word: wi, ch: best.0 })
}

/// Прямоугольники подсветки `(x от левого края колонки, y в документе, ширина, высота)`
/// для строк `lines` (диапазон индексов), попадающих в выделение `[s, e]`.
pub fn reflow_rects(
    layout: &DocLayout,
    s: SelPos,
    e: SelPos,
    lines: std::ops::Range<usize>,
    measure: &dyn Fn(&Word, &str) -> i32,
) -> Vec<(i32, i32, i32, i32)> {
    let mut out = Vec::new();
    let end = lines.end.min(layout.lines.len());
    for li in lines.start.max(s.unit)..end.min(e.unit + 1) {
        let line = &layout.lines[li];
        let mut x0: Option<i32> = None;
        let mut x1 = 0;
        for (wi, w) in line.words.iter().enumerate() {
            let n = nchars(&w.text);
            let from = if li == s.unit && wi == s.word { s.ch } else if li == s.unit && wi < s.word { continue } else { 0 };
            let to = if li == e.unit && wi == e.word { e.ch } else if li == e.unit && wi > e.word { break } else { n };
            if from >= to && !(from == 0 && to == 0 && n == 0) {
                continue;
            }
            let xa = w.x + if from == 0 { 0 } else { measure(w, &prefix(&w.text, from)) };
            let xb = if to >= n { w.x + w.w } else { w.x + measure(w, &prefix(&w.text, to)) };
            x0 = Some(x0.map_or(xa, |v: i32| v.min(xa)));
            x1 = x1.max(xb);
        }
        if let Some(a) = x0 {
            out.push((a, line.y, (x1 - a).max(2), line.h));
        }
    }
    out
}

/// Текст выделения. Слова строки — через пробел, переносы слов с дефисом склеиваются,
/// строки разных абзацев — через перевод строки.
pub fn reflow_text(layout: &DocLayout, s: SelPos, e: SelPos) -> String {
    let mut out = String::new();
    let last = layout.lines.len().saturating_sub(1);
    for li in s.unit..=e.unit.min(last) {
        let line = &layout.lines[li];
        let mut line_txt = String::new();
        for (wi, w) in line.words.iter().enumerate() {
            let n = nchars(&w.text);
            let from = if li == s.unit && wi == s.word { s.ch } else if li == s.unit && wi < s.word { continue } else { 0 };
            let to = if li == e.unit && wi == e.word { e.ch } else if li == e.unit && wi > e.word { break } else { n };
            if from >= to {
                continue;
            }
            let mut piece: String = w.text.chars().skip(from).take(to - from).collect();
            // Последнее слово строки с «мягким» переносом: следующая строка продолжает то же слово.
            let is_last = wi + 1 == line.words.len();
            if is_last && to == n && piece.ends_with('-') && li < last && li < e.unit {
                if let Some(nw) = layout.lines[li + 1].words.first() {
                    let same_block = layout.lines[li + 1].block == line.block && layout.lines[li + 1].chapter == line.chapter;
                    if same_block && nw.offset == w.offset + n.saturating_sub(1) {
                        piece.pop();
                    }
                }
            }
            if !line_txt.is_empty() {
                line_txt.push(' ');
            }
            line_txt.push_str(&piece);
        }
        if line_txt.is_empty() {
            continue;
        }
        if !out.is_empty() {
            let prev = &layout.lines[li - 1];
            let same_par = prev.block == line.block && prev.chapter == line.chapter;
            if !prev_soft_hyphen(&out, layout, li) {
                out.push(if same_par { ' ' } else { '\n' });
            }
        }
        out.push_str(&line_txt);
    }
    out
}

/// Предыдущая строка закончилась мягким переносом (дефис уже удалён) — пробел не нужен.
fn prev_soft_hyphen(out: &str, layout: &DocLayout, li: usize) -> bool {
    if li == 0 {
        return false;
    }
    let prev = &layout.lines[li - 1];
    let (Some(lw), Some(nw)) = (prev.words.last(), layout.lines[li].words.first()) else { return false };
    let n = nchars(&lw.text);
    lw.text.ends_with('-')
        && prev.block == layout.lines[li].block
        && prev.chapter == layout.lines[li].chapter
        && nw.offset == lw.offset + n.saturating_sub(1)
        && !out.ends_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Line, LayoutParams, FAMILY_SERIF};
    use crate::model::Style;

    fn w(text: &str, x: i32, offset: usize) -> Word {
        Word { text: text.into(), style: Style::default(), px: 20, x, w: text.chars().count() as i32 * 10, offset }
    }

    fn layout() -> DocLayout {
        let l = |y: i32, block: usize, words: Vec<Word>| Line { chapter: 0, block, start_offset: 0, y, h: 20, baseline: y + 15, words };
        DocLayout {
            id: 1,
            lines: vec![
                l(0, 0, vec![w("Привет", 0, 0), w("мир", 70, 7), w("заме-", 110, 11)]),
                l(20, 0, vec![w("чательно", 0, 15), w("всё", 90, 24)]),
                l(40, 1, vec![w("Новый", 0, 0), w("абзац", 60, 6)]),
            ],
            height: 60,
            params: LayoutParams { width: 300, font_size: 20.0, line_height: 1.0, family: FAMILY_SERIF, justify: false, hyphens: true },
        }
    }

    fn m(_: &Word, s: &str) -> i32 {
        s.chars().count() as i32 * 10
    }

    #[test]
    fn hit_finds_word_and_char() {
        let lay = layout();
        let p = reflow_hit(&lay, 73, 5.0, &m).unwrap();
        assert_eq!(p, SelPos { unit: 0, word: 1, ch: 0 }); // 73 ближе к границе 70, чем к 80
        let p = reflow_hit(&lay, 86, 5.0, &m).unwrap();
        assert_eq!(p, SelPos { unit: 0, word: 1, ch: 2 });
        let p = reflow_hit(&lay, 500, 25.0, &m).unwrap();
        assert_eq!(p, SelPos { unit: 1, word: 1, ch: 3 });
    }

    #[test]
    fn text_joins_words_lines_and_soft_hyphen() {
        let lay = layout();
        let s = SelPos { unit: 0, word: 0, ch: 0 };
        let e = SelPos { unit: 2, word: 1, ch: 5 };
        assert_eq!(reflow_text(&lay, s, e), "Привет мир замечательно всё\nНовый абзац");
        // Часть слова
        let s = SelPos { unit: 0, word: 0, ch: 3 };
        let e = SelPos { unit: 0, word: 1, ch: 2 };
        assert_eq!(reflow_text(&lay, s, e), "вет ми");
    }

    #[test]
    fn rects_cover_selected_part() {
        let lay = layout();
        let s = SelPos { unit: 0, word: 1, ch: 1 };
        let e = SelPos { unit: 1, word: 0, ch: 4 };
        let r = reflow_rects(&lay, s, e, 0..3, &m);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], (80, 0, 160 - 80, 20)); // от «мир»[1] до конца строки («заме-»: 110 + 5 символов * 10)
        assert_eq!(r[1], (0, 20, 40, 20));
    }

    #[test]
    fn ordered_and_empty() {
        let a = SelPos { unit: 3, word: 0, ch: 1 };
        let b = SelPos { unit: 1, word: 2, ch: 0 };
        let s = Selection { anchor: a, focus: b };
        assert_eq!(s.ordered(), (b, a));
        assert!(!s.is_empty());
        assert!(Selection { anchor: a, focus: a }.is_empty());
    }
}
