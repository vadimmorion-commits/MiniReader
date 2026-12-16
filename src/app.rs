// Состояние приложения и обработка ввода: библиотека, читалка, панели,
// настройки, закладки, листание с перекрытием и сохранением якоря.

use std::collections::HashMap;

use crate::autofmt;
use crate::formats::parse_book;
use crate::layout::{layout_book, Anchor, DocLayout, LayoutParams, Metrics, FAMILY_SANS, FAMILY_SERIF};
use crate::model::{Book, Style};
use crate::paging::{self, ZoneAction};
use crate::platform::{self, Event, Image};
use crate::settings::*;
use crate::store::*;

pub const TOP_BAR_H: i32 = 56;
pub const BOTTOM_BAR_H: i32 = 78;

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
}

#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    DeleteBook(String),
    CloseBook,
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
    SetFont(usize),
    FontDelta(i32),
    LineHeightDelta(i32),
    MeasureDelta(i32),
    SetTheme(usize),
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
    InstallUpdate,
}

pub struct Hit {
    pub rect: (i32, i32, i32, i32),
    pub action: Action,
}

pub struct Reader {
    pub book_id: String,
    pub book: Book,
    pub layout: DocLayout,
    pub scroll: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScrollCtx {
    None,
    Library,
    Sheet,
}

pub struct App {
    pub scale: f32,
    /// Размер клиентской области в физических пикселях.
    pub phys_w: i32,
    pub phys_h: i32,
    /// Логические размеры (96 dpi).
    pub win_w: i32,
    pub win_h: i32,
    pub screen: Screen,
    pub store: Store,
    pub hits: Vec<Hit>,

    pub lib_scroll: f64,
    pub lib_max_scroll: f64,
    pub confirm: Option<Confirm>,

    pub reader: Option<Reader>,
    pub panel: Panel,
    pub sheet_scroll: f64,
    pub sheet_max_scroll: f64,

    pub toast: Option<String>,
    pub toast_timer: bool,

    /// Кэш обложек: id книги → загруженная картинка (None — обложки нет).
    pub covers: HashMap<String, Option<Image>>,

    pub need_relayout: bool,
    pub need_save: bool,

    /// Курсор мыши в логических координатах (для подсветки наведения).
    pub pointer: Option<(f32, f32)>,
    /// Найденное обновление (если есть).
    pub update: Option<crate::update::UpdateInfo>,
    pub update_manual: bool,
    pub update_checking: bool,

    down: Option<(f32, f32)>,
    drag_ctx: ScrollCtx,
    drag_start_scroll: f64,
    dragging: bool,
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

pub fn content_rect(win_h: i32, pad_v: f64) -> (i32, i32, i32) {
    // (top, bottom, height) области чтения.
    let top = TOP_BAR_H + pad_v.round() as i32;
    let bottom = win_h - BOTTOM_BAR_H - pad_v.round() as i32;
    (top, bottom, (bottom - top).max(40))
}

pub fn viewport_height(win_h: i32, pad_v: f64) -> f64 {
    content_rect(win_h, pad_v).2 as f64
}

pub fn column_width(win_w: i32, s: &Settings) -> i32 {
    ((s.measure * s.font_size).round() as i32)
        .min((win_w - 2 * s.margin_x.round() as i32).max(120))
        .max(120)
}

fn family_of(s: &Settings) -> u8 {
    if s.font == "sans" { FAMILY_SANS } else { FAMILY_SERIF }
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
            confirm: None,
            reader: None,
            panel: Panel::None,
            sheet_scroll: 0.0,
            sheet_max_scroll: 0.0,
            toast: None,
            toast_timer: false,
            covers: HashMap::new(),
            need_relayout: false,
            need_save: false,
            pointer: None,
            update: None,
            update_manual: false,
            update_checking: false,
            down: None,
            drag_ctx: ScrollCtx::None,
            drag_start_scroll: 0.0,
            dragging: false,
        }
    }

