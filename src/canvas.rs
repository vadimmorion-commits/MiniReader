// Кольцевое полотно прокрутки: текст книги рисуется один раз в большую внеэкранную
// поверхность, а при прокрутке на экран копируется (BitBlt) готовый сдвинутый фрагмент.
// Новые строки дорисовываются только в открывающуюся кромку, поэтому стоимость кадра
// не зависит от объёма текста на экране — это и даёт плавность анимаций и жестов.

use crate::platform::{Painter, Surface};
use std::sync::atomic::{AtomicBool, Ordering};

/// Только для замеров (MR_BENCH): рисовать без кэша, как делала старая версия.
pub static BYPASS: AtomicBool = AtomicBool::new(false);

pub struct ScrollCanvas {
    surf: Option<Surface>,
    key: u64,
    dpi: i32,
    /// Диапазон рядов документа (физические пиксели), уже нарисованных в кольце.
    valid: (i32, i32),
}

impl Default for ScrollCanvas {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollCanvas {
    pub fn new() -> Self {
        ScrollCanvas { surf: None, key: 0, dpi: 0, valid: (0, 0) }
    }

    /// Освобождает память (при закрытии книги).
    pub fn release(&mut self) {
        self.surf = None;
        self.valid = (0, 0);
    }

    /// Показывает на `target` в точке `(dst_x, dst_y)` (физ. px) окно высотой `view_h`,
    /// начинающееся с ряда `view_a` документа высотой `doc_h`.
    /// `key` — подпись всего, от чего зависит картинка (тема, раскладка, шрифт…): при смене
    /// полотно перерисовывается. `draw(p, a, b)` рисует ряды документа `[a, b)` в
    /// логических координатах (смещение и отсечение уже выставлены в `p`).
    #[allow(clippy::too_many_arguments)]
    pub fn present(
        &mut self,
        target: &Painter,
        key: u64,
        dpi: i32,
        bg: u32,
        width: i32,
        doc_h: i32,
        view_a: i32,
        view_h: i32,
        dst_x: i32,
        dst_y: i32,
        mut draw: impl FnMut(&Painter, i32, i32),
    ) {
        if width <= 0 || view_h <= 0 || doc_h <= 0 {
            return;
        }
        let margin = view_h * 3 / 4;
        let cap = view_h + margin * 2;
        let stale = BYPASS.load(Ordering::Relaxed) || match &self.surf {
            Some(s) => s.w != width || s.h != cap || self.key != key || self.dpi != dpi,
            None => true,
        };
        if stale {
            self.surf = Surface::new(width, cap);
            self.key = key;
            self.dpi = dpi;
            self.valid = (0, 0);
        }
        let Some(surf) = self.surf.as_ref() else { return };
        let view_a = view_a.clamp(0, doc_h.max(1) - 1);
        let need_b = (view_a + view_h).min(doc_h);
        let mut valid = self.valid;

        // 1) Видимое окно должно быть нарисовано полностью.
        extend(surf, &mut valid, view_a, need_b, cap, dpi, bg, &mut draw);
        // 2) Запас вокруг окна дорисовывается порциями, чтобы кадр не «пухнул».
        let budget = (view_h / 4).max(64);
        let want_a = (view_a - margin).max(0);
        let want_b = (view_a + view_h + margin).min(doc_h);
        let (va, vb) = valid;
        let ta = want_a.max(va - budget).min(va);
        let tb = want_b.min(vb + budget).max(vb);
        extend(surf, &mut valid, ta, tb, cap, dpi, bg, &mut draw);
        self.valid = valid;

        // 3) Копирование на экран (до двух кусков из-за зацикливания кольца).
        let rows = need_b - view_a;
        let ra = view_a % cap;
        let first = rows.min(cap - ra);
        target.blit_surface(surf, ra, first, dst_x, dst_y);
        if rows > first {
            target.blit_surface(surf, 0, rows - first, dst_x, dst_y + first);
        }
    }
}

/// Расширяет нарисованный диапазон `valid` до покрытия `[ta, tb)` (длиной не больше `cap`).
#[allow(clippy::too_many_arguments)]
fn extend(
    surf: &Surface,
    valid: &mut (i32, i32),
    ta: i32,
    tb: i32,
    cap: i32,
    dpi: i32,
    bg: u32,
    draw: &mut impl FnMut(&Painter, i32, i32),
) {
    if tb <= ta {
        return;
    }
    let (mut va, mut vb) = *valid;
    if vb <= va || tb < va || ta > vb {
        // Прыжок: старое содержимое бесполезно.
        va = ta;
        vb = ta;
    }
    if ta < va {
        render(surf, ta, va, cap, dpi, bg, draw);
        va = ta;
        vb = vb.min(va + cap);
    }
    if tb > vb {
        render(surf, vb, tb, cap, dpi, bg, draw);
        vb = tb;
        va = va.max(vb - cap);
    }
    *valid = (va, vb);
}

fn render(surf: &Surface, mut a: i32, b: i32, cap: i32, dpi: i32, bg: u32, draw: &mut impl FnMut(&Painter, i32, i32)) {
    while a < b {
        let ra = a % cap;
        let len = (b - a).min(cap - ra);
        let p = surf.rows_painter(ra, len, ra - a, dpi, bg);
        draw(&p, a, a + len);
        a += len;
    }
}
