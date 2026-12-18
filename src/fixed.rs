// Постраничные форматы (PDF, DjVu): общий трейт движка и просмотрщик с непрерывной
// вертикальной прокруткой.
//
// Как это работает (почему быстро и без «пустоты»):
//  * один фоновый поток рендера с приоритетной очередью: UI каждый кадр заново говорит,
//    какие страницы нужны сейчас (видимые → ближайшие), устаревшие задания отбрасываются;
//  * сначала рисуется маленькое превью страницы (миллисекунды) — оно сразу показывается
//    растянутым, затем подменяется чётким рендером;
//  * рендер выполняется ровно в физический размер экрана и сразу превращается в DIB-секцию
//    (в фоновом потоке), поэтому кадр — это обычный BitBlt без масштабирования и копирования;
//  * автообрезка полей — общая для документа (по превью первых страниц), с пересчётом
//    позиции прокрутки, чтобы страница не «прыгала».

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};

use crate::platform::{Bitmap, BitmapRef};

#[derive(Clone, Debug)]
pub struct PageOutlineItem {
    pub title: String,
    /// Индекс страницы с нуля.
    pub page: usize,
    /// Вложенность в дереве закладок (0 — верхний уровень).
    pub level: usize,
}

/// Отрендеренная страница: пиксели BGRA (порядок байт как в GDI).
pub struct RenderedPage {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

/// Движок постраничного формата (pdfium / djvulibre), загружаемый динамически.
pub trait PageDocument: Send + Sync {
    fn page_count(&self) -> usize;
    /// Размер страницы в пунктах (1/72 дюйма).
    fn page_size(&self, page: usize) -> (f32, f32);
    /// Рендер страницы в BGRA с шириной `width_px` (высота пропорциональна).
    fn render_page_native(&self, page: usize, width_px: i32) -> Result<RenderedPage, String>;
    /// Рендер страницы шириной `full_w`, из которой вырезаны столбцы `[x0, x0 + out_w)`.
    /// Движки могут переопределить, чтобы не рисовать лишнего.
    fn render_page_clip(&self, page: usize, full_w: i32, x0: i32, out_w: i32) -> Result<RenderedPage, String> {
        let full = self.render_page_native(page, full_w)?;
        Ok(crop_columns(full, x0, out_w))
    }
    fn outline(&self) -> Vec<PageOutlineItem> {
        Vec::new()
    }
    fn page_text(&self, _page: usize) -> Option<String> {
        None
    }
    /// Движок умеет выделять текст (геометрия символов).
    fn supports_selection(&self) -> bool {
        false
    }
    /// Индекс символа под точкой страницы; `fx, fy` — доли ширины/высоты от левого верхнего угла.
    fn char_at(&self, _page: usize, _fx: f32, _fy: f32) -> Option<usize> {
        None
    }
    /// Прямоугольники символов `start..=end` в долях страницы: `[left, top, right, bottom]`.
    fn selection_rects(&self, _page: usize, _start: usize, _end: usize) -> Vec<[f32; 4]> {
        Vec::new()
    }
    /// Текст символов `start..end` (`end = None` — до конца страницы).
    fn text_range(&self, _page: usize, _start: usize, _end: Option<usize>) -> Option<String> {
        None
    }
}

/// Кодирует страницу в 24-битный BMP (читается GDI+; для обложек библиотеки).
pub fn encode_bmp24(page: &RenderedPage) -> Vec<u8> {
    let (w, h) = (page.w as usize, page.h as usize);
    let row = (w * 3 + 3) & !3;
    let size = 54 + row * h;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    let pad = vec![0u8; row - w * 3];
    for y in (0..h).rev() {
        let src = &page.px[y * w * 4..(y + 1) * w * 4];
        for px in src.chunks_exact(4) {
            out.extend_from_slice(&px[0..3]);
        }
        out.extend_from_slice(&pad);
    }
    out
}

/// Вырезает столбцы `[x0, x0 + out_w)` из растра.
pub fn crop_columns(src: RenderedPage, x0: i32, out_w: i32) -> RenderedPage {
    if x0 <= 0 && out_w >= src.w {
        return src;
    }
    let x0 = x0.clamp(0, src.w - 1);
    let out_w = out_w.clamp(1, src.w - x0);
    let mut px = Vec::with_capacity((out_w * src.h * 4) as usize);
    for y in 0..src.h as usize {
        let row = y * src.w as usize * 4;
        px.extend_from_slice(&src.px[row + x0 as usize * 4..row + (x0 + out_w) as usize * 4]);
    }
    RenderedPage { w: out_w, h: src.h, px }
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

/// Ширина превью страницы в пикселях.
const PREVIEW_W: i32 = 320;
/// Предел ширины чёткого рендера (дальше растягиваем), чтобы не съесть память на больших zoom.
const MAX_FULL_PX: i32 = 3600;
/// Бюджет памяти чётких страниц.
const FULL_BUDGET_BYTES: usize = 110 * 1024 * 1024;
/// Сколько превью держим в памяти (по ~0,6 МБ).
const MAX_PREVIEWS: usize = 48;
/// Сколько заданий держим в очереди.
const MAX_QUEUE: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct JobKey {
    page: usize,
    full_px: i32,
    x0: i32,
    preview: bool,
}

struct RenderMsg {
    gen: u64,
    key: JobKey,
    result: Result<Rendered, String>,
}

struct Rendered {
    bmp: Bitmap,
    /// Превью: поля содержимого слева/справа (доли ширины).
    margins: Option<(f32, f32)>,
    /// Чёткая страница с обрезкой: содержимое упирается в край — обрезка режет контент.
    edge_hit: bool,
}

struct State {
    queue: Vec<JobKey>,
    current: Option<JobKey>,
    quit: bool,
    gen: u64,
    color_mode: u8,
}

struct Shared {
    state: Mutex<State>,
    cv: Condvar,
}

fn worker(doc: Arc<dyn PageDocument>, shared: Arc<Shared>, tx: mpsc::Sender<RenderMsg>) {
    loop {
        let (job, gen, mode) = {
            let mut st = match shared.state.lock() {
                Ok(s) => s,
                Err(_) => return,
            };
            loop {
                if st.quit {
                    return;
                }
                if !st.queue.is_empty() {
                    let j = st.queue.remove(0);
                    st.current = Some(j);
                    break (j, st.gen, st.color_mode);
                }
                st = match shared.cv.wait(st) {
                    Ok(s) => s,
                    Err(_) => return,
                };
            }
        };
        let result = render_job(&*doc, job, PageColorMode::from_u8(mode));
        if let Ok(mut st) = shared.state.lock() {
            st.current = None;
        }
        if tx.send(RenderMsg { gen, key: job, result }).is_err() {
            return;
        }
        crate::platform::post_wake();
    }
}

fn render_job(doc: &dyn PageDocument, job: JobKey, mode: PageColorMode) -> Result<Rendered, String> {
    let (mut page, margins, edge_hit) = if job.preview {
        let p = doc.render_page_native(job.page, PREVIEW_W)?;
        let m = content_margins(&p.px, p.w, p.h);
        (p, m, false)
    } else {
        let out_w = (job.full_px - 2 * job.x0).max(16);
        let p = doc.render_page_clip(job.page, job.full_px, job.x0, out_w)?;
        let hit = job.x0 > 0 && touches_side_edges(&p.px, p.w, p.h);
        (p, None, hit)
    };
    if page.w <= 0 || page.h <= 0 || page.px.len() < (page.w as usize) * (page.h as usize) * 4 {
        return Err("Пустой результат рендера".into());
    }
    apply_color_mode(&mut page.px, mode);
    let bmp = Bitmap::from_bgra(page.w, page.h, &page.px).ok_or_else(|| "Не удалось создать растр страницы".to_string())?;
    Ok(Rendered { bmp, margins, edge_hit })
}

struct FullEntry {
    key: JobKey,
    bmp: Bitmap,
    used: u64,
}

/// Зазор между страницами разворота, логические px.
const SPREAD_GAP: f32 = 12.0;

pub struct FixedPageReader {
    pub doc: Arc<dyn PageDocument>,
    /// Индекс текущей страницы (по верхней границе области чтения).
    pub page: usize,
    /// Масштаб: 1.0 — страница по ширине контента.
    pub zoom: f32,
    pub color_mode: PageColorMode,
    pub auto_crop: bool,
    /// Режим «разворот»: по две страницы в ряд (обложка — отдельно).
    pub spread: bool,
    pub outline: Vec<PageOutlineItem>,
    /// Разрыв между страницами в логических px.
    pub gap: f32,
    /// Где страницы нарисованы в последнем кадре: (страница, прямоугольник в логических px, доли ширины страницы от/до).
    pub view_rects: Vec<(usize, (i32, i32, i32, i32), f32, f32)>,
    full: Vec<FullEntry>,
    previews: HashMap<usize, (Bitmap, u64)>,
    margins: HashMap<usize, (f32, f32)>,
    /// Общая обрезка боковых полей (доля ширины с каждой стороны).
    crop: f32,
    crop_locked: bool,
    crop_value: f32,
    /// Обнаружено, что обрезка режет содержимое (полноформатные иллюстрации): для документа отключена.
    crop_clipping: bool,
    frame_no: u64,
    last_scroll: f64,
    dir: i32,
    /// Верхние границы страниц (len = n + 1), кэш для быстрых запросов.
    offsets: Vec<f32>,
    offsets_key: (f32, f32, f32),
    shared: Arc<Shared>,
    rx: mpsc::Receiver<RenderMsg>,
    failed: HashSet<JobKey>,
    submitted: Vec<JobKey>,
    generation: u64,
}

impl FixedPageReader {
    pub fn new(doc: Box<dyn PageDocument>, zoom: f32, color_mode: u8, auto_crop: bool) -> Self {
        let outline = doc.outline();
        let doc: Arc<dyn PageDocument> = Arc::from(doc);
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            state: Mutex::new(State { queue: Vec::new(), current: None, quit: false, gen: 0, color_mode }),
            cv: Condvar::new(),
        });
        {
            let (d, s) = (Arc::clone(&doc), Arc::clone(&shared));
            let _ = std::thread::Builder::new().name("mr-page-render".into()).spawn(move || worker(d, s, tx));
        }
        FixedPageReader {
            doc,
            page: 0,
            zoom: zoom.clamp(0.5, 4.0),
            color_mode: PageColorMode::from_u8(color_mode),
            auto_crop,
            spread: false,
            outline,
            gap: 16.0,
            view_rects: Vec::new(),
            full: Vec::new(),
            previews: HashMap::new(),
            margins: HashMap::new(),
            crop: 0.0,
            crop_locked: false,
            crop_value: 0.0,
            crop_clipping: false,
            frame_no: 0,
            last_scroll: 0.0,
            dir: 1,
            offsets: Vec::new(),
            offsets_key: (0.0, 0.0, 0.0),
            shared,
            rx,
            failed: HashSet::new(),
            submitted: Vec::new(),
            generation: 0,
        }
    }