    /// Вызывается из platform::run после загрузки шрифтов и GDI+:
    /// автоматически открывает последнюю читавшуюся книгу на её странице.
    /// Режим ввода с учётом настройки и наличия тачскрина.
    pub fn mouse_mode(&self) -> bool {
        match self.store.settings.input.as_str() {
            "touch" => false,
            "mouse" => true,
            _ => !platform::has_touch(),
        }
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

    pub fn startup(&mut self) {
        crate::update::cleanup_old();
        if self.store.settings.updates {
            self.spawn_update_check(false);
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
    }

    pub fn shutdown(&self) {
        self.store.save();
    }

    pub fn set_toast(&mut self, msg: &str) {
        self.toast = Some(msg.to_string());
        if self.toast_timer {
            platform::kill_timer();
        }
        platform::set_timer(2600);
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
                let (_, _, ch) = content_rect(self.win_h, self.store.settings.pad_v);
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
        }
    }

    pub fn relayout(&mut self) {
        let params = self.layout_params();
        if let Some(r) = &mut self.reader {
            let anchor = r.layout.anchor_at(r.scroll);
            let doc = layout_book(&r.book, &params, &GdiMetrics);
            r.scroll = doc.scroll_for_anchor(&anchor);
            r.layout = doc;
        }
        self.clamp_scroll();
    }

    pub fn persist_progress(&mut self) {
        let pad_v = self.store.settings.pad_v;
        let overlap = self.store.settings.overlap;
        let Some((book_id, anchor, percent, page, pages)) = self.reader.as_ref().map(|r| {
            let (_, _, ch) = content_rect(self.win_h, pad_v);
            let info = paging::page_info(r.scroll, r.layout.height as f64, ch as f64, overlap);
            (r.book_id.clone(), r.layout.anchor_at(r.scroll), info.percent, info.page, info.pages)
        }) else {
            return;
        };
        self.store.set_progress(&book_id, anchor, percent, page, pages);
        self.need_save = true;
    }

    fn current_chapter(&self) -> usize {
        match &self.reader {
            Some(r) => r.layout.anchor_at(r.scroll).chapter,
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
                // Предложенный системой прямоугольник не применяем: при создании
                // окна Windows присылает WM_DPICHANGED с раздутым rect, и окно
                // вылезает за экран. Физический размер окна остаётся как есть.
                let _ = rect;
                if (new_scale - self.scale).abs() > 0.001 {
                    self.scale = new_scale;
                    self.need_relayout = true;
                }
                // Пересчитываем логический размер из физических габаритов окна
                // всегда: phys_w/phys_h могли обновиться раньше, чем scale.
                let w = (self.phys_w as f32 / self.scale).round() as i32;
                let h = (self.phys_h as f32 / self.scale).round() as i32;
                if w > 0 && h > 0 && (w != self.win_w || h != self.win_h) {
                    self.win_w = w;
                    self.win_h = h;
                    self.need_relayout = true;
                }
            }
            Event::PointerDown(x, y) => {
                self.pointer = Some((x / self.scale, y / self.scale));
                self.pointer_down(x / self.scale, y / self.scale);
            }
            Event::PointerMove(x, y) => {
                self.pointer = Some((x / self.scale, y / self.scale));
                self.pointer_move(x / self.scale, y / self.scale);
            }
            Event::Hover(x, y) => self.pointer = Some((x / self.scale, y / self.scale)),
            Event::PointerUp(x, y) => self.pointer_up(x / self.scale, y / self.scale),
            Event::PointerLeave => self.pointer = None,
            Event::Wheel(delta) => self.on_wheel(delta as f64 / 120.0),
            Event::Key(vk) => self.on_key(vk),
            Event::DropFiles(paths) => {
                if self.confirm.is_none() && self.screen == Screen::Library {
                    self.import_paths(paths);
                }
            }
            Event::Timer(_) => {
                self.toast = None;
                self.toast_timer = false;
            }
            Event::UpdateFound(_) => {
                self.update_checking = false;
                if let Some(info) = crate::update::take_found() {
                    self.set_toast(&format!("Доступно обновление {}", info.version));
                    self.update = Some(info);
                } else if self.update_manual {
                    self.set_toast("У вас последняя версия");
                }
                self.update_manual = false;
            }
        }
    }

    fn pointer_down(&mut self, x: f32, y: f32) {
        self.down = Some((x, y));
        self.dragging = false;
        if self.confirm.is_some() {
            self.drag_ctx = ScrollCtx::None;
        } else if self.screen == Screen::Library {
            self.drag_ctx = ScrollCtx::Library;
            self.drag_start_scroll = self.lib_scroll;
        } else if self.panel != Panel::None {
            self.drag_ctx = ScrollCtx::Sheet;
            self.drag_start_scroll = self.sheet_scroll;
        } else {
            self.drag_ctx = ScrollCtx::None;
        }
    }

