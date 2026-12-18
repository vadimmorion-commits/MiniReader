// Состояние приложения и обработка ввода: библиотека, читалка, панели,
// настройки, закладки, листание с перекрытием, адаптация сенсор/мышь и горячие клавиши.

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use crate::autofmt;
use crate::fixed::FixedPageReader;
use crate::formats::parse_book;
use crate::layout::{
    layout_book, Anchor, DocLayout, LayoutParams, Metrics, FAMILY_CUSTOM_BASE, FAMILY_GEORGIA, FAMILY_LITERATA,
    FAMILY_LORA, FAMILY_MERRIWEATHER, FAMILY_PLEX, FAMILY_SANS, FAMILY_SEGOE, FAMILY_SERIF,
};
use crate::model::{Book, Style};
use crate::paging::{self, ZoneAction};
use crate::platform::{self, Event, Image};
use crate::settings::*;
use crate::store::*;

pub const TOUCH_TOP_BAR_H: i32 = 60;
pub const TOUCH_BOTTOM_BAR_H: i32 = 84;
pub const MOUSE_TOP_BAR_H: i32 = 48;
pub const MOUSE_BOTTOM_BAR_H: i32 = 54;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Library,
    Reader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    None,
    Toc,
    Bookmarks,
    Settings,
    /// «О программе»: версия, что нового, краткая инструкция.
    About,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    /// Файл книги недоступен (отключён носитель, файл удалён): (id книги, причина).
    BookMissing(String, String),
    DeleteBook(String),
    CloseBook,
    InstallUpdate,
    ExitApp,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    AddBook,
    OpenBook(usize),
    AskDelete(usize),
    ConfirmYes,
    ConfirmNo,
    BackToLibrary,
    PrevPage,
    NextPage,
    TogglePanels,
    OpenPanel(Panel),
    ClosePanel,
    GotoChapter(usize),
    AddBookmark,
    JumpBookmark(usize),
    DeleteBookmark(usize),
    SetFont(String),
    FontDelta(i32),
    LineHeightDelta(i32),
    LetterSpacingDelta(i32),
    MeasureDelta(i32),
    SetTheme(usize),
    SetThemeShade(u8),
    SetLibraryView(usize),
    SetLibrarySort(usize),
    FocusLibSearch,
    ClearLibSearch,
    ToggleBookSearch,
    SearchPrev,
    SearchNext,
    CloseBookSearch,
    ToggleFullscreen,
    ShowFootnote(usize),
    CloseFootnote,
    ToggleShowNavButtons,
    ToggleSingleBar,
    ToggleFullWidth,
    SetRightZone(usize),
    ToggleTouchScroll,
    ToggleConfirmExit,
    ToggleAutoTheme,
    SetOverlap(usize),
    ToggleJustify,
    ToggleHyphens,
    SetZones(usize),
    TogglePanelsDefault,
    MarginDelta(i32),
    PadDelta(i32),
    ToggleAutoformat,
    AskCloseBook,
    SetInput(usize),
    ToggleUpdates,
    CheckUpdates,
    AskInstallUpdate,
    DismissUpdateBanner,
    /// PDF/DjVu: увеличить/уменьшить масштаб страниц.
    PdfZoomIn,
    PdfZoomOut,
    /// PDF/DjVu: переключить цветовой режим (оригинал → приглушённый → ночной).
    SetPdfColorMode(u8),
    /// PDF/DjVu: переключить автообрезку полей.
    TogglePdfAutoCrop,
    TogglePdfFitPage,
    ToggleBarBottom,
    ToggleSelectText,
    ToggleInstantTurn,
    CopySelection,
    ClearSelection,
    CopyShareLink,
    TogglePdfSpread,
    OpenAbout,
}

#[derive(Clone)]
pub struct Hit {
    pub rect: (i32, i32, i32, i32),
    pub action: Action,
    pub radius: i32,
}