    pub fn page_count(&self) -> usize {
        self.doc.page_count()
    }

    /// Ширина «слота» одной страницы: вся область чтения или половина (разворот).
    pub fn slot_w(&self, content_w: f32) -> f32 {
        if self.spread {
            ((content_w - SPREAD_GAP) * 0.5).max(40.0)
        } else {
            content_w
        }
    }

    /// Первая страница ряда, в котором лежит `page` (в разворотах: [0], [1,2], [3,4], …).
    pub fn row_first(&self, page: usize) -> usize {
        if !self.spread {
            return page;
        }
        if self.page_count() > 2 {
            if page == 0 { 0 } else { page - (page - 1) % 2 }
        } else {
            page - page % 2
        }
    }

    /// Сколько страниц в ряду, начинающемся со страницы `first`.
    fn row_len(&self, first: usize) -> usize {
        let n = self.page_count();
        if !self.spread {
            return 1;
        }
        if first == 0 && n > 2 {
            return 1;
        }
        (n - first).min(2)
    }

    /// Левая граница слота страницы в области чтения (логические px).
    fn slot_x(&self, page: usize, content_w: f32) -> f32 {
        let sw = self.slot_w(content_w);
        let first = self.row_first(page);
        if self.row_len(first) == 1 {
            (content_w - sw) * 0.5
        } else if page == first {
            0.0
        } else {
            sw + SPREAD_GAP
        }
    }

