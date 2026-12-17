// Постраничные форматы (PDF, DjVu): общий трейт движка и просмотрщик
// с непрерывной вертикальной прокруткой, кэшем отрендеренных страниц,
// режимами масштаба/цвета и автообрезкой полей.

#[derive(Clone, Debug)]
pub struct PageOutlineItem {
    pub title: String,
    /// Индекс страницы с нуля.
    pub page: usize,
}

/// Отрендеренная страница: пиксели BGRA (порядок байт как в GDI+ PixelFormat32bppARGB).
pub struct RenderedPage {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

/// Движок постраничного формата (pdfium / djvulibre), загружаемый динамически.
pub trait PageDocument: Send {
    fn page_count(&self) -> usize;
    /// Размер страницы в пунктах (1/72 дюйма).
    fn page_size(&self, page: usize) -> (f32, f32);
    /// Рендер страницы в BGRA с шириной `width_px` (высота пропорциональна).
    fn render_page_native(&self, page: usize, width_px: i32) -> Result<RenderedPage, String>;
    fn outline(&self) -> Vec<PageOutlineItem> {
        Vec::new()
    }
    fn page_text(&self, _page: usize) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PageColorMode {
    Original,
    /// Приглушённая сепия (меньше белого).
    Dim,
    /// Ночной режим: инверсия яркости.
    Night,
}

impl PageColorMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => PageColorMode::Dim,
            2 => PageColorMode::Night,
            _ => PageColorMode::Original,
        }
    }
}

struct Cached {
    page: usize,
    width_px: i32,
    w: i32,
    h: i32,
    px: Vec<u8>,
    /// Отступ контента слева/сверху в пикселях (автообрезка полей).
    crop: (i32, i32),
}

pub struct FixedPageReader {
    pub doc: Box<dyn PageDocument>,
    /// Индекс текущей страницы (по верхней границе области чтения).
    pub page: usize,
    pub scroll: f64,
    /// Масштаб: 1.0 — страница по ширине контента.
    pub zoom: f32,
    pub color_mode: PageColorMode,
    pub auto_crop: bool,
    pub outline: Vec<PageOutlineItem>,
    /// Разрыв между страницами в логических px.
    pub gap: f32,
    cache: Vec<Cached>,
    max_entries: usize,
}

impl FixedPageReader {
    pub fn new(doc: Box<dyn PageDocument>, zoom: f32, color_mode: u8, auto_crop: bool) -> Self {
        let outline = doc.outline();
        FixedPageReader {
            doc,
            page: 0,
            scroll: 0.0,
            zoom: zoom.clamp(0.5, 4.0),
            color_mode: PageColorMode::from_u8(color_mode),
            auto_crop,
            outline,
            gap: 16.0,
            cache: Vec::new(),
            max_entries: 6,
        }
    }

    pub fn page_count(&self) -> usize {
        self.doc.page_count()
    }

    /// Размер страницы на экране при текущем масштабе (логические px).
    pub fn page_display_size(&self, page: usize, content_w: f32) -> (f32, f32) {
        let (pw, ph) = self.doc.page_size(page);
        if pw <= 0.0 || ph <= 0.0 {
            return (content_w, content_w * 1.414);
        }
        let w = (content_w * self.zoom).min(content_w * 4.0);
        (w, w * ph / pw)
    }

    /// Сбрасывает кэш отрендеренных страниц (после смены режима цвета/обрезки).
    pub fn cache_clear(&mut self) {
        self.cache.clear();
    }

    /// Полная высота всех страниц при текущем масштабе.
    pub fn total_height(&self, content_w: f32) -> f32 {
        let n = self.page_count();
        let mut h = 0.0;
        for i in 0..n {
            h += self.page_display_size(i, content_w).1 + self.gap;
        }
        h.max(0.0)
    }

    pub fn max_scroll(&self, content_w: f32, viewport_h: f32) -> f64 {
        (self.total_height(content_w) - viewport_h).max(0.0) as f64
    }

    /// Верхняя граница страницы `page` в координатах прокрутки.
    pub fn page_top(&self, page: usize, content_w: f32) -> f32 {
        let n = page.min(self.page_count());
        let mut y = 0.0;
        for i in 0..n {
            y += self.page_display_size(i, content_w).1 + self.gap;
        }
        y
    }

    pub fn current_page_at(&self, scroll: f64, content_w: f32) -> usize {
        let y = scroll as f32;
        let n = self.page_count().max(1);
        for i in 0..n {
            let top = self.page_top(i, content_w);
            let (_, ph) = self.page_display_size(i, content_w);
            if y < top + ph + self.gap * 0.5 {
                return i;
            }
        }
        n - 1
    }

    /// Приводит прокрутку к началу страницы (для перелистывания).
    pub fn scroll_to_page(&mut self, page: usize, content_w: f32) {
        let n = self.page_count();
        let p = if n == 0 { 0 } else { page.min(n - 1) };
        self.page = p;
        self.scroll = self.page_top(p, content_w) as f64;
    }