pub struct Reader {
    pub book_id: String,
    pub book: Book,
    pub layout: DocLayout,
    pub scroll: f64,
    /// Постраничный документ (PDF/DjVu); None — переформатируемый текст.
    pub fixed: Option<FixedPageReader>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScrollCtx {
    None,
    Library,
    Sheet,
    Reader,
    Scrub,
    /// Жест выделяет текст (включено в настройках).
    Select,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnimKind {
    Reader,
    Library,
    Sheet,
}

#[derive(Clone, Copy, Debug)]
struct ScrollAnim {
    kind: AnimKind,
    from: f64,
    to: f64,
    start: Instant,
    dur_ms: u32,
    /// true — колесо: экспоненциальное сглаживание к цели (без рывков при новых щелчках).
    glide: bool,
    /// true — инерция после жеста: скорость `vel` (px/с) затухает по экспоненте.
    fling: bool,
    vel: f64,
}

pub struct App {
    pub scale: f32,
    pub phys_w: i32,
    pub phys_h: i32,
    pub win_w: i32,
    pub win_h: i32,
    pub screen: Screen,
    pub store: Store,
    pub hits: Vec<Hit>,

    pub lib_scroll: f64,
    pub lib_max_scroll: f64,
    pub lib_query: String,
    pub lib_search_focused: bool,
    pub confirm: Option<Confirm>,
    pub search_open: bool,
    pub search_query: String,
    pub search_hits: Vec<usize>,
    /// Поиск по страницам PDF/DjVu идёт в фоне: поколение запроса и результат.
    pub search_gen: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub search_result: std::sync::Arc<std::sync::Mutex<Option<(u64, Vec<usize>)>>>,
    pub search_busy: bool,
    pub search_idx: usize,
    pub active_footnote: Option<(String, String)>,
    pub scrub_rect: Option<(i32, i32, i32, i32)>,
    pub fullscreen: bool,

    pub reader: Option<Reader>,
    pub panel: Panel,
    /// Какая шторка уже показана и когда появилась (анимация подъёма).
    pub sheet_seen: Panel,
    pub sheet_t0: Instant,
    pub confirm_seen: bool,
    pub confirm_t0: Instant,
    pub sheet_scroll: f64,
    pub sheet_max_scroll: f64,

    pub toast: Option<String>,
    pub toast_timer: bool,

    /// Кэш обложек (даунскейленных до 256×360): id книги → картинка.
    pub covers: HashMap<String, Option<Image>>,

    pub need_relayout: bool,
    pub need_save: bool,

    /// Курсор мыши в логических координатах (для подсветки наведения).
    pub pointer: Option<(f32, f32)>,
    /// Текущая точка нажатия (для визуального состояния Pressed).
    pub pressed: Option<(f32, f32)>,
    /// Автопереключение в режим мыши при реальном движении мыши на сенсорном устройстве.
    pub auto_mouse_active: bool,
    /// Когда в последний раз было касание пальцем: «мышиные» события сразу после него — эхо касания.
    last_touch_at: Option<Instant>,
    /// Готовый кадр под открытой шторкой (читалка + затемнение): листание настроек не перерисовывает его.
    pub bg_cache: Option<(u64, Vec<Hit>)>,
    pub bg_gen: u64,
    pub bg_restored: bool,
    /// Фоновый импорт книг: готовые к добавлению файлы и число ещё не обработанных.
    import_done: std::sync::Arc<std::sync::Mutex<Vec<crate::store::Staged>>>,
    pub importing: usize,
    import_added: usize,
    import_err: Option<String>,

    /// Найденное обновление (если есть).
    pub update: Option<crate::update::UpdateInfo>,
    pub update_banner_dismissed: bool,
    pub update_manual: bool,
    pub update_checking: bool,
    pub update_installing: bool,

    down: Option<(f32, f32)>,
    drag_ctx: ScrollCtx,
    /// Текущее выделение текста и вспомогательное состояние жеста.
    pub sel: Option<crate::selection::Selection>,
    pub sel_dragging: bool,
    sel_anchor: Option<crate::selection::SelPos>,
    down_touch: bool,
    longpress: Option<(Instant, f32, f32)>,
    /// Прямоугольник плашки «Копировать» (чтобы нажатие по ней не сбрасывало выделение).
    pub sel_pill: Option<(i32, i32, i32, i32)>,
    pub sel_cache: HashMap<(usize, usize, usize), Vec<[f32; 4]>>,
    drag_start_scroll: f64,
    pub(crate) dragging: bool,

    /// Плавная прокрутка: текущая анимация (перелистывание, колесо, прыжки).
    anim: Option<ScrollAnim>,
    /// Последние точки жеста (время, y) — для инерции после отпускания пальца.
    drag_samples: Vec<(Instant, f32)>,
    /// Суффиксные суммы символов по строкам для оценки «~N мин» (id раскладки, суммы).
    rem_cache: (u64, Vec<u32>),
    /// Полотно прокрутки текста книги (кэш отрисованных строк).
    pub canvas: crate::canvas::ScrollCanvas,
}

pub struct GdiMetrics;

impl Metrics for GdiMetrics {
    fn width(&self, text: &str, style: Style, px: i32, family: u8) -> i32 {
        let key = platform::font_key_for(family, px, style.bold, style.italic);
        platform::measure_text(key, text)
    }
    fn line_metrics(&self, style: Style, px: i32, family: u8) -> (i32, i32) {
        let key = platform::font_key_for(family, px, style.bold, style.italic);
        platform::font_metrics(key)
    }
}

pub fn content_rect_with_bars(win_h: i32, pad_v: f64, top_bar: i32, bottom_bar: i32) -> (i32, i32, i32) {
    let top = top_bar + pad_v.round() as i32;
    let bottom = win_h - bottom_bar - pad_v.round() as i32;
    (top, bottom, (bottom - top).max(40))
}

pub fn column_width(win_w: i32, s: &Settings) -> i32 {
    let max_w = (win_w - 2 * s.margin_x.round() as i32).max(120);
    if s.full_width {
        max_w
    } else {
        ((s.measure * s.font_size).round() as i32).min(max_w).max(120)
    }
}

pub fn family_of(s: &Settings) -> u8 {
    match s.font.as_str() {
        "serif" => FAMILY_SERIF,
        "sans" => FAMILY_SANS,
        "literata" => FAMILY_LITERATA,
        "georgia" => FAMILY_GEORGIA,
        "segoe" => FAMILY_SEGOE,
        "lora" => FAMILY_LORA,
        "merriweather" => FAMILY_MERRIWEATHER,
        "plex" => FAMILY_PLEX,
        other => {
            if let Some(name) = other.strip_prefix("custom:") {
                if let Some(idx) = platform::custom_fonts().iter().position(|f| f.eq_ignore_ascii_case(name)) {
                    return FAMILY_CUSTOM_BASE.saturating_add(idx as u8);
                }
            }
            FAMILY_SERIF
        }
    }
}

impl App {
    pub fn new(store: Store) -> App {
        App {
            scale: 1.0,
            phys_w: 1000,
            phys_h: 700,
            win_w: 1000,
            win_h: 700,
            screen: Screen::Library,
            store,
            hits: Vec::new(),
            lib_scroll: 0.0,
            lib_max_scroll: 0.0,
            lib_query: String::new(),
            lib_search_focused: false,
            confirm: None,
            search_open: false,
            search_query: String::new(),
            search_hits: Vec::new(),
            search_gen: Default::default(),
            search_result: Default::default(),
            search_busy: false,
            search_idx: 0,
            active_footnote: None,
            scrub_rect: None,
            fullscreen: false,
            reader: None,
            panel: Panel::None,
            sheet_seen: Panel::None,
            sheet_t0: Instant::now(),
            confirm_seen: false,
            confirm_t0: Instant::now(),
            sheet_scroll: 0.0,
            sheet_max_scroll: 0.0,
            toast: None,
            toast_timer: false,
            covers: HashMap::new(),
            need_relayout: false,
            need_save: false,
            pointer: None,
            pressed: None,
            auto_mouse_active: false,
            last_touch_at: None,
            bg_cache: None,
            bg_gen: 0,
            bg_restored: false,
            import_done: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            importing: 0,
            import_added: 0,
            import_err: None,
            update: None,
            update_banner_dismissed: false,
            update_manual: false,
            update_checking: false,
            update_installing: false,
            down: None,
            drag_ctx: ScrollCtx::None,
            sel: None,
            sel_dragging: false,
            sel_anchor: None,
            down_touch: false,
            longpress: None,
            sel_pill: None,
            sel_cache: HashMap::new(),
            drag_start_scroll: 0.0,
            dragging: false,
            anim: None,
            drag_samples: Vec::new(),
            rem_cache: (u64::MAX, Vec::new()),
            canvas: crate::canvas::ScrollCanvas::new(),
        }
    }

    /// Режим ввода: мышь/клавиатура vs сенсор (с опциональным автопереключением по движению мыши).
    /// Недавнее касание: вызванные им «мышиные» сообщения не должны переключать режим интерфейса.
    fn touch_echo(&self) -> bool {
        self.last_touch_at.map_or(false, |t| t.elapsed().as_millis() < 2500)
    }

    pub fn mouse_mode(&self) -> bool {
        match self.store.settings.input.as_str() {
            "touch" => false,
            "mouse" => true,
            _ => !platform::has_touch() || self.auto_mouse_active,
        }
    }

    /// Активная тема с учётом настройки «Тема по системе Windows».
    pub fn effective_theme(&self) -> &str {
        if self.store.settings.auto_theme && platform::system_prefers_dark() {
            if self.store.settings.theme == "oled" {
                "oled"
            } else {
                "night"
            }
        } else {
            &self.store.settings.theme
        }
    }

    pub fn top_bar_h(&self) -> i32 {
        if self.mouse_mode() { MOUSE_TOP_BAR_H } else { TOUCH_TOP_BAR_H }
    }

    pub fn bottom_bar_h(&self) -> i32 {
        if self.bar_at_bottom() {
            self.top_bar_h()
        } else if self.store.settings.single_bar {
            0
        } else if !self.store.settings.show_nav_buttons {
            26
        } else if self.mouse_mode() {
            MOUSE_BOTTOM_BAR_H
        } else {
            TOUCH_BOTTOM_BAR_H
        }
    }

    /// Единая панель стоит внизу экрана.
    pub fn bar_at_bottom(&self) -> bool {
        self.store.settings.single_bar && self.store.settings.single_bar_bottom
    }

    pub fn reader_content_rect(&self) -> (i32, i32, i32) {
        // Единая панель внизу: сверху ничего не рисуется, место не резервируем.
        let show_top = if self.store.settings.single_bar {
            !self.bar_at_bottom()
        } else {
            self.store.settings.panels || self.store.settings.zones == "buttons" || self.mouse_mode()
        };
        let top_h = if show_top { self.top_bar_h() } else { 12 };
        content_rect_with_bars(self.win_h, self.store.settings.pad_v, top_h, self.bottom_bar_h())
    }

    fn spawn_update_check(&mut self, manual: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        self.update_manual = manual;
        std::thread::spawn(move || {
            if !manual {
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
            let info = crate::update::check();
            crate::update::set_found(info);
            platform::post_update_found(true);
        });
    }

    fn spawn_update_install(&mut self, info: crate::update::UpdateInfo) {
        if self.update_installing {
            return;
        }
        self.update_installing = true;
        self.store.save();
        self.set_toast(&format!("Скачиваю версию {}…", info.version));
        std::thread::spawn(move || {
            let ok = crate::update::install(&info);
            platform::post_update_installed(ok);
        });
    }

    pub fn startup(&mut self) {
        crate::update::cleanup_old();
        if let Some(notice) = self.store.recovery_notice.take() {
            self.set_toast(&notice);
        }
        if self.store.settings.updates {
            self.spawn_update_check(false);
        }
        // После установки новой версии (и при первом запуске) один раз показываем «Что нового».
        let show_about = self.store.settings.last_seen_version != crate::update::current_version();
        if show_about {
            self.store.settings.last_seen_version = crate::update::current_version().to_string();
            self.store.save();
        }
        if let Some(id) = self.store.last_book.clone() {
            if self.store.is_active(&id) {
                if let Some(idx) = self.store.books.iter().position(|b| b.id == id) {
                    self.open_book(idx);
                }
            } else {
                self.store.set_last_book(None);
                self.store.save();
            }
        }
        if show_about {
            self.panel = Panel::About;
            self.sheet_scroll = 0.0;
        }
    }

    pub fn shutdown(&self) {
        self.store.save();
    }

    pub fn set_toast(&mut self, msg: &str) {
        self.toast = Some(msg.to_string());
        if self.toast_timer {
            platform::kill_timer();
        }
        platform::set_timer(2800);
        self.toast_timer = true;
    }

    fn layout_params(&self) -> LayoutParams {
        let s = &self.store.settings;
        LayoutParams {
            width: column_width(self.win_w, s),
            font_size: s.font_size,
            line_height: s.line_height,
            family: family_of(s),
            justify: s.justify,
            hyphens: s.hyphens,
        }
    }

    pub fn max_scroll_reader(&self) -> f64 {
        match &self.reader {
            Some(r) => {
                let (_, _, ch) = self.reader_content_rect();
                if let Some(f) = &r.fixed {
                    return f.max_scroll(self.win_w as f32, ch as f32);
                }
                paging::max_scroll(r.layout.height as f64, ch as f64)
            }
            None => 0.0,
        }
    }

    fn clamp_scroll(&mut self) {
        let max = self.max_scroll_reader();
        if let Some(r) = &mut self.reader {
            if r.scroll.is_nan() || r.scroll < 0.0 {
                r.scroll = 0.0;
            }
            if r.scroll > max {
                r.scroll = max;
            }
            if let Some(f) = r.fixed.as_mut() {
                f.page = f.current_page_at(r.scroll, self.win_w as f32);
            }
        }
    }

    /// Эффективный масштаб PDF/DjVu: «По ширине» — настройка pdf_zoom; «Страница целиком» —
    /// так, чтобы первая страница помещалась по высоте области чтения.
    pub fn apply_pdf_zoom(&mut self) {
        let (_, _, ch) = self.reader_content_rect();
        let (fit, zoom) = (self.store.settings.pdf_fit_page, self.store.settings.pdf_zoom as f32);
        let spread = self.store.settings.pdf_spread;
        let w = self.win_w as f32;
        if let Some(r) = self.reader.as_mut() {
            if let Some(f) = r.fixed.as_mut() {
                let page = f.current_page_at(r.scroll, w);
                let spread_changed = f.spread != spread;
                f.set_spread(spread);
                let new_zoom = if fit {
                    // Высота страницы при масштабе 1 (с учётом обрезки полей и разворота).
                    let h1 = f.page_display_size(page, w).1 / f.zoom.max(0.01);
                    if h1 > 1.0 {
                        (ch as f32 / h1).clamp(0.2, 1.0)
                    } else {
                        1.0
                    }
                } else {
                    zoom
                };
                if spread_changed {
                    f.zoom = new_zoom;
                    f.zoom_changed();
                    r.scroll = f.scroll_to_page(page, w);
                } else if (new_zoom - f.zoom).abs() > 1e-4 {
                    f.zoom = new_zoom;
                    f.zoom_changed();
                    r.scroll = f.scroll_to_page(page, w);
                }
            }
        }
        self.clamp_scroll();
    }

    pub fn relayout(&mut self) {
        platform::set_measure_letter_spacing(self.store.settings.letter_spacing.round() as i32);
        let params = self.layout_params();
        if let Some(r) = &mut self.reader {
            if r.fixed.is_none() && r.layout.params == params {
                // Раскладка не изменилась — выделение остаётся.
            } else {
                self.sel = None;
            }
            if r.fixed.is_some() {
                // Постраничные документы не переформатируются: при смене размера окна
                // пересчитываем только масштаб «Страница целиком».
                self.clamp_scroll();
                if self.store.settings.pdf_fit_page {
                    self.apply_pdf_zoom();
                }
                if self.reader.is_some() {
                    self.persist_progress();
                }
                return;
            }
            let anchor = r.layout.anchor_at(r.scroll);
            let doc = layout_book(&r.book, &params, &GdiMetrics);
            r.scroll = doc.scroll_for_anchor(&anchor);
            r.layout = doc;
        }
        self.clamp_scroll();
        if self.reader.is_some() {
            self.persist_progress();
        }
    }

    pub fn persist_progress(&mut self) {
        let overlap = self.store.settings.overlap;
        let (_, _, ch) = self.reader_content_rect();
        let Some((book_id, anchor, percent, page, pages)) = self.reader.as_ref().map(|r| {
            if let Some(f) = &r.fixed {
                let n = f.page_count().max(1);
                let cur = f.current_page_at(r.scroll, self.win_w as f32);
                let percent = ((cur + 1) as f64 * 100.0 / n as f64).round().min(100.0) as i64;
                // offset — положение внутри страницы в тысячных долях её высоты.
                let w = self.win_w as f32;
                let top = f.page_top(cur, w);
                let ph = f.page_display_size(cur, w).1.max(1.0);
                let frac = (((r.scroll as f32 - top) / ph).clamp(0.0, 0.999) * 1000.0) as usize;
                let anchor = Anchor { chapter: cur, block: 0, offset: frac };
                return (r.book_id.clone(), anchor, percent, cur as i64 + 1, n as i64);
            }
            let info = paging::page_info(r.scroll, r.layout.height as f64, ch as f64, overlap);
            (r.book_id.clone(), r.layout.anchor_at(r.scroll), info.percent as i64, info.page as i64, info.pages as i64)
        }) else {
            return;
        };
        self.store.set_progress(&book_id, anchor, percent, page, pages);
        self.need_save = true;
    }

    fn current_chapter(&self) -> usize {
        match &self.reader {
            Some(r) => {
                if let Some(f) = &r.fixed {
                    return f.page;
                }
                r.layout.anchor_at(r.scroll).chapter
            }
            None => 0,
        }
    }

    pub fn flush_actions(&mut self, _hwnd: *mut std::ffi::c_void) {
        if self.need_relayout {
            self.need_relayout = false;
            self.relayout();
        }
        if self.need_save {
            self.need_save = false;
            self.store.save();
        }
    }

    fn update_hover_cursor(&self) {
        if !self.mouse_mode() {
            platform::set_hover_hand(false);
            return;
        }
        let over_hit = self.pointer.map_or(false, |(px, py)| {
            let (ix, iy) = (px.round() as i32, py.round() as i32);
            self.hits.iter().rev().any(|h| {
                let (x, y, w, hh) = h.rect;
                ix >= x && ix < x + w && iy >= y && iy < y + hh
            })
        });
        platform::set_hover_hand(over_hit);
    }

    pub fn on_event(&mut self, ev: Event) {
        match ev {
            Event::Resize(pw, ph) => {
                self.phys_w = pw;
                self.phys_h = ph;
                let w = (pw as f32 / self.scale).round() as i32;
                let h = (ph as f32 / self.scale).round() as i32;
                if w > 0 && h > 0 && (w != self.win_w || h != self.win_h) {
                    self.win_w = w;
                    self.win_h = h;
                    self.relayout();
                }
            }
            Event::DpiChanged(dpi, rect) => {
                let new_scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
                let _ = rect;
                if (new_scale - self.scale).abs() > 0.001 {
                    self.scale = new_scale;
                    platform::set_measure_scale(new_scale);
                    self.need_relayout = true;
                }
                let w = (self.phys_w as f32 / self.scale).round() as i32;
                let h = (self.phys_h as f32 / self.scale).round() as i32;
                if w > 0 && h > 0 && (w != self.win_w || h != self.win_h) {
                    self.win_w = w;
                    self.win_h = h;
                    self.need_relayout = true;
                }
            }
            Event::PointerDown(x, y, from_touch) => {
                if self.store.settings.input == "auto" {
                    let prev_mouse = self.mouse_mode();
                    if from_touch {
                        self.last_touch_at = Some(Instant::now());
                        self.auto_mouse_active = false;
                    } else if !self.touch_echo() {
                        // Настоящая мышь (в том числе на устройстве с сенсорным экраном).
                        self.auto_mouse_active = true;
                    }
                    if prev_mouse != self.mouse_mode() && self.reader.is_some() {
                        self.need_relayout = true;
                    }
                }
                let lx = x / self.scale;
                let ly = y / self.scale;
                self.pointer = if from_touch { None } else { Some((lx, ly)) };
                self.pressed = Some((lx, ly));
                self.down_touch = from_touch;
                self.pointer_down(lx, ly);
            }
            Event::PointerMove(x, y) => {
                if self.down_touch {
                    self.last_touch_at = Some(Instant::now());
                }
                let lx = x / self.scale;
                let ly = y / self.scale;
                self.pointer = Some((lx, ly));
                self.pointer_move(lx, ly);
            }
            Event::Hover(x, y, from_touch) => {
                if self.store.settings.input == "auto" && !from_touch && !self.auto_mouse_active && !self.touch_echo() && self.down.is_none() {
                    let prev_mouse = self.mouse_mode();
                    self.auto_mouse_active = true;
                    if prev_mouse != self.mouse_mode() && self.reader.is_some() {
                        self.need_relayout = true;
                    }
                }
                if !from_touch {
                    self.pointer = Some((x / self.scale, y / self.scale));
                }
                self.update_hover_cursor();
            }
            Event::PointerUp(x, y) => {
                if self.down_touch {
                    self.last_touch_at = Some(Instant::now());
                }
                self.pressed = None;
                self.pointer_up(x / self.scale, y / self.scale);
                self.update_hover_cursor();
            }
            Event::PointerLeave => {
                self.pointer = None;
                self.pressed = None;
                platform::set_hover_hand(false);
            }
            Event::Wheel(delta) => self.on_wheel(delta as f64 / 120.0),
            Event::Key(vk) => self.on_key(vk),
            Event::Char(ch) => self.on_char(ch),
            Event::DropFiles(paths) => {
                if self.confirm.is_none() && self.screen == Screen::Library {
                    self.import_paths(paths);
                }
            }
            Event::Timer(1) => {
                self.toast = None;
                self.toast_timer = false;
            }
            Event::Timer(_) | Event::Frame => {
                self.tick_anim();
            }
            // Фоновый рендер страницы готов: перерисовка выполняется в dispatch.
            Event::Wake => {
                self.poll_search();
                self.poll_import();
            }
            Event::UpdateFound(_) => {
                self.update_checking = false;
                if let Some(info) = crate::update::take_found() {
                    self.update_banner_dismissed = false;
                    self.set_toast(&format!("Доступно обновление {}", info.version));
                    self.update = Some(info);
                } else if self.update_manual {
                    match crate::update::take_error() {
                        Some(e) => self.set_toast(&format!("Не удалось проверить обновления: {e}")),
                        None => self.set_toast(&format!("Установлена последняя версия ({})", crate::update::current_version())),
                    }
                }
                self.update_manual = false;
            }
            Event::UpdateInstalled(ok) => {
                self.update_installing = false;
                if ok {
                    platform::quit_app();
                } else {
                    self.set_toast("Не удалось скачать обновление — проверьте сеть");
                }
            }
            Event::CloseRequested => {
                if self.store.settings.confirm_exit {
                    if !matches!(self.confirm, Some(Confirm::ExitApp)) {
                        self.confirm = Some(Confirm::ExitApp);
                    }
                } else {
                    self.store.save();
                    platform::close_window();
                }
            }
        }
    }

    /// Выделение разрешено настройками и возможно на этом экране.
    fn selection_ready(&self) -> bool {
        self.store.settings.select_text
            && self.screen == Screen::Reader
            && self.panel == Panel::None
            && self.confirm.is_none()
            && self.reader.is_some()
    }

    /// Позиция в тексте под точкой экрана (логические px).
    pub fn text_pos_at(&self, x: f32, y: f32) -> Option<crate::selection::SelPos> {
        use crate::selection::{reflow_hit, SelPos};
        let r = self.reader.as_ref()?;
        let (ctop, _, _) = self.reader_content_rect();
        if let Some(f) = &r.fixed {
            if !f.doc.supports_selection() {
                return None;
            }
            let (ix, iy) = (x.round() as i32, y.round() as i32);
            for (page, (rx, ry, rw, rh), fl, fr) in &f.view_rects {
                if ix >= *rx && ix < rx + rw && iy >= *ry && iy < ry + rh && *rw > 0 && *rh > 0 {
                    let fx = fl + (x - *rx as f32) / *rw as f32 * (fr - fl);
                    let fy = (y - *ry as f32) / *rh as f32;
                    return f.doc.char_at(*page, fx, fy).map(|ch| SelPos { unit: *page, word: 0, ch });
                }
            }
            return None;
        }
        let col_x = (self.win_w - r.layout.params.width) / 2;
        let doc_y = r.scroll + (y - ctop as f32) as f64;
        let family = r.layout.params.family;
        let measure = move |w: &crate::layout::Word, s: &str| {
            platform::measure_text(platform::font_key_for(family, w.px, w.style.bold, w.style.italic), s)
        };
        reflow_hit(&r.layout, x.round() as i32 - col_x, doc_y, &measure)
    }

    /// Текст текущего выделения.
    pub fn selection_text(&self) -> Option<String> {
        let sel = self.sel?;
        if sel.is_empty() {
            return None;
        }
        let r = self.reader.as_ref()?;
        let (s, e) = sel.ordered();
        let text = if let Some(f) = &r.fixed {
            let mut parts = Vec::new();
            for page in s.unit..=e.unit.min(f.page_count().saturating_sub(1)) {
                let start = if page == s.unit { s.ch } else { 0 };
                let end = if page == e.unit { Some(e.ch + 1) } else { None };
                if let Some(t) = f.doc.text_range(page, start, end) {
                    if !t.trim().is_empty() {
                        parts.push(t.trim_end().to_string());
                    }
                }
            }
            parts.join("\n")
        } else {
            crate::selection::reflow_text(&r.layout, s, e)
        };
        (!text.trim().is_empty()).then_some(text)
    }

    fn copy_selection(&mut self) {
        match self.selection_text() {
            Some(t) => {
                let n = t.chars().count();
                if platform::set_clipboard_text(&t) {
                    self.set_toast(&format!("Скопировано: {n} симв."));
                    self.sel = None;
                } else {
                    self.set_toast("Не удалось записать в буфер обмена");
                }
            }
            None => self.set_toast("Нечего копировать"),
        }
    }

    /// Выделение жестом: якорь — место нажатия, фокус — текущая позиция; у краёв экрана — автопрокрутка.
    fn update_selection(&mut self, x: f32, y: f32) {
        let (ctop, cbottom, _) = self.reader_content_rect();
        let edge = 28.0;
        let step = if y < ctop as f32 + edge { -14.0 } else if y > cbottom as f32 - edge { 14.0 } else { 0.0 };
        if step != 0.0 {
            if let Some(r) = &mut self.reader {
                r.scroll += step;
            }
            self.clamp_scroll();
        }
        let Some(pos) = self.text_pos_at(x, y) else { return };
        let anchor = *self.sel_anchor.get_or_insert(pos);
        self.sel = Some(crate::selection::Selection { anchor, focus: pos });
        self.sel_dragging = true;
    }

    /// Долгое нажатие пальцем: выделяет слово под пальцем, дальше выделение можно тянуть.
    fn check_longpress(&mut self) {
        let Some((t0, x, y)) = self.longpress else { return };
        if self.dragging || self.down.is_none() {
            self.longpress = None;
            return;
        }
        if t0.elapsed().as_millis() < 450 {
            return;
        }
        self.longpress = None;
        let Some(pos) = self.text_pos_at(x, y) else {
            if self.reader.as_ref().and_then(|r| r.fixed.as_ref()).map_or(false, |f| !f.doc.supports_selection()) {
                self.set_toast("Для этого документа (DjVu) выделение пока недоступно");
            }
            return;
        };
        let (a, b) = self.word_bounds(pos);
        self.sel_anchor = Some(a);
        self.sel = Some(crate::selection::Selection { anchor: a, focus: b });
        self.drag_ctx = ScrollCtx::Select;
        self.anim = None;
    }

    /// Границы слова вокруг позиции (для выделения долгим нажатием).
    fn word_bounds(&self, pos: crate::selection::SelPos) -> (crate::selection::SelPos, crate::selection::SelPos) {
        use crate::selection::SelPos;
        let Some(r) = self.reader.as_ref() else { return (pos, pos) };
        if let Some(f) = &r.fixed {
            // Текст страницы: ищем границы буквенно-цифровой последовательности вокруг символа.
            if let Some(t) = f.doc.text_range(pos.unit, 0, None) {
                let chars: Vec<char> = t.chars().collect();
                let i = pos.ch.min(chars.len().saturating_sub(1));
                if chars.get(i).map_or(false, |c| c.is_alphanumeric()) {
                    let (mut a, mut b) = (i, i);
                    while a > 0 && chars[a - 1].is_alphanumeric() {
                        a -= 1;
                    }
                    while b + 1 < chars.len() && chars[b + 1].is_alphanumeric() {
                        b += 1;
                    }
                    return (SelPos { ch: a, ..pos }, SelPos { ch: b, ..pos });
                }
            }
            return (pos, pos);
        }
        let Some(w) = r.layout.lines.get(pos.unit).and_then(|l| l.words.get(pos.word)) else { return (pos, pos) };
        let n = w.text.chars().count();
        (SelPos { ch: 0, ..pos }, SelPos { ch: n, ..pos })
    }

    fn pointer_down(&mut self, x: f32, y: f32) {
        self.down = Some((x, y));
        self.dragging = false;
        if matches!(self.anim, Some(a) if a.fling) {
            self.anim = None; // касание гасит инерцию
        }
        self.drag_samples.clear();
        self.drag_samples.push((Instant::now(), y));
        self.longpress = None;
        // Выделение текста (если включено): нажатие в области чтения, кроме плашки «Копировать».
        let sel_ok = self.selection_ready() && {
            let (ctop, cbottom, _) = self.reader_content_rect();
            let iy = y.round() as i32;
            let on_pill = self.sel_pill.map_or(false, |(px, py, pw, ph)| {
                let ix = x.round() as i32;
                ix >= px && ix < px + pw && iy >= py && iy < py + ph
            });
            if !on_pill && iy >= ctop && iy < cbottom {
                self.sel = None;
                self.sel_anchor = None;
                self.sel_dragging = false;
                true
            } else {
                false
            }
        };
        if self.confirm.is_some() {
            self.drag_ctx = ScrollCtx::None;
        } else if self.panel != Panel::None {
            self.drag_ctx = ScrollCtx::Sheet;
            self.drag_start_scroll = self.sheet_scroll;
        } else if self.screen == Screen::Library {
            self.drag_ctx = ScrollCtx::Library;
            self.drag_start_scroll = self.lib_scroll;
        } else if self.hit_scrub(x, y) {
            self.drag_ctx = ScrollCtx::Scrub;
            self.scrub_to_x(x);
        } else if sel_ok && !self.down_touch {
            // Мышь: протаскивание выделяет текст (колесо по-прежнему прокручивает).
            self.drag_ctx = ScrollCtx::Select;
            self.sel_anchor = self.text_pos_at(x, y);
        } else if self.store.settings.touch_scroll {
            let (ctop, cbottom, _) = self.reader_content_rect();
            let iy = y.round() as i32;
            if iy >= ctop && iy < cbottom {
                if let Some(r) = &self.reader {
                    self.drag_ctx = ScrollCtx::Reader;
                    self.drag_start_scroll = r.scroll;
                } else {
                    self.drag_ctx = ScrollCtx::None;
                }
            } else {
                self.drag_ctx = ScrollCtx::None;
            }
        } else {
            self.drag_ctx = ScrollCtx::None;
        }
        // Палец: долгое нажатие начинает выделение, обычное протаскивание — прокрутка.
        if sel_ok && self.down_touch {
            self.longpress = Some((Instant::now(), x, y));
        }
    }

    fn pointer_move(&mut self, x: f32, y: f32) {
        let Some((dx, dy)) = self.down else { return };
        let dist = ((x - dx).powi(2) + (y - dy).powi(2)).sqrt();
        if dist > 8.0 {
            self.dragging = true;
            self.pressed = None;
            if !matches!(self.drag_ctx, ScrollCtx::Select) {
                self.longpress = None; // это прокрутка, а не долгое нажатие
            }
        }
        if self.dragging {
            let now = Instant::now();
            self.drag_samples.push((now, y));
            self.drag_samples.retain(|(t, _)| now.duration_since(*t).as_millis() <= 120);
            self.anim_cancel(AnimKind::Reader);
            self.anim_cancel(AnimKind::Library);
            self.anim_cancel(AnimKind::Sheet);
            let delta = (y - dy) as f64;
            match self.drag_ctx {
                ScrollCtx::Library => {
                    self.lib_scroll = (self.drag_start_scroll - delta).clamp(0.0, self.lib_max_scroll);
                }
                ScrollCtx::Sheet => {
                    self.sheet_scroll = (self.drag_start_scroll - delta).clamp(0.0, self.sheet_max_scroll);
                }
                ScrollCtx::Reader => {
                    if let Some(r) = &mut self.reader {
                        r.scroll = self.drag_start_scroll - delta;
                    }
                    self.clamp_scroll();
                }
                ScrollCtx::Scrub => {
                    self.scrub_to_x(x);
                }
                ScrollCtx::Select => self.update_selection(x, y),
                ScrollCtx::None => {}
            }
        }
    }

    fn pointer_up(&mut self, x: f32, y: f32) {
        self.check_book_alive();
        let was_drag = self.dragging;
        let drag_ctx = self.drag_ctx;
        self.down = None;
        self.dragging = false;
        self.drag_ctx = ScrollCtx::None;
        self.longpress = None;
        if matches!(drag_ctx, ScrollCtx::Select) {
            self.sel_dragging = false;
            if self.sel.map_or(false, |s| s.is_empty()) {
                self.sel = None;
            }
            // Выделение состоялось — это не касание, листать не нужно.
            if self.sel.is_some() {
                return;
            }
        }
        if was_drag || matches!(drag_ctx, ScrollCtx::Scrub) {
            // Инерция: скорость по последним ~100 мс жеста, если палец не остановился перед отпусканием.
            let kind = match drag_ctx {
                ScrollCtx::Reader => Some(AnimKind::Reader),
                ScrollCtx::Library => Some(AnimKind::Library),
                ScrollCtx::Sheet => Some(AnimKind::Sheet),
                _ => None,
            };
            let mut fling_started = false;
            if let (Some(kind), Some(&(t0, y0)), Some(&(t1, y1))) = (kind, self.drag_samples.first(), self.drag_samples.last()) {
                let span = t1.duration_since(t0).as_secs_f64();
                let idle = Instant::now().duration_since(t1).as_millis();
                if span > 0.015 && idle < 70 {
                    let vel = -((y1 - y0) as f64) / span;
                    if vel.abs() > 350.0 {
                        let vel = vel.clamp(-6000.0, 6000.0);
                        self.anim = Some(ScrollAnim {
                            kind,
                            from: 0.0,
                            to: 0.0,
                            start: Instant::now(),
                            dur_ms: 1,
                            glide: false,
                            fling: true,
                            vel,
                        });
                        fling_started = true;
                    }
                }
            }
            self.drag_samples.clear();
            if !fling_started && matches!(drag_ctx, ScrollCtx::Reader | ScrollCtx::Scrub) {
                self.persist_progress();
            }
            return;
        }
        let (ix, iy) = (x.round() as i32, y.round() as i32);
        for hit in self.hits.iter().rev() {
            let (hx, hy, hw, hh) = hit.rect;
            if ix >= hx && ix < hx + hw && iy >= hy && iy < hy + hh {
                let action = hit.action.clone();
                self.do_action(action);
                return;
            }
        }
        // Клик вне всплывающей сноски закрывает её без листания.
        if self.screen == Screen::Reader && self.active_footnote.is_some() && self.confirm.is_none() {
            self.active_footnote = None;
            return;
        }
        // Клик мимо поля поиска в библиотеке снимает фокус ввода.
        if self.screen == Screen::Library && self.lib_search_focused {
            self.lib_search_focused = false;
        }
        // Клик вне шторки закрывает открытую панель.
        if self.panel != Panel::None && self.confirm.is_none() {
            self.panel = Panel::None;
            return;
        }
        // Клик мимо кнопок в читалке с широкими зонами — зоны касания по всей области чтения.
        if self.screen == Screen::Reader && self.panel == Panel::None && self.confirm.is_none() {
            if self.store.settings.zones == "wide" {
                let (ctop, cbottom, _) = self.reader_content_rect();
                if iy >= ctop && iy < cbottom {
                    let act = paging::zone_action_custom(ix as f64, self.win_w as f64, true, self.store.settings.right_zone_pct);
                    match act {
                        ZoneAction::Prev => self.turn(-1),
                        ZoneAction::Next => self.turn(1),
                        ZoneAction::Toggle => self.do_action(Action::TogglePanels),
                        ZoneAction::None => {}
                    }
                }
            }
        }
    }

    // ------------------------------------------------------- плавная прокрутка

    fn anim_current(&self, kind: AnimKind) -> f64 {
        match kind {
            AnimKind::Reader => self.reader.as_ref().map(|r| r.scroll).unwrap_or(0.0),
            AnimKind::Library => self.lib_scroll,
            AnimKind::Sheet => self.sheet_scroll,
        }
    }

    fn anim_clamp(&self, kind: AnimKind, v: f64) -> f64 {
        let max = match kind {
            AnimKind::Reader => self.max_scroll_reader(),
            AnimKind::Library => self.lib_max_scroll,
            AnimKind::Sheet => self.sheet_max_scroll,
        };
        v.clamp(0.0, max.max(0.0))
    }

    fn anim_apply(&mut self, kind: AnimKind, v: f64) {
        match kind {
            AnimKind::Reader => {
                if let Some(r) = &mut self.reader {
                    r.scroll = v;
                }
            }
            AnimKind::Library => self.lib_scroll = v,
            AnimKind::Sheet => self.sheet_scroll = v,
        }
    }

    fn anim_start(&mut self, kind: AnimKind, to: f64, dur_ms: u32) {
        let to = self.anim_clamp(kind, to);
        let from = self.anim_current(kind);
        self.anim = Some(ScrollAnim { kind, from, to, start: Instant::now(), dur_ms: dur_ms.max(1), glide: false, fling: false, vel: 0.0 });
    }

    /// Колесо: накопительный глайд — новая цель = прежняя цель + дельта.
    fn anim_glide(&mut self, kind: AnimKind, delta: f64) {
        let base = match &self.anim {
            Some(a) if a.kind == kind && !a.fling => a.to,
            _ => self.anim_current(kind),
        };
        let from = self.anim_current(kind);
        let to = self.anim_clamp(kind, base + delta);
        self.anim = Some(ScrollAnim { kind, from, to, start: Instant::now(), dur_ms: 160, glide: true, fling: false, vel: 0.0 });
    }

    fn anim_cancel(&mut self, kind: AnimKind) {
        if let Some(a) = &self.anim {
            if a.kind == kind {
                self.anim = None;
            }
        }
    }

    /// Нужны ли кадры по вертикальной синхронизации (идёт анимация прокрутки).
    pub fn wants_frame(&self) -> bool {
        self.anim.is_some()
            || self.longpress.is_some()
            || (self.confirm.is_some() && self.confirm_seen && self.confirm_t0.elapsed().as_millis() < 200)
            || (self.panel != Panel::None && self.sheet_seen == self.panel && self.sheet_t0.elapsed().as_millis() < 240)
    }

    /// Идёт движение (анимация или жест): верхнюю строку не подрезаем.
    pub fn is_scrolling(&self) -> bool {
        self.anim.is_some() || self.dragging
    }

    /// Кадр анимации: колесо — экспонента к цели, перелистывание/прыжки — ease-out по времени,
    /// после жеста пальцем — инерция с затуханием.
    fn tick_anim(&mut self) {
        self.check_longpress();
        let Some(a) = self.anim else { return };
        let now = Instant::now();
        let dt_ms = now.duration_since(a.start).as_secs_f64() * 1000.0;
        if a.fling {
            let dt = (dt_ms / 1000.0).min(0.05);
            let cur = self.anim_current(a.kind);
            let v = a.vel * (-dt / 0.32).exp();
            let next = cur + (a.vel + v) * 0.5 * dt;
            let clamped = self.anim_clamp(a.kind, next);
            self.anim_apply(a.kind, clamped);
            if a.kind == AnimKind::Reader {
                self.clamp_scroll();
            }
            if v.abs() < 25.0 || (clamped - next).abs() > 0.01 {
                self.anim = None;
                if a.kind == AnimKind::Reader {
                    self.persist_progress();
                }
            } else {
                self.anim = Some(ScrollAnim { start: now, vel: v, ..a });
            }
            return;
        }
        if a.glide {
            let cur = self.anim_current(a.kind);
            // Сглаживание с постоянной времени ~65 мс: движение непрерывно даже при частых щелчках.
            let alpha = 1.0 - (-dt_ms / 65.0).exp();
            let v = self.anim_clamp(a.kind, cur + (a.to - cur) * alpha);
            let remaining = (a.to - v).abs();
            if remaining < 0.4 || dt_ms <= 0.0 {
                self.anim_apply(a.kind, a.to);
                if a.kind == AnimKind::Reader {
                    self.clamp_scroll();
                    self.persist_progress();
                }
                self.anim = None;
            } else {
                self.anim_apply(a.kind, v);
                if a.kind == AnimKind::Reader {
                    self.clamp_scroll();
                }
                self.anim = Some(ScrollAnim { from: v, start: now, ..a });
            }
        } else {
            let t = (dt_ms / a.dur_ms as f64).min(1.0);
            // Плавный разгон и торможение (ease-in-out cubic): страница «едет», а не прыгает.
            let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
            let v = self.anim_clamp(a.kind, a.from + (a.to - a.from) * e);
            self.anim_apply(a.kind, v);
            if a.kind == AnimKind::Reader {
                self.clamp_scroll();
            }
            if t >= 1.0 {
                self.anim = None;
                if a.kind == AnimKind::Reader {
                    self.persist_progress();
                }
            }
        }
    }

    fn on_wheel(&mut self, notches: f64) {
        self.check_book_alive();
        if self.confirm.is_some() {
            return;
        }
        if self.panel != Panel::None {
            self.anim_glide(AnimKind::Sheet, -notches * 72.0);
            return;
        }
        match self.screen {
            Screen::Library => {
                self.anim_glide(AnimKind::Library, -notches * 90.0);
            }
            Screen::Reader => {
                if false {
                } else {
                    let s = &self.store.settings;
                    let line = s.font_size * s.line_height;
                    self.anim_glide(AnimKind::Reader, -notches * line * 3.0);
                }
            }
        }
    }

    fn on_key(&mut self, vk: u32) {
        self.check_book_alive();
        const VK_BACK: u32 = 0x08;
        const VK_RETURN: u32 = 0x0D;
        const VK_ESCAPE: u32 = 0x1B;
        const VK_SPACE: u32 = 0x20;
        const VK_PRIOR: u32 = 0x21;
        const VK_NEXT: u32 = 0x22;
        const VK_END: u32 = 0x23;
        const VK_HOME: u32 = 0x24;
        const VK_LEFT: u32 = 0x25;
        const VK_UP: u32 = 0x26;
        const VK_RIGHT: u32 = 0x27;
        const VK_DOWN: u32 = 0x28;
        const VK_ADD: u32 = 0x6B;
        const VK_SUBTRACT: u32 = 0x6D;
        const VK_OEM_PLUS: u32 = 0xBB;
        const VK_OEM_MINUS: u32 = 0xBD;
        const VK_B: u32 = 0x42;
        const VK_F: u32 = 0x46;
        const VK_M: u32 = 0x4D;
        const VK_O: u32 = 0x4F;
        const VK_S: u32 = 0x53;
        const VK_T: u32 = 0x54;
        const VK_F11: u32 = 0x7A;

        if vk == VK_F11 {
            self.do_action(Action::ToggleFullscreen);
            return;
        }

        // Esc в библиотеке выходит из полноэкранного режима.
        if vk == VK_ESCAPE && self.fullscreen && self.screen == Screen::Library && self.confirm.is_none() && !self.lib_search_focused {
            self.do_action(Action::ToggleFullscreen);
            return;
        }

        // Выделение текста: Ctrl+C копирует, Esc снимает выделение.
        if self.screen == Screen::Reader && self.confirm.is_none() && self.sel.is_some() {
            const VK_C: u32 = 0x43;
            if vk == VK_C && platform::is_ctrl_down() {
                self.do_action(Action::CopySelection);
                return;
            }
            if vk == VK_ESCAPE {
                self.do_action(Action::ClearSelection);
                return;
            }
        }

        // Ctrl+F — поиск по книге (в читалке) или фокус поиска по библиотеке.
        if vk == VK_F && platform::is_ctrl_down() && self.confirm.is_none() {
            if self.screen == Screen::Reader {
                self.do_action(Action::ToggleBookSearch);
            } else {
                self.lib_search_focused = true;
            }
            return;
        }

        // 1. Модальный диалог подтверждения перехватывает весь ввод с клавиатуры.
        if self.confirm.is_some() {
            match vk {
                VK_ESCAPE => self.do_action(Action::ConfirmNo),
                VK_RETURN => self.do_action(Action::ConfirmYes),
                _ => {}
            }
            return;
        }

        // 2. Открытая шторка: изолируем фокус, не листаем книгу на фоне.
        if self.panel != Panel::None {
            match vk {
                VK_ESCAPE => self.do_action(Action::ClosePanel),
                VK_UP => self.on_wheel(1.2),
                VK_DOWN => self.on_wheel(-1.2),
                VK_PRIOR => self.on_wheel(4.5),
                VK_NEXT => self.on_wheel(-4.5),
                VK_HOME => self.sheet_scroll = 0.0,
                VK_END => self.sheet_scroll = self.sheet_max_scroll,
                VK_T => self.do_action(Action::OpenPanel(Panel::Toc)),
                VK_B => self.do_action(Action::OpenPanel(Panel::Bookmarks)),
                VK_S => self.do_action(Action::OpenPanel(Panel::Settings)),
                _ => {}
            }
            return;
        }

        // 2б. Открытая сноска: Esc закрывает её.
        if self.screen == Screen::Reader && self.active_footnote.is_some() {
            if vk == VK_ESCAPE {
                self.active_footnote = None;
            }
            return;
        }

        // 2в. Панель поиска внутри книги.
        if self.screen == Screen::Reader && self.search_open {
            match vk {
                VK_ESCAPE => self.do_action(Action::CloseBookSearch),
                VK_BACK => {
                    self.search_query.pop();
                    self.run_book_search();
                }
                VK_RETURN => {
                    if platform::is_shift_down() {
                        self.do_action(Action::SearchPrev);
                    } else {
                        self.do_action(Action::SearchNext);
                    }
                }
                _ => {}
            }
            return;
        }

        // 3. Экран библиотеки.
        if self.screen == Screen::Library {
            if self.lib_search_focused {
                match vk {
                    VK_ESCAPE => {
                        self.lib_query.clear();
                        self.lib_search_focused = false;
                        self.lib_scroll = 0.0;
                    }
                    VK_BACK => {
                        self.lib_query.pop();
                        self.lib_scroll = 0.0;
                    }
                    VK_RETURN => {
                        self.lib_search_focused = false;
                    }
                    _ => {}
                }
                return;
            }
            match vk {
                VK_UP => self.on_wheel(1.5),
                VK_DOWN => self.on_wheel(-1.5),
                VK_PRIOR => self.on_wheel(5.0),
                VK_NEXT => self.on_wheel(-5.0),
                VK_HOME => self.lib_scroll = 0.0,
                VK_END => self.lib_scroll = self.lib_max_scroll,
                VK_O => self.do_action(Action::AddBook),
                VK_RETURN => {
                    if !self.store.books.is_empty() {
                        let idx = self
                            .store
                            .last_book
                            .as_ref()
                            .and_then(|id| self.store.books.iter().position(|b| &b.id == id))
                            .unwrap_or(0);
                        self.open_book(idx);
                    }
                }
                _ => {}
            }
            return;
        }

        // 4. Экран чтения.
        match vk {
            VK_ESCAPE => {
                if self.fullscreen {
                    self.do_action(Action::ToggleFullscreen);
                } else {
                    self.do_action(Action::BackToLibrary);
                }
            }
            VK_BACK => self.do_action(Action::BackToLibrary),
            VK_LEFT | VK_PRIOR => self.turn(-1),
            VK_RIGHT | VK_NEXT | VK_SPACE => self.turn(1),
            VK_UP => self.on_wheel(1.0),
            VK_DOWN => self.on_wheel(-1.0),
            VK_HOME => {
                self.anim_start(AnimKind::Reader, 0.0, 320);
            }
            VK_END => {
                let max = self.max_scroll_reader();
                self.anim_start(AnimKind::Reader, max, 320);
            }
            VK_ADD | VK_OEM_PLUS => self.do_action(Action::FontDelta(1)),
            VK_SUBTRACT | VK_OEM_MINUS => self.do_action(Action::FontDelta(-1)),
            VK_T => self.do_action(Action::OpenPanel(Panel::Toc)),
            VK_B => self.do_action(Action::OpenPanel(Panel::Bookmarks)),
            VK_S => self.do_action(Action::OpenPanel(Panel::Settings)),
            VK_M => self.do_action(Action::AddBookmark),
            VK_F => self.do_action(Action::TogglePanels),
            _ => {}
        }
    }

    /// Перелистывание к позиции: плавно или мгновенно (настройка «Листание»).
    fn turn_to(&mut self, target: f64) {
        if self.store.settings.instant_turn {
            self.anim = None;
            let t = self.anim_clamp(AnimKind::Reader, target);
            self.anim_apply(AnimKind::Reader, t);
            self.clamp_scroll();
            self.persist_progress();
        } else {
            self.anim_start(AnimKind::Reader, target, 280);
        }
    }

    fn turn(&mut self, dir: i32) {
        // PDF/DjVu: перелистывание на одну страницу документа — плавный скролл к странице.
        if let Some(r) = &self.reader {
            if let Some(f) = r.fixed.as_ref() {
                let w = self.win_w as f32;
                let cur = f.current_page_at(r.scroll, w);
                let next = (cur as i64 + dir as i64).clamp(0, f.page_count() as i64 - 1) as usize;
                if next != cur {
                    let target = f.page_top(next, w) as f64;
                    self.turn_to(target);
                }
                return;
            }
        }
        let overlap = self.store.settings.overlap;
        let (_, _, ch) = self.reader_content_rect();
        let Some(r) = &self.reader else { return };
        let info = paging::page_info(r.scroll, r.layout.height as f64, ch as f64, overlap);
        let next = if dir > 0 {
            if info.at_end {
                return;
            }
            paging::next_target(r.scroll, info.step, info.max)
        } else {
            if info.at_start {
                return;
            }
            paging::prev_target(r.scroll, info.step)
        };
        if (next - r.scroll).abs() > 0.1 {
            let target = r.layout.snap_scroll_to_line(next);
            self.turn_to(target);
        }
    }

    /// Добавление книг: чтение и копирование (флешка, сеть) идут в фоновом потоке, окно не замирает.
    fn import_paths(&mut self, paths: Vec<String>) {
        let mut ok_paths: Vec<String> = Vec::new();
        for path in paths {
            let p = Path::new(&path);
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
            let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
            if !matches!(ext.as_str(), "fb2" | "epub" | "txt" | "text" | "pdf" | "djvu" | "djv") {
                self.import_err = Some(format!("«{}»: поддерживаются FB2, EPUB, TXT, PDF и DjVu", name));
                continue;
            }
            ok_paths.push(path);
        }
        if ok_paths.is_empty() {
            if let Some(e) = self.import_err.take() {
                self.set_toast(&e);
            }
            return;
        }
        self.importing += ok_paths.len();
        self.set_toast(&format!("Добавляю книги: {}…", self.importing));
        let (dir, out) = (self.store.dir.clone(), self.import_done.clone());
        std::thread::spawn(move || {
            for (i, path) in ok_paths.iter().enumerate() {
                let staged = crate::store::stage_import(&dir, path, i as u64);
                if let Ok(mut g) = out.lock() {
                    g.push(staged);
                }
                platform::post_wake();
            }
        });
    }

    /// Забирает книги, прочитанные в фоне (по Event::Wake), и заносит их в библиотеку.
    fn poll_import(&mut self) {
        let done: Vec<crate::store::Staged> = match self.import_done.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => return,
        };
        if done.is_empty() {
            return;
        }
        for staged in done {
            self.importing = self.importing.saturating_sub(1);
            match self.store.finish_import(staged) {
                Ok(_) => self.import_added += 1,
                Err(e) => self.import_err = Some(e),
            }
        }
        if self.importing == 0 {
            let added = std::mem::take(&mut self.import_added);
            if added > 0 {
                self.import_err = None;
                self.set_toast(&plural_books(added));
            } else if let Some(e) = self.import_err.take() {
                self.set_toast(&e);
            }
        } else {
            self.set_toast(&format!("Добавляю книги: {}…", self.importing));
        }
    }

    fn reload_book(&mut self) {
        let Some(r) = &self.reader else { return };
        let Some(rec) = self.store.book_record(&r.book_id).cloned() else { return };
        let bytes = match self.store.read_book_bytes(&rec) {
            Ok(b) => b,
            Err(e) => {
                self.set_toast(&e);
                return;
            }
        };
        let mut book = match parse_book(&rec.source_name, &bytes, Some(&rec.title), Some(&rec.author)) {
            Ok(b) => b,
            Err(e) => {
                self.set_toast(&e);
                return;
            }
        };
        if self.store.settings.autoformat {
            autofmt::format_book(&mut book);
        }
        let anchor = r.layout.anchor_at(r.scroll);
        platform::set_measure_letter_spacing(self.store.settings.letter_spacing.round() as i32);
        let params = self.layout_params();
        let doc = layout_book(&book, &params, &GdiMetrics);
        let scroll = doc.scroll_for_anchor(&anchor);
        if let Some(r) = &mut self.reader {
            r.book = book;
            r.layout = doc;
            r.scroll = scroll;
        }
        self.clamp_scroll();
        self.persist_progress();
    }

    /// Файл книги недоступен: возвращаемся в библиотеку и показываем окно с кнопкой «Обновить».
    fn show_book_missing(&mut self, id: &str, reason: String) {
        if self.reader.is_some() {
            self.back_to_library();
        }
        self.screen = Screen::Library;
        self.panel = Panel::None;
        self.confirm = Some(Confirm::BookMissing(id.to_string(), reason));
    }

    /// Для открытого PDF/DjVu: файл читается движком с диска по мере надобности. Если носитель
    /// отключили — не ждём ошибок отрисовки, а сообщаем об этом сразу.
    fn check_book_alive(&mut self) {
        let Some(r) = &self.reader else { return };
        if r.fixed.is_none() || self.confirm.is_some() {
            return;
        }
        let Some(rec) = self.store.book_record(&r.book_id).cloned() else { return };
        if !self.store.book_path(&rec).exists() {
            self.show_book_missing(&rec.id, "файл не найден".to_string());
        }
    }

    pub fn open_book(&mut self, idx: usize) {
        self.anim = None;
        self.sel = None;
        let Some(rec) = self.store.books.get(idx).cloned() else { return };
        if crate::store::is_paged_ext(&rec.format) {
            self.open_paged_book(&rec);
            return;
        }
        let bytes = match self.store.read_book_bytes(&rec) {
            Ok(b) => b,
            Err(_) => {
                self.show_book_missing(&rec.id, "файл не найден или недоступен".to_string());
                return;
            }
        };
        let mut book = match parse_book(&rec.source_name, &bytes, Some(&rec.title), Some(&rec.author)) {
            Ok(b) => b,
            Err(e) => {
                self.set_toast(&e);
                return;
            }
        };
        if self.store.settings.autoformat {
            autofmt::format_book(&mut book);
        }
        platform::set_measure_letter_spacing(self.store.settings.letter_spacing.round() as i32);
        let params = self.layout_params();
        let doc = layout_book(&book, &params, &GdiMetrics);
        let anchor = self.store.progress_of(&rec.id).map(|p| p.anchor).unwrap_or_default();
        let scroll = doc.scroll_for_anchor(&anchor);
        self.store.set_last_book(Some(&rec.id));
        self.need_save = true;
        // Освобождаем кэш обложек при входе в чтение, чтобы удерживать память в ~20–35 МБ.
        self.covers.clear();
        self.reader = Some(Reader { book_id: rec.id, book, layout: doc, scroll, fixed: None });
        self.screen = Screen::Reader;
        self.panel = Panel::None;
        self.sheet_scroll = 0.0;
        self.toast = None;
        self.confirm = None;
        self.search_open = false;
        self.search_query.clear();
        self.search_hits.clear();
        self.search_idx = 0;
        self.active_footnote = None;
        self.scrub_rect = None;
        self.clamp_scroll();
        self.persist_progress();
    }

    /// Открытие постраничного формата (PDF/DjVu): движок грузится динамически,
    /// ошибка показывается тостом, читалка не открывается.
    fn open_paged_book(&mut self, rec: &crate::store::BookRecord) {
        let path = self.store.book_path(rec).to_string_lossy().into_owned();
        if !Path::new(&path).exists() {
            self.show_book_missing(&rec.id, "файл не найден".to_string());
            return;
        }
        let doc: Result<Box<dyn crate::fixed::PageDocument>, String> = if rec.format == "pdf" {
            crate::pdf::PdfiumDoc::open(&path).map(|d| Box::new(d) as Box<dyn crate::fixed::PageDocument>)
        } else {
            crate::djvu::DjVuDoc::open(&path).map(|d| Box::new(d) as Box<dyn crate::fixed::PageDocument>)
        };
        let doc = match doc {
            Ok(d) => d,
            Err(e) => {
                self.set_toast(&e);
                return;
            }
        };
        let s = &self.store.settings;
        let mut fixed = FixedPageReader::new(doc, s.pdf_zoom as f32, s.pdf_color_mode, s.pdf_auto_crop);
        let mut start_scroll = 0.0;
        let mut saved_frac = 0usize;
        if let Some(p) = self.store.progress_of(&rec.id) {
            start_scroll = fixed.scroll_to_page(p.anchor.chapter, self.win_w as f32);
            saved_frac = p.anchor.offset.min(999);
        }

        let book = Book {
            title: rec.title.clone(),
            author: (!rec.author.is_empty()).then(|| rec.author.clone()),
            language: String::new(),
            format: rec.format.clone(),
            chapters: Vec::new(),
            cover: None,
            notes: Vec::new(),
        };
        self.reader = Some(Reader {
            book_id: rec.id.clone(),
            book,
            layout: DocLayout { id: 0, lines: Vec::new(), height: 0, params: self.layout_params() },
            scroll: start_scroll,
            fixed: Some(fixed),
        });
        // Запоминаем, что читали именно эту книгу: при следующем запуске откроется она (как и для текстовых).
        self.store.set_last_book(Some(&rec.id));
        self.need_save = true;
        self.screen = Screen::Reader;
        self.panel = Panel::None;
        self.sheet_scroll = 0.0;
        self.toast = None;
        self.confirm = None;
        self.search_open = false;
        self.search_query.clear();
        self.search_hits.clear();
        self.search_idx = 0;
        self.active_footnote = None;
        self.scrub_rect = None;
        self.apply_pdf_zoom();
        // Возвращаемся не просто на страницу, а на то место внутри неё, где закончили читать.
        if saved_frac > 0 {
            let w = self.win_w as f32;
            if let Some(r) = self.reader.as_mut() {
                if let Some(f) = r.fixed.as_ref() {
                    let page = f.page;
                    let ph = f.page_display_size(page, w).1;
                    r.scroll = (f.page_top(page, w) + ph * saved_frac as f32 / 1000.0) as f64;
                }
            }
        }
        self.clamp_scroll();
        self.persist_progress();
    }

    fn back_to_library(&mut self) {
        self.anim = None;
        self.sel = None;
        self.persist_progress();
        self.reader = None;
        self.canvas.release();
        self.panel = Panel::None;
        self.screen = Screen::Library;
        self.sheet_scroll = 0.0;
        self.toast = None;
        self.search_open = false;
        self.search_query.clear();
        self.search_hits.clear();
        self.active_footnote = None;
        self.scrub_rect = None;
    }

    fn on_char(&mut self, ch: char) {
        if self.confirm.is_some() || ch.is_control() {
            return;
        }
        if self.screen == Screen::Library && self.lib_search_focused {
            if self.lib_query.chars().count() < 64 {
                self.lib_query.push(ch);
                self.lib_scroll = 0.0;
            }
            return;
        }
        if self.screen == Screen::Reader && self.search_open {
            if self.search_query.chars().count() < 64 {
                self.search_query.push(ch);
                self.run_book_search();
            }
        }
    }

    fn hit_scrub(&self, x: f32, y: f32) -> bool {
        let Some((rx, ry, rw, rh)) = self.scrub_rect else { return false };
        let (ix, iy) = (x.round() as i32, y.round() as i32);
        ix >= rx - 6 && ix <= rx + rw + 6 && iy >= ry - 10 && iy <= ry + rh + 10
    }

    fn scrub_to_x(&mut self, x: f32) {
        let Some((rx, _, rw, _)) = self.scrub_rect else { return };
        if rw <= 0 {
            return;
        }
        let ratio = ((x - rx as f32) / rw as f32).clamp(0.0, 1.0) as f64;
        let max = self.max_scroll_reader();
        if let Some(r) = &mut self.reader {
            r.scroll = ratio * max;
        }
        self.clamp_scroll();
    }

    /// Оценка оставшихся минут чтения по количеству оставшихся символов (~1100 симв/мин).
    /// Суффиксные суммы считаются один раз на раскладку — кадр не зависит от размера книги.
    pub fn remaining_minutes(&mut self) -> Option<i32> {
        let r = self.reader.as_ref()?;
        if r.fixed.is_some() {
            return None;
        }
        if self.rem_cache.0 != r.layout.id || self.rem_cache.1.len() != r.layout.lines.len() + 1 {
            let mut suffix = vec![0u32; r.layout.lines.len() + 1];
            for (i, l) in r.layout.lines.iter().enumerate().rev() {
                let c: usize = l.words.iter().map(|w| w.text.chars().count() + 1).sum();
                suffix[i] = suffix[i + 1].saturating_add(c as u32);
            }
            self.rem_cache = (r.layout.id, suffix);
        }
        let start = r.layout.top_line_index(r.scroll).min(r.layout.lines.len());
        let rem_chars = self.rem_cache.1[start] as usize;
        if rem_chars < 120 {
            return None;
        }
        Some(((rem_chars as f64 / 1100.0).round() as i32).max(1))
    }

    fn run_book_search(&mut self) {
        self.search_hits.clear();
        self.search_idx = 0;
        self.search_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.search_busy = false;
        let q = self.search_query.trim().to_lowercase();
        if q.chars().count() < 2 {
            return;
        }
        if let Some(r) = &self.reader {
            if let Some(f) = &r.fixed {
                // Извлечение текста из сотен страниц занимает секунды — делаем в фоне.
                use std::sync::atomic::Ordering;
                let gen = self.search_gen.fetch_add(1, Ordering::SeqCst) + 1;
                let (doc, n) = (f.doc.clone(), f.page_count());
                let (gen_ref, out) = (self.search_gen.clone(), self.search_result.clone());
                self.search_busy = true;
                std::thread::spawn(move || {
                    let mut hits = Vec::new();
                    for p in 0..n {
                        if gen_ref.load(Ordering::SeqCst) != gen {
                            return; // запрос устарел
                        }
                        if let Some(t) = doc.page_text(p) {
                            if t.to_lowercase().contains(&q) {
                                hits.push(p);
                            }
                        }
                    }
                    if let Ok(mut g) = out.lock() {
                        *g = Some((gen, hits));
                    }
                    platform::post_wake();
                });
                return;
            } else {
                for (li, _) in r.layout.lines.iter().enumerate() {
                    let lt = r.layout.line_text(li).to_lowercase();
                    if lt.contains(&q) {
                        self.search_hits.push(li);
                    }
                }
            }
        }
        if !self.search_hits.is_empty() {
            self.jump_search_hit(0);
        }
    }

    /// Забирает результат фонового поиска (вызывается по Event::Wake).
    fn poll_search(&mut self) {
        use std::sync::atomic::Ordering;
        let res = self.search_result.lock().ok().and_then(|mut g| g.take());
        if let Some((gen, hits)) = res {
            if gen == self.search_gen.load(Ordering::SeqCst) {
                self.search_busy = false;
                self.search_hits = hits;
                self.search_idx = 0;
                if !self.search_hits.is_empty() {
                    self.jump_search_hit(0);
                }
            }
        }
    }

    fn jump_search_hit(&mut self, idx: usize) {
        if self.search_hits.is_empty() {
            return;
        }
        let len = self.search_hits.len();
        self.search_idx = idx % len;
        let line_idx = self.search_hits[self.search_idx];
        if let Some(r) = &mut self.reader {
            if let Some(f) = r.fixed.as_mut() {
                r.scroll = f.scroll_to_page(line_idx, self.win_w as f32);
            } else if let Some(line) = r.layout.lines.get(line_idx) {
                r.scroll = (line.y - 48).max(0) as f64;
            }
        }
        self.clamp_scroll();
        self.persist_progress();
    }

    fn add_bookmark(&mut self) {
        let (_, _, ch) = self.reader_content_rect();
        let Some(r) = &self.reader else { return };
        if let Some(f) = &r.fixed {
            let anchor = Anchor { chapter: f.page, block: 0, offset: 0 };
            let n = f.page_count().max(1);
            let percent = ((f.page + 1) as f64 * 100.0 / n as f64).round().min(100.0) as i64;
            let quote = format!("Страница {} из {}", f.page + 1, n);
            let id = r.book_id.clone();
            if self.store.bookmarks_of(&id).iter().any(|m| m.anchor == anchor) {
                self.set_toast("Закладка на этом месте уже есть");
                return;
            }
            self.store.add_bookmark(&id, anchor, percent, quote);
            self.set_toast("Закладка добавлена");
            return;
        }
        let idx = r.layout.top_line_index(r.scroll);
        let anchor = r.layout.anchor_at(r.scroll);
        let info = paging::page_info(r.scroll, r.layout.height as f64, ch as f64, self.store.settings.overlap);
        let mut quote = r.layout.line_text(idx);
        if quote.chars().count() > 110 {
            quote = quote.chars().take(110).collect::<String>() + "…";
        }
        if quote.trim().is_empty() {
            quote = "Начало главы".into();
        }
        let id = r.book_id.clone();
        if self.store.bookmarks_of(&id).iter().any(|m| m.anchor == anchor) {
            self.set_toast("Закладка на этом месте уже есть");
            return;
        }
        self.store.add_bookmark(&id, anchor, info.percent, quote);
        self.set_toast("Закладка добавлена");
    }

    fn jump(&mut self, anchor: Anchor, from_panel: bool) {
        let Some(r) = &mut self.reader else { return };
        if let Some(f) = r.fixed.as_mut() {
            r.scroll = f.scroll_to_page(anchor.chapter, self.win_w as f32);
        } else {
            r.scroll = r.layout.scroll_for_anchor(&anchor);
        }
        self.clamp_scroll();
        if from_panel {
            self.panel = Panel::None;
        }
        self.persist_progress();
    }

    pub fn do_action(&mut self, a: Action) {
        self.bg_gen = self.bg_gen.wrapping_add(1);
        match a {
            Action::AddBook => {
                if let Some(path) = platform::pick_book_file() {
                    self.import_paths(vec![path]);
                }
            }
            Action::OpenBook(i) => self.open_book(i),
            Action::AskDelete(i) => {
                self.confirm = self.store.books.get(i).map(|b| Confirm::DeleteBook(b.id.clone()));
            }
            Action::ConfirmYes => match self.confirm.take() {
                Some(Confirm::BookMissing(id, _)) => {
                    // «Обновить»: пробуем открыть книгу снова (носитель подключён обратно).
                    match self.store.books.iter().position(|b| b.id == id) {
                        Some(idx) => self.open_book(idx),
                        None => self.set_toast("Книга удалена из библиотеки"),
                    }
                }
                Some(Confirm::DeleteBook(id)) => {
                    self.covers.remove(&id);
                    self.store.remove_book(&id);
                    self.set_toast("Книга удалена");
                }
                Some(Confirm::CloseBook) => {
                    if let Some(r) = &self.reader {
                        let id = r.book_id.clone();
                        self.store.close_book(&id);
                    }
                    self.reader = None;
                    self.covers.clear();
                    self.panel = Panel::None;
                    self.screen = Screen::Library;
                    self.sheet_scroll = 0.0;
                    self.set_toast("Книга закрыта, страница сброшена");
                }
                Some(Confirm::InstallUpdate) => {
                    if let Some(info) = self.update.clone() {
                        self.spawn_update_install(info);
                    }
                }
                Some(Confirm::ExitApp) => {
                    self.store.save();
                    platform::close_window();
                }
                None => {}
            },
            Action::ConfirmNo => self.confirm = None,
            Action::BackToLibrary => self.back_to_library(),
            Action::PrevPage => self.turn(-1),
            Action::NextPage => self.turn(1),
            Action::TogglePanels => {
                let s = &mut self.store.settings;
                s.panels = !s.panels;
                self.need_save = true;
            }
            Action::OpenPanel(p) => {
                if self.panel == p {
                    self.panel = Panel::None;
                } else {
                    self.panel = p;
                    self.sheet_scroll = 0.0;
                }
            }
            Action::ToggleSelectText => {
                self.store.settings.select_text = !self.store.settings.select_text;
                self.need_save = true;
                self.sel = None;
                if self.store.settings.select_text {
                    let djvu = self.reader.as_ref().and_then(|r| r.fixed.as_ref()).map_or(false, |f| !f.doc.supports_selection());
                    if djvu {
                        self.set_toast("Для этого документа (DjVu) выделение пока недоступно");
                    }
                }
            }
            Action::ToggleInstantTurn => {
                self.store.settings.instant_turn = !self.store.settings.instant_turn;
                self.need_save = true;
            }
            Action::CopyShareLink => {
                if platform::set_clipboard_text(crate::about::SHARE_URL) {
                    self.set_toast("Ссылка на скачивание скопирована");
                } else {
                    self.set_toast("Не удалось записать в буфер обмена");
                }
            }
            Action::CopySelection => self.copy_selection(),
            Action::ClearSelection => self.sel = None,
            Action::OpenAbout => {
                self.panel = Panel::About;
                self.sheet_scroll = 0.0;
            }
            Action::ClosePanel => self.panel = Panel::None,
            Action::GotoChapter(i) => {
                // PDF/DjVu: глава — это страница из закладок документа.
                let fixed_page = self.reader.as_ref().and_then(|r| r.fixed.as_ref()).map(|f| {
                    if f.outline.is_empty() {
                        i.min(f.page_count().saturating_sub(1))
                    } else {
                        f.outline.get(i).map(|o| o.page).unwrap_or(0)
                    }
                });
                let page = fixed_page;
                if let Some(pg) = page {
                    let w = self.win_w as f32;
                    let target = self
                        .reader
                        .as_ref()
                        .and_then(|r| r.fixed.as_ref())
                        .map(|f| f.page_top(pg, w) as f64);
                    if let Some(t) = target {
                        self.anim_start(AnimKind::Reader, t, 320);
                    }
                } else {
                    self.jump(Anchor { chapter: i, block: 0, offset: 0 }, true);
                }
            }
            Action::AddBookmark => self.add_bookmark(),
            Action::JumpBookmark(j) => {
                let id = self.reader.as_ref().map(|r| r.book_id.clone()).unwrap_or_default();
                if let Some(m) = self.store.bookmarks_of(&id).get(j) {
                    let anchor = m.anchor;
                    self.jump(anchor, true);
                }
            }
            Action::DeleteBookmark(j) => {
                let id = self.reader.as_ref().map(|r| r.book_id.clone()).unwrap_or_default();
                if let Some(m) = self.store.bookmarks_of(&id).get(j) {
                    let mid = m.id.clone();
                    self.store.remove_bookmark(&id, &mid);
                }
            }
            Action::SetFont(id) => {
                self.store.settings.font = id;
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::FontDelta(d) => {
                let s = &mut self.store.settings;
                s.font_size = (s.font_size + d as f64).round().clamp(FONT_SIZE_RANGE.0, FONT_SIZE_RANGE.1);
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::LineHeightDelta(d) => {
                let s = &mut self.store.settings;
                let v = ((s.line_height + d as f64 * 0.05) * 100.0).round() / 100.0;
                s.line_height = v.clamp(LINE_HEIGHT_RANGE.0, LINE_HEIGHT_RANGE.1);
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::LetterSpacingDelta(d) => {
                let s = &mut self.store.settings;
                let v = ((s.letter_spacing + d as f64 * 0.5) * 10.0).round() / 10.0;
                s.letter_spacing = v.clamp(LETTER_SPACING_RANGE.0, LETTER_SPACING_RANGE.1);
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::MeasureDelta(d) => {
                let s = &mut self.store.settings;
                s.measure = (s.measure + d as f64).round().clamp(MEASURE_RANGE.0, MEASURE_RANGE.1);
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::SetTheme(i) => {
                if let Some((id, _, _)) = THEMES.get(i) {
                    self.store.settings.theme = id.to_string();
                    self.store.settings.theme_shade = 0;
                    self.store.settings.auto_theme = false;
                    self.need_save = true;
                }
            }
            Action::SetThemeShade(sh) => {
                self.store.settings.theme_shade = sh.min(THEME_SHADE_COUNT - 1);
                self.need_save = true;
            }
            Action::SetLibraryView(i) => {
                if let Some((id, _)) = LIBRARY_VIEWS.get(i) {
                    self.store.settings.library_view = id.to_string();
                    self.lib_scroll = 0.0;
                    self.need_save = true;
                }
            }
            Action::SetLibrarySort(i) => {
                if let Some((id, _)) = LIBRARY_SORTS.get(i) {
                    self.store.settings.library_sort = id.to_string();
                    self.lib_scroll = 0.0;
                    self.need_save = true;
                }
            }
            Action::FocusLibSearch => {
                self.lib_search_focused = true;
            }
            Action::ClearLibSearch => {
                self.lib_query.clear();
                self.lib_search_focused = false;
                self.lib_scroll = 0.0;
            }
            Action::ToggleBookSearch => {
                self.search_open = !self.search_open;
                if self.search_open {
                    self.panel = Panel::None;
                    self.active_footnote = None;
                } else {
                    self.search_query.clear();
                    self.search_hits.clear();
                }
            }
            Action::SearchPrev => {
                if !self.search_hits.is_empty() {
                    let next = if self.search_idx == 0 { self.search_hits.len() - 1 } else { self.search_idx - 1 };
                    self.jump_search_hit(next);
                }
            }
            Action::SearchNext => {
                if !self.search_hits.is_empty() {
                    self.jump_search_hit(self.search_idx + 1);
                }
            }
            Action::CloseBookSearch => {
                self.search_open = false;
                self.search_query.clear();
                self.search_hits.clear();
            }
            Action::ToggleFullscreen => {
                self.fullscreen = platform::toggle_fullscreen();
            }
            Action::ShowFootnote(idx) => {
                if let Some(r) = &self.reader {
                    if let Some((key, body)) = r.book.notes.get(idx) {
                        self.active_footnote = Some((key.clone(), body.clone()));
                    }
                }
            }
            Action::CloseFootnote => {
                self.active_footnote = None;
            }
            Action::ToggleShowNavButtons => {
                self.store.settings.show_nav_buttons = !self.store.settings.show_nav_buttons;
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::ToggleBarBottom => {
                self.store.settings.single_bar_bottom = !self.store.settings.single_bar_bottom;
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::ToggleSingleBar => {
                self.store.settings.single_bar = !self.store.settings.single_bar;
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::ToggleFullWidth => {
                self.store.settings.full_width = !self.store.settings.full_width;
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::SetRightZone(i) => {
                if let Some(pct) = RIGHT_ZONES.get(i) {
                    self.store.settings.right_zone_pct = *pct;
                    self.need_save = true;
                }
            }
            Action::ToggleTouchScroll => {
                self.store.settings.touch_scroll = !self.store.settings.touch_scroll;
                self.need_save = true;
            }
            Action::PdfZoomIn | Action::PdfZoomOut => {
                let step = if a == Action::PdfZoomIn { 0.25 } else { -0.25 };
                let z = (self.store.settings.pdf_zoom + step).clamp(0.5, 4.0);
                if (z - self.store.settings.pdf_zoom).abs() > 1e-6 || self.store.settings.pdf_fit_page {
                    self.store.settings.pdf_zoom = z;
                    self.store.settings.pdf_fit_page = false;
                    self.need_save = true;
                    self.apply_pdf_zoom();
                }
            }
            Action::SetPdfColorMode(m) => {
                self.store.settings.pdf_color_mode = m.clamp(0, 2);
                self.need_save = true;
                if let Some(r) = self.reader.as_mut() {
                    if let Some(f) = r.fixed.as_mut() {
                        f.color_mode = crate::fixed::PageColorMode::from_u8(m);
                        f.cache_clear();
                    }
                }
            }
            Action::TogglePdfSpread => {
                self.store.settings.pdf_spread = !self.store.settings.pdf_spread;
                self.need_save = true;
                self.apply_pdf_zoom();
            }
            Action::TogglePdfFitPage => {
                self.store.settings.pdf_fit_page = !self.store.settings.pdf_fit_page;
                self.need_save = true;
                self.apply_pdf_zoom();
            }
            Action::TogglePdfAutoCrop => {
                self.store.settings.pdf_auto_crop = !self.store.settings.pdf_auto_crop;
                self.need_save = true;
                if let Some(r) = self.reader.as_mut() {
                    if let Some(f) = r.fixed.as_mut() {
                        f.auto_crop = self.store.settings.pdf_auto_crop;
                        f.reset_crop();
                    }
                }
            }
            Action::ToggleConfirmExit => {
                self.store.settings.confirm_exit = !self.store.settings.confirm_exit;
                self.need_save = true;
            }
            Action::ToggleAutoTheme => {
                self.store.settings.auto_theme = !self.store.settings.auto_theme;
                self.need_save = true;
            }
            Action::SetOverlap(i) => {
                if let Some(o) = OVERLAPS.get(i) {
                    self.store.settings.overlap = *o;
                    self.need_save = true;
                }
            }
            Action::ToggleJustify => {
                self.store.settings.justify = !self.store.settings.justify;
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::ToggleHyphens => {
                self.store.settings.hyphens = !self.store.settings.hyphens;
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::SetZones(i) => {
                if let Some((id, _, _)) = ZONES.get(i) {
                    self.store.settings.zones = id.to_string();
                    self.need_save = true;
                }
            }
            Action::TogglePanelsDefault => {
                self.store.settings.panels = !self.store.settings.panels;
                self.need_save = true;
            }
            Action::MarginDelta(d) => {
                let s = &mut self.store.settings;
                s.margin_x = (s.margin_x + d as f64).clamp(MARGIN_X_RANGE.0, MARGIN_X_RANGE.1);
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::PadDelta(d) => {
                let s = &mut self.store.settings;
                s.pad_v = (s.pad_v + d as f64).clamp(PAD_V_RANGE.0, PAD_V_RANGE.1);
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::ToggleAutoformat => {
                self.store.settings.autoformat = !self.store.settings.autoformat;
                self.need_save = true;
                self.reload_book();
            }
            Action::AskCloseBook => {
                self.confirm = Some(Confirm::CloseBook);
            }
            Action::SetInput(i) => {
                if let Some((id, _)) = INPUTS.get(i) {
                    self.store.settings.input = id.to_string();
                    self.auto_mouse_active = *id == "mouse";
                    self.need_relayout = true;
                    self.need_save = true;
                }
            }
            Action::ToggleUpdates => {
                self.store.settings.updates = !self.store.settings.updates;
                self.need_save = true;
                if self.store.settings.updates && self.update.is_none() {
                    self.spawn_update_check(false);
                }
            }
            Action::CheckUpdates => {
                if self.update_checking {
                    self.set_toast("Проверяю обновления…");
                } else {
                    self.spawn_update_check(true);
                    self.set_toast("Проверяю обновления…");
                }
            }
            Action::AskInstallUpdate => {
                if self.update.is_some() && !self.update_installing {
                    self.confirm = Some(Confirm::InstallUpdate);
                }
            }
            Action::DismissUpdateBanner => {
                self.update_banner_dismissed = true;
            }
        }
        if self.reader.is_some() {
            self.clamp_scroll();
        }
    }

    pub fn current_chapter_pub(&self) -> usize {
        self.current_chapter()
    }
}

fn plural_books(n: usize) -> String {
    let word = plural_ru(n, "Добавлена", "Добавлено", "Добавлено");
    let noun = plural_ru(n, "книга", "книги", "книг");
    format!("{} {} {}", word, n, noun)
}

pub fn plural_ru(n: usize, one: &str, few: &str, many: &str) -> String {
    let n100 = n % 100;
    let n10 = n % 10;
    if n100 >= 11 && n100 <= 14 {
        many.to_string()
    } else if n10 == 1 {
        one.to_string()
    } else if (2..=4).contains(&n10) {
        few.to_string()
    } else {
        many.to_string()
    }
}