    /// Размер страницы на экране при текущем масштабе: (видимая ширина, высота), логические px.
    pub fn page_display_size(&self, page: usize, content_w: f32) -> (f32, f32) {
        let (pw, ph) = self.doc.page_size(page);
        let vis_w = self.slot_w(content_w) * self.zoom;
        if pw <= 0.0 || ph <= 0.0 {
            return (vis_w, vis_w * 1.414);
        }
        let full_w = vis_w / (1.0 - 2.0 * self.crop);
        (vis_w, full_w * ph / pw)
    }

    fn build_offsets(&self, content_w: f32) -> Vec<f32> {
        let n = self.page_count();
        let mut v = Vec::with_capacity(n + 1);
        let mut y = 0.0f32;
        let mut i = 0;
        while i < n {
            let len = self.row_len(i);
            let mut rh = 0.0f32;
            for k in 0..len {
                v.push(y);
                rh = rh.max(self.page_display_size(i + k, content_w).1);
            }
            y += rh + self.gap;
            i += len;
        }
        v.push(y);
        v
    }

    fn offsets_ok(&self, content_w: f32) -> bool {
        self.offsets.len() == self.page_count() + 1
            && (self.offsets_key.0 - content_w).abs() < 0.01
            && (self.offsets_key.1 - self.zoom).abs() < 1e-4
            && (self.offsets_key.2 - self.crop).abs() < 1e-5
    }