    fn pointer_move(&mut self, x: f32, y: f32) {
        let Some((dx, dy)) = self.down else { return };
        let dist = ((x - dx).powi(2) + (y - dy).powi(2)).sqrt();
        if dist > 8.0 {
            self.dragging = true;
        }
        if self.dragging {
            let delta = (y - dy) as f64;
            match self.drag_ctx {
                ScrollCtx::Library => {
                    self.lib_scroll = (self.drag_start_scroll - delta).clamp(0.0, self.lib_max_scroll);
                }
                ScrollCtx::Sheet => {
                    self.sheet_scroll = (self.drag_start_scroll - delta).clamp(0.0, self.sheet_max_scroll);
                }
                ScrollCtx::None => {}
            }
        }
    }

    fn pointer_up(&mut self, x: f32, y: f32) {
        let was_drag = self.dragging;
        self.down = None;
        self.dragging = false;
        self.drag_ctx = ScrollCtx::None;
        if was_drag {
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
        // Клик мимо элементов: в читалке с широкими зонами — зоны касания.
        if self.screen == Screen::Reader && self.panel == Panel::None && self.confirm.is_none() {
            if self.store.settings.zones == "wide" {
                let (_, _, ch) = content_rect(self.win_h, self.store.settings.pad_v);
                let top = TOP_BAR_H;
                if iy >= top && iy < top + ch {
                    let act = paging::zone_action(ix as f64, self.win_w as f64, true);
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

    fn on_wheel(&mut self, notches: f64) {
        if self.confirm.is_some() {
            return;
        }
        match self.screen {
            Screen::Library => {
                self.lib_scroll = (self.lib_scroll - notches * 90.0).clamp(0.0, self.lib_max_scroll);
            }
            Screen::Reader => {
                if self.panel != Panel::None {
                    self.sheet_scroll = (self.sheet_scroll - notches * 70.0).clamp(0.0, self.sheet_max_scroll);
                } else {
                    let s = &self.store.settings;
                    let line = s.font_size * s.line_height;
                    if let Some(r) = &mut self.reader {
                        r.scroll -= notches * line * 3.0;
                    }
                    self.clamp_scroll();
                    self.persist_progress();
                }
            }
        }
    }

    fn on_key(&mut self, vk: u32) {
        const VK_LEFT: u32 = 0x25;
        const VK_UP: u32 = 0x26;
        const VK_RIGHT: u32 = 0x27;
        const VK_DOWN: u32 = 0x28;
        const VK_PRIOR: u32 = 0x21;
        const VK_NEXT: u32 = 0x22;
        const VK_HOME: u32 = 0x24;
        const VK_END: u32 = 0x23;
        const VK_ESCAPE: u32 = 0x1B;
        const VK_SPACE: u32 = 0x20;
        const VK_ADD: u32 = 0x6B;
        const VK_OEM_PLUS: u32 = 0xBB;
        const VK_SUBTRACT: u32 = 0x6D;
        const VK_OEM_MINUS: u32 = 0xBD;
        match vk {
            VK_ESCAPE => {
                if self.confirm.is_some() {
                    self.do_action(Action::ConfirmNo);
                } else if self.panel != Panel::None {
                    self.do_action(Action::ClosePanel);
                }
            }
            _ if self.confirm.is_some() => {}
            VK_LEFT | VK_PRIOR => {
                if self.screen == Screen::Reader {
                    self.turn(-1);
                }
            }
            VK_RIGHT | VK_NEXT | VK_SPACE => {
                if self.screen == Screen::Reader {
                    self.turn(1);
                }
            }
            VK_UP => self.on_wheel(1.0),
            VK_DOWN => self.on_wheel(-1.0),
            VK_HOME => {
                if let Some(r) = &mut self.reader {
                    r.scroll = 0.0;
                    self.persist_progress();
                }
            }
            VK_END => {
                let max = self.max_scroll_reader();
                if let Some(r) = &mut self.reader {
                    r.scroll = max;
                    self.persist_progress();
                }
            }
            VK_ADD | VK_OEM_PLUS => self.do_action(Action::FontDelta(1)),
            VK_SUBTRACT | VK_OEM_MINUS => self.do_action(Action::FontDelta(-1)),
            _ => {}
        }
    }

    fn turn(&mut self, dir: i32) {
        let pad_v = self.store.settings.pad_v;
        let overlap = self.store.settings.overlap;
        let Some(r) = &mut self.reader else { return };
        let (_, _, ch) = content_rect(self.win_h, pad_v);
        let info = paging::page_info(r.scroll, r.layout.height as f64, ch as f64, overlap);
        r.scroll = if dir > 0 {
            paging::next_target(r.scroll, info.step, info.max)
        } else {
            paging::prev_target(r.scroll, info.step)
        };
        self.persist_progress();
    }

    fn import_paths(&mut self, paths: Vec<String>) {
        let mut added = 0usize;
        let mut last_err: Option<String> = None;
        for path in paths {
            let name = std::path::Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone());
            let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
            if !matches!(ext.as_str(), "fb2" | "epub" | "txt" | "text") {
                last_err = Some(format!("«{}»: поддерживаются только FB2, EPUB и TXT", name));
                continue;
            }
            if self.store.books.iter().any(|b| b.source_name == name) {
                last_err = Some(format!("«{}» уже есть в библиотеке", name));
                continue;
            }
            match self.store.import_path(&path) {
                Ok(_) => added += 1,
                Err(e) => last_err = Some(e),
            }
        }
        if added > 0 {
            self.set_toast(&plural_books(added));
        } else if let Some(e) = last_err {
            self.set_toast(&e);
        }
    }

    /// Перечитывает файл книги и перевёрстывает её, сохраняя позицию.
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
        let params = self.layout_params();
        let doc = layout_book(&book, &params, &GdiMetrics);
        let scroll = doc.scroll_for_anchor(&anchor);
        if let Some(r) = &mut self.reader {
            r.book = book;
            r.layout = doc;
            r.scroll = scroll;
        }
        self.clamp_scroll();
    }

    pub fn open_book(&mut self, idx: usize) {
        let Some(rec) = self.store.books.get(idx).cloned() else { return };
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
        let params = self.layout_params();
        let doc = layout_book(&book, &params, &GdiMetrics);
        let anchor = self.store.progress_of(&rec.id).map(|p| p.anchor).unwrap_or_default();
        let scroll = doc.scroll_for_anchor(&anchor);
        self.store.set_last_book(Some(&rec.id));
        self.need_save = true;
        self.reader = Some(Reader { book_id: rec.id, book, layout: doc, scroll });
        self.screen = Screen::Reader;
        self.panel = Panel::None;
        self.sheet_scroll = 0.0;
        self.toast = None;
        self.confirm = None;
        self.clamp_scroll();
        self.persist_progress();
    }

    fn back_to_library(&mut self) {
        self.persist_progress();
        self.reader = None;
        self.panel = Panel::None;
        self.screen = Screen::Library;
        self.sheet_scroll = 0.0;
        self.toast = None;
    }

    fn add_bookmark(&mut self) {
        let Some(r) = &self.reader else { return };
        let idx = r.layout.top_line_index(r.scroll);
        let anchor = r.layout.anchor_at(r.scroll);
        let (_, _, ch) = content_rect(self.win_h, self.store.settings.pad_v);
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
        r.scroll = r.layout.scroll_for_anchor(&anchor);
        self.clamp_scroll();
        if from_panel {
            self.panel = Panel::None;
        }
        self.persist_progress();
    }

    pub fn do_action(&mut self, a: Action) {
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
                    self.panel = Panel::None;
                    self.screen = Screen::Library;
                    self.sheet_scroll = 0.0;
                    self.set_toast("Книга закрыта, страница сброшена");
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
            Action::ClosePanel => self.panel = Panel::None,
            Action::GotoChapter(i) => self.jump(Anchor { chapter: i, block: 0, offset: 0 }, true),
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
            Action::SetFont(i) => {
                if let Some((id, _)) = FONTS.get(i) {
                    self.store.settings.font = id.to_string();
                    self.need_relayout = true;
                    self.need_save = true;
                }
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
            Action::MeasureDelta(d) => {
                let s = &mut self.store.settings;
                s.measure = (s.measure + d as f64).round().clamp(MEASURE_RANGE.0, MEASURE_RANGE.1);
                self.need_relayout = true;
                self.need_save = true;
            }
            Action::SetTheme(i) => {
                if let Some((id, _, _)) = THEMES.get(i) {
                    self.store.settings.theme = id.to_string();
                    self.need_save = true;
                }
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
            Action::InstallUpdate => {
                if let Some(info) = self.update.clone() {
                    self.store.save();
                    self.set_toast(&format!("Устанавливаю {}…", info.version));
                    if crate::update::install(&info) {
                        platform::quit_app();
                    } else {
                        self.set_toast("Не удалось установить обновление");
                    }
                }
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
