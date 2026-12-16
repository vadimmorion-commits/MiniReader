// Чистая математика листания: одно нажатие «Вперёд» пролистывает 90% экрана,
// 10% прочитанного остаётся на месте. Порт src/core/paging.js.

pub const DEFAULT_OVERLAP: f64 = 0.10;
pub const MAX_OVERLAP: f64 = 0.4;

pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.min(max).max(min)
}

pub fn compute_step(viewport_height: f64, overlap: f64) -> f64 {
    let h = viewport_height.max(0.0);
    let o = if overlap.is_nan() { 0.0 } else { clamp(overlap, 0.0, MAX_OVERLAP) };
    (h * (1.0 - o)).floor().max(1.0)
}

pub fn max_scroll(scroll_height: f64, viewport_height: f64) -> f64 {
    (scroll_height.round() - viewport_height.round()).max(0.0)
}

pub fn next_target(scroll_top: f64, step: f64, max: f64) -> f64 {
    clamp(scroll_top + step, 0.0, max)
}

/// «Назад» всегда встаёт на начало предыдущей страницы и не пропускает
/// последнюю неполную страницу.
pub fn prev_target(scroll_top: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return 0.0;
    }
    let s = scroll_top.max(0.0);
    ((s - 1.0) / step).floor().max(0.0) * step
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageInfo {
    pub step: f64,
    pub max: f64,
    pub page: i64,
    pub pages: i64,
    pub percent: i64,
    pub at_start: bool,
    pub at_end: bool,
}

pub fn page_info(scroll_top: f64, scroll_height: f64, viewport_height: f64, overlap: f64) -> PageInfo {
    let step = compute_step(viewport_height, overlap);
    let max = max_scroll(scroll_height, viewport_height);
    let st = clamp(scroll_top, 0.0, max);
    let pages = if max <= 0.0 { 1 } else { (max / step).ceil() as i64 + 1 };
    let at_end = max - st <= 0.5;
    let at_start = st <= 0.5;
    let page = if max <= 0.0 {
        1
    } else if at_end {
        pages
    } else {
        clamp((st / step).floor() + 1.0, 1.0, pages as f64) as i64
    };
    let percent = if max <= 0.0 { 100 } else { clamp((st / max * 100.0).round(), 0.0, 100.0) as i64 };
    PageInfo { step, max, page, pages, percent, at_start, at_end }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneAction {
    Prev,
    Next,
    Toggle,
    None,
}

/// Зоны касания по ширине области чтения (режим «широкие зоны»).
pub fn zone_action(x: f64, width: f64, wide: bool) -> ZoneAction {
    if !wide || width <= 0.0 {
        return ZoneAction::None;
    }
    let ratio = clamp(x / width, 0.0, 1.0);
    if ratio >= 0.6 {
        ZoneAction::Next
    } else if ratio < 0.28 {
        ZoneAction::Prev
    } else {
        ZoneAction::Toggle
    }
}

/// Вариант широких зон касания с настраиваемой шириной правой зоны «Вперёд» (40% / 50% / 60%).
pub fn zone_action_custom(x: f64, width: f64, wide: bool, right_zone_pct: f64) -> ZoneAction {
    if !wide || width <= 0.0 {
        return ZoneAction::None;
    }
    let ratio = clamp(x / width, 0.0, 1.0);
    let right_pct = clamp(right_zone_pct, 0.35, 0.65);
    let right_start = 1.0 - right_pct;
    let left_end = (right_start - 0.16).max(0.18).min(0.28);
    if ratio >= right_start {
        ZoneAction::Next
    } else if ratio < left_end {
        ZoneAction::Prev
    } else {
        ZoneAction::Toggle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_is_90_percent_by_default() {
        assert_eq!(compute_step(1000.0, 0.10), 900.0);
        assert_eq!(compute_step(1000.0, 0.15), 850.0);
        assert_eq!(compute_step(1000.0, 0.0), 1000.0);
        assert_eq!(compute_step(0.0, 0.1), 1.0);
        assert_eq!(compute_step(1000.0, 0.9), 600.0);
    }

    #[test]
    fn prev_lands_on_previous_page_start() {
        // 1350 — середина второй страницы (900..1800), «назад» встаёт на её начало
        assert_eq!(prev_target(1350.0, 900.0), 900.0);
        // с конца неполной последней страницы (max=1500) «назад» идёт на 900, а не на 1050
        assert_eq!(prev_target(1500.0, 900.0), 900.0);
        assert_eq!(prev_target(900.0, 900.0), 0.0);
        assert_eq!(prev_target(0.0, 900.0), 0.0);
        assert_eq!(next_target(900.0, 900.0, 1500.0), 1500.0);
        assert_eq!(prev_target(450.0, 900.0), 0.0);
    }

    #[test]
    fn page_info_counts_last_partial_page() {
        let info = page_info(1500.0, 2500.0, 1000.0, 0.1);
        assert_eq!(info.step, 900.0);
        assert_eq!(info.max, 1500.0);
        assert_eq!(info.pages, 3);
        assert_eq!(info.page, 3);
        assert_eq!(info.percent, 100);
        assert!(info.at_end);
        let mid = page_info(900.0, 2500.0, 1000.0, 0.1);
        assert_eq!(mid.page, 2);
        assert_eq!(mid.percent, 60);
        let short = page_info(0.0, 800.0, 1000.0, 0.1);
        assert_eq!((short.page, short.pages, short.percent), (1, 1, 100));
    }

    #[test]
    fn zones_match_presets() {
        assert_eq!(zone_action(10.0, 1000.0, true), ZoneAction::Prev);
        assert_eq!(zone_action(500.0, 1000.0, true), ZoneAction::Toggle);
        assert_eq!(zone_action(700.0, 1000.0, true), ZoneAction::Next);
        assert_eq!(zone_action(700.0, 1000.0, false), ZoneAction::None);
    }
}