    fn ensure_offsets(&mut self, content_w: f32) {
        if !self.offsets_ok(content_w) {
            self.offsets = self.build_offsets(content_w);
            self.offsets_key = (content_w, self.zoom, self.crop);
        }
    }

    /// Сбрасывает всё, что нарисовано (смена режима цвета/масштаба).
    pub fn cache_clear(&mut self) {
        self.full.clear();
        self.previews.clear();
        self.failed.clear();
        self.submitted.clear();
        self.generation = self.generation.wrapping_add(1);
        self.offsets.clear();
        if let Ok(mut st) = self.shared.state.lock() {
            st.queue.clear();
            st.gen = self.generation;
            st.color_mode = match self.color_mode {
                PageColorMode::Original => 0,
                PageColorMode::Dim => 1,
                PageColorMode::Night => 2,
            };
        }
    }

    /// Сбрасывает только чёткие страницы (смена масштаба/обрезки): превью остаются как заглушки.
    pub fn zoom_changed(&mut self) {
        self.full.clear();
        self.failed.clear();
        self.submitted.clear();
        self.offsets.clear();
        if let Ok(mut st) = self.shared.state.lock() {
            st.queue.clear();
        }
    }

    /// Переключает «1 лист / 2 листа (разворот)».
    pub fn set_spread(&mut self, on: bool) {
        if self.spread != on {
            self.spread = on;
            self.zoom_changed();
        }
    }

    /// Пересчитать общую обрезку полей (после переключения «Обрезка полей»).
    pub fn reset_crop(&mut self) {
        self.crop_locked = false;
        self.crop_clipping = false;
        self.zoom_changed();
    }

    /// Полная высота всех страниц при текущем масштабе.
    pub fn total_height(&self, content_w: f32) -> f32 {
        if self.offsets_ok(content_w) {
            return self.offsets[self.offsets.len() - 1].max(0.0);
        }
        self.build_offsets(content_w).last().copied().unwrap_or(0.0).max(0.0)
    }

    pub fn max_scroll(&self, content_w: f32, viewport_h: f32) -> f64 {
        (self.total_height(content_w) - viewport_h).max(0.0) as f64
    }

    /// Верхняя граница страницы `page` в координатах прокрутки.
    pub fn page_top(&self, page: usize, content_w: f32) -> f32 {
        if self.offsets_ok(content_w) {
            let n = self.page_count();
            return self.offsets[page.min(n)];
        }
        let n = page.min(self.page_count());
        self.build_offsets(content_w)[n]
    }