    /// Готовит кадр: рендерит и кэширует видимые страницы + соседние для prefetch.
    /// Возвращает элементы для рисования (источник — кэш, назначение — экран).
    pub fn prepare_view(&mut self, x: i32, y: i32, w: i32, h: i32, scale: f32) -> Vec<DrawPage> {
        let mut items = Vec::new();
        if w <= 0 || h <= 0 || self.page_count() == 0 {
            return items;
        }
        let content_w = w as f32;
        let view_top = self.scroll as f32;
        let view_bottom = view_top + h as f32;
        let n = self.page_count();
        for i in 0..n {
            let (pw, ph) = self.page_display_size(i, content_w);
            let top = self.page_top(i, content_w);
            if top > view_bottom + ph {
                break;
            }
            if top + ph < view_top {
                continue;
            }
            let target_px = (pw * scale).round().max(32.0) as i32;
            if !self.cache_key(i, target_px) {
                self.render_into_cache(i, target_px);
            }
            let Some(c) = self.cache.iter().find(|c| c.page == i && c.width_px == target_px) else {
                continue;
            };
            let (rw, rh) = (c.w, c.h);
            let (cx, cy) = c.crop;
            // Автообрезка: показываем содержательную область, растягивая на ширину страницы.
            let sx = cx as f32 / rw as f32;
            let sy = cy as f32 / rh as f32;
            let sw = (1.0 - sx * 2.0).max(0.05);
            let sh = (1.0 - sy * 2.0).max(0.05);
            let disp_top = top - view_top;
            let dst_x = x;
            let dst_w = (pw * sw).round() as i32;
            let dst_h = (ph * sh).round() as i32;
            let dst_y = y + disp_top.round() as i32 + (ph * sy).round() as i32;
            // Обрезка по области чтения (виртуально длинные страницы всё равно цельные).
            items.push(DrawPage {
                page: i,
                width_px: target_px,
                src: (sx, sy, sw, sh),
                dst: (dst_x, dst_y, dst_w, dst_h),
            });
        }
        // Prefetch: страницы сразу за нижней и перед верхней границей.
        if let Some(last) = items.last().map(|d| d.page) {
            if last + 1 < n {
                let i = last + 1;
                let target = (self.page_display_size(i, content_w).0 * scale).round().max(32.0) as i32;
                if !self.cache_key(i, target) {
                    self.render_into_cache(i, target);
                }
            }
        }
        items
    }

    /// Доступ к закэшированным пикселям страницы (после prepare_view).
    fn cache_key(&self, page: usize, width_px: i32) -> bool {
        self.cache.iter().any(|c| c.page == page && c.width_px == width_px)
    }

    pub fn cached_px(&self, page: usize, width_px: i32) -> Option<(&[u8], i32, i32)> {
        self.cache
            .iter()
            .find(|c| c.page == page && c.width_px == width_px)
            .map(|c| (c.px.as_slice(), c.w, c.h))
    }

    fn render_into_cache(&mut self, page: usize, width_px: i32) {
        let mut rendered = match self.doc.render_page_native(page, width_px) {
            Ok(r) => r,
            Err(_) => return,
        };
        if rendered.w <= 0 || rendered.h <= 0 || rendered.px.len() < (rendered.w * rendered.h * 4) as usize {
            return;
        }
        apply_color_mode(&mut rendered.px, self.color_mode);
        let crop = if self.auto_crop {
            content_bbox(&rendered.px, rendered.w, rendered.h)
        } else {
            (0, 0)
        };
        // Держим не больше max_entries страниц (текущая + соседние).
        while self.cache.len() >= self.max_entries {
            self.cache.pop();
        }
        self.cache.insert(
            0,
            Cached { page, width_px, w: rendered.w, h: rendered.h, px: rendered.px, crop },
        );
    }
}

/// Готовый к рисованию элемент страницы.
#[derive(Clone, Copy)]
pub struct DrawPage {
    pub page: usize,
    pub width_px: i32,
    /// Доли источника (sx, sy, sw, sh) после автообрезки.
    pub src: (f32, f32, f32, f32),
    /// Прямоугольник назначения в логических px.
    pub dst: (i32, i32, i32, i32),
}

/// Автообрезка однотонных полей: находит ограничивающий прямоугольник
/// непохожих на фон (белый) пикселей. Возвращает отступ в пикселях (x, y).
pub fn content_bbox(px: &[u8], w: i32, h: i32) -> (i32, i32) {
    if w <= 8 || h <= 8 {
        return (0, 0);
    }
    let stride = (w * 4) as usize;
    let mut min_x = w;
    let mut max_x = 0;
    let mut min_y = h;
    let mut max_y = 0;
    for y in 0..h {
        let row = y as usize * stride;
        for x in 0..w {
            let o = row + x as usize * 4;
            let (b, g, r) = (px[o], px[o + 1], px[o + 2]);
            // Порог: заметно темнее белой бумаги.
            if r < 238 || g < 238 || b < 238 {
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return (0, 0);
    }
    let pad_x = ((max_x - min_x) as f32 * 0.04).round() as i32 + 8;
    let pad_y = ((max_y - min_y) as f32 * 0.04).round() as i32 + 8;
    let cx = (min_x - pad_x).max(0).min(w / 4);
    let cy = (min_y - pad_y).max(0).min(h / 4);
    (cx, cy)
}

/// Применяет цветовой режим к буферу BGRA.
pub fn apply_color_mode(px: &mut [u8], mode: PageColorMode) {
    match mode {
        PageColorMode::Original => {}
        PageColorMode::Dim => {
            for p in px.chunks_exact_mut(4) {
                p[0] = (p[0] as f32 * 0.86 + 14.0).min(255.0) as u8;
                p[1] = (p[1] as f32 * 0.84 + 14.0).min(255.0) as u8;
                p[2] = (p[2] as f32 * 0.78 + 16.0).min(255.0) as u8;
            }
        }
        PageColorMode::Night => {
            // Ночная инверсия яркости: белая бумага → тёмная, чёрный текст → светлый.
            for p in px.chunks_exact_mut(4) {
                let b = p[0] as u32;
                let g = p[1] as u32;
                let r = p[2] as u32;
                let luma = (r * 77 + g * 150 + b * 29) >> 8;
                let inv = 255 - luma;
                p[0] = ((inv as f32 * 0.96) as u32).min(255) as u8;
                p[1] = inv as u8;
                p[2] = inv as u8;
            }
        }
    }
}
