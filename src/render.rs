// Отрисовка экранов: библиотека, страница книги, панели (содержание,
// закладки, настройки), подтверждение действия, всплывающая подсказка.
// Во время отрисовки собираются области нажатий (hits) для текущего кадра.

use crate::app::*;
use crate::layout::{Anchor, FAMILY_SANS, FAMILY_SERIF};
use crate::paging::{self, PageInfo};
use crate::platform::{self, FontKey, Painter};
use crate::settings::*;
use crate::store::display_title;

use windows_sys::Win32::Graphics::Gdi::{
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
};

struct Palette {
    bg: u32,
    surface: u32,
    surface2: u32,
    text: u32,
    muted: u32,
    accent: u32,
    on_accent: u32,
    border: u32,
    overlay: u32,
}

fn palette(theme: &str) -> Palette {
    match theme {
        "sepia" => Palette {
            bg: 0xefdfbe,
            surface: 0xf9efd9,
            surface2: 0xe7d5b1,
            text: 0x33261a,
            muted: 0x6f5a44,
            accent: 0x9a3b22,
            on_accent: 0xfff8f0,
            border: 0xd2bd96,
            overlay: 0x3a2c1e,
        },
        "day" => Palette {
            bg: 0xfbfbf9,
            surface: 0xffffff,
            surface2: 0xefefec,
            text: 0x1e1e1c,
            muted: 0x6a6a64,
            accent: 0xb0452a,
            on_accent: 0xffffff,
            border: 0xe0e0da,
            overlay: 0x2a2a28,
        },
        "night" => Palette {
            bg: 0x15171b,
            surface: 0x1f2228,
            surface2: 0x2a2e37,
            text: 0xe7e2d7,
            muted: 0x9b968c,
            accent: 0xe07a55,
            on_accent: 0x17191d,
            border: 0x363b46,
            overlay: 0x050607,
        },
        _ => Palette {
            bg: 0xefe7d8,
            surface: 0xfbf6ec,
            surface2: 0xede3d0,
            text: 0x2a2119,
            muted: 0x6b5d4e,
            accent: 0x9a3b22,
            on_accent: 0xfff8f0,
            border: 0xd9ccb6,
            overlay: 0x3a3028,
        },
    }
}

fn sans(px: i32, bold: bool) -> FontKey {
    platform::font_key_for(FAMILY_SANS, px, bold, false)
}

fn serif(px: i32, bold: bool, italic: bool) -> FontKey {
    platform::font_key_for(FAMILY_SERIF, px, bold, italic)
}

fn books_count_label(n: usize, one: &str, few: &str, many: &str) -> String {
    format!("{} {}", n, plural_ru(n, one, few, many))
}

impl App {
    fn hit(&mut self, x: i32, y: i32, w: i32, h: i32, action: Action) {
        self.hits.push(Hit { rect: (x, y, w, h), action });
    }

    pub fn paint(&mut self, p: &mut Painter) {
        self.hits.clear();
        let pal = palette(&self.store.settings.theme);
        p.fill_rect(0, 0, self.win_w, self.win_h, pal.bg);
        match self.screen {
            Screen::Library => self.paint_library(p, &pal),
            Screen::Reader => self.paint_reader(p, &pal),
        }
        if let Some(conf) = self.confirm.clone() {
            let base = self.hits.len();
            self.paint_confirm(p, &pal, &conf);
            self.hits.drain(..base);
        }
        // Наведение мыши: в режиме «мышь и клавиатура» подсвечиваем элемент под курсором.
        if self.confirm.is_none() && self.mouse_mode() {
            if let Some((px, py)) = self.pointer {
                let (ix, iy) = (px.round() as i32, py.round() as i32);
                if let Some(h) = self.hits.iter().rev().find(|h| {
                    let (x, y, w, hh) = h.rect;
                    ix >= x && ix < x + w && iy >= y && iy < y + hh
                }) {
                    let (x, y, w, hh) = h.rect;
                    p.border_round_rect(x + 1, y + 1, w - 2, hh - 2, 12, pal.accent, 2);
                }
            }
        }
        if let Some(msg) = self.toast.clone() {
            self.paint_toast(p, &pal, &msg);
        }
    }