    pub fn current_page_at(&self, scroll: f64, content_w: f32) -> usize {
        let y = scroll as f32;
        let n = self.page_count().max(1);
        let built;
        let off: &Vec<f32> = if self.offsets_ok(content_w) {
            &self.offsets
        } else {
            built = self.build_offsets(content_w);
            &built
        };
        // Последняя страница, чей ряд начался не ниже y + gap/2; затем — первая страница ряда.
        let (mut lo, mut hi) = (0usize, n - 1);
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if off[mid] <= y + self.gap * 0.5 {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        self.row_first(lo)
    }

    /// Прокрутка, при которой `page` стоит у верхней границы. Запоминает страницу как текущую.
    pub fn scroll_to_page(&mut self, page: usize, content_w: f32) -> f64 {
        self.ensure_offsets(content_w);
        let n = self.page_count();
        let p = if n == 0 { 0 } else { page.min(n - 1) };
        self.page = p;
        self.page_top(p, content_w) as f64
    }

    /// Страницы, по превью которых оценивается общая обрезка полей (равномерно по книге).
    fn sample_pages(n: usize) -> Vec<usize> {
        if n <= 3 {
            return (0..n).collect();
        }
        let k = 8.min(n - 2);
        let mut v: Vec<usize> = (0..k).map(|j| 1 + j * (n - 2) / k).collect();
        v.dedup();
        v
    }

    /// Применяет общую обрезку полей. Возвращает новую прокрутку, если геометрия изменилась.
    fn update_crop(&mut self, scroll: f64, content_w: f32) -> Option<f64> {
        let n = self.page_count();
        let enabled = self.auto_crop && !self.crop_clipping;
        if enabled && !self.crop_locked && n > 0 && Self::sample_pages(n).iter().all(|p| self.margins.contains_key(p)) {
            // Первую и последнюю страницы (обложки, форзацы) не учитываем.
            let skip_edges = n > 3;
            let m = self
                .margins
                .iter()
                .filter(|(p, _)| !skip_edges || (**p != 0 && **p != n - 1))
                .map(|(_, (l, r))| l.min(*r))
                .fold(f32::MAX, f32::min);
            let c = if m == f32::MAX { 0.0 } else { (m - 0.02).clamp(0.0, 0.30) };
            self.crop_value = if c < 0.02 { 0.0 } else { c };
            self.crop_locked = true;
        }
        let target = if enabled && self.crop_locked { self.crop_value } else { 0.0 };
        if (target - self.crop).abs() < 1e-5 {
            return None;
        }
        // Сохраняем положение внутри страницы при смене геометрии.
        self.ensure_offsets(content_w);
        let p = self.current_page_at(scroll, content_w);
        let top = self.page_top(p, content_w);
        let h = self.page_display_size(p, content_w).1.max(1.0);
        let frac = ((scroll as f32 - top) / h).clamp(0.0, 1.0);
        self.crop = target;
        self.full.clear();
        self.failed.clear();
        self.submitted.clear();
        if let Ok(mut st) = self.shared.state.lock() {
            st.queue.clear();
        }
        self.offsets.clear();
        self.ensure_offsets(content_w);
        let ntop = self.page_top(p, content_w);
        let nh = self.page_display_size(p, content_w).1;
        Some((ntop + frac * nh) as f64)
    }

    /// Готовит кадр: забирает готовые страницы, обновляет очередь рендера и возвращает
    /// элементы для рисования в физических пикселях. `x, y, w, h` — область чтения (логические px).
    /// `scroll` может быть скорректирован (смена автообрезки).
    pub fn prepare_view(&mut self, scroll: &mut f64, y: i32, w: i32, h: i32, scale: f32) -> Vec<DrawItem> {
        let mut items = Vec::new();
        if w <= 0 || h <= 0 || self.page_count() == 0 {
            return items;
        }
        self.frame_no += 1;
        let content_w = w as f32;
        self.drain_results();
        if let Some(ns) = self.update_crop(*scroll, content_w) {
            *scroll = ns;
        }
        self.ensure_offsets(content_w);
        let n = self.page_count();
        let max_scroll = (self.total_height(content_w) - h as f32).max(0.0) as f64;
        if *scroll > max_scroll {
            *scroll = max_scroll;
        }
        if (*scroll - self.last_scroll).abs() > 0.5 {
            self.dir = if *scroll > self.last_scroll { 1 } else { -1 };
            self.last_scroll = *scroll;
        }
        let view_top = *scroll as f32;
        let view_bottom = view_top + h as f32;
        let mid = view_top + h as f32 * 0.5;

        // Видимые страницы.
        let first = self.current_page_at(*scroll, content_w);
        let mut visible: Vec<usize> = Vec::new();
        for i in first..n {
            let top = self.page_top(i, content_w);
            if top > view_bottom {
                break;
            }
            let ph = self.page_display_size(i, content_w).1;
            if top + ph >= view_top {
                visible.push(i);
            }
        }
        // Страницы предыдущего ряда, ещё видимые у верхней кромки.
        for back in 1..=if self.spread { 2 } else { 1 } {
            if first >= back {
                let i = first - back;
                let top = self.page_top(i, content_w);
                if top + self.page_display_size(i, content_w).1 >= view_top {
                    visible.insert(0, i);
                }
            }
        }

        // Очередь заданий: что нужно прямо сейчас — в порядке важности.
        let mut wanted: Vec<JobKey> = Vec::new();
        let mut by_center = visible.clone();
        by_center.sort_by(|a, b| {
            let da = (self.page_top(*a, content_w) + self.page_display_size(*a, content_w).1 * 0.5 - mid).abs();
            let db = (self.page_top(*b, content_w) + self.page_display_size(*b, content_w).1 * 0.5 - mid).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        for &i in &by_center {
            if !self.previews.contains_key(&i) {
                wanted.push(self.preview_key(i));
            }
        }
        for &i in &by_center {
            let k = self.full_key(i, content_w, scale);
            if !self.has_full(&k) && !self.failed.contains(&k) {
                wanted.push(k);
            }
        }
        // Упреждающий рендер: по направлению прокрутки.
        let (lo, hi) = (visible.first().copied().unwrap_or(0), visible.last().copied().unwrap_or(0));
        let ahead: Vec<usize> = if self.dir >= 0 {
            (hi + 1..(hi + 4).min(n)).collect()
        } else {
            (lo.saturating_sub(3)..lo).rev().collect()
        };
        for &i in &ahead {
            if !self.previews.contains_key(&i) {
                wanted.push(self.preview_key(i));
            }
        }
        if let Some(&i) = ahead.first() {
            let k = self.full_key(i, content_w, scale);
            if !self.has_full(&k) && !self.failed.contains(&k) {
                wanted.push(k);
            }
        }
        // Превью выборочных страниц нужны для расчёта обрезки полей, если она ещё не посчитана.
        if self.auto_crop && !self.crop_locked && !self.crop_clipping {
            for i in Self::sample_pages(n) {
                if !self.previews.contains_key(&i) && !self.margins.contains_key(&i) {
                    wanted.push(self.preview_key(i));
                }
            }
        }
        wanted.dedup();
        wanted.truncate(MAX_QUEUE);
        self.submit(wanted);

        // Рисуем.
        self.view_rects.clear();
        for &i in &visible {
            let top = self.page_top(i, content_w);
            let (vis_w, ph) = self.page_display_size(i, content_w);
            let slot_w = self.slot_w(content_w);
            let slot_x = self.slot_x(i, content_w);
            let shown_w = vis_w.min(slot_w);
            let x_off = slot_x + (slot_w - shown_w) * 0.5;
            let dst_y = ((top - view_top) * scale).round() as i32;
            let rect_log = (
                x_off.round() as i32,
                y + (top - view_top).round() as i32,
                shown_w.round() as i32,
                ph.round() as i32,
            );
            let key = self.full_key(i, content_w, scale);
            let nat_full = (vis_w / (1.0 - 2.0 * self.crop) * scale).round() as i32;
            let nat_h = (ph * scale).round().max(1.0) as i32;
            let nat_w = (shown_w * scale).round().max(1.0) as i32;
            let nat_x = (x_off * scale).round() as i32;
            let out_w = (key.full_px - 2 * key.x0).max(16);
            // Доля видимой части обрезанной страницы (при zoom > 1 видим только центр).
            let vis_frac = (slot_w / vis_w).min(1.0);
            let src_w_f = out_w as f32 * vis_frac;
            let src_x_f = (out_w as f32 - src_w_f) * 0.5;
            {
                // Какая доля ширины страницы видна в прямоугольнике (учёт обрезки полей и масштаба).
                let c = self.crop;
                let fl = c + (1.0 - 2.0 * c) * (src_x_f / out_w as f32);
                let fr = c + (1.0 - 2.0 * c) * ((src_x_f + src_w_f) / out_w as f32);
                self.view_rects.push((i, rect_log, fl, fr));
            }
            if let Some(idx) = self.full.iter().position(|e| e.key == key) {
                self.full[idx].used = self.frame_no;
                let b = self.full[idx].bmp.as_ref();
                let sw = (src_w_f.round() as i32).clamp(1, b.w);
                let sx = (src_x_f.round() as i32).clamp(0, b.w - sw);
                // Размер совпал с экранным — 1:1 (быстрый BitBlt); иначе растягиваем.
                let dst_px = if key.full_px == nat_full {
                    (nat_x + ((nat_w - sw) / 2).max(0), dst_y, sw, b.h)
                } else {
                    (nat_x, dst_y, nat_w, nat_h)
                };
                items.push(DrawItem { page: i, kind: ItemKind::Image { bmp: b, src: (sx, 0, sw, b.h) }, dst_px, rect_log });
            } else if let Some((pb, used)) = self.previews.get_mut(&i) {
                *used = self.frame_no;
                let b = pb.as_ref();
                // Доли страницы целиком: учитываем обрезку и видимую часть.
                let c = self.crop;
                let fl = c + (1.0 - 2.0 * c) * (src_x_f / out_w as f32);
                let fr = c + (1.0 - 2.0 * c) * ((src_x_f + src_w_f) / out_w as f32);
                let sx = (fl * b.w as f32).round() as i32;
                let sw = (((fr - fl) * b.w as f32).round() as i32).max(1);
                items.push(DrawItem {
                    page: i,
                    kind: ItemKind::Image { bmp: b, src: (sx, 0, sw, b.h) },
                    dst_px: (nat_x, dst_y, nat_w, nat_h),
                    rect_log,
                });
            } else {
                let kind = if self.failed.contains(&key) { ItemKind::Failed } else { ItemKind::Loading };
                items.push(DrawItem { page: i, kind, dst_px: (nat_x, dst_y, nat_w, nat_h), rect_log });
            }
        }
        self.evict();
        items
    }

    fn preview_key(&self, page: usize) -> JobKey {
        JobKey { page, full_px: PREVIEW_W, x0: 0, preview: true }
    }

    fn full_key(&self, page: usize, content_w: f32, scale: f32) -> JobKey {
        let (vis_w, _) = self.page_display_size(page, content_w);
        let nat_full = (vis_w / (1.0 - 2.0 * self.crop) * scale).round() as i32;
        let full_px = nat_full.clamp(32, MAX_FULL_PX);
        let x0 = (self.crop * full_px as f32).round() as i32;
        JobKey { page, full_px, x0, preview: false }
    }

    fn has_full(&self, k: &JobKey) -> bool {
        self.full.iter().any(|e| e.key == *k)
    }

    fn submit(&mut self, wanted: Vec<JobKey>) {
        if wanted == self.submitted {
            return;
        }
        if let Ok(mut st) = self.shared.state.lock() {
            let cur = st.current;
            st.queue = wanted.iter().copied().filter(|k| Some(*k) != cur).collect();
            self.submitted = wanted;
            if !st.queue.is_empty() {
                self.shared.cv.notify_one();
            }
        }
    }

    fn drain_results(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            if m.gen != self.generation {
                continue;
            }
            match m.result {
                Ok(Rendered { bmp, margins, edge_hit }) => {
                    if edge_hit && self.crop > 0.0 {
                        // Обрезка режет содержимое (иллюстрация во весь лист): отключаем её для документа.
                        self.crop_clipping = true;
                    }
                    if m.key.preview {
                        if let Some(mg) = margins {
                            self.margins.insert(m.key.page, mg);
                        } else {
                            // Пустая страница не влияет на обрезку, но отмечаем как «измеренную».
                            self.margins.entry(m.key.page).or_insert((0.5, 0.5));
                        }
                        self.previews.insert(m.key.page, (bmp, self.frame_no));
                    } else {
                        self.full.retain(|e| e.key != m.key);
                        self.full.push(FullEntry { key: m.key, bmp, used: self.frame_no });
                    }
                }
                Err(_) => {
                    self.failed.insert(m.key);
                }
            }
        }
    }

    fn evict(&mut self) {
        let mut total: usize = self.full.iter().map(|e| e.bmp.bytes()).sum();
        while total > FULL_BUDGET_BYTES && self.full.len() > 1 {
            let (idx, _) = self
                .full
                .iter()
                .enumerate()
                .filter(|(_, e)| e.used + 1 < self.frame_no)
                .min_by_key(|(_, e)| e.used)
                .map(|(i, e)| (i, e.used))
                .unwrap_or((usize::MAX, 0));
            if idx == usize::MAX {
                break;
            }
            total -= self.full[idx].bmp.bytes();
            self.full.swap_remove(idx);
        }
        while self.previews.len() > MAX_PREVIEWS {
            let oldest = self.previews.iter().min_by_key(|(_, (_, u))| *u).map(|(k, _)| *k);
            match oldest {
                Some(k) if self.previews.get(&k).map_or(false, |(_, u)| *u + 1 < self.frame_no) => {
                    self.previews.remove(&k);
                }
                _ => break,
            }
        }
    }

    /// Есть ли задания в работе (для индикации).
    pub fn has_pending(&self) -> bool {
        self.shared.state.lock().map_or(false, |s| s.current.is_some() || !s.queue.is_empty())
    }
}

impl Drop for FixedPageReader {
    fn drop(&mut self) {
        if let Ok(mut st) = self.shared.state.lock() {
            st.quit = true;
            st.queue.clear();
        }
        self.shared.cv.notify_all();
    }
}

#[derive(Clone, Copy)]
pub enum ItemKind {
    /// Готовый растр (чёткий или превью) и его источник в пикселях.
    Image { bmp: BitmapRef, src: (i32, i32, i32, i32) },
    Loading,
    Failed,
}

/// Готовый к рисованию элемент страницы.
#[derive(Clone, Copy)]
pub struct DrawItem {
    pub page: usize,
    pub kind: ItemKind,
    /// Прямоугольник назначения в физических px относительно верха области чтения.
    pub dst_px: (i32, i32, i32, i32),
    /// Тот же прямоугольник в логических px (для заглушек и текста).
    pub rect_log: (i32, i32, i32, i32),
}

/// Левое/правое поля содержимого (доли ширины), по пикселям темнее белой бумаги.
/// `None` — страница пустая или содержимое занимает почти всю ширину не пригодно для обрезки.
pub fn content_margins(px: &[u8], w: i32, h: i32) -> Option<(f32, f32)> {
    if w <= 8 || h <= 8 {
        return None;
    }
    let stride = (w * 4) as usize;
    let mut min_x = w;
    let mut max_x = -1;
    for y in (0..h).step_by(2) {
        let row = y as usize * stride;
        for x in 0..w {
            let o = row + x as usize * 4;
            if px[o] < 232 || px[o + 1] < 232 || px[o + 2] < 232 {
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
            }
        }
    }
    if max_x < min_x {
        return None;
    }
    Some((min_x as f32 / w as f32, (w - 1 - max_x) as f32 / w as f32))
}

/// Есть ли непустые пиксели в крайних столбцах растра (содержимое продолжается за обрезкой).
pub fn touches_side_edges(px: &[u8], w: i32, h: i32) -> bool {
    if w < 8 || h < 8 {
        return false;
    }
    let stride = (w * 4) as usize;
    let mut hits = 0;
    for y in (0..h).step_by(2) {
        let row = y as usize * stride;
        for x in [0, 1, w - 2, w - 1] {
            let o = row + x as usize * 4;
            if px[o] < 215 || px[o + 1] < 215 || px[o + 2] < 215 {
                hits += 1;
            }
        }
    }
    // Одиночные «грязные» пиксели скана не считаем — нужна заметная линия содержимого.
    hits >= 6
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margins_find_content_columns() {
        let (w, h) = (100, 100);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for y in 10..90 {
            for x in 20..70 {
                let o = ((y * w + x) * 4) as usize;
                px[o] = 0;
                px[o + 1] = 0;
                px[o + 2] = 0;
            }
        }
        let (l, r) = content_margins(&px, w, h).unwrap();
        assert!((l - 0.20).abs() < 0.011, "left {}", l);
        assert!((r - 0.30).abs() < 0.011, "right {}", r);
    }

    #[test]
    fn bmp_has_header_and_size() {
        let page = RenderedPage { w: 3, h: 2, px: vec![255; 24] };
        let b = encode_bmp24(&page);
        assert_eq!(&b[0..2], b"BM");
        assert_eq!(b.len(), 54 + 12 * 2);
    }

    #[test]
    fn blank_page_has_no_margins() {
        let px = vec![255u8; 100 * 100 * 4];
        assert!(content_margins(&px, 100, 100).is_none());
    }

    #[test]
    fn crop_columns_keeps_rows() {
        let src = RenderedPage { w: 4, h: 2, px: (0..32).collect() };
        let out = crop_columns(src, 1, 2);
        assert_eq!((out.w, out.h), (2, 2));
        assert_eq!(&out.px[0..8], &[4, 5, 6, 7, 8, 9, 10, 11]);
    }
}