    fn paint_toast(&self, p: &Painter, pal: &Palette, msg: &str) {
        let key = sans(14, true);
        let tw = (platform::measure_text(key, msg) + 40).min(self.win_w - 24).max(120);
        let x = (self.win_w - tw) / 2;
        let y = if self.screen == Screen::Reader { self.win_h - BOTTOM_BAR_H - 52 } else { self.win_h - 56 };
        p.round_rect(x, y, tw, 38, 19, pal.text);
        p.text_box(msg, x + 14, y, tw - 28, 38, key, pal.bg, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
    }

    // ------------------------------------------------------------ библиотека

    fn paint_library(&mut self, p: &Painter, pal: &Palette) {
        let (w, h) = (self.win_w, self.win_h);
        p.text_box("MiniReader", 20, 12, w - 220, 40, serif(30, true, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
        let sub = format!("Офлайн-читалка · {}", books_count_label(self.store.books.len(), "книга", "книги", "книг"));
        p.text_box(&sub, 20, 52, w - 220, 22, sans(14, false), pal.muted, DT_SINGLELINE | DT_LEFT | DT_VCENTER);

        let bw = 156;
        let bx = w - 20 - bw;
        p.round_rect(bx, 20, bw, 44, 22, pal.accent);
        p.text_center("+ Добавить", bx, 20, bw, 44, sans(16, true), pal.on_accent);
        self.hit(bx, 20, bw, 44, Action::AddBook);

        let y0 = 92;
        let bottom = h - 16;
        let card_h = 104;
        let gap = 10;
        let header_h = 28;
        let x = 20;
        let cw = w - 40;
        let n = self.store.books.len();

        // Активные книги (открывались и не закрыты) — последние прочитанные сверху.
        let mut active: Vec<usize> = (0..n).filter(|&i| self.store.is_active(&self.store.books[i].id)).collect();
        active.sort_by_key(|&i| {
            let id = &self.store.books[i].id;
            std::cmp::Reverse(self.store.progress_of(id).map(|p| p.updated_at).unwrap_or(0))
        });
        let rest: Vec<usize> = (0..n).filter(|&i| !self.store.is_active(&self.store.books[i].id)).collect();

        // Список элементов: заголовки секций и карточки.
        enum Item {
            Header(&'static str),
            Book(usize),
        }
        let mut items: Vec<Item> = Vec::new();
        if !active.is_empty() {
            items.push(Item::Header("Активные книги"));
            for &i in &active {
                items.push(Item::Book(i));
            }
            if !rest.is_empty() {
                items.push(Item::Header("Все книги"));
            }
        }
        for &i in &rest {
            items.push(Item::Book(i));
        }
        let content_h: f64 = items
            .iter()
            .map(|it| match it {
                Item::Header(_) => header_h as f64,
                Item::Book(_) => (card_h + gap) as f64,
            })
            .sum::<f64>()
            - gap as f64;
        let content_h = content_h.max(0.0);
        self.lib_max_scroll = (content_h - (bottom - y0) as f64).max(0.0);
        self.lib_scroll = self.lib_scroll.clamp(0.0, self.lib_max_scroll);

        let clip = p.push_clip(0, y0, w, (bottom - y0).max(1));
        if n == 0 {
            let hint = "Библиотека пуста.\nНажмите «+ Добавить» или перетащите сюда файлы .fb2, .epub, .txt";
            let tw = 520.min(w - 60);
            p.text_box(hint, (w - tw) / 2, y0 + 120, tw, 120, sans(16, false), pal.muted, DT_WORDBREAK | DT_CENTER);
        } else {
            let mut y = y0 as f64 - self.lib_scroll;
            for it in items.iter() {
                match it {
                    Item::Header(title) => {
                        let ry = y.round() as i32;
                        if ry + header_h >= y0 && ry <= bottom {
                            p.text_box(title, x + 2, ry + 4, cw - 4, header_h - 4, sans(14, true), pal.muted, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
                        }
                        y += header_h as f64;
                    }
                    Item::Book(i) => {
                        let cy = y.round() as i32;
                        y += (card_h + gap) as f64;
                        if cy + card_h < y0 || cy > bottom {
                            continue;
                        }
                        self.paint_book_card(p, pal, *i, x, cy, cw, card_h);
                    }
                }
            }
        }
        p.pop_clip(clip);
    }

    fn paint_book_card(&mut self, p: &Painter, pal: &Palette, i: usize, x: i32, cy: i32, cw: i32, card_h: i32) {
        let b = self.store.books[i].clone();
        let progress = self.store.progress_of(&b.id).cloned();
        let percent = progress.as_ref().map(|pr| pr.percent).unwrap_or(0) as i32;
        let active = progress.as_ref().map(|pr| pr.active).unwrap_or(false);

        p.round_rect(x, cy, cw, card_h, 16, pal.surface);
        p.border_round_rect(x, cy, cw, card_h, 16, pal.border, 1);

        // Обложка слева: вписываем в рамку целиком, без обрезки и искажений, в цвете.
        let cov_w = 62;
        let cov_h = 84;
        let cov_x = x + 14;
        let cov_y = cy + (card_h - cov_h) / 2;
        p.round_rect(cov_x - 1, cov_y - 1, cov_w + 2, cov_h + 2, 6, pal.surface2);
        if !self.covers.contains_key(&b.id) {
            let img = platform::load_image(&self.store.cover_path(&b.id));
            self.covers.insert(b.id.clone(), img);
        }
        let mut drew_cover = false;
        if let Some(Some(img)) = self.covers.get(&b.id) {
            let iw = img.w.max(1) as f32;
            let ih = img.h.max(1) as f32;
            let scale = (cov_w as f32 / iw).min(cov_h as f32 / ih);
            let dw = (iw * scale).round().max(1.0) as i32;
            let dh = (ih * scale).round().max(1.0) as i32;
            let dx = cov_x + (cov_w - dw) / 2;
            let dy = cov_y + (cov_h - dh) / 2;
            p.draw_image(img, dx, dy, dw, dh);
            drew_cover = true;
        }
        if !drew_cover {
            let label = match b.format.as_str() {
                "fb2" => "FB2",
                "epub" => "EPUB",
                _ => "TXT",
            };
            p.text_center(label, cov_x, cov_y, cov_w, cov_h, sans(11, true), pal.accent);
        }

        let tx = cov_x + cov_w + 14;
        let right_reserve = 54;
        let tw = (cw - (tx - x) - right_reserve).max(80);
        let title = display_title(&b);
        p.text_box(&title, tx, cy + 8, tw, 30, serif(20, true, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
        let author = if b.author.trim().is_empty() { "Автор не указан" } else { b.author.trim() };
        p.text_box(author, tx, cy + 37, tw, 20, sans(14, false), pal.muted, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);

        // Строка статуса: для активной книги — номер страницы и процент.
        let badge = match b.format.as_str() {
            "fb2" => "FB2",
            "epub" => "EPUB",
            _ => "TXT",
        };
        p.round_rect(tx, cy + 68, 50, 22, 8, pal.surface2);
        p.text_center(badge, tx, cy + 68, 50, 22, sans(11, true), pal.accent);

        let status = match &progress {
            Some(pr) if pr.active => {
                format!("стр. {} из {} · {}%", pr.page.max(1), pr.pages.max(1), percent)
            }
            Some(_) if percent > 0 => format!("{}%", percent),
            _ => "Не начата".to_string(),
        };
        let status_color = if active { pal.accent } else { pal.muted };
        p.text_box(&status, tx + 58, cy + 66, (tw - 58).max(60), 24, sans(13, true), status_color, DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_END_ELLIPSIS);

        // Компактная полоса прогресса под бейджем.
        let bar_x = tx + 58;
        let bar_w = (tw - 58).max(40);
        let bar_y = cy + 84;
        p.round_rect(bar_x, bar_y, bar_w, 6, 3, pal.surface2);
        if percent > 0 {
            let fill_w = ((bar_w as f64 * percent as f64 / 100.0).round() as i32).max(6).min(bar_w);
            p.round_rect(bar_x, bar_y, fill_w, 6, 3, pal.accent);
        }

        // Кнопка удаления — заметная, в круге.
        let del_x = x + cw - 46;
        let del_y = cy + 8;
        p.round_rect(del_x, del_y, 34, 34, 17, pal.surface2);
        p.text_center("×", del_x, del_y, 34, 34, sans(22, true), pal.text);

        self.hit(x, cy, cw, card_h, Action::OpenBook(i));
        self.hit(del_x - 5, del_y - 5, 44, 44, Action::AskDelete(i));
    }

    fn paint_confirm(&mut self, p: &Painter, pal: &Palette, conf: &Confirm) {
        let (w, h) = (self.win_w, self.win_h);
        p.fill_rect(0, 0, w, h, pal.overlay);
        let (confirm_title, body, yes_label) = match conf {
            Confirm::DeleteBook(id) => {
                let title_text = self.store.book_record(id).map(display_title).unwrap_or_else(|| "эту книгу".to_string());
                ("Удалить книгу?", format!("«{}» и прогресс чтения будут удалены из библиотеки.", title_text), "Удалить")
            }
            Confirm::CloseBook => {
                let title_text = self
                    .reader
                    .as_ref()
                    .map(|r| r.book.title.clone())
                    .unwrap_or_else(|| "Книга".to_string());
                (
                    "Закрыть книгу?",
                    format!("«{}» будет закрыта: активная книга и страница сбросятся. Файл останется в библиотеке.", title_text),
                    "Закрыть",
                )
            }
        };
        let cw = 380.min(w - 40);
        let ch = 216;
        let cx = (w - cw) / 2;
        let cy = (h - ch) / 2;
        p.round_rect(cx, cy, cw, ch, 18, pal.surface);
        p.border_round_rect(cx, cy, cw, ch, 18, pal.border, 1);
        p.text_box(confirm_title, cx + 22, cy + 16, cw - 44, 30, serif(21, true, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
        p.text_box(&body, cx + 22, cy + 50, cw - 44, 92, sans(14, false), pal.muted, DT_WORDBREAK | DT_LEFT);
        let bw = (cw - 56) / 2;
        let by = cy + ch - 60;
        p.round_rect(cx + 22, by, bw, 44, 12, pal.surface2);
        p.text_center("Отмена", cx + 22, by, bw, 44, sans(15, true), pal.text);
        self.hit(cx + 22, by, bw, 44, Action::ConfirmNo);
        let bx2 = cx + 22 + bw + 12;
        p.round_rect(bx2, by, bw, 44, 12, pal.accent);
        p.text_center(yes_label, bx2, by, bw, 44, sans(15, true), pal.on_accent);
        self.hit(bx2, by, bw, 44, Action::ConfirmYes);
    }

    // ------------------------------------------------------------ читалка

    fn paint_reader(&mut self, p: &Painter, pal: &Palette) {
        let (w, h) = (self.win_w, self.win_h);
        let pad_v = self.store.settings.pad_v;
        let (ctop, cbottom, ch) = content_rect(h, pad_v);
        let _ = cbottom;

        // Страница книги (заимствование reader заканчивается в этом блоке).
        let (info, book_title) = {
            let Some(reader) = &self.reader else { return };
            let col_w = reader.layout.params.width;
            let col_x = (w - col_w) / 2;
            let y_off = ctop - reader.scroll.round() as i32;
            let start = reader.layout.top_line_index(reader.scroll);
            let clip = p.push_clip(0, ctop, w, ch);
            for line in &reader.layout.lines[start.min(reader.layout.lines.len())..] {
                let ly = line.y + y_off;
                if ly > ctop + ch {
                    break;
                }
                if ly + line.h < ctop {
                    continue;
                }
                let rel_baseline = line.baseline - line.y;
                for wd in &line.words {
                    let key = platform::font_key_for(reader.layout.params.family, wd.px, wd.style.bold, wd.style.italic);
                    let mut baseline = ly + rel_baseline;
                    if wd.style.sub {
                        baseline += wd.px / 3;
                    } else if wd.style.sup {
                        baseline -= wd.px / 4;
                    }
                    p.word_at(&wd.text, col_x + wd.x, baseline, key, pal.text);
                    if wd.style.underline {
                        p.fill_rect(col_x + wd.x, baseline + 2, wd.w, 1, pal.text);
                    }
                    if wd.style.strike {
                        p.fill_rect(col_x + wd.x, baseline - wd.px / 3, wd.w, 1, pal.text);
                    }
                }
            }
            p.pop_clip(clip);
            let info = paging::page_info(reader.scroll, reader.layout.height as f64, ch as f64, self.store.settings.overlap);
            (info, reader.book.title.clone())
        };

        let show_panels = self.store.settings.panels || self.store.settings.zones == "buttons";
        let panel_open = self.panel != Panel::None;

        // Верхняя панель.
        if show_panels {
            p.fill_rect(0, 0, w, TOP_BAR_H, pal.surface);
            p.fill_rect(0, TOP_BAR_H - 1, w, 1, pal.border);
            p.round_rect(8, 8, 150, 40, 12, pal.surface2);
            p.text_center("← Библиотека", 8, 8, 150, 40, sans(15, true), pal.text);
            self.hit(8, 8, 150, 40, Action::BackToLibrary);

            let buttons: [(&str, i32, Panel, Action); 3] = [
                ("Закладки", 106, Panel::Bookmarks, Action::OpenPanel(Panel::Bookmarks)),
                ("Содержание", 122, Panel::Toc, Action::OpenPanel(Panel::Toc)),
                ("Настройки", 114, Panel::Settings, Action::OpenPanel(Panel::Settings)),
            ];
            let total = 106 + 8 + 122 + 8 + 114;
            let mut bx = w - 8 - total;
            let title_space = bx - 8 - 166;
            if title_space > 100 {
                let title = book_title.clone();
                p.text_box(&title, 166, 8, title_space, 40, sans(15, false), pal.muted, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            }
            for (label, bw, panel, action) in buttons {
                let active = self.panel == panel;
                let (bg, fg) = if active { (pal.accent, pal.on_accent) } else { (pal.surface2, pal.text) };
                p.round_rect(bx, 8, bw, 40, 12, bg);
                p.text_center(label, bx, 8, bw, 40, sans(15, active), fg);
                self.hit(bx, 8, bw, 40, action);
                bx += bw + 8;
            }
        }

        // Нижняя панель: статус и крупные кнопки.
        let by0 = h - BOTTOM_BAR_H;
        p.fill_rect(0, by0, w, BOTTOM_BAR_H, pal.surface);
        p.fill_rect(0, by0, w, 1, pal.border);
        let status = format!("Страница {} из {} · {}%", info.page, info.pages, info.percent);
        p.text_box(&status, 0, by0 + 4, w, 20, sans(13, false), pal.muted, DT_SINGLELINE | DT_VCENTER | DT_CENTER);

        let pad = 12;
        let gap = 10;
        let btn_h = 44;
        let btn_y = by0 + 28;
        let bw = (w - 2 * pad - gap) / 2;
        let prev_enabled = !info.at_start;
        let next_enabled = !info.at_end;

        let (bg, fg) = if prev_enabled { (pal.surface2, pal.text) } else { (pal.surface2, pal.muted) };
        p.round_rect(pad, btn_y, bw, btn_h, 14, bg);
        p.text_center("‹ Назад", pad, btn_y, bw, btn_h, sans(18, true), fg);
        self.hit(pad, btn_y, bw, btn_h, Action::PrevPage);

        let nx = pad + bw + gap;
        let (bg, fg) = if next_enabled { (pal.accent, pal.on_accent) } else { (pal.surface2, pal.muted) };
        p.round_rect(nx, btn_y, bw, btn_h, 14, bg);
        p.text_center("Вперёд ›", nx, btn_y, bw, btn_h, sans(18, true), fg);
        self.hit(nx, btn_y, bw, btn_h, Action::NextPage);

        // Широкие зоны касания обрабатываются в pointer_up как клик мимо кнопок.

        if panel_open {
            self.paint_sheet(p, pal, &info);
        }
    }

    // ------------------------------------------------------------ панели

    fn paint_sheet(&mut self, p: &Painter, pal: &Palette, info: &PageInfo) {
        let (w, h) = (self.win_w, self.win_h);
        let sx = 12;
        let sy = TOP_BAR_H + 6;
        let sw = w - 24;
        let sh = h - TOP_BAR_H - BOTTOM_BAR_H - 12;
        if sh < 80 {
            return;
        }
        p.round_rect(sx, sy, sw, sh, 18, pal.surface);
        p.border_round_rect(sx, sy, sw, sh, 18, pal.border, 1);

        let title = match self.panel {
            Panel::Toc => "Содержание",
            Panel::Bookmarks => "Закладки",
            Panel::Settings => "Настройки",
            Panel::None => "",
        };
        p.text_box(title, sx + 20, sy + 8, sw - 150, 42, serif(21, true, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
        p.round_rect(sx + sw - 112, sy + 10, 96, 38, 12, pal.surface2);
        p.text_center("Готово", sx + sw - 112, sy + 10, 96, 38, sans(15, true), pal.text);
        self.hit(sx + sw - 112, sy + 10, 96, 38, Action::ClosePanel);

        let rx = sx + 12;
        let rw = sw - 24;
        let rows_top = sy + 58;
        let rows_h = (sh - 58 - 10).max(20);

        match self.panel {
            Panel::Toc => self.paint_toc(p, pal, rx, rows_top, rw, rows_h),
            Panel::Bookmarks => self.paint_bookmarks(p, pal, rx, rows_top, rw, rows_h),
            Panel::Settings => self.paint_settings(p, pal, rx, rows_top, rw, rows_h),
            Panel::None => {}
        }
        let _ = info;
    }

    fn paint_toc(&mut self, p: &Painter, pal: &Palette, rx: i32, rows_top: i32, rw: i32, rows_h: i32) {
        let Some(reader) = &self.reader else { return };
        let chapters: Vec<String> = reader
            .book
            .chapters
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let t = c.title.trim();
                if t.is_empty() {
                    format!("Глава {}", i + 1)
                } else {
                    t.to_string()
                }
            })
            .collect();
        let cur = self.current_chapter_pub();
        let row_h = 50;
        let content_h = chapters.len() as f64 * row_h as f64;
        self.sheet_max_scroll = (content_h - rows_h as f64).max(0.0);
        self.sheet_scroll = self.sheet_scroll.clamp(0.0, self.sheet_max_scroll);

        let clip = p.push_clip(rx, rows_top, rw, rows_h);
        for (i, title) in chapters.iter().enumerate() {
            let ry = rows_top + (i as f64 * row_h as f64 - self.sheet_scroll).round() as i32;
            if ry + row_h < rows_top || ry > rows_top + rows_h {
                continue;
            }
            let active = i == cur;
            if active {
                p.round_rect(rx, ry, rw, row_h - 4, 12, pal.surface2);
                p.fill_rect(rx, ry + 12, 4, row_h - 28, pal.accent);
            }
            let key = sans(16, active);
            let color = if active { pal.accent } else { pal.text };
            p.text_box(title, rx + 18, ry, rw - 34, row_h - 4, key, color, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            if ry >= rows_top && ry + row_h - 4 <= rows_top + rows_h {
                self.hit(rx, ry, rw, row_h - 4, Action::GotoChapter(i));
            }
        }
        p.pop_clip(clip);
    }

    fn paint_bookmarks(&mut self, p: &Painter, pal: &Palette, rx: i32, rows_top: i32, rw: i32, rows_h: i32) {
        let Some(reader) = &self.reader else { return };
        let marks: Vec<crate::store::Bookmark> = self.store.bookmarks_of(&reader.book_id).to_vec();
        let add_h: i32 = 48;
        let hint_h: i32 = if marks.is_empty() { 70 } else { 0 };
        let mark_h: i32 = 78;
        let content_h = (add_h + 10 + hint_h) as f64 + (marks.len() * mark_h as usize) as f64;
        self.sheet_max_scroll = (content_h - rows_h as f64).max(0.0);
        self.sheet_scroll = self.sheet_scroll.clamp(0.0, self.sheet_max_scroll);

        let clip = p.push_clip(rx, rows_top, rw, rows_h);

        let add_y = rows_top - self.sheet_scroll.round() as i32;
        if add_y + add_h >= rows_top && add_y <= rows_top + rows_h {
            p.round_rect(rx, add_y, rw, add_h, 14, pal.accent);
            p.text_center("+ Добавить закладку", rx, add_y, rw, add_h, sans(16, true), pal.on_accent);
            self.hit(rx, add_y, rw, add_h, Action::AddBookmark);
        }

        let mut y = rows_top + add_h + 10 - self.sheet_scroll.round() as i32;
        if marks.is_empty() {
            if y + hint_h >= rows_top && y <= rows_top + rows_h {
                let hint = "Закладок пока нет.\nДобавьте закладку с текущей страницы — она запомнит цитату и место.";
                p.text_box(hint, rx + 6, y + 4, rw - 12, hint_h, sans(14, false), pal.muted, DT_WORDBREAK | DT_LEFT);
            }
        } else {
            for (i, m) in marks.iter().enumerate() {
                if y + mark_h >= rows_top && y <= rows_top + rows_h {
                    p.round_rect(rx, y, rw, mark_h - 6, 12, pal.surface2);
                    let quote = if m.quote.trim().is_empty() { "Без цитаты" } else { m.quote.trim() };
                    p.text_box(quote, rx + 14, y + 8, rw - 74, 42, sans(15, false), pal.text, DT_WORDBREAK | DT_LEFT | DT_END_ELLIPSIS);
                    p.text_box(&format!("{}% книги", m.percent), rx + 14, y + 48, 200, 18, sans(12, true), pal.accent, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
                    p.text_center("×", rx + rw - 54, y + 14, 46, 46, sans(24, false), pal.muted);
                    if y >= rows_top && y + mark_h - 6 <= rows_top + rows_h {
                        self.hit(rx, y, rw, mark_h - 6, Action::JumpBookmark(i));
                        self.hit(rx + rw - 54, y + 14, 46, 46, Action::DeleteBookmark(i));
                    }
                }
                y += mark_h;
            }
        }
        p.pop_clip(clip);
    }

    fn chip(&mut self, p: &Painter, pal: &Palette, x: i32, y: i32, w: i32, h: i32, label: &str, selected: bool, enabled: bool, action: Action) {
        let (bg, fg) = if selected {
            (pal.accent, pal.on_accent)
        } else {
            (pal.surface2, if enabled { pal.text } else { pal.muted })
        };
        p.round_rect(x, y, w, h, 10, bg);
        p.text_box(label, x + 4, y, w - 8, h, sans(14, selected), fg, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
        if enabled {
            self.hit(x, y, w, h, action);
        }
    }

    fn chip_nohit(&self, p: &Painter, pal: &Palette, x: i32, y: i32, w: i32, h: i32, label: &str, selected: bool) {
        let (bg, fg) = if selected { (pal.accent, pal.on_accent) } else { (pal.surface2, pal.text) };
        p.round_rect(x, y, w, h, 10, bg);
        p.text_box(label, x + 4, y, w - 8, h, sans(14, selected), fg, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
    }

    #[allow(clippy::too_many_arguments)]
    fn stepper(&mut self, p: &Painter, pal: &Palette, x: i32, y: i32, w: i32, h: i32, value: &str, dec: Action, inc: Action, dec_enabled: bool, inc_enabled: bool) {
        let bw = 42;
        let vw = (w - 2 * bw - 12).max(40);
        p.round_rect(x, y, bw, h, 10, pal.surface2);
        p.text_center("−", x, y, bw, h, sans(20, true), if dec_enabled { pal.text } else { pal.muted });
        self.hit(x, y, bw, h, dec);
        p.text_box(value, x + bw + 6, y, vw, h, sans(16, true), if dec_enabled || inc_enabled { pal.text } else { pal.muted }, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        let x2 = x + bw + 6 + vw + 6;
        p.round_rect(x2, y, bw, h, 10, pal.surface2);
        p.text_center("+", x2, y, bw, h, sans(20, true), if inc_enabled { pal.text } else { pal.muted });
        self.hit(x2, y, bw, h, inc);
    }

    fn stepper_nohit(&self, p: &Painter, pal: &Palette, x: i32, y: i32, w: i32, h: i32, value: &str) {
        let bw = 42;
        let vw = (w - 2 * bw - 12).max(40);
        p.round_rect(x, y, bw, h, 10, pal.surface2);
        p.text_center("−", x, y, bw, h, sans(20, true), pal.text);
        p.text_box(value, x + bw + 6, y, vw, h, sans(16, true), pal.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        let x2 = x + bw + 6 + vw + 6;
        p.round_rect(x2, y, bw, h, 10, pal.surface2);
        p.text_center("+", x2, y, bw, h, sans(20, true), pal.text);
    }

    fn paint_settings(&mut self, p: &Painter, pal: &Palette, rx: i32, rows_top: i32, rw: i32, rows_h: i32) {
        let s = self.store.settings.clone();
        let rows: [(&str, u8); 17] = [
            ("Шрифт", 0),
            ("Размер шрифта", 1),
            ("Межстрочный интервал", 2),
            ("Ширина полосы", 3),
            ("Боковые поля", 4),
            ("Отступы сверху и снизу", 5),
            ("Тема", 6),
            ("Перекрытие страниц", 7),
            ("Выравнивать по ширине", 8),
            ("Переносы слов", 9),
            ("Автоформатирование текста", 10),
            ("Зоны касания", 11),
            ("Панели при открытии", 12),
            ("Закрыть книгу и сбросить страницу", 13),
            ("Режим ввода", 14),
            ("Автообновление", 15),
            ("Обновления", 16),
        ];
        let row_h = 48;
        let close_row_h = 62;
        let content_h = (rows.len() - 1) as f64 * row_h as f64 + close_row_h as f64 + 6.0;
        self.sheet_max_scroll = (content_h - rows_h as f64).max(0.0);
        self.sheet_scroll = self.sheet_scroll.clamp(0.0, self.sheet_max_scroll);

        let label_w = 190;
        let x1 = rx + label_w + 6;
        let x2 = rx + rw - 10;
        let cw = (x2 - x1).max(120);
        let ch = 36;

        let clip = p.push_clip(rx, rows_top, rw, rows_h);
        let mut ry = rows_top - self.sheet_scroll.round() as i32;
        for (label, kind) in rows.iter() {
            let rh = if *kind == 13 { close_row_h } else { row_h };
            if ry + rh >= rows_top && ry <= rows_top + rows_h {
                let visible = ry >= rows_top && ry + rh <= rows_top + rows_h;
                if *kind == 13 {
                    let bwid = (cw - 20).min(300).max(140);
                    let bx = x1;
                    let by = ry + (rh - 40) / 2;
                    p.round_rect(bx, by, bwid, 40, 12, pal.surface2);
                    p.text_box("Закрыть книгу…", bx, by, bwid, 40, sans(15, true), pal.accent, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                    if visible {
                        self.hit(bx, by, bwid, 40, Action::AskCloseBook);
                    }
                } else {
                    p.text_box(label, rx + 12, ry, label_w, row_h, sans(15, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
                    p.fill_rect(rx + 12, ry + row_h - 1, rw - 24, 1, pal.border);
                    let cy = ry + (row_h - ch) / 2;
                    match kind {
                        0 => {
                            let cwid = (cw - 8) / 2;
                            for (fi, (_, flabel)) in FONTS.iter().enumerate() {
                                let sel = s.font == FONTS[fi].0;
                                let fx = x1 + fi as i32 * (cwid + 8);
                                if visible {
                                    self.chip(p, pal, fx, cy, cwid, ch, flabel, sel, true, Action::SetFont(fi));
                                } else {
                                    self.chip_nohit(p, pal, fx, cy, cwid, ch, flabel, sel);
                                }
                            }
                        }
                        1 => {
                            let val = format!("{}", s.font_size.round() as i32);
                            let dec_en = s.font_size > FONT_SIZE_RANGE.0;
                            let inc_en = s.font_size < FONT_SIZE_RANGE.1;
                            if visible {
                                self.stepper(p, pal, x1, cy, cw, ch, &val, Action::FontDelta(-1), Action::FontDelta(1), dec_en, inc_en);
                            } else {
                                self.stepper_nohit(p, pal, x1, cy, cw, ch, &val);
                            }
                        }
                        2 => {
                            let val = format!("{:.2}", s.line_height);
                            let dec_en = s.line_height > LINE_HEIGHT_RANGE.0 + 1e-6;
                            let inc_en = s.line_height < LINE_HEIGHT_RANGE.1 - 1e-6;
                            if visible {
                                self.stepper(p, pal, x1, cy, cw, ch, &val, Action::LineHeightDelta(-1), Action::LineHeightDelta(1), dec_en, inc_en);
                            } else {
                                self.stepper_nohit(p, pal, x1, cy, cw, ch, &val);
                            }
                        }
                        3 => {
                            let val = format!("{}", s.measure.round() as i32);
                            let dec_en = s.measure > MEASURE_RANGE.0;
                            let inc_en = s.measure < MEASURE_RANGE.1;
                            if visible {
                                self.stepper(p, pal, x1, cy, cw, ch, &val, Action::MeasureDelta(-2), Action::MeasureDelta(2), dec_en, inc_en);
                            } else {
                                self.stepper_nohit(p, pal, x1, cy, cw, ch, &val);
                            }
                        }
                        4 => {
                            let val = format!("{}", s.margin_x.round() as i32);
                            let dec_en = s.margin_x > MARGIN_X_RANGE.0;
                            let inc_en = s.margin_x < MARGIN_X_RANGE.1;
                            if visible {
                                self.stepper(p, pal, x1, cy, cw, ch, &val, Action::MarginDelta(-4), Action::MarginDelta(4), dec_en, inc_en);
                            } else {
                                self.stepper_nohit(p, pal, x1, cy, cw, ch, &val);
                            }
                        }
                        5 => {
                            let val = format!("{}", s.pad_v.round() as i32);
                            let dec_en = s.pad_v > PAD_V_RANGE.0;
                            let inc_en = s.pad_v < PAD_V_RANGE.1;
                            if visible {
                                self.stepper(p, pal, x1, cy, cw, ch, &val, Action::PadDelta(-4), Action::PadDelta(4), dec_en, inc_en);
                            } else {
                                self.stepper_nohit(p, pal, x1, cy, cw, ch, &val);
                            }
                        }
                        6 => {
                            let labels = ["Бумага", "Сепия", "День", "Ночь"];
                            let cwid = (cw - 3 * 6) / 4;
                            for (ti, tlabel) in labels.iter().enumerate() {
                                let sel = s.theme == THEMES[ti].0;
                                let tx = x1 + ti as i32 * (cwid + 6);
                                if visible {
                                    self.chip(p, pal, tx, cy, cwid, ch, tlabel, sel, true, Action::SetTheme(ti));
                                } else {
                                    self.chip_nohit(p, pal, tx, cy, cwid, ch, tlabel, sel);
                                }
                            }
                        }
                        7 => {
                            let labels = ["0%", "5%", "10%", "15%", "20%"];
                            let cwid = (cw - 4 * 6) / 5;
                            for (oi, olabel) in labels.iter().enumerate() {
                                let sel = (s.overlap - OVERLAPS[oi]).abs() < 1e-9;
                                let ox = x1 + oi as i32 * (cwid + 6);
                                if visible {
                                    self.chip(p, pal, ox, cy, cwid, ch, olabel, sel, true, Action::SetOverlap(oi));
                                } else {
                                    self.chip_nohit(p, pal, ox, cy, cwid, ch, olabel, sel);
                                }
                            }
                        }
                        8 => {
                            let label = if s.justify { "Вкл" } else { "Выкл" };
                            let bwid = 96.min(cw);
                            if visible {
                                self.chip(p, pal, x1, cy, bwid, ch, label, s.justify, true, Action::ToggleJustify);
                            } else {
                                self.chip_nohit(p, pal, x1, cy, bwid, ch, label, s.justify);
                            }
                        }
                        9 => {
                            let label = if s.hyphens { "Вкл" } else { "Выкл" };
                            let bwid = 96.min(cw);
                            if visible {
                                self.chip(p, pal, x1, cy, bwid, ch, label, s.hyphens, true, Action::ToggleHyphens);
                            } else {
                                self.chip_nohit(p, pal, x1, cy, bwid, ch, label, s.hyphens);
                            }
                        }
                        10 => {
                            let label = if s.autoformat { "Вкл" } else { "Выкл" };
                            let bwid = 96.min(cw);
                            if visible {
                                self.chip(p, pal, x1, cy, bwid, ch, label, s.autoformat, true, Action::ToggleAutoformat);
                            } else {
                                self.chip_nohit(p, pal, x1, cy, bwid, ch, label, s.autoformat);
                            }
                        }
                        11 => {
                            let labels = ["Широкие зоны", "Только кнопки"];
                            let cwid = (cw - 8) / 2;
                            for (zi, zlabel) in labels.iter().enumerate() {
                                let sel = s.zones == ZONES[zi].0;
                                let zx = x1 + zi as i32 * (cwid + 8);
                                if visible {
                                    self.chip(p, pal, zx, cy, cwid, ch, zlabel, sel, true, Action::SetZones(zi));
                                } else {
                                    self.chip_nohit(p, pal, zx, cy, cwid, ch, zlabel, sel);
                                }
                            }
                        }
                        12 => {
                            let label = if s.panels { "Вкл" } else { "Выкл" };
                            let bwid = 96.min(cw);
                            if visible {
                                self.chip(p, pal, x1, cy, bwid, ch, label, s.panels, true, Action::TogglePanelsDefault);
                            } else {
                                self.chip_nohit(p, pal, x1, cy, bwid, ch, label, s.panels);
                            }
                        }
                        14 => {
                            let cwid = (cw - 2 * 6) / 3;
                            for (ii, (_, ilabel)) in INPUTS.iter().enumerate() {
                                let sel = s.input == INPUTS[ii].0;
                                let ix = x1 + ii as i32 * (cwid + 6);
                                if visible {
                                    self.chip(p, pal, ix, cy, cwid, ch, ilabel, sel, true, Action::SetInput(ii));
                                } else {
                                    self.chip_nohit(p, pal, ix, cy, cwid, ch, ilabel, sel);
                                }
                            }
                        }
                        15 => {
                            let label = if s.updates { "Вкл" } else { "Выкл" };
                            let bwid = 96.min(cw);
                            if visible {
                                self.chip(p, pal, x1, cy, bwid, ch, label, s.updates, true, Action::ToggleUpdates);
                            } else {
                                self.chip_nohit(p, pal, x1, cy, bwid, ch, label, s.updates);
                            }
                        }
                        _ => {
                            let (label, action) = match &self.update {
                                Some(info) => (format!("Установить версию {}", info.version), Action::InstallUpdate),
                                None => ("Проверить обновления".to_string(), Action::CheckUpdates),
                            };
                            let bwid = (cw - 20).min(300).max(140);
                            p.round_rect(x1, cy, bwid, ch, 10, pal.surface2);
                            p.text_box(&label, x1, cy, bwid, ch, sans(14, true), pal.accent, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
                            if visible {
                                self.hit(x1, cy, bwid, ch, action);
                            }
                        }
                    }
                }
            }
            ry += rh;
        }
        p.pop_clip(clip);
    }
}

#[allow(dead_code)]
fn _unused(_: Anchor, _: FontKey) {}
