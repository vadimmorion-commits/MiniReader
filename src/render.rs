// Редизайн интерфейса MiniReader:
// - Единые токены UiTokens (сенсор ≥ 48–56px, мышь компактнее + hover/pressed/hand cursor)
// - 8 тем × 4 синхронных оттенка фона и текста (32 пары, контраст WCAG AAA ≥ 7:1)
// - 18 слотов иконок assets/icons/<name>.png (GDI+ ColorMatrix) + чёткие GDI-фолбэки
// - Адаптивная вёрстка для ширины 460–1920px и DPI 100%/175%/200% (без обрезания правого края)
// - Баннер обновления в библиотеке и подтверждение установки

use crate::app::*;
use crate::layout::{Anchor, FAMILY_SANS, FAMILY_SERIF};
use crate::paging::{self, PageInfo};
use crate::platform::{self, FontKey, Painter};
use crate::settings::*;
use crate::store::display_title;

use windows_sys::Win32::Graphics::Gdi::{
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
};

struct Palette {
    bg: u32,
    surface: u32,
    surface2: u32,
    hover: u32,
    pressed: u32,
    text: u32,
    muted: u32,
    accent: u32,
    accent_soft: u32,
    on_accent: u32,
    border: u32,
    overlay: u32,
    danger: u32,
}

/// Перенос текста по словам под заданную ширину (логические px).
fn wrap_text(key: FontKey, text: &str, width: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if cur.is_empty() || platform::measure_text(key, &cand) <= width {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Подпись масштаба PDF/DjVu: 100% — страница по ширине области чтения.
fn pdf_zoom_label(s: &crate::settings::Settings) -> String {
    if s.pdf_fit_page {
        "Целиком".to_string()
    } else {
        format!("{}%", (s.pdf_zoom * 100.0).round() as i32)
    }
}

fn palette(theme: &str, shade: u8) -> Palette {
    match theme {
        "sepia" => match shade {
            0 => Palette {
            bg: 0xead9b7,
            surface: 0xf4e8ce,
            surface2: 0xdec89e,
            hover: 0xd4bd90,
            pressed: 0xc6ac7c,
            text: 0x2e2115,
            muted: 0x5a4630,
            accent: 0x8b321a,
            accent_soft: 0xe8cfb8,
            on_accent: 0xfff8ee,
            border: 0xcbb388,
            overlay: 0x302317,
            danger: 0x9b2c2c,
        },
            1 => Palette {
            bg: 0xf0e2c4,
            surface: 0xf8eed8,
            surface2: 0xe4d2ae,
            hover: 0xdac59c,
            pressed: 0xceb689,
            text: 0x332517,
            muted: 0x5e4a34,
            accent: 0x8d361d,
            accent_soft: 0xecd6c0,
            on_accent: 0xfff9f0,
            border: 0xd4bf97,
            overlay: 0x302418,
            danger: 0x9b2c2c,
        },
            2 => Palette {
            bg: 0xe0c99e,
            surface: 0xecdaac,
            surface2: 0xd3b886,
            hover: 0xc8aa74,
            pressed: 0xba9a62,
            text: 0x24180d,
            muted: 0x4e3b26,
            accent: 0x7c2a14,
            accent_soft: 0xdfc1a3,
            on_accent: 0xfff7ec,
            border: 0xbe9f6b,
            overlay: 0x281c11,
            danger: 0x8f2424,
        },
            _ => Palette {
            bg: 0xe6d3ae,
            surface: 0xf1e2c4,
            surface2: 0xd8c092,
            hover: 0xceb483,
            pressed: 0xc0a36f,
            text: 0x1c130b,
            muted: 0x4b3926,
            accent: 0x7a2813,
            accent_soft: 0xe2c6ad,
            on_accent: 0xffffff,
            border: 0xc4aa7b,
            overlay: 0x241a10,
            danger: 0x8d2323,
        },
        },
        "day" => match shade {
            0 => Palette {
            bg: 0xf8f8f6,
            surface: 0xffffff,
            surface2: 0xecece8,
            hover: 0xe2e2dc,
            pressed: 0xd5d5ce,
            text: 0x1a1a18,
            muted: 0x575752,
            accent: 0x9e381e,
            accent_soft: 0xf5e5e0,
            on_accent: 0xffffff,
            border: 0xdcdcd6,
            overlay: 0x242422,
            danger: 0xb42318,
        },
            1 => Palette {
            bg: 0xedeeeb,
            surface: 0xf6f7f5,
            surface2: 0xe1e3df,
            hover: 0xd6d9d3,
            pressed: 0xc9cdc6,
            text: 0x20211f,
            muted: 0x525550,
            accent: 0x8f341d,
            accent_soft: 0xece0dc,
            on_accent: 0xffffff,
            border: 0xcfd2cc,
            overlay: 0x232422,
            danger: 0xa92218,
        },
            2 => Palette {
            bg: 0xf2f5f8,
            surface: 0xfafbfd,
            surface2: 0xe4eaf0,
            hover: 0xd7e0e9,
            pressed: 0xc8d4e0,
            text: 0x182028,
            muted: 0x4e5a66,
            accent: 0x255686,
            accent_soft: 0xdfeaf4,
            on_accent: 0xffffff,
            border: 0xcfd9e3,
            overlay: 0x1c242c,
            danger: 0xb42318,
        },
            _ => Palette {
            bg: 0xffffff,
            surface: 0xf9f9f9,
            surface2: 0xececec,
            hover: 0xe1e1e1,
            pressed: 0xd4d4d4,
            text: 0x111111,
            muted: 0x4d4d4d,
            accent: 0x963016,
            accent_soft: 0xf7e3dd,
            on_accent: 0xffffff,
            border: 0xd8d8d8,
            overlay: 0x191919,
            danger: 0xb42318,
        },
        },
        "sage" => match shade {
            0 => Palette {
            bg: 0xe4ece3,
            surface: 0xeff5ee,
            surface2: 0xd5e1d4,
            hover: 0xc8d7c6,
            pressed: 0xb9ccb7,
            text: 0x1d2920,
            muted: 0x495a4c,
            accent: 0x2b6242,
            accent_soft: 0xd4e6d9,
            on_accent: 0xf8fcf9,
            border: 0xc1d1bf,
            overlay: 0x1f2a21,
            danger: 0xa62d27,
        },
            1 => Palette {
            bg: 0xedf3ec,
            surface: 0xf6faf5,
            surface2: 0xdfe9de,
            hover: 0xd2dfd0,
            pressed: 0xc3d4c1,
            text: 0x202e24,
            muted: 0x4d5f51,
            accent: 0x2c6544,
            accent_soft: 0xdcece0,
            on_accent: 0xffffff,
            border: 0xcbd9c9,
            overlay: 0x202b22,
            danger: 0xa62d27,
        },
            2 => Palette {
            bg: 0xd6e2d4,
            surface: 0xe4ede2,
            surface2: 0xc5d5c2,
            hover: 0xb7cbb4,
            pressed: 0xa7bea4,
            text: 0x172219,
            muted: 0x405143,
            accent: 0x245638,
            accent_soft: 0xc6dccb,
            on_accent: 0xf7fcf8,
            border: 0xb1c4ae,
            overlay: 0x19241b,
            danger: 0x9e2a24,
        },
            _ => Palette {
            bg: 0xe6ede5,
            surface: 0xf2f7f1,
            surface2: 0xd7e2d5,
            hover: 0xc9d7c7,
            pressed: 0xbacbb8,
            text: 0x111a13,
            muted: 0x3f4f42,
            accent: 0x1e5133,
            accent_soft: 0xd2e5d7,
            on_accent: 0xffffff,
            border: 0xc0d0be,
            overlay: 0x162018,
            danger: 0xa12620,
        },
        },
        "dusk" => match shade {
            0 => Palette {
            bg: 0x25272b,
            surface: 0x2f3237,
            surface2: 0x3a3e45,
            hover: 0x454a52,
            pressed: 0x505660,
            text: 0xe4e2dc,
            muted: 0xa8a7a2,
            accent: 0xdf855e,
            accent_soft: 0x43312a,
            on_accent: 0x181615,
            border: 0x474c54,
            overlay: 0x121315,
            danger: 0xe3746d,
        },
            1 => Palette {
            bg: 0x2b2826,
            surface: 0x35312e,
            surface2: 0x413c38,
            hover: 0x4d4742,
            pressed: 0x59524c,
            text: 0xe8e0d5,
            muted: 0xb2a89c,
            accent: 0xe38961,
            accent_soft: 0x49352b,
            on_accent: 0x1a1614,
            border: 0x4f4944,
            overlay: 0x141211,
            danger: 0xe3746d,
        },
            2 => Palette {
            bg: 0x2c3036,
            surface: 0x363b42,
            surface2: 0x414750,
            hover: 0x4d545e,
            pressed: 0x59616d,
            text: 0xdce1e6,
            muted: 0xa4abb4,
            accent: 0x82b1df,
            accent_soft: 0x2e3b4a,
            on_accent: 0x12161b,
            border: 0x4e5560,
            overlay: 0x131518,
            danger: 0xe57973,
        },
            _ => Palette {
            bg: 0x1d1f23,
            surface: 0x26292e,
            surface2: 0x31353b,
            hover: 0x3c4149,
            pressed: 0x474d57,
            text: 0xeceae4,
            muted: 0xa7a9ad,
            accent: 0xe28862,
            accent_soft: 0x3d2b24,
            on_accent: 0x151413,
            border: 0x3e434b,
            overlay: 0x0d0e10,
            danger: 0xe4726b,
        },
        },
        "night" => match shade {
            0 => Palette {
            bg: 0x171513,
            surface: 0x211e1b,
            surface2: 0x2d2925,
            hover: 0x38332d,
            pressed: 0x443e37,
            text: 0xe6ddd0,
            muted: 0xa89e90,
            accent: 0xdf7b57,
            accent_soft: 0x35251f,
            on_accent: 0x171513,
            border: 0x3b352f,
            overlay: 0x080706,
            danger: 0xe06c65,
        },
            1 => Palette {
            bg: 0x151618,
            surface: 0x1f2023,
            surface2: 0x2a2c30,
            hover: 0x35383d,
            pressed: 0x41444a,
            text: 0xe1e3e6,
            muted: 0xa0a4aa,
            accent: 0x7dace0,
            accent_soft: 0x222f3d,
            on_accent: 0x101318,
            border: 0x36393f,
            overlay: 0x070809,
            danger: 0xe2716b,
        },
            2 => Palette {
            bg: 0x121822,
            surface: 0x1b2331,
            surface2: 0x253042,
            hover: 0x303d54,
            pressed: 0x3b4b66,
            text: 0xdde5f0,
            muted: 0x99a7ba,
            accent: 0x7ab0e8,
            accent_soft: 0x203247,
            on_accent: 0x0e141d,
            border: 0x313f54,
            overlay: 0x06090d,
            danger: 0xe67770,
        },
            _ => Palette {
            bg: 0x1b1917,
            surface: 0x25221f,
            surface2: 0x312d29,
            hover: 0x3c3732,
            pressed: 0x48423c,
            text: 0xcfc5b7,
            muted: 0x9d9385,
            accent: 0xd67b58,
            accent_soft: 0x362721,
            on_accent: 0x181513,
            border: 0x3e3832,
            overlay: 0x0a0908,
            danger: 0xdb6f68,
        },
        },
        "amber" => match shade {
            0 => Palette {
            bg: 0x18120c,
            surface: 0x221a12,
            surface2: 0x2f2419,
            hover: 0x3b2d20,
            pressed: 0x473627,
            text: 0xebc999,
            muted: 0xb8986e,
            accent: 0xe89b4c,
            accent_soft: 0x3a2816,
            on_accent: 0x18110a,
            border: 0x423222,
            overlay: 0x090603,
            danger: 0xe27462,
        },
            1 => Palette {
            bg: 0x1f1710,
            surface: 0x2a2016,
            surface2: 0x372a1e,
            hover: 0x443425,
            pressed: 0x513f2d,
            text: 0xf0d5ac,
            muted: 0xbc9f77,
            accent: 0xeca052,
            accent_soft: 0x422e1a,
            on_accent: 0x1a120b,
            border: 0x4b3a29,
            overlay: 0x0c0805,
            danger: 0xe47866,
        },
            2 => Palette {
            bg: 0x140f0a,
            surface: 0x1e1710,
            surface2: 0x2a2017,
            hover: 0x36291d,
            pressed: 0x423324,
            text: 0xd9b07c,
            muted: 0xa8855a,
            accent: 0xdf9144,
            accent_soft: 0x342414,
            on_accent: 0x140e08,
            border: 0x3b2d1f,
            overlay: 0x060402,
            danger: 0xdc6f5d,
        },
            _ => Palette {
            bg: 0x120d08,
            surface: 0x1c150e,
            surface2: 0x281f15,
            hover: 0x34281b,
            pressed: 0x413222,
            text: 0xf5dfbd,
            muted: 0xc2a57e,
            accent: 0xf0a858,
            accent_soft: 0x372613,
            on_accent: 0x130d07,
            border: 0x3d2e1e,
            overlay: 0x050301,
            danger: 0xe77b69,
        },
        },
        "oled" => match shade {
            0 => Palette {
            bg: 0x000000,
            surface: 0x0d0d0d,
            surface2: 0x1a1a1a,
            hover: 0x242424,
            pressed: 0x303030,
            text: 0xdfdcd6,
            muted: 0x9e9a92,
            accent: 0xe2805c,
            accent_soft: 0x241712,
            on_accent: 0x000000,
            border: 0x2a2a2a,
            overlay: 0x000000,
            danger: 0xe57373,
        },
            1 => Palette {
            bg: 0x000000,
            surface: 0x0c0c0c,
            surface2: 0x181818,
            hover: 0x222222,
            pressed: 0x2e2e2e,
            text: 0xbdb9b1,
            muted: 0x8e8a82,
            accent: 0xd87c5a,
            accent_soft: 0x211612,
            on_accent: 0x000000,
            border: 0x262626,
            overlay: 0x000000,
            danger: 0xdc6f6f,
        },
            2 => Palette {
            bg: 0x000000,
            surface: 0x0f0c09,
            surface2: 0x1d1711,
            hover: 0x292018,
            pressed: 0x362a1f,
            text: 0xe2bc8a,
            muted: 0xa88b63,
            accent: 0xe89b4c,
            accent_soft: 0x261a0e,
            on_accent: 0x000000,
            border: 0x2e241a,
            overlay: 0x000000,
            danger: 0xe27462,
        },
            _ => Palette {
            bg: 0x000000,
            surface: 0x0e0f11,
            surface2: 0x1b1d21,
            hover: 0x26292e,
            pressed: 0x33373e,
            text: 0xf2f2f0,
            muted: 0xa7a7a3,
            accent: 0x7fb4e8,
            accent_soft: 0x162230,
            on_accent: 0x000000,
            border: 0x2c2f35,
            overlay: 0x000000,
            danger: 0xeb7b75,
        },
        },
        // "paper" (по умолчанию)
        _ => match shade {
            0 => Palette {
            bg: 0xf3ede0,
            surface: 0xfbf8f1,
            surface2: 0xe8dfce,
            hover: 0xdfd4bf,
            pressed: 0xd4c6ad,
            text: 0x261e17,
            muted: 0x5e4f40,
            accent: 0x9a3b22,
            accent_soft: 0xf0dfd6,
            on_accent: 0xfffbf5,
            border: 0xd8ccb6,
            overlay: 0x2f261e,
            danger: 0xa12c24,
        },
            1 => Palette {
            bg: 0xf7f3e8,
            surface: 0xfdfbf6,
            surface2: 0xece6d8,
            hover: 0xe3dbc9,
            pressed: 0xd7ceba,
            text: 0x2f2720,
            muted: 0x615446,
            accent: 0x924024,
            accent_soft: 0xf2e4db,
            on_accent: 0xfffbf5,
            border: 0xddd5c4,
            overlay: 0x2e261f,
            danger: 0xa12c24,
        },
            2 => Palette {
            bg: 0xede3d0,
            surface: 0xf6efe1,
            surface2: 0xe1d4bc,
            hover: 0xd7c7aa,
            pressed: 0xcbb998,
            text: 0x231b13,
            muted: 0x584938,
            accent: 0x8c341d,
            accent_soft: 0xead6c8,
            on_accent: 0xfff9f2,
            border: 0xcfc0a5,
            overlay: 0x2b2118,
            danger: 0x9a2a22,
        },
            _ => Palette {
            bg: 0xf5f1e6,
            surface: 0xfcf9f2,
            surface2: 0xe8e2d2,
            hover: 0xddd5c2,
            pressed: 0xd0c6b0,
            text: 0x14110e,
            muted: 0x4d453c,
            accent: 0x882e18,
            accent_soft: 0xeedbd3,
            on_accent: 0xffffff,
            border: 0xd5ccb9,
            overlay: 0x1e1a16,
            danger: 0x9b221b,
        },
        },
    }
}

/// Единые токены размеров, адаптирующиеся под режим ввода (сенсор / мышь) и ширину окна.
#[derive(Clone, Copy)]
struct UiTokens {
    mouse: bool,
    narrow: bool,
    top_h: i32,
    bottom_h: i32,
    row_h: i32,
    btn_h: i32,
    icon_sm: i32,
    icon_md: i32,
    radius_card: i32,
    radius_btn: i32,
    pad: i32,
}

impl UiTokens {
    fn from_app(app: &App) -> Self {
        let mouse = app.mouse_mode();
        let narrow = app.win_w < 680;
        if mouse {
            UiTokens {
                mouse: true,
                narrow,
                top_h: MOUSE_TOP_BAR_H,
                bottom_h: app.bottom_bar_h(),
                row_h: 44,
                btn_h: 36,
                icon_sm: 18,
                icon_md: 20,
                radius_card: 12,
                radius_btn: 8,
                pad: if narrow { 12 } else { 20 },
            }
        } else {
            UiTokens {
                mouse: false,
                narrow,
                top_h: TOUCH_TOP_BAR_H,
                bottom_h: app.bottom_bar_h(),
                row_h: 56,
                btn_h: 48,
                icon_sm: 22,
                icon_md: 26,
                radius_card: 16,
                radius_btn: 12,
                pad: if narrow { 14 } else { 20 },
            }
        }
    }
}

/// Все 18 слотов иконок из ТЗ §4.4 (assets/icons/<name>.png + векторный GDI-фолбэк).
#[derive(Clone, Copy)]
#[allow(dead_code)]
enum Icon {
    AddBook,
    Delete,
    BackLibrary,
    Toc,
    Bookmarks,
    Settings,
    CloseBook,
    Prev,
    Next,
    BookmarkAdd,
    FontMinus,
    FontPlus,
    Theme,
    Margins,
    Autoformat,
    Confirm,
    Library,
    Search,
    Fullscreen,
}

impl Icon {
    fn file_name(self) -> &'static str {
        match self {
            Icon::AddBook => "add-book",
            Icon::Delete => "delete",
            Icon::BackLibrary => "back-library",
            Icon::Toc => "toc",
            Icon::Bookmarks => "bookmarks",
            Icon::Settings => "settings",
            Icon::CloseBook => "close-book",
            Icon::Prev => "prev",
            Icon::Next => "next",
            Icon::BookmarkAdd => "bookmark-add",
            Icon::FontMinus => "font-minus",
            Icon::FontPlus => "font-plus",
            Icon::Theme => "theme",
            Icon::Margins => "margins",
            Icon::Autoformat => "autoformat",
            Icon::Confirm => "confirm",
            Icon::Library => "library",
            Icon::Search => "search",
            Icon::Fullscreen => "fullscreen",
        }
    }
}

fn draw_icon(p: &Painter, icon: Icon, x: i32, y: i32, size: i32, color: u32) {
    if p.draw_tinted_icon(icon.file_name(), x, y, size, color) {
        return;
    }
    // Чёткий геометрический векторный GDI-фолбэк, если PNG-иконки ещё не добавлены.
    let cx = x + size / 2;
    let cy = y + size / 2;
    let r = (size as f32 * 0.34).round() as i32;
    let t = 2;
    match icon {
        Icon::AddBook | Icon::FontPlus => {
            p.line(cx - r, cy, cx + r, cy, color, t);
            p.line(cx, cy - r, cx, cy + r, color, t);
        }
        Icon::FontMinus => {
            p.line(cx - r, cy, cx + r, cy, color, t);
        }
        Icon::Delete | Icon::CloseBook => {
            let d = (r as f32 * 0.78).round() as i32;
            p.line(cx - d, cy - d, cx + d, cy + d, color, t);
            p.line(cx + d, cy - d, cx - d, cy + d, color, t);
        }
        Icon::BackLibrary => {
            p.line(cx - r, cy, cx + r, cy, color, t);
            p.line(cx - r, cy, cx - r / 3, cy - r * 2 / 3, color, t);
            p.line(cx - r, cy, cx - r / 3, cy + r * 2 / 3, color, t);
        }
        Icon::Prev => {
            p.line(cx + r / 3, cy - r * 2 / 3, cx - r / 2, cy, color, t);
            p.line(cx - r / 2, cy, cx + r / 3, cy + r * 2 / 3, color, t);
        }
        Icon::Next => {
            p.line(cx - r / 3, cy - r * 2 / 3, cx + r / 2, cy, color, t);
            p.line(cx + r / 2, cy, cx - r / 3, cy + r * 2 / 3, color, t);
        }
        Icon::Toc => {
            let dy = (r as f32 * 0.65).round() as i32;
            p.line(cx - r, cy - dy, cx + r, cy - dy, color, t);
            p.line(cx - r, cy, cx + r, cy, color, t);
            p.line(cx - r, cy + dy, cx + r * 2 / 3, cy + dy, color, t);
        }
        Icon::Bookmarks | Icon::BookmarkAdd => {
            let w = (r as f32 * 0.72).round() as i32;
            p.line(cx - w, cy - r, cx + w, cy - r, color, t);
            p.line(cx - w, cy - r, cx - w, cy + r, color, t);
            p.line(cx + w, cy - r, cx + w, cy + r, color, t);
            p.line(cx - w, cy + r, cx, cy + r / 3, color, t);
            p.line(cx + w, cy + r, cx, cy + r / 3, color, t);
        }
        Icon::Settings => {
            let dy = (r as f32 * 0.65).round() as i32;
            p.line(cx - r, cy - dy, cx + r, cy - dy, color, t);
            p.circle_fill(cx - r / 3, cy - dy, 3, color);
            p.line(cx - r, cy, cx + r, cy, color, t);
            p.circle_fill(cx + r / 3, cy, 3, color);
            p.line(cx - r, cy + dy, cx + r, cy + dy, color, t);
            p.circle_fill(cx - r / 4, cy + dy, 3, color);
        }
        Icon::Theme => {
            p.circle_outline(cx, cy, r, color, t);
            p.circle_fill(cx + r / 4, cy, r / 2, color);
        }
        Icon::Margins => {
            p.border_round_rect(cx - r, cy - r, r * 2, r * 2, 3, color, t);
            p.line(cx - r / 2, cy - r / 3, cx + r / 2, cy - r / 3, color, 1);
            p.line(cx - r / 2, cy + r / 3, cx + r / 2, cy + r / 3, color, 1);
        }
        Icon::Autoformat => {
            p.line(cx - r, cy - r / 2, cx + r, cy - r / 2, color, t);
            p.line(cx - r, cy, cx + r / 2, cy, color, t);
            p.line(cx - r, cy + r / 2, cx + r * 3 / 4, cy + r / 2, color, t);
        }
        Icon::Confirm => {
            p.line(cx - r * 3 / 4, cy, cx - r / 5, cy + r * 2 / 3, color, t);
            p.line(cx - r / 5, cy + r * 2 / 3, cx + r, cy - r * 2 / 3, color, t);
        }
        Icon::Library => {
            p.border_round_rect(cx - r, cy - r, r * 2, r * 2, 3, color, t);
            p.line(cx, cy - r, cx, cy + r, color, t);
        }
        Icon::Search => {
            let sr = (r as f32 * 0.72).round() as i32;
            p.circle_outline(cx - 2, cy - 2, sr, color, t);
            p.line(cx + sr / 2, cy + sr / 2, cx + r, cy + r, color, t);
        }
        Icon::Fullscreen => {
            let k = (r as f32 * 0.75).round() as i32;
            p.line(cx - k, cy - k, cx + k, cy + k, color, t);
            p.line(cx + k, cy - k, cx + k, cy - k + t * 3, color, t);
            p.line(cx + k, cy - k, cx + k - t * 3, cy - k, color, t);
            p.line(cx - k, cy + k, cx - k, cy + k - t * 3, color, t);
            p.line(cx - k, cy + k, cx - k + t * 3, cy + k, color, t);
        }
    }
}


/// Индекс сноски, на которую указывает слово (подчёркнутое/надстрочное «1», «[2]» и т.п.).
fn footnote_index(notes: &[(String, String)], wd: &crate::layout::Word) -> Option<usize> {
    if notes.is_empty() || !(wd.style.underline || wd.style.sup) {
        return None;
    }
    let clean = wd.text.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | ',' | '.' | ';'));
    if clean.is_empty() {
        return None;
    }
    notes
        .iter()
        .position(|(nid, _)| nid == clean || nid.trim_start_matches(|c: char| !c.is_ascii_digit()) == clean)
        .or_else(|| clean.parse::<usize>().ok().and_then(|n| if n >= 1 && n <= notes.len() { Some(n - 1) } else { None }))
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

fn pt_in(pt: Option<(f32, f32)>, x: i32, y: i32, w: i32, h: i32) -> bool {
    let Some((px, py)) = pt else { return false };
    let (ix, iy) = (px.round() as i32, py.round() as i32);
    ix >= x && ix < x + w && iy >= y && iy < y + h
}

impl App {
    fn hit(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32, action: Action) {
        self.hits.push(Hit { rect: (x, y, w, h), action, radius });
    }

    fn is_hovered(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        self.confirm.is_none() && self.mouse_mode() && pt_in(self.pointer, x, y, w, h)
    }

    fn is_pressed(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        pt_in(self.pressed, x, y, w, h)
    }

    fn btn_fill(&self, pal: &Palette, x: i32, y: i32, w: i32, h: i32, primary: bool, enabled: bool) -> (u32, u32) {
        if !enabled {
            return (pal.surface2, pal.muted);
        }
        if primary {
            let bg = if self.is_pressed(x, y, w, h) { pal.text } else { pal.accent };
            return (bg, pal.on_accent);
        }
        if self.is_pressed(x, y, w, h) {
            (pal.pressed, pal.text)
        } else if self.is_hovered(x, y, w, h) {
            (pal.hover, pal.text)
        } else {
            (pal.surface2, pal.text)
        }
    }

    pub fn paint(&mut self, p: &mut Painter) {
        self.hits.clear();
        let pal = palette(self.effective_theme(), self.store.settings.theme_shade);
        let tok = UiTokens::from_app(self);

        p.fill_rect(0, 0, self.win_w, self.win_h, pal.bg);
        match self.screen {
            Screen::Library => self.paint_library(p, &pal, tok),
            Screen::Reader => self.paint_reader(p, &pal, tok),
        }
        if let Some(conf) = self.confirm.clone() {
            let base = self.hits.len();
            self.paint_confirm(p, &pal, tok, &conf);
            self.hits.drain(..base);
        } else {
            self.confirm_seen = false;
        }
        // Тонкая акцентная рамка фокуса/наведения только в режиме мыши.
        if self.confirm.is_none() && tok.mouse {
            if let Some((px, py)) = self.pointer {
                let (ix, iy) = (px.round() as i32, py.round() as i32);
                if let Some(h) = self.hits.iter().rev().find(|h| {
                    let (x, y, w, hh) = h.rect;
                    ix >= x && ix < x + w && iy >= y && iy < y + hh
                }) {
                    let (x, y, w, hh) = h.rect;
                    p.border_round_rect(x, y, w, hh, h.radius, pal.accent, 2);
                }
            }
        }
        if let Some(msg) = self.toast.clone() {
            self.paint_toast(p, &pal, tok, &msg);
        }
    }

    fn paint_toast(&self, p: &Painter, pal: &Palette, tok: UiTokens, msg: &str) {
        let key = sans(14, true);
        let tw = (platform::measure_text(key, msg) + 44).min(self.win_w - 28).max(140);
        let x = (self.win_w - tw) / 2;
        let y = if self.screen == Screen::Reader {
            self.win_h - tok.bottom_h - 52
        } else {
            self.win_h - 58
        };
        p.round_rect(x, y, tw, 40, 20, pal.text);
        p.text_box(
            msg,
            x + 16,
            y,
            tw - 32,
            40,
            key,
            pal.bg,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
        );
    }

    // ------------------------------------------------------------ библиотека

    fn paint_library(&mut self, p: &Painter, pal: &Palette, tok: UiTokens) {
        if self.try_restore_sheet_bg(p, pal, tok) {
            return;
        }
        self.paint_library_content(p, pal, tok);
        if self.panel != Panel::None {
            // Шторка настроек поверх библиотеки; кнопки библиотеки под ней не нажимаются.
            let base = self.hits.len();
            let info = PageInfo { step: 0.0, max: 0.0, page: 0, pages: 0, percent: 0, at_start: true, at_end: true };
            self.paint_sheet(p, pal, tok, &info);
            self.hits.drain(..base);
        } else {
            self.sheet_seen = Panel::None;
        }
    }

    fn paint_library_content(&mut self, p: &Painter, pal: &Palette, tok: UiTokens) {
        let (w, h) = (self.win_w, self.win_h);
        let max_content_w = 1120.min(w - tok.pad * 2);
        let left_x = (w - max_content_w) / 2;

        // Шапка библиотеки
        let header_h = if tok.mouse { 76 } else { 88 };
        p.fill_rect(0, 0, w, header_h, pal.surface);
        p.fill_rect(0, header_h - 1, w, 1, pal.border);

        let btn_w = if tok.narrow { 48 } else if tok.mouse { 148 } else { 166 };
        let btn_h = tok.btn_h;
        let bx = left_x + max_content_w - btn_w;
        let by = (header_h - btn_h) / 2;

        // Переключатель вида обложек: Крупные / Средние / Мелкие
        let seg_h = if tok.mouse { 32 } else { 40 };
        let seg_btn_w = if tok.narrow { 52 } else { 74 };
        let seg_total_w = seg_btn_w * 3 + 8;
        // Справа налево: «Добавить», полноэкранный режим, «Продолжить» (если есть последняя книга).
        let fs_w = btn_h;
        let fs_x = bx - 10 - fs_w;
        let last_idx = self
            .store
            .last_book
            .as_ref()
            .and_then(|id| self.store.books.iter().position(|b| &b.id == id));
        let gear_x = fs_x - 10 - fs_w;
        let cont_w = if tok.narrow { 92 } else { 150 };
        let cont_x = gear_x - 10 - cont_w;
        let left_btn_x = if last_idx.is_some() { cont_x } else { gear_x };
        let seg_x = left_btn_x - seg_total_w - 10;
        let seg_y = (header_h - seg_h) / 2;
        let show_seg = seg_x > left_x + 150;
        if show_seg {
            p.round_rect(seg_x - 2, seg_y - 2, seg_total_w + 4, seg_h + 4, tok.radius_btn, pal.surface2);
            for (vi, (vid, vlabel)) in LIBRARY_VIEWS.iter().enumerate() {
                let sx = seg_x + vi as i32 * (seg_btn_w + 4);
                let sel = self.store.settings.library_view == *vid;
                if sel {
                    p.round_rect(sx, seg_y, seg_btn_w, seg_h, (tok.radius_btn - 2).max(4), pal.surface);
                }
                let lbl = if tok.narrow {
                    match *vid {
                        "large" => "Круп.",
                        "compact" => "Мелк.",
                        _ => "Сред.",
                    }
                } else {
                    *vlabel
                };
                p.text_box(
                    lbl,
                    sx + 2,
                    seg_y,
                    seg_btn_w - 4,
                    seg_h,
                    sans(12, sel),
                    if sel { pal.text } else { pal.muted },
                    DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
                );
                self.hit(sx, seg_y, seg_btn_w, seg_h, tok.radius_btn, Action::SetLibraryView(vi));
            }
        }
        let right_edge = if show_seg { seg_x - 12 } else { left_btn_x - 12 };
        let title_w = (right_edge - left_x).max(120);
        p.text_box(
            "MiniReader",
            left_x,
            10,
            title_w,
            34,
            serif(28, true, false),
            pal.text,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT,
        );
        let mode_label = if tok.mouse { "Мышь и клавиатура" } else { "Сенсорный режим" };
        let sub = format!(
            "{} · {}",
            books_count_label(self.store.books.len(), "книга", "книги", "книг"),
            mode_label
        );
        p.text_box(
            &sub,
            left_x,
            46,
            title_w,
            22,
            sans(13, false),
            pal.muted,
            DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );

        // Полноэкранный режим: выйти из него можно и на экране библиотеки.
        {
            let (fbg, ffg) = if self.fullscreen {
                (pal.accent, pal.on_accent)
            } else {
                self.btn_fill(pal, fs_x, by, fs_w, btn_h, false, true)
            };
            p.round_rect(fs_x, by, fs_w, btn_h, tok.radius_btn, fbg);
            draw_icon(p, Icon::Fullscreen, fs_x + (fs_w - tok.icon_sm) / 2, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, ffg);
            self.hit(fs_x, by, fs_w, btn_h, tok.radius_btn, Action::ToggleFullscreen);
        }
        // Настройки доступны и из библиотеки.
        {
            let (gbg, gfg) = if self.panel == Panel::Settings {
                (pal.accent, pal.on_accent)
            } else {
                self.btn_fill(pal, gear_x, by, fs_w, btn_h, false, true)
            };
            p.round_rect(gear_x, by, fs_w, btn_h, tok.radius_btn, gbg);
            draw_icon(p, Icon::Settings, gear_x + (fs_w - tok.icon_sm) / 2, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, gfg);
            self.hit(gear_x, by, fs_w, btn_h, tok.radius_btn, Action::OpenPanel(Panel::Settings));
        }
        // «Продолжить» — вернуться к последней открытой книге.
        if let Some(i) = last_idx {
            let (cbg, cfg) = self.btn_fill(pal, cont_x, by, cont_w, btn_h, false, true);
            p.round_rect(cont_x, by, cont_w, btn_h, tok.radius_btn, cbg);
            p.text_box(
                if tok.narrow { "К книге" } else { "Продолжить" },
                cont_x + 8,
                by,
                cont_w - 16,
                btn_h,
                sans(14, true),
                cfg,
                DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
            );
            self.hit(cont_x, by, cont_w, btn_h, tok.radius_btn, Action::OpenBook(i));
        }

        // Кнопка «Добавить книгу»
        let (bg, fg) = self.btn_fill(pal, bx, by, btn_w, btn_h, true, true);
        p.round_rect(bx, by, btn_w, btn_h, tok.radius_btn, bg);
        if tok.narrow {
            draw_icon(p, Icon::AddBook, bx + (btn_w - tok.icon_md) / 2, by + (btn_h - tok.icon_md) / 2, tok.icon_md, fg);
        } else {
            draw_icon(p, Icon::AddBook, bx + 14, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, fg);
            p.text_box(
                "Добавить",
                bx + 14 + tok.icon_sm + 8,
                by,
                btn_w - 28 - tok.icon_sm,
                btn_h,
                sans(15, true),
                fg,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT,
            );
        }
        self.hit(bx, by, btn_w, btn_h, tok.radius_btn, Action::AddBook);

        let mut y0 = header_h + 10;

        // Панель поиска и сортировки в библиотеке
        {
            let bar_h = if tok.mouse { 34 } else { 42 };
            let sort_seg_w = if tok.narrow { 64 } else { 78 };
            let sort_total_w = sort_seg_w * LIBRARY_SORTS.len() as i32 + 6;
            let search_w = (max_content_w - sort_total_w - 10).max(140);
            let search_x = left_x;

            p.round_rect(search_x, y0, search_w, bar_h, tok.radius_btn, pal.surface);
            p.border_round_rect(
                search_x,
                y0,
                search_w,
                bar_h,
                tok.radius_btn,
                if self.lib_search_focused { pal.accent } else { pal.border },
                1,
            );
            draw_icon(p, Icon::Search, search_x + 10, y0 + (bar_h - 16) / 2, 16, pal.muted);
            let q_display = if self.lib_query.is_empty() {
                if self.lib_search_focused { "|".to_string() } else { "Поиск по названию или автору…".to_string() }
            } else if self.lib_search_focused {
                format!("{}|", self.lib_query)
            } else {
                self.lib_query.clone()
            };
            let q_color = if self.lib_query.is_empty() && !self.lib_search_focused { pal.muted } else { pal.text };
            let clear_w = if !self.lib_query.is_empty() { 28 } else { 0 };
            p.text_box(
                &q_display,
                search_x + 32,
                y0,
                (search_w - 38 - clear_w).max(40),
                bar_h,
                sans(13, false),
                q_color,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
            );
            self.hit(search_x, y0, search_w - clear_w, bar_h, tok.radius_btn, Action::FocusLibSearch);
            if clear_w > 0 {
                let cx_clr = search_x + search_w - clear_w;
                p.text_center("×", cx_clr, y0, clear_w, bar_h, sans(15, true), pal.muted);
                self.hit(cx_clr, y0, clear_w, bar_h, tok.radius_btn, Action::ClearLibSearch);
            }

            let sx0 = search_x + search_w + 10;
            if sx0 + sort_total_w <= left_x + max_content_w + 2 {
                p.round_rect(sx0, y0, sort_total_w, bar_h, tok.radius_btn, pal.surface2);
                for (si, (sid, slbl)) in LIBRARY_SORTS.iter().enumerate() {
                    let rx = sx0 + 3 + si as i32 * sort_seg_w;
                    let sel = self.store.settings.library_sort == *sid;
                    if sel {
                        p.round_rect(rx, y0 + 3, sort_seg_w, bar_h - 6, tok.radius_btn - 2, pal.surface);
                    }
                    p.text_center(
                        slbl,
                        rx,
                        y0,
                        sort_seg_w,
                        bar_h,
                        sans(12, sel),
                        if sel { pal.text } else { pal.muted },
                    );
                    self.hit(rx, y0, sort_seg_w, bar_h, tok.radius_btn - 2, Action::SetLibrarySort(si));
                }
            }
            y0 += bar_h + 10;
        }

        // Аккуратный баннер обновления в библиотеке (ТЗ §5)
        if let Some(info) = self.update.clone() {
            if !self.update_banner_dismissed {
                let bh = if tok.narrow { 74 } else { 56 };
                p.round_rect(left_x, y0, max_content_w, bh, tok.radius_card, pal.accent_soft);
                p.border_round_rect(left_x, y0, max_content_w, bh, tok.radius_card, pal.accent, 1);

                let dismiss_w = if tok.mouse { 32 } else { 44 };
                let inst_w = if tok.narrow { 116 } else { 150 };
                let inst_h = if tok.mouse { 34 } else { 42 };
                let dismiss_x = left_x + max_content_w - dismiss_w - 8;
                let inst_x = dismiss_x - inst_w - 8;
                let ctrl_y = y0 + (bh - inst_h) / 2;

                let msg_w = (inst_x - left_x - 20).max(100);
                let headline = format!("Доступна версия MiniReader {}", info.version);
                p.text_box(
                    &headline,
                    left_x + 16,
                    y0 + 8,
                    msg_w,
                    22,
                    sans(14, true),
                    pal.text,
                    DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
                );
                let note = if info.notes.is_empty() {
                    "Нажмите «Обновить» для быстрой установки".to_string()
                } else {
                    info.notes.clone()
                };
                p.text_box(
                    &note,
                    left_x + 16,
                    y0 + 30,
                    msg_w,
                    20,
                    sans(12, false),
                    pal.muted,
                    DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
                );

                let (ibg, ifg) = self.btn_fill(pal, inst_x, ctrl_y, inst_w, inst_h, true, !self.update_installing);
                p.round_rect(inst_x, ctrl_y, inst_w, inst_h, tok.radius_btn, ibg);
                let label = if self.update_installing { "Загрузка…" } else { "Обновить" };
                p.text_center(label, inst_x, ctrl_y, inst_w, inst_h, sans(14, true), ifg);
                if !self.update_installing {
                    self.hit(inst_x, ctrl_y, inst_w, inst_h, tok.radius_btn, Action::AskInstallUpdate);
                }

                let dy = y0 + (bh - dismiss_w) / 2;
                draw_icon(
                    p,
                    Icon::CloseBook,
                    dismiss_x + (dismiss_w - 16) / 2,
                    dy + (dismiss_w - 16) / 2,
                    16,
                    pal.muted,
                );
                self.hit(dismiss_x, dy, dismiss_w, dismiss_w, tok.radius_btn, Action::DismissUpdateBanner);

                y0 += bh + 12;
            }
        }

        let bottom = h - 16;
        let view_mode = self.store.settings.library_view.clone();
        let gap = 12;
        let sec_h = 30;
        let cols = match view_mode.as_str() {
            "large" => (max_content_w / 172).clamp(2, 5),
            "compact" => if max_content_w >= 920 { 2 } else { 1 },
            _ => if max_content_w >= 860 { 2 } else { 1 },
        };
        let card_h = match view_mode.as_str() {
            "large" => 264,
            "compact" => if tok.mouse { 60 } else { 68 },
            _ => if tok.mouse { 108 } else { 116 },
        };
        let col_w = (max_content_w - (cols - 1) * gap) / cols;
        let n = self.store.books.len();

        let q_lower = self.lib_query.trim().to_lowercase();
        let matches_q = |i: usize| -> bool {
            if q_lower.is_empty() {
                return true;
            }
            let b = &self.store.books[i];
            display_title(b).to_lowercase().contains(&q_lower)
                || b.author.to_lowercase().contains(&q_lower)
                || b.format.to_lowercase().contains(&q_lower)
        };
        let sort_mode = self.store.settings.library_sort.clone();
        let sort_list = |list: &mut Vec<usize>| {
            match sort_mode.as_str() {
                "title" => list.sort_by(|&a, &b| display_title(&self.store.books[a]).to_lowercase().cmp(&display_title(&self.store.books[b]).to_lowercase())),
                "author" => list.sort_by(|&a, &b| self.store.books[a].author.to_lowercase().cmp(&self.store.books[b].author.to_lowercase())),
                _ => list.sort_by_key(|&i| {
                    let id = &self.store.books[i].id;
                    std::cmp::Reverse(self.store.progress_of(id).map(|pr| pr.updated_at).unwrap_or(0))
                }),
            }
        };
        let mut active: Vec<usize> = (0..n).filter(|&i| matches_q(i) && self.store.is_active(&self.store.books[i].id)).collect();
        sort_list(&mut active);
        let mut rest: Vec<usize> = (0..n).filter(|&i| matches_q(i) && !self.store.is_active(&self.store.books[i].id)).collect();
        sort_list(&mut rest);
        let filtered_count = active.len() + rest.len();

        enum Row {
            Header(&'static str),
            Cards(Vec<usize>),
        }
        let mut rows: Vec<Row> = Vec::new();
        let push_chunked = |rows: &mut Vec<Row>, list: &[usize], cols: usize| {
            for chunk in list.chunks(cols) {
                rows.push(Row::Cards(chunk.to_vec()));
            }
        };
        if !active.is_empty() {
            rows.push(Row::Header("Читаю сейчас"));
            push_chunked(&mut rows, &active, cols as usize);
            if !rest.is_empty() {
                rows.push(Row::Header("Вся библиотека"));
            }
        }
        push_chunked(&mut rows, &rest, cols as usize);

        let content_h: f64 = rows
            .iter()
            .map(|r| match r {
                Row::Header(_) => sec_h as f64,
                Row::Cards(_) => (card_h + gap) as f64,
            })
            .sum::<f64>();
        self.lib_max_scroll = (content_h - (bottom - y0) as f64).max(0.0);
        self.lib_scroll = self.lib_scroll.clamp(0.0, self.lib_max_scroll);

        let clip = p.push_clip(0, y0, w, (bottom - y0).max(1));
        if n == 0 {
            let tw = 460.min(max_content_w - 32);
            let cy = y0 + 96;
            draw_icon(p, Icon::Library, (w - 40) / 2, cy - 52, 40, pal.muted);
            let hint = "Библиотека пуста.\nНажмите «Добавить» или перетащите сюда файлы FB2, EPUB или TXT.";
            p.text_box(hint, (w - tw) / 2, cy, tw, 96, sans(15, false), pal.muted, DT_WORDBREAK | DT_CENTER);
        } else if filtered_count == 0 {
            let tw = 440.min(max_content_w - 32);
            let cy = y0 + 80;
            let msg = format!("По запросу «{}» книги не найдены.", self.lib_query.trim());
            p.text_box(&msg, (w - tw) / 2, cy, tw, 44, sans(15, false), pal.muted, DT_WORDBREAK | DT_CENTER);
        } else {
            let mut y = y0 as f64 - self.lib_scroll;
            for row in rows {
                match row {
                    Row::Header(title) => {
                        let ry = y.round() as i32;
                        if ry + sec_h >= y0 && ry <= bottom {
                            p.text_box(
                                title,
                                left_x + 2,
                                ry,
                                max_content_w - 4,
                                sec_h,
                                sans(13, true),
                                pal.muted,
                                DT_SINGLELINE | DT_VCENTER | DT_LEFT,
                            );
                        }
                        y += sec_h as f64;
                    }
                    Row::Cards(indices) => {
                        let cy = y.round() as i32;
                        y += (card_h + gap) as f64;
                        if cy + card_h < y0 || cy > bottom {
                            continue;
                        }
                        for (ci, book_idx) in indices.into_iter().enumerate() {
                            let cx = left_x + ci as i32 * (col_w + gap);
                            self.paint_book_card(p, pal, tok, book_idx, cx, cy, col_w, card_h);
                        }
                    }
                }
            }
        }
        p.pop_clip(clip);
    }

    fn paint_book_card(
        &mut self,
        p: &Painter,
        pal: &Palette,
        tok: UiTokens,
        i: usize,
        x: i32,
        cy: i32,
        cw: i32,
        card_h: i32,
    ) {
        let b = self.store.books[i].clone();
        let progress = self.store.progress_of(&b.id).cloned();
        let percent = progress.as_ref().map(|pr| pr.percent).unwrap_or(0) as i32;
        let active = progress.as_ref().map(|pr| pr.active).unwrap_or(false);

        let card_bg = if self.is_pressed(x, cy, cw, card_h) {
            pal.surface2
        } else {
            pal.surface
        };
        p.round_rect(x, cy, cw, card_h, tok.radius_card, card_bg);
        p.border_round_rect(
            x,
            cy,
            cw,
            card_h,
            tok.radius_card,
            if active { pal.accent } else { pal.border },
            1,
        );

        let view_mode = self.store.settings.library_view.clone();
        let fmt_label = match b.format.as_str() {
            "fb2" => "FB2",
            "epub" => "EPUB",
            "pdf" => "PDF",
            "djvu" | "djv" => "DJVU",
            _ => "TXT",
        };
        if !self.covers.contains_key(&b.id) {
            let img = platform::load_image(&self.store.cover_path(&b.id));
            self.covers.insert(b.id.clone(), img);
        }

        if view_mode == "large" {
            let pad_c = 10;
            let cov_w = (cw - pad_c * 2).max(80);
            let cov_h = 166;
            let cov_x = x + pad_c;
            let cov_y = cy + pad_c;
            p.round_rect(cov_x, cov_y, cov_w, cov_h, 8, pal.surface2);
            let mut drew_cover = false;
            if let Some(Some(img)) = self.covers.get(&b.id) {
                let iw = img.w.max(1) as f32;
                let ih = img.h.max(1) as f32;
                let scale = (cov_w as f32 / iw).min(cov_h as f32 / ih);
                let dw = (iw * scale).round().max(1.0) as i32;
                let dh = (ih * scale).round().max(1.0) as i32;
                p.draw_image(img, cov_x + (cov_w - dw) / 2, cov_y + (cov_h - dh) / 2, dw, dh);
                drew_cover = true;
            }
            if !drew_cover {
                p.border_round_rect(cov_x, cov_y, cov_w, cov_h, 8, pal.border, 1);
                p.text_center(fmt_label, cov_x, cov_y, cov_w, cov_h, sans(15, true), pal.accent);
            }
            let title = display_title(&b);
            p.text_box(&title, cov_x, cov_y + cov_h + 8, cov_w, 22, serif(15, true, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            let author = if b.author.trim().is_empty() { "Автор не указан" } else { b.author.trim() };
            p.text_box(author, cov_x, cov_y + cov_h + 30, cov_w, 18, sans(12, false), pal.muted, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            let stat = if percent > 0 { format!("{} · {}%", fmt_label, percent) } else { format!("{} · Не начата", fmt_label) };
            p.text_box(&stat, cov_x, cov_y + cov_h + 48, cov_w, 16, sans(11, active), if active { pal.accent } else { pal.muted }, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            let bar_y = cy + card_h - 10;
            p.round_rect(cov_x, bar_y, cov_w, 4, 2, pal.surface2);
            if percent > 0 {
                let fw = ((cov_w as f64 * percent as f64 / 100.0).round() as i32).max(6).min(cov_w);
                p.round_rect(cov_x, bar_y, fw, 4, 2, pal.accent);
            }
            let del_sz = if tok.mouse { 30 } else { 38 };
            let del_x = x + cw - del_sz - 8;
            let del_y = cy + 8;
            let (dbg, _) = self.btn_fill(pal, del_x, del_y, del_sz, del_sz, false, true);
            p.round_rect(del_x, del_y, del_sz, del_sz, del_sz / 2, dbg);
            draw_icon(p, Icon::Delete, del_x + (del_sz - 16) / 2, del_y + (del_sz - 16) / 2, 16, pal.muted);
            self.hit(x, cy, cw, card_h, tok.radius_card, Action::OpenBook(i));
            self.hit(del_x - 2, del_y - 2, del_sz + 4, del_sz + 4, del_sz / 2, Action::AskDelete(i));
            return;
        }

        if view_mode == "compact" {
            let cov_w = 34;
            let cov_h = 46;
            let cov_x = x + 10;
            let cov_y = cy + (card_h - cov_h) / 2;
            p.round_rect(cov_x, cov_y, cov_w, cov_h, 4, pal.surface2);
            let mut drew_cover = false;
            if let Some(Some(img)) = self.covers.get(&b.id) {
                let iw = img.w.max(1) as f32;
                let ih = img.h.max(1) as f32;
                let scale = (cov_w as f32 / iw).min(cov_h as f32 / ih);
                let dw = (iw * scale).round().max(1.0) as i32;
                let dh = (ih * scale).round().max(1.0) as i32;
                p.draw_image(img, cov_x + (cov_w - dw) / 2, cov_y + (cov_h - dh) / 2, dw, dh);
                drew_cover = true;
            }
            if !drew_cover {
                p.border_round_rect(cov_x, cov_y, cov_w, cov_h, 4, pal.border, 1);
                p.text_center(fmt_label, cov_x, cov_y, cov_w, cov_h, sans(9, true), pal.accent);
            }
            let del_sz = if tok.mouse { 30 } else { 38 };
            let del_x = x + cw - del_sz - 8;
            let del_y = cy + (card_h - del_sz) / 2;
            let tx = cov_x + cov_w + 10;
            let tw = (del_x - tx - 8).max(80);
            let title = display_title(&b);
            p.text_box(&title, tx, cy + 8, tw, 22, serif(15, true, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            let author = if b.author.trim().is_empty() { "Автор не указан" } else { b.author.trim() };
            let meta = if percent > 0 {
                format!("{} · {} · {}%", author, fmt_label, percent)
            } else {
                format!("{} · {}", author, fmt_label)
            };
            p.text_box(&meta, tx, cy + 32, tw, 18, sans(12, false), if active { pal.accent } else { pal.muted }, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            let (dbg, _) = self.btn_fill(pal, del_x, del_y, del_sz, del_sz, false, true);
            p.round_rect(del_x, del_y, del_sz, del_sz, del_sz / 2, dbg);
            draw_icon(p, Icon::Delete, del_x + (del_sz - 15) / 2, del_y + (del_sz - 15) / 2, 15, pal.muted);
            self.hit(x, cy, cw, card_h, tok.radius_card, Action::OpenBook(i));
            self.hit(del_x - 2, del_y - 2, del_sz + 4, del_sz + 4, del_sz / 2, Action::AskDelete(i));
            return;
        }

        // Обложка 62×84 в цвете без искажений (контракт ТЗ §3.5)
        let cov_w = 62;
        let cov_h = 84;
        let cov_x = x + 14;
        let cov_y = cy + (card_h - cov_h) / 2;
        p.round_rect(cov_x - 1, cov_y - 1, cov_w + 2, cov_h + 2, 6, pal.surface2);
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
            p.border_round_rect(cov_x, cov_y, cov_w, cov_h, 5, pal.border, 1);
            p.text_center(fmt_label, cov_x, cov_y, cov_w, cov_h, sans(12, true), pal.accent);
        }

        let del_sz = if tok.mouse { 34 } else { 44 };
        let del_x = x + cw - del_sz - 10;
        let del_y = cy + 10;

        let tx = cov_x + cov_w + 14;
        let tw = (del_x - tx - 8).max(80);
        let title = display_title(&b);
        p.text_box(
            &title,
            tx,
            cy + 12,
            tw,
            26,
            serif(19, true, false),
            pal.text,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
        );
        let author = if b.author.trim().is_empty() { "Автор не указан" } else { b.author.trim() };
        p.text_box(
            author,
            tx,
            cy + 40,
            tw,
            20,
            sans(13, false),
            pal.muted,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
        );

        // Чистые метаданные без лишних капсул: формат · стр. N из M · P%
        let meta_w = (x + cw - 16 - tx).max(80);
        let status = match &progress {
            Some(pr) if pr.active => {
                format!("{} · стр. {} из {} · {}%", fmt_label, pr.page.max(1), pr.pages.max(1), percent)
            }
            Some(_) if percent > 0 => format!("{} · {}%", fmt_label, percent),
            _ => format!("{} · Не начата", fmt_label),
        };
        p.text_box(
            &status,
            tx,
            cy + 68,
            meta_w,
            18,
            sans(12, active),
            if active { pal.accent } else { pal.muted },
            DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
        );

        // Тонкая полоса прогресса
        let bar_y = cy + card_h - 16;
        p.round_rect(tx, bar_y, meta_w, 4, 2, pal.surface2);
        if percent > 0 {
            let fill_w = ((meta_w as f64 * percent as f64 / 100.0).round() as i32).max(6).min(meta_w);
            p.round_rect(tx, bar_y, fill_w, 4, 2, pal.accent);
        }

        // Кнопка удаления книги
        let (dbg, _) = self.btn_fill(pal, del_x, del_y, del_sz, del_sz, false, true);
        p.round_rect(del_x, del_y, del_sz, del_sz, del_sz / 2, dbg);
        let isz = if tok.mouse { 16 } else { 20 };
        draw_icon(
            p,
            Icon::Delete,
            del_x + (del_sz - isz) / 2,
            del_y + (del_sz - isz) / 2,
            isz,
            pal.muted,
        );

        self.hit(x, cy, cw, card_h, tok.radius_card, Action::OpenBook(i));
        self.hit(del_x - 2, del_y - 2, del_sz + 4, del_sz + 4, del_sz / 2, Action::AskDelete(i));
    }

    fn paint_confirm(&mut self, p: &Painter, pal: &Palette, tok: UiTokens, conf: &Confirm) {
        let (w, h) = (self.win_w, self.win_h);
        // Диалог: затемнение появляется плавно (~180 мс), страница под ним остаётся видимой.
        if !self.confirm_seen {
            self.confirm_seen = true;
            self.confirm_t0 = std::time::Instant::now();
        }
        let ct = (self.confirm_t0.elapsed().as_secs_f32() / 0.18).min(1.0);
        p.scrim(0, 0, w, h, pal.overlay, (150.0 * (1.0 - (1.0 - ct).powi(3))) as u8);
        let (confirm_title, body, yes_label, destructive) = match conf {
            Confirm::BookMissing(id, reason) => {
                let title_text = self.store.book_record(id).map(display_title).unwrap_or_else(|| "Книга".to_string());
                (
                    "Книга недоступна",
                    format!("«{}»: {}. Подключите носитель с книгой и нажмите «Обновить». Прогресс чтения сохранён.", title_text, reason),
                    "Обновить",
                    false,
                )
            }
            Confirm::DeleteBook(id) => {
                let title_text = self
                    .store
                    .book_record(id)
                    .map(display_title)
                    .unwrap_or_else(|| "эту книгу".to_string());
                (
                    "Удалить книгу?",
                    format!("«{}» и прогресс чтения будут удалены из библиотеки.", title_text),
                    "Удалить",
                    true,
                )
            }
            Confirm::CloseBook => {
                let title_text = self
                    .reader
                    .as_ref()
                    .map(|r| r.book.title.clone())
                    .unwrap_or_else(|| "Книга".to_string());
                (
                    "Закрыть книгу?",
                    format!(
                        "«{}» будет закрыта: активная книга и текущая страница сбросятся. Файл останется в библиотеке.",
                        title_text
                    ),
                    "Закрыть",
                    true,
                )
            }
            Confirm::InstallUpdate => {
                let ver = self.update.as_ref().map(|u| u.version.as_str()).unwrap_or("");
                (
                    "Установить обновление?",
                    format!(
                        "Будет загружена версия MiniReader {}. После установки приложение автоматически перезапустится на текущей странице.",
                        ver
                    ),
                    "Установить",
                    false,
                )
            }
            Confirm::ExitApp => (
                "Выйти из MiniReader?",
                "Прогресс чтения и закладки сохранены. Вы уверены, что хотите закрыть приложение?".to_string(),
                "Выйти",
                true,
            ),
        };
        let cw = 400.min(w - 32);
        let ch = if tok.mouse { 210 } else { 226 };
        let cx = (w - cw) / 2;
        let cy = (h - ch) / 2;
        p.round_rect(cx, cy, cw, ch, tok.radius_card + 2, pal.surface);
        p.border_round_rect(cx, cy, cw, ch, tok.radius_card + 2, pal.border, 1);

        p.text_box(
            confirm_title,
            cx + 22,
            cy + 18,
            cw - 44,
            30,
            serif(22, true, false),
            pal.text,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT,
        );
        p.text_box(&body, cx + 22, cy + 54, cw - 44, 88, sans(14, false), pal.muted, DT_WORDBREAK | DT_LEFT);

        let bw = (cw - 56) / 2;
        let bh = tok.btn_h;
        let by = cy + ch - bh - 18;

        let (cbg, cfg) = self.btn_fill(pal, cx + 22, by, bw, bh, false, true);
        p.round_rect(cx + 22, by, bw, bh, tok.radius_btn, cbg);
        let no_lbl = match conf {
            Confirm::ExitApp => "Остаться",
            Confirm::BookMissing(..) => "В библиотеку",
            _ => "Отмена",
        };
        p.text_center(no_lbl, cx + 22, by, bw, bh, sans(15, true), cfg);
        self.hit(cx + 22, by, bw, bh, tok.radius_btn, Action::ConfirmNo);

        let bx2 = cx + 22 + bw + 12;
        let yes_bg = if destructive { pal.danger } else { pal.accent };
        p.round_rect(bx2, by, bw, bh, tok.radius_btn, yes_bg);
        p.text_center(yes_label, bx2, by, bw, bh, sans(15, true), pal.on_accent);
        self.hit(bx2, by, bw, bh, tok.radius_btn, Action::ConfirmYes);
    }

    // ------------------------------------------------------------ читалка

    /// Ключ кадра под шторкой: пока он не меняется, читалка за шторкой не перерисовывается.
    fn sheet_bg_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        (self.panel as u8, (self.screen == Screen::Library), self.win_w, self.win_h, self.scale.to_bits(), self.bg_gen, self.fullscreen, self.search_open).hash(&mut hs);
        (self.lib_scroll.to_bits(), self.store.books.len()).hash(&mut hs);
        self.effective_theme().hash(&mut hs);
        self.store.settings.theme_shade.hash(&mut hs);
        if let Some(r) = &self.reader {
            r.scroll.to_bits().hash(&mut hs);
            r.layout.id.hash(&mut hs);
            if r.fixed.is_some() {
                // Страницы PDF дорисовываются фоном: обновляем подложку раз в ~0,7 с.
                (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 700) as u64).hash(&mut hs);
            }
        }
        hs.finish()
    }

    /// Шторка открыта и появилась полностью: возвращаем готовый кадр под ней и рисуем только шторку.
    fn try_restore_sheet_bg(&mut self, p: &Painter, pal: &Palette, tok: UiTokens) -> bool {
        self.bg_restored = false;
        if self.panel == Panel::None || self.sheet_seen != self.panel || self.sheet_t0.elapsed().as_millis() < 240 {
            return false;
        }
        let key = self.sheet_bg_key();
        if !matches!(&self.bg_cache, Some((k, _)) if *k == key) || !p.snap_restore(0, 0, self.win_w, self.win_h) {
            return false;
        }
        if let Some((_, hits)) = &self.bg_cache {
            self.hits = hits.clone();
        }
        self.bg_restored = true;
        let info = PageInfo { step: 0.0, max: 0.0, page: 0, pages: 0, percent: 0, at_start: true, at_end: true };
        let base = self.hits.len();
        self.paint_sheet(p, pal, tok, &info);
        if self.screen == Screen::Library {
            self.hits.drain(..base);
        }
        true
    }

    fn paint_reader(&mut self, p: &Painter, pal: &Palette, tok: UiTokens) {
        if self.try_restore_sheet_bg(p, pal, tok) {
            return;
        }
        let (w, h) = (self.win_w, self.win_h);
        let (ctop, cbottom, ch) = self.reader_content_rect();
        let extra_spacing = self.store.settings.letter_spacing.round() as i32;
        self.scrub_rect = None;
        let active_search_line = if self.search_open {
            self.search_hits.get(self.search_idx).copied()
        } else {
            None
        };
        let mut footnote_hits: Vec<((i32, i32, i32, i32), usize)> = Vec::new();

        // PDF/DjVu: постраничный рендер движком (pdfium / djvulibre) в область чтения.
        let fixed_info = {
            let Some(reader) = self.reader.as_mut() else { return };
            match reader.fixed.as_mut() {
                Some(f) => {
                    let clip = p.push_clip(0, ctop, w, ch);
                    let items = f.prepare_view(&mut reader.scroll, ctop, w, ch, self.scale);
                    let top_px = (ctop as f32 * self.scale).round() as i32;
                    for it in &items {
                        match it.kind {
                            crate::fixed::ItemKind::Image { bmp, src } => {
                                let (dx, dy, dw, dh) = it.dst_px;
                                p.blit_bitmap(bmp, src, (dx, dy + top_px, dw, dh));
                            }
                            crate::fixed::ItemKind::Loading | crate::fixed::ItemKind::Failed => {
                                let (dx, dy, dw, dh) = it.rect_log;
                                p.round_rect(dx, dy, dw, dh, tok.radius_btn.min(14), pal.surface2);
                                let msg = if matches!(it.kind, crate::fixed::ItemKind::Failed) {
                                    "Страница не отрисовалась"
                                } else {
                                    "Загрузка страницы…"
                                };
                                // Подпись держим в видимой части страницы.
                                let ty = dy.max(ctop);
                                let th = (dy + dh).min(ctop + ch) - ty;
                                p.text_center(msg, dx, ty, dw, th.max(0), sans(15, false), pal.muted);
                            }
                        }
                    }
                    p.pop_clip(clip);
                    let n = f.page_count().max(1) as i64;
                    let cur = f.current_page_at(reader.scroll, w as f32) as i64;
                    let percent = ((cur + 1) * 100 / n).min(100);
                    let info = paging::PageInfo {
                        step: ch as f64,
                        max: f.max_scroll(w as f32, ch as f32),
                        page: cur + 1,
                        pages: n,
                        percent,
                        at_start: cur == 0,
                        at_end: cur + 1 >= n,
                    };
                    Some((info, reader.book.title.clone()))
                }
                None => None,
            }
        };

        // Страница книги
        let (info, book_title) = match fixed_info {
            Some(x) => x,
            None => {
            let Some(reader) = &self.reader else { return };
            let col_w = reader.layout.params.width;
            let col_x = (w - col_w) / 2;
            let sc = self.scale;
            let dpi = (sc * 96.0).round() as i32;
            let view_a = (reader.scroll * sc as f64).round() as i32;
            let view_h = (ch as f32 * sc).round() as i32;
            let doc_h = (reader.layout.height as f32 * sc).ceil() as i32 + 4;
            let phys_w = (w as f32 * sc).round() as i32;
            let key = {
                use std::hash::{Hash, Hasher};
                let mut hs = std::collections::hash_map::DefaultHasher::new();
                (pal.bg, pal.text, pal.accent, pal.accent_soft).hash(&mut hs);
                (reader.layout.id, sc.to_bits(), phys_w, col_x, extra_spacing, active_search_line).hash(&mut hs);
                hs.finish()
            };
            let layout = &reader.layout;
            let notes = &reader.book.notes;
            // Полотно: текст рисуется в кольцевую поверхность только для открывающихся рядов,
            // на экран копируется готовый сдвинутый фрагмент.
            let clip = p.push_clip(0, ctop, w, ch);
            self.canvas.present(p, key, dpi, pal.bg, phys_w, doc_h, view_a, view_h, 0, (ctop as f32 * sc).round() as i32, |cp, da, db| {
                let ya = (da as f32 / sc - 2.0) as f64;
                let yb = (db as f32 / sc + 2.0) as i32;
                let start = layout.top_line_index(ya);
                for (rel_idx, line) in layout.lines[start.min(layout.lines.len())..].iter().enumerate() {
                    if line.y > yb {
                        break;
                    }
                    let line_idx = start + rel_idx;
                    let ly = line.y;
                    if active_search_line == Some(line_idx) {
                        cp.round_rect(col_x - 8, ly, col_w + 16, line.h, 4, pal.accent_soft);
                        cp.fill_rect(col_x - 8, ly + 2, 3, (line.h - 4).max(4), pal.accent);
                    }
                    let rel_baseline = line.baseline - line.y;
                    for wd in &line.words {
                        let key = platform::font_key_for(layout.params.family, wd.px, wd.style.bold, wd.style.italic);
                        let mut baseline = ly + rel_baseline;
                        if wd.style.sub {
                            baseline += wd.px / 3;
                        } else if wd.style.sup {
                            baseline -= wd.px / 4;
                        }
                        let note_match = footnote_index(notes, wd);
                        let fg_col = if note_match.is_some() { pal.accent } else { pal.text };
                        cp.word_at_spaced(&wd.text, col_x + wd.x, baseline, key, fg_col, extra_spacing);
                        if wd.style.underline || note_match.is_some() {
                            cp.fill_rect(col_x + wd.x, baseline + 2, wd.w, 1, fg_col);
                        }
                        if wd.style.strike {
                            cp.fill_rect(col_x + wd.x, baseline - wd.px / 3, wd.w, 1, pal.text);
                        }
                    }
                }
            });
            // Хит-зоны сносок только для видимых строк (без рисования).
            if !notes.is_empty() {
                let y_off = ctop - reader.scroll.round() as i32;
                let start = layout.top_line_index(reader.scroll);
                for line in layout.lines[start.min(layout.lines.len())..].iter() {
                    let ly = line.y + y_off;
                    if ly > ctop + ch {
                        break;
                    }
                    for wd in &line.words {
                        if let Some(nidx) = footnote_index(notes, wd) {
                            footnote_hits.push(((col_x + wd.x - 4, ly, wd.w + 8, line.h), nidx));
                        }
                    }
                }
            }
            p.pop_clip(clip);
            let info = paging::page_info(reader.scroll, reader.layout.height as f64, ch as f64, self.store.settings.overlap);
            (info, reader.book.title.clone())
            }
        };
        self.paint_selection(p, pal, tok, ctop, ch, w);
        for ((fx, fy, fw, fh), nidx) in footnote_hits {
            self.hit(fx, fy, fw, fh, 4, Action::ShowFootnote(nidx));
        }

        let single_bar = self.store.settings.single_bar;
        let show_panels = single_bar || self.store.settings.panels || self.store.settings.zones == "buttons" || tok.mouse;
        let panel_open = self.panel != Panel::None;
        let clock = platform::local_time_hm();
        let status = match self.remaining_minutes() {
            Some(m) => format!("Стр. {}/{} · {}% · ~{} мин · {}", info.page, info.pages, info.percent, m, clock),
            None => format!("Стр. {}/{} · {}% · {}", info.page, info.pages, info.percent, clock),
        };
        let prev_enabled = !info.at_start;
        let next_enabled = !info.at_end;

        // Верхняя панель: либо единая компактная иконочная (single_bar), либо стандартная адаптивная.
        if show_panels && single_bar {
            let tbh = tok.top_h;
            let at_bottom = self.bar_at_bottom();
            let y0 = if at_bottom { h - tbh } else { 0 };
            p.fill_rect(0, y0, w, tbh, pal.surface);
            p.fill_rect(0, if at_bottom { y0 } else { y0 + tbh - 1 }, w, 1, pal.border);

            let btn_h = if tok.mouse { 32 } else { 48 };
            let by = y0 + if at_bottom { 3 } else { 0 } + ((tbh - 3) - btn_h).max(2) / 2;
            let gap = 5;

            let left_icons: [(Icon, Option<Panel>, Action); 5] = [
                (Icon::BackLibrary, None, Action::BackToLibrary),
                (Icon::Search, None, Action::ToggleBookSearch),
                (Icon::BookmarkAdd, None, Action::AddBookmark),
                (Icon::Bookmarks, Some(Panel::Bookmarks), Action::OpenPanel(Panel::Bookmarks)),
                (Icon::Toc, Some(Panel::Toc), Action::OpenPanel(Panel::Toc)),
            ];
            let mut lx = 10;
            for (icon, pkind, action) in left_icons {
                let active = pkind.map_or(matches!(action, Action::ToggleBookSearch) && self.search_open, |pk| self.panel == pk);
                let (bg, fg) = if active {
                    (pal.accent, pal.on_accent)
                } else {
                    self.btn_fill(pal, lx, by, btn_h, btn_h, false, true)
                };
                p.round_rect(lx, by, btn_h, btn_h, tok.radius_btn, bg);
                draw_icon(p, icon, lx + (btn_h - tok.icon_sm) / 2, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, fg);
                self.hit(lx, by, btn_h, btn_h, tok.radius_btn, action);
                lx += btn_h + gap;
            }

            let right_icons: [(Icon, bool, bool, bool, Action); 4] = [
                (Icon::Prev, false, false, prev_enabled, Action::PrevPage),
                (Icon::Next, true, false, next_enabled, Action::NextPage),
                (Icon::Settings, false, self.panel == Panel::Settings, true, Action::OpenPanel(Panel::Settings)),
                (Icon::Fullscreen, false, self.fullscreen, true, Action::ToggleFullscreen),
            ];
            let total_r = right_icons.len() as i32 * btn_h + (right_icons.len() as i32 - 1) * gap;
            let rx_start = (w - 10 - total_r).max(lx + 8);
            let mut rx_cur = rx_start;
            for (icon, primary, active, enabled, action) in right_icons {
                let (bg, fg) = if active {
                    (pal.accent, pal.on_accent)
                } else {
                    self.btn_fill(pal, rx_cur, by, btn_h, btn_h, primary, enabled)
                };
                p.round_rect(rx_cur, by, btn_h, btn_h, tok.radius_btn, bg);
                draw_icon(p, icon, rx_cur + (btn_h - tok.icon_sm) / 2, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, fg);
                if enabled {
                    self.hit(rx_cur, by, btn_h, btn_h, tok.radius_btn, action);
                }
                rx_cur += btn_h + gap;
            }

            let mid_x = lx + 8;
            let mid_w = rx_start - mid_x - 8;
            if mid_w > 64 {
                let compact_status = if mid_w >= 260 {
                    status.clone()
                } else {
                    format!("{}/{} · {}% · {}", info.page, info.pages, info.percent, clock)
                };
                p.text_box(
                    &compact_status,
                    mid_x,
                    by,
                    mid_w,
                    btn_h,
                    sans(12, false),
                    pal.muted,
                    DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
                );
            }

            // Встроенная полоса прогресса / перемотки по нижней кромке единой панели (3px)
            let bar_y = if at_bottom { y0 } else { tbh - 3 };
            p.fill_rect(0, bar_y, w, 3, pal.surface2);
            let fill_w = ((w as f64 * info.percent as f64 / 100.0).round() as i32).max(4).min(w);
            p.fill_rect(0, bar_y, fill_w, 3, pal.accent);
            self.scrub_rect = Some((0, bar_y - 3, w, 8));
        } else if show_panels {
            let tbh = tok.top_h;
            p.fill_rect(0, 0, w, tbh, pal.surface);
            p.fill_rect(0, tbh - 1, w, 1, pal.border);

            let btn_h = if tok.mouse { 34 } else { 48 };
            let by = (tbh - btn_h) / 2;
            let icon_only = w < 660;

            let back_w = if icon_only { btn_h } else if tok.mouse { 126 } else { 148 };
            let (bbg, bfg) = self.btn_fill(pal, 10, by, back_w, btn_h, false, true);
            p.round_rect(10, by, back_w, btn_h, tok.radius_btn, bbg);
            if icon_only {
                draw_icon(
                    p,
                    Icon::BackLibrary,
                    10 + (back_w - tok.icon_md) / 2,
                    by + (btn_h - tok.icon_md) / 2,
                    tok.icon_md,
                    bfg,
                );
            } else {
                draw_icon(p, Icon::BackLibrary, 20, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, bfg);
                p.text_box(
                    "Библиотека",
                    20 + tok.icon_sm + 6,
                    by,
                    back_w - 28 - tok.icon_sm,
                    btn_h,
                    sans(14, true),
                    bfg,
                    DT_SINGLELINE | DT_VCENTER | DT_LEFT,
                );
            }
            self.hit(10, by, back_w, btn_h, tok.radius_btn, Action::BackToLibrary);

            // Ширина кнопки с подписью: отступ, значок, текст (жирным, на случай активной кнопки), отступ.
            let lw = |label: &str| -> i32 { 10 + tok.icon_sm + 8 + platform::measure_text(sans(14, true), label) + 12 };
            let right_specs: [(&str, Icon, i32, Option<Panel>, Action); 5] = [
                ("", Icon::Search, btn_h, None, Action::ToggleBookSearch),
                ("", Icon::BookmarkAdd, btn_h, None, Action::AddBookmark),
                ("Закладки", Icon::Bookmarks, if icon_only { btn_h } else { lw("Закладки") }, Some(Panel::Bookmarks), Action::OpenPanel(Panel::Bookmarks)),
                ("Оглавление", Icon::Toc, if icon_only { btn_h } else { lw("Оглавление") }, Some(Panel::Toc), Action::OpenPanel(Panel::Toc)),
                ("Настройки", Icon::Settings, if icon_only { btn_h } else { lw("Настройки") }, Some(Panel::Settings), Action::OpenPanel(Panel::Settings)),
            ];
            let gap = 6;
            let fs_w = btn_h;
            let total_right: i32 = right_specs.iter().map(|s| s.2).sum::<i32>() + fs_w + gap * (right_specs.len() as i32);
            let mut bx = (w - 10 - total_right).max(10 + back_w + 8);

            let title_x = 10 + back_w + 14;
            let title_w = bx - title_x - 14;
            if title_w > 90 {
                p.text_box(
                    &book_title,
                    title_x,
                    by,
                    title_w,
                    btn_h,
                    sans(14, false),
                    pal.muted,
                    DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
                );
            }

            for (label, icon, bw, pkind, action) in right_specs {
                let active = pkind.map_or(matches!(action, Action::ToggleBookSearch) && self.search_open, |pk| self.panel == pk);
                let (bg, fg) = if active {
                    (pal.accent, pal.on_accent)
                } else {
                    self.btn_fill(pal, bx, by, bw, btn_h, false, true)
                };
                p.round_rect(bx, by, bw, btn_h, tok.radius_btn, bg);
                if icon_only || label.is_empty() {
                    draw_icon(p, icon, bx + (bw - tok.icon_sm) / 2, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, fg);
                } else {
                    draw_icon(p, icon, bx + 10, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, fg);
                    p.text_box(
                        label,
                        bx + 10 + tok.icon_sm + 8,
                        by,
                        bw - 22 - tok.icon_sm,
                        btn_h,
                        sans(14, active),
                        fg,
                        DT_SINGLELINE | DT_VCENTER | DT_LEFT,
                    );
                }
                self.hit(bx, by, bw, btn_h, tok.radius_btn, action);
                bx += bw + gap;
            }
            let (fbg, ffg) = if self.fullscreen {
                (pal.accent, pal.on_accent)
            } else {
                self.btn_fill(pal, bx, by, fs_w, btn_h, false, true)
            };
            p.round_rect(bx, by, fs_w, btn_h, tok.radius_btn, fbg);
            draw_icon(p, Icon::Fullscreen, bx + (fs_w - tok.icon_sm) / 2, by + (btn_h - tok.icon_sm) / 2, tok.icon_sm, ffg);
            self.hit(bx, by, fs_w, btn_h, tok.radius_btn, Action::ToggleFullscreen);
        }

        // Плавающая панель поиска по тексту книги (Ctrl+F)
        if self.search_open {
            let sbh = if tok.mouse { 40 } else { 48 };
            let sbw = (w - 24).min(560);
            let sbx = (w - sbw) / 2;
            let sby = if show_panels && !self.bar_at_bottom() { tok.top_h + 6 } else { 8 };
            p.round_rect(sbx, sby, sbw, sbh, tok.radius_btn + 2, pal.surface);
            p.border_round_rect(sbx, sby, sbw, sbh, tok.radius_btn + 2, pal.accent, 1);
            draw_icon(p, Icon::Search, sbx + 10, sby + (sbh - 16) / 2, 16, pal.muted);

            let btn_sz = if tok.mouse { 28 } else { 36 };
            let btn_y = sby + (sbh - btn_sz) / 2;
            let close_x = sbx + sbw - btn_sz - 6;
            let next_x = close_x - btn_sz - 4;
            let prev_x = next_x - btn_sz - 4;
            let cnt_w = 64;
            let cnt_x = prev_x - cnt_w - 4;

            let q_text = if self.search_query.is_empty() {
                "Поиск по книге (от 2 букв)…|".to_string()
            } else {
                format!("{}|", self.search_query)
            };
            let q_col = if self.search_query.is_empty() { pal.muted } else { pal.text };
            p.text_box(
                &q_text,
                sbx + 32,
                sby,
                (cnt_x - sbx - 36).max(60),
                sbh,
                sans(14, false),
                q_col,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
            );
            let cnt_str = if self.search_query.trim().chars().count() < 2 {
                "—".to_string()
            } else if self.search_busy {
                "Поиск…".to_string()
            } else if self.search_hits.is_empty() {
                "0 совп.".to_string()
            } else {
                format!("{} / {}", self.search_idx + 1, self.search_hits.len())
            };
            p.text_center(&cnt_str, cnt_x, sby, cnt_w, sbh, sans(12, false), pal.muted);

            let has_hits = !self.search_hits.is_empty();
            p.round_rect(prev_x, btn_y, btn_sz, btn_sz, 6, pal.surface2);
            p.text_center("‹", prev_x, btn_y, btn_sz, btn_sz, sans(16, true), if has_hits { pal.text } else { pal.muted });
            if has_hits {
                self.hit(prev_x, btn_y, btn_sz, btn_sz, 6, Action::SearchPrev);
            }
            p.round_rect(next_x, btn_y, btn_sz, btn_sz, 6, pal.surface2);
            p.text_center("›", next_x, btn_y, btn_sz, btn_sz, sans(16, true), if has_hits { pal.text } else { pal.muted });
            if has_hits {
                self.hit(next_x, btn_y, btn_sz, btn_sz, 6, Action::SearchNext);
            }
            p.text_center("×", close_x, btn_y, btn_sz, btn_sz, sans(16, true), pal.muted);
            self.hit(close_x, btn_y, btn_sz, btn_sz, 6, Action::CloseBookSearch);
        }

        // Всплывающая карточка сноски FB2/EPUB внизу страницы
        if let Some((fn_key, fn_body)) = self.active_footnote.clone() {
            let fw = (w - 28).min(540);
            let fh = 132;
            let fx = (w - fw) / 2;
            let fy = (cbottom - fh - 10).max(ctop + 8);
            p.round_rect(fx, fy, fw, fh, tok.radius_card, pal.surface);
            p.border_round_rect(fx, fy, fw, fh, tok.radius_card, pal.accent, 2);
            let hdr = format!("Примечание [{}]", fn_key);
            p.text_box(&hdr, fx + 16, fy + 10, fw - 110, 22, sans(13, true), pal.accent, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
            let cbw = 78;
            let cbh = 28;
            let cbx = fx + fw - cbw - 12;
            let cby = fy + 8;
            p.round_rect(cbx, cby, cbw, cbh, tok.radius_btn, pal.surface2);
            p.text_center("Закрыть", cbx, cby, cbw, cbh, sans(12, true), pal.text);
            self.hit(cbx, cby, cbw, cbh, tok.radius_btn, Action::CloseFootnote);
            p.text_box(&fn_body, fx + 16, fy + 38, fw - 32, fh - 48, sans(14, false), pal.text, DT_WORDBREAK | DT_LEFT);
        }

        // Нижняя панель: скрыта в режиме единой компактной панели (single_bar)
        if !single_bar && tok.bottom_h > 0 {
        let by0 = h - tok.bottom_h;
        p.fill_rect(0, by0, w, tok.bottom_h, pal.surface);
        p.fill_rect(0, by0, w, 1, pal.border);

        if !self.store.settings.show_nav_buttons {
            let status_w = 235.min(w - 60);
            let bar_x = 12;
            let bar_w = (w - status_w - 32).max(40);
            let bar_y = by0 + (tok.bottom_h - 4) / 2;
            p.round_rect(bar_x, bar_y, bar_w, 4, 2, pal.surface2);
            let fill_w = ((bar_w as f64 * info.percent as f64 / 100.0).round() as i32).max(4).min(bar_w);
            p.round_rect(bar_x, bar_y, fill_w, 4, 2, pal.accent);
            p.circle_fill(bar_x + fill_w, bar_y + 2, 5, pal.accent);
            self.scrub_rect = Some((bar_x, bar_y, bar_w, 4));
            p.text_box(
                &status,
                w - status_w - 12,
                by0,
                status_w,
                tok.bottom_h,
                sans(11, false),
                pal.muted,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
            );
        } else if tok.mouse {
            let bw = 112;
            let bh = 36;
            let by = by0 + (tok.bottom_h - bh) / 2;

            let (pbg, pfg) = self.btn_fill(pal, 12, by, bw, bh, false, prev_enabled);
            p.round_rect(12, by, bw, bh, tok.radius_btn, pbg);
            draw_icon(p, Icon::Prev, 22, by + (bh - 16) / 2, 16, pfg);
            p.text_box("Назад", 42, by, bw - 50, bh, sans(14, true), pfg, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
            if prev_enabled {
                self.hit(12, by, bw, bh, tok.radius_btn, Action::PrevPage);
            }

            let nx = w - 12 - bw;
            let (nbg, nfg) = self.btn_fill(pal, nx, by, bw, bh, true, next_enabled);
            p.round_rect(nx, by, bw, bh, tok.radius_btn, nbg);
            p.text_box("Вперёд", nx + 14, by, bw - 44, bh, sans(14, true), nfg, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
            draw_icon(p, Icon::Next, nx + bw - 28, by + (bh - 16) / 2, 16, nfg);
            if next_enabled {
                self.hit(nx, by, bw, bh, tok.radius_btn, Action::NextPage);
            }

            let mut mid_x = 12 + bw + 14;
            // PDF/DjVu: быстрые кнопки масштаба и «1/2 листа» (в компактных раскладках они только в настройках).
            if self.reader.as_ref().map_or(false, |r| r.fixed.is_some()) && w >= 900 {
                let s = &self.store.settings;
                let (ch_, cy_) = (30, by0 + 8);
                let zl = pdf_zoom_label(s);
                let (spread, nz) = (s.pdf_spread, 3);
                let mut cx = mid_x;
                for (lbl, wd, sel, act) in [
                    ("−", 32, false, Action::PdfZoomOut),
                    (zl.as_str(), 74, false, Action::TogglePdfFitPage),
                    ("+", 32, false, Action::PdfZoomIn),
                    ("1", 32, !spread, Action::TogglePdfSpread),
                    ("2", 32, spread, Action::TogglePdfSpread),
                ] {
                    self.chip(p, pal, tok, cx, cy_, wd, ch_, lbl, sel, true, true, act);
                    cx += wd + if nz > 0 { 6 } else { 0 };
                }
                mid_x = cx + 8;
            }
            let mid_w = (nx - mid_x - 14).max(60);
            let full_status = if mid_w >= 500 {
                format!("{}   ·   Ctrl+F поиск · F11 экран · ←/→ листать", status)
            } else {
                status
            };
            p.text_box(
                &full_status,
                mid_x,
                by0 + 5,
                mid_w,
                22,
                sans(12, false),
                pal.muted,
                DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
            );
            let bar_w = mid_w.min(340);
            let bar_x = mid_x + (mid_w - bar_w) / 2;
            let bar_y = by0 + tok.bottom_h - 12;
            p.round_rect(bar_x, bar_y, bar_w, 4, 2, pal.surface2);
            let fill_w = ((bar_w as f64 * info.percent as f64 / 100.0).round() as i32).max(4).min(bar_w);
            p.round_rect(bar_x, bar_y, fill_w, 4, 2, pal.accent);
            self.scrub_rect = Some((bar_x, bar_y, bar_w, 4));
        } else {
            // Сенсор: бегунок прогресса + статус/часы сверху + 2 крупные кнопки под большой палец
            let status_w = 220.min(w - 60);
            let bar_x = 12;
            let bar_w = (w - status_w - 32).max(40);
            let bar_y = by0 + 11;
            p.round_rect(bar_x, bar_y, bar_w, 4, 2, pal.surface2);
            let fill_w = ((bar_w as f64 * info.percent as f64 / 100.0).round() as i32).max(4).min(bar_w);
            p.round_rect(bar_x, bar_y, fill_w, 4, 2, pal.accent);
            self.scrub_rect = Some((bar_x, bar_y, bar_w, 4));
            p.text_box(&status, w - status_w - 12, by0 + 3, status_w, 20, sans(12, false), pal.muted, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            let pad = 12;
            let gap = 10;
            let btn_h = 52;
            let btn_y = by0 + 26;
            let bw = (w - 2 * pad - gap) / 2;

            let (pbg, pfg) = self.btn_fill(pal, pad, btn_y, bw, btn_h, false, prev_enabled);
            p.round_rect(pad, btn_y, bw, btn_h, 14, pbg);
            p.text_center("‹ Назад", pad, btn_y, bw, btn_h, sans(18, true), pfg);
            if prev_enabled {
                self.hit(pad, btn_y, bw, btn_h, 14, Action::PrevPage);
            }

            let nx = pad + bw + gap;
            let (nbg, nfg) = self.btn_fill(pal, nx, btn_y, bw, btn_h, true, next_enabled);
            p.round_rect(nx, btn_y, bw, btn_h, 14, nbg);
            p.text_center("Вперёд ›", nx, btn_y, bw, btn_h, sans(18, true), nfg);
            if next_enabled {
                self.hit(nx, btn_y, bw, btn_h, 14, Action::NextPage);
            }
        }
        }

        if panel_open {
            self.paint_sheet(p, pal, tok, &info);
        } else {
            self.sheet_seen = Panel::None;
        }
    }

    // ------------------------------------------------------------ панели (шторки)

    fn paint_sheet(&mut self, p: &Painter, pal: &Palette, tok: UiTokens, _info: &PageInfo) {
        let (w, h) = (self.win_w, self.win_h);
        let max_sw = 680.min(w - 24);
        let sx = (w - max_sw) / 2;
        let shown = self.panel;
        // Появление шторки: плавный подъём на ~36 px за 220 мс (ease-out cubic).
        if self.sheet_seen != shown {
            self.sheet_seen = shown;
            self.sheet_t0 = std::time::Instant::now();
        }
        let t = (self.sheet_t0.elapsed().as_secs_f32() / 0.22).min(1.0);
        let slide = ((1.0 - t).powi(3) * 36.0).round() as i32;
        if !self.bg_restored {
            let top = if self.screen == Screen::Library || self.bar_at_bottom() { 0 } else { tok.top_h };
            p.scrim(0, top, w, h - top, pal.overlay, (90.0 * (1.0 - (1.0 - t).powi(3))) as u8);
            if t >= 1.0 && self.panel != Panel::None && self.sheet_seen == self.panel && self.sheet_t0.elapsed().as_millis() >= 240 {
                p.snap_save(0, 0, w, h);
                self.bg_cache = Some((self.sheet_bg_key(), self.hits.clone()));
            }
        }
        let sheet_top = if self.screen == Screen::Library || self.bar_at_bottom() { 0 } else { tok.top_h };
        let sy = sheet_top + 8 + slide;
        let sw = max_sw;
        let sh = h - sheet_top - if self.screen == Screen::Library { 0 } else { tok.bottom_h } - 16;
        if sh < 90 {
            return;
        }
        p.round_rect(sx, sy, sw, sh, tok.radius_card + 2, pal.surface);
        p.border_round_rect(sx, sy, sw, sh, tok.radius_card + 2, pal.border, 1);

        let title = match shown {
            Panel::Toc => "Оглавление",
            Panel::Bookmarks => "Закладки",
            Panel::Settings => "Настройки",
            Panel::About => "О программе",
            Panel::None => "",
        };
        let head_h = if tok.mouse { 50 } else { 58 };
        p.text_box(
            title,
            sx + 20,
            sy + 6,
            sw - 140,
            head_h - 10,
            serif(22, true, false),
            pal.text,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT,
        );
        let done_w = 96;
        let done_h = if tok.mouse { 34 } else { 42 };
        let done_x = sx + sw - done_w - 14;
        let done_y = sy + (head_h - done_h) / 2;
        let (dbg, dfg) = self.btn_fill(pal, done_x, done_y, done_w, done_h, false, true);
        p.round_rect(done_x, done_y, done_w, done_h, tok.radius_btn, dbg);
        p.text_center("Готово", done_x, done_y, done_w, done_h, sans(14, true), dfg);
        self.hit(done_x, done_y, done_w, done_h, tok.radius_btn, Action::ClosePanel);
        p.fill_rect(sx + 14, sy + head_h - 1, sw - 28, 1, pal.border);

        let rx = sx + 14;
        let rw = sw - 28;
        let rows_top = sy + head_h + 6;
        let rows_h = (sh - head_h - 14).max(20);

        match shown {
            Panel::Toc => self.paint_toc(p, pal, tok, rx, rows_top, rw, rows_h),
            Panel::Bookmarks => self.paint_bookmarks(p, pal, tok, rx, rows_top, rw, rows_h),
            Panel::Settings => self.paint_settings(p, pal, tok, rx, rows_top, rw, rows_h),
            Panel::About => self.paint_about(p, pal, tok, rx, rows_top, rw, rows_h),
            Panel::None => {}
        }
    }

    /// Подсветка выделенного текста и плашка «Копировать / Снять».
    fn paint_selection(&mut self, p: &Painter, pal: &Palette, tok: UiTokens, ctop: i32, ch: i32, w: i32) {
        self.sel_pill = None;
        let Some(sel) = self.sel else { return };
        if sel.is_empty() {
            return;
        }
        let (s, e) = sel.ordered();
        let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
        {
            let Some(r) = &self.reader else { return };
            if let Some(f) = &r.fixed {
                if self.sel_cache.len() > 96 {
                    self.sel_cache.clear();
                }
                for (page, rect, fl, fr) in &f.view_rects {
                    if *page < s.unit || *page > e.unit || *fr <= *fl {
                        continue;
                    }
                    let a = if *page == s.unit { s.ch } else { 0 };
                    let b = if *page == e.unit { e.ch } else { usize::MAX };
                    let doc = f.doc.clone();
                    let list = self.sel_cache.entry((*page, a, b)).or_insert_with(|| doc.selection_rects(*page, a, b));
                    for q in list.iter() {
                        let x0 = rect.0 as f32 + (q[0] - fl) / (fr - fl) * rect.2 as f32;
                        let x1 = rect.0 as f32 + (q[2] - fl) / (fr - fl) * rect.2 as f32;
                        let y0 = rect.1 as f32 + q[1] * rect.3 as f32;
                        let y1 = rect.1 as f32 + q[3] * rect.3 as f32;
                        rects.push((x0.round() as i32, y0.round() as i32, ((x1 - x0).round() as i32).max(2), ((y1 - y0).round() as i32).max(2)));
                    }
                }
            } else {
                let layout = &r.layout;
                let col_x = (w - layout.params.width) / 2;
                let family = layout.params.family;
                let measure = move |wd: &crate::layout::Word, t: &str| {
                    platform::measure_text(platform::font_key_for(family, wd.px, wd.style.bold, wd.style.italic), t)
                };
                let first = layout.top_line_index(r.scroll);
                let mut last = first;
                while last < layout.lines.len() && (layout.lines[last].y as f64) < r.scroll + ch as f64 {
                    last += 1;
                }
                for (rx, ry, rw, rh) in crate::selection::reflow_rects(layout, s, e, first..last, &measure) {
                    rects.push((col_x + rx, ctop + ry - r.scroll.round() as i32, rw, rh));
                }
            }
        }
        let clip = p.push_clip(0, ctop, w, ch);
        for (x, y, rw, rh) in rects {
            p.scrim(x, y, rw, rh, pal.accent, 85);
        }
        p.pop_clip(clip);

        // Плавающая плашка действий — только когда жест выделения закончен.
        if !self.sel_dragging {
            let (bh, gap) = (if tok.mouse { 36 } else { 46 }, 8);
            let (cw, xw) = (150, 110);
            let pw = cw + xw + gap + 16;
            let px = (w - pw) / 2;
            let py = ctop + ch - bh - 22;
            p.round_rect(px, py, pw, bh + 16, tok.radius_card, pal.surface);
            p.border_round_rect(px, py, pw, bh + 16, tok.radius_card, pal.border, 1);
            let by = py + 8;
            let (bg, fg) = self.btn_fill(pal, px + 8, by, cw, bh, true, true);
            p.round_rect(px + 8, by, cw, bh, tok.radius_btn, bg);
            p.text_center("Копировать", px + 8, by, cw, bh, sans(14, true), fg);
            self.hit(px + 8, by, cw, bh, tok.radius_btn, Action::CopySelection);
            let (bg2, fg2) = self.btn_fill(pal, px + 8 + cw + gap, by, xw, bh, false, true);
            p.round_rect(px + 8 + cw + gap, by, xw, bh, tok.radius_btn, bg2);
            p.text_center("Снять", px + 8 + cw + gap, by, xw, bh, sans(14, true), fg2);
            self.hit(px + 8 + cw + gap, by, xw, bh, tok.radius_btn, Action::ClearSelection);
            self.sel_pill = Some((px, py, pw, bh + 16));
        }
    }

    /// «О программе»: версия и обновления, что нового, краткая инструкция (прокручивается).
    fn paint_about(&mut self, p: &Painter, pal: &Palette, tok: UiTokens, rx: i32, rows_top: i32, rw: i32, rows_h: i32) {
        use crate::about::Kind;
        let pad = 16;
        let tw = (rw - 2 * pad).max(120);
        let body = sans(14, false);
        let bold = sans(14, true);
        let btn_h = if tok.mouse { 38 } else { 46 };

        // Раскладка: сначала считаем высоту содержимого, потом рисуем со смещением прокрутки.
        enum It {
            Title(String),
            Status(String),
            Button(String, Action, bool),
            Head(String),
            Sub(String),
            Text(Vec<String>, bool),
            Qr,
        }
        let ver = crate::update::current_version();
        let mut items: Vec<It> = vec![It::Title(format!("MiniReader {ver}"))];
        let status = if self.update_installing {
            "Устанавливается обновление…".to_string()
        } else if self.update_checking {
            "Проверяю обновления…".to_string()
        } else if let Some(u) = &self.update {
            format!("Доступна новая версия {}", u.version)
        } else {
            "Установлена последняя известная версия".to_string()
        };
        items.push(It::Status(status));
        match &self.update {
            Some(u) => items.push(It::Button(format!("Установить версию {}", u.version), Action::AskInstallUpdate, true)),
            None => items.push(It::Button("Проверить обновления".to_string(), Action::CheckUpdates, false)),
        }
        items.push(It::Head("Что нового".to_string()));
        for l in crate::about::whats_new(3) {
            match l.kind {
                Kind::Sub => items.push(It::Sub(l.text)),
                _ => items.push(It::Text(wrap_text(body, &l.text, tw - 18), true)),
            }
        }
        items.push(It::Head("Как пользоваться".to_string()));
        for l in crate::about::help() {
            items.push(It::Text(wrap_text(body, &l.text, tw - 18), true));
        }
        items.push(It::Head("Поделиться приложением".to_string()));
        items.push(It::Text(wrap_text(body, "Наведите камеру на QR-код, чтобы открыть страницу скачивания последней версии, или скопируйте ссылку.", tw), false));
        items.push(It::Qr);
        items.push(It::Button("Копировать ссылку".to_string(), Action::CopyShareLink, false));

        let line_h = 21;
        let qr = crate::qr::encode(crate::about::SHARE_URL);
        let qr_mod = 6;
        let qr_quiet = 4;
        let qr_side = qr.as_ref().map_or(0, |q| (q.size as i32 + 2 * qr_quiet) * qr_mod);
        let qr_total = qr_side + 14;
        let height_of = |it: &It| -> i32 {
            match it {
                It::Title(_) => 40,
                It::Status(_) => 26,
                It::Button(..) => btn_h + 14,
                It::Head(_) => 46,
                It::Sub(_) => 30,
                It::Text(lines, _) => lines.len() as i32 * line_h + 6,
                It::Qr => qr_total,
            }
        };
        let total: i32 = items.iter().map(&height_of).sum::<i32>() + 12;
        self.sheet_max_scroll = (total - rows_h).max(0) as f64;
        self.sheet_scroll = self.sheet_scroll.clamp(0.0, self.sheet_max_scroll);

        let clip = p.push_clip(rx, rows_top, rw, rows_h);
        let mut y = rows_top - self.sheet_scroll.round() as i32;
        let x = rx + pad;
        for it in &items {
            let h = height_of(it);
            if y + h >= rows_top && y <= rows_top + rows_h {
                match it {
                    It::Title(t) => {
                        p.text_box(t, x, y + 4, tw, 34, serif(24, true, false), pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
                    }
                    It::Status(t) => {
                        p.text_box(t, x, y, tw, 24, body, pal.muted, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
                    }
                    It::Button(label, action, primary) => {
                        let bw = tw.min(300);
                        let by = y + 4;
                        let enabled = !self.update_installing && !self.update_checking;
                        let (bg, fg) = self.btn_fill(pal, x, by, bw, btn_h, *primary, enabled);
                        p.round_rect(x, by, bw, btn_h, tok.radius_btn, bg);
                        p.text_box(label, x + 8, by, bw - 16, btn_h, bold, fg, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
                        if enabled && by >= rows_top && by + btn_h <= rows_top + rows_h {
                            self.hit(x, by, bw, btn_h, tok.radius_btn, action.clone());
                        }
                    }
                    It::Head(t) => {
                        p.text_box(t, x, y + 14, tw, 26, sans(17, true), pal.accent, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
                        p.fill_rect(x, y + 42, tw, 1, pal.border);
                    }
                    It::Sub(t) => {
                        p.text_box(t, x, y + 6, tw, 24, bold, pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
                    }
                    It::Text(lines, bullet) => {
                        for (i, ln) in lines.iter().enumerate() {
                            let ly = y + 3 + i as i32 * line_h;
                            if *bullet && i == 0 {
                                p.circle_fill(x + 5, ly + line_h / 2, 2, pal.accent);
                            }
                            let tx = if *bullet { x + 18 } else { x };
                            p.text_box(ln, tx, ly, tw - (tx - x), line_h, body, pal.text, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
                        }
                    }
                    It::Qr => {
                        // Белая подложка и чёрные модули независимо от темы — так код читается камерой.
                        if let Some(q) = &qr {
                            let (qx, qy) = (x, y + 4);
                            p.fill_rect(qx, qy, qr_side, qr_side, 0xFFFFFF);
                            for my in 0..q.size {
                                for mx in 0..q.size {
                                    if q.dark(mx, my) {
                                        p.fill_rect(qx + (mx as i32 + qr_quiet) * qr_mod, qy + (my as i32 + qr_quiet) * qr_mod, qr_mod, qr_mod, 0x000000);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            y += h;
        }
        p.pop_clip(clip);
    }

    fn paint_toc(&mut self, p: &Painter, pal: &Palette, tok: UiTokens, rx: i32, rows_top: i32, rw: i32, rows_h: i32) {
        let Some(reader) = &self.reader else { return };
        // PDF/DjVu: оглавление берётся из закладок документа (fixed.outline).
        let fixed_outline: Vec<String> = match reader.fixed.as_ref() {
            Some(f) => f
                .outline
                .iter()
                .map(|o| {
                    let t = o.title.trim();
                    let t = if t.is_empty() { format!("Стр. {}", o.page + 1) } else { t.to_string() };
                    format!("{}{}", "    ".repeat(o.level.min(4)), t)
                })
                .collect(),
            None => Vec::new(),
        };
        let fixed_pages: Vec<String> = match reader.fixed.as_ref() {
            Some(f) if f.outline.is_empty() => (0..f.page_count()).map(|i| format!("Стр. {}", i + 1)).collect(),
            _ => Vec::new(),
        };
        let chapters: Vec<String> = if !fixed_outline.is_empty() {
            fixed_outline
        } else if !fixed_pages.is_empty() {
            fixed_pages
        } else {
            reader
                .book
                .chapters
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let t = c.title.trim();
                    if t.is_empty() { format!("Глава {}", i + 1) } else { t.to_string() }
                })
                .collect()
        };
        let cur = self.current_chapter_pub();
        let row_h = tok.row_h;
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
            let hovered = self.is_hovered(rx, ry, rw, row_h - 4);
            if active {
                p.round_rect(rx, ry, rw, row_h - 4, tok.radius_btn, pal.accent_soft);
            } else if hovered {
                p.round_rect(rx, ry, rw, row_h - 4, tok.radius_btn, pal.surface2);
            }
            let key = sans(15, active);
            let color = if active { pal.accent } else { pal.text };
            p.text_box(
                title,
                rx + 16,
                ry,
                rw - 32,
                row_h - 4,
                key,
                color,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
            );
            if ry >= rows_top && ry + row_h - 4 <= rows_top + rows_h {
                self.hit(rx, ry, rw, row_h - 4, tok.radius_btn, Action::GotoChapter(i));
            }
        }
        p.pop_clip(clip);
    }

    fn paint_bookmarks(&mut self, p: &Painter, pal: &Palette, tok: UiTokens, rx: i32, rows_top: i32, rw: i32, rows_h: i32) {
        let Some(reader) = &self.reader else { return };
        let marks: Vec<crate::store::Bookmark> = self.store.bookmarks_of(&reader.book_id).to_vec();
        let add_h: i32 = tok.btn_h;
        let hint_h: i32 = if marks.is_empty() { 72 } else { 0 };
        let mark_h: i32 = if tok.mouse { 76 } else { 84 };
        let content_h = (add_h + 12 + hint_h) as f64 + (marks.len() * mark_h as usize) as f64;
        self.sheet_max_scroll = (content_h - rows_h as f64).max(0.0);
        self.sheet_scroll = self.sheet_scroll.clamp(0.0, self.sheet_max_scroll);

        let clip = p.push_clip(rx, rows_top, rw, rows_h);

        let add_y = rows_top - self.sheet_scroll.round() as i32;
        if add_y + add_h >= rows_top && add_y <= rows_top + rows_h {
            let (bg, fg) = self.btn_fill(pal, rx, add_y, rw, add_h, true, true);
            p.round_rect(rx, add_y, rw, add_h, tok.radius_btn, bg);
            p.text_center("+ Добавить закладку", rx, add_y, rw, add_h, sans(15, true), fg);
            self.hit(rx, add_y, rw, add_h, tok.radius_btn, Action::AddBookmark);
        }

        let mut y = rows_top + add_h + 12 - self.sheet_scroll.round() as i32;
        if marks.is_empty() {
            if y + hint_h >= rows_top && y <= rows_top + rows_h {
                let hint = "Закладок пока нет.\nДобавьте закладку с текущей страницы — она запомнит цитату и точное место.";
                p.text_box(hint, rx + 6, y + 6, rw - 12, hint_h, sans(14, false), pal.muted, DT_WORDBREAK | DT_LEFT);
            }
        } else {
            for (i, m) in marks.iter().enumerate() {
                if y + mark_h >= rows_top && y <= rows_top + rows_h {
                    p.round_rect(rx, y, rw, mark_h - 6, tok.radius_btn, pal.surface2);
                    let quote = if m.quote.trim().is_empty() { "Без цитаты" } else { m.quote.trim() };
                    p.text_box(quote, rx + 14, y + 8, rw - 70, 40, sans(14, false), pal.text, DT_WORDBREAK | DT_LEFT | DT_END_ELLIPSIS);
                    p.text_box(
                        &format!("{}% книги", m.percent),
                        rx + 14,
                        y + mark_h - 28,
                        200,
                        18,
                        sans(12, true),
                        pal.accent,
                        DT_SINGLELINE | DT_VCENTER | DT_LEFT,
                    );
                    let del_sz = if tok.mouse { 34 } else { 44 };
                    let dx = rx + rw - del_sz - 10;
                    let dy = y + (mark_h - 6 - del_sz) / 2;
                    draw_icon(p, Icon::Delete, dx + (del_sz - 18) / 2, dy + (del_sz - 18) / 2, 18, pal.muted);
                    if y >= rows_top && y + mark_h - 6 <= rows_top + rows_h {
                        self.hit(rx, y, rw, mark_h - 6, tok.radius_btn, Action::JumpBookmark(i));
                        self.hit(dx, dy, del_sz, del_sz, del_sz / 2, Action::DeleteBookmark(i));
                    }
                }
                y += mark_h;
            }
        }
        p.pop_clip(clip);
    }

    #[allow(clippy::too_many_arguments)]
    fn chip(
        &mut self,
        p: &Painter,
        pal: &Palette,
        tok: UiTokens,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: &str,
        selected: bool,
        enabled: bool,
        visible: bool,
        action: Action,
    ) {
        let (bg, fg) = if selected {
            (pal.accent, pal.on_accent)
        } else {
            self.btn_fill(pal, x, y, w, h, false, enabled)
        };
        p.round_rect(x, y, w, h, tok.radius_btn, bg);
        p.text_box(
            label,
            x + 4,
            y,
            w - 8,
            h,
            sans(13, selected),
            fg,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
        );
        if enabled && visible {
            self.hit(x, y, w, h, tok.radius_btn, action);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stepper(
        &mut self,
        p: &Painter,
        pal: &Palette,
        tok: UiTokens,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        value: &str,
        dec: Action,
        inc: Action,
        dec_enabled: bool,
        inc_enabled: bool,
        visible: bool,
    ) {
        let bw = if tok.mouse { 38 } else { 48 };
        let vw = (w - 2 * bw - 12).max(48);
        let (dbg, dfg) = self.btn_fill(pal, x, y, bw, h, false, dec_enabled);
        p.round_rect(x, y, bw, h, tok.radius_btn, dbg);
        draw_icon(p, Icon::FontMinus, x + (bw - 16) / 2, y + (h - 16) / 2, 16, dfg);
        if dec_enabled && visible {
            self.hit(x, y, bw, h, tok.radius_btn, dec);
        }

        p.text_box(value, x + bw + 6, y, vw, h, sans(15, true), pal.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER);

        let x2 = x + bw + 6 + vw + 6;
        let (ibg, ifg) = self.btn_fill(pal, x2, y, bw, h, false, inc_enabled);
        p.round_rect(x2, y, bw, h, tok.radius_btn, ibg);
        draw_icon(p, Icon::FontPlus, x2 + (bw - 16) / 2, y + (h - 16) / 2, 16, ifg);
        if inc_enabled && visible {
            self.hit(x2, y, bw, h, tok.radius_btn, inc);
        }
    }

    fn paint_settings(&mut self, p: &Painter, pal: &Palette, tok: UiTokens, rx: i32, rows_top: i32, rw: i32, rows_h: i32) {
        let s = self.store.settings.clone();
        let stacked = rw < 520;
        let custom_fonts = platform::custom_fonts();
        let mut all_fonts: Vec<(String, String)> = FONTS.iter().map(|(id, l)| ((*id).to_string(), (*l).to_string())).collect();
        for cf in custom_fonts {
            all_fonts.push((format!("custom:{}", cf), cf.clone()));
        }

        let rows: [(&str, u8); 33] = [
            ("Шрифт", 0),
            ("Размер шрифта", 1),
            ("Межстрочный интервал", 2),
            ("Межбуквенный интервал", 17),
            ("Текст на всю ширину", 24),
            ("Ширина полосы", 3),
            ("Боковые поля", 4),
            ("Отступы сверху и снизу", 5),
            ("Тема оформления", 6),
            ("Оттенок фона и текста", 19),
            ("Тема по системе Windows", 18),
            ("Перекрытие страниц", 7),
            ("Выравнивать по ширине", 8),
            ("Переносы слов", 9),
            ("Автоформатирование текста", 10),
            ("Зоны касания", 11),
            ("Правая зона «Вперёд»", 20),
            ("Прокрутка пальцем (1:1)", 21),
            ("PDF/DjVu: масштаб страниц", 26),
            ("PDF/DjVu: листов на экране", 29),
            ("PDF/DjVu: цвет и поля", 27),
            ("Компоновка панелей", 25),
            ("Положение панели", 28),
            ("Кнопки Назад/Вперёд внизу", 22),
            ("Подтверждать выход по ×", 23),
            ("Панели при открытии", 12),
            ("Режим ввода", 14),
            ("Автообновление", 15),
            ("Обновления", 16),
            ("Листание страниц", 32),
            ("Выделение и копирование текста", 31),
            ("О программе", 30),
            ("Закрыть книгу", 13),
        ];

        let ctrl_h = if tok.mouse { 36 } else { 44 };
        let font_rows = ((all_fonts.len() + 2) / 3).max(1) as i32;
        let theme_rows = ((THEMES.len() + 3) / 4).max(1) as i32;
        let row_height_of = |kind: u8| -> i32 {
            if kind == 0 {
                let grid_h = font_rows * (ctrl_h + 6);
                if stacked { 28 + grid_h + 8 } else { grid_h.max(tok.row_h) + 8 }
            } else if kind == 6 {
                let grid_h = theme_rows * (ctrl_h + 6);
                if stacked { 28 + grid_h + 8 } else { grid_h.max(tok.row_h) + 8 }
            } else if kind == 13 {
                ctrl_h + 24
            } else if kind == 27 {
                if stacked {
                    26 + ctrl_h * 2 + 6 + 14
                } else {
                    ctrl_h * 2 + 6 + 16
                }
            } else if stacked {
                26 + ctrl_h + 14
            } else {
                tok.row_h
            }
        };

        let has_book = self.reader.is_some();
        let content_h: f64 = rows.iter().filter(|(_, k)| *k != 13 || has_book).map(|(_, k)| row_height_of(*k) as f64).sum::<f64>() + 8.0;
        self.sheet_max_scroll = (content_h - rows_h as f64).max(0.0);
        self.sheet_scroll = self.sheet_scroll.clamp(0.0, self.sheet_max_scroll);

        let label_w = if stacked { rw - 16 } else { 200 };
        let x1 = if stacked { rx + 8 } else { rx + label_w + 10 };
        let cw = if stacked { (rw - 16).max(120) } else { (rx + rw - 8 - x1).max(140) };

        let clip = p.push_clip(rx, rows_top, rw, rows_h);
        let mut ry = rows_top - self.sheet_scroll.round() as i32;

        for (label, kind) in rows {
            if kind == 13 && self.reader.is_none() {
                continue; // «Закрыть книгу» — только когда книга открыта
            }
            let rh = row_height_of(kind);
            if ry + rh >= rows_top && ry <= rows_top + rows_h {
                let visible = ry >= rows_top && ry + rh <= rows_top + rows_h;
                if kind == 13 {
                    let bwid = cw.min(320).max(160);
                    let bx = if stacked { x1 } else { rx + (rw - bwid) / 2 };
                    let by = ry + (rh - ctrl_h) / 2;
                    let (bg, _) = self.btn_fill(pal, bx, by, bwid, ctrl_h, false, true);
                    p.round_rect(bx, by, bwid, ctrl_h, tok.radius_btn, bg);
                    p.text_center("Закрыть книгу…", bx, by, bwid, ctrl_h, sans(15, true), pal.danger);
                    if visible {
                        self.hit(bx, by, bwid, ctrl_h, tok.radius_btn, Action::AskCloseBook);
                    }
                } else {
                    let ly = if stacked { ry + 4 } else { ry };
                    let lh = if stacked { 22 } else { rh };
                    p.text_box(
                        label,
                        rx + 8,
                        ly,
                        label_w,
                        lh,
                        sans(14, false),
                        pal.text,
                        DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
                    );
                    p.fill_rect(rx + 8, ry + rh - 1, rw - 16, 1, pal.border);
                    let cy = if stacked { ry + 28 } else if kind == 27 { ry + 8 } else { ry + (rh - ctrl_h) / 2 };

                    match kind {
                        0 => {
                            let cols = 3;
                            let gap = 6;
                            let cwid = (cw - gap * (cols - 1)) / cols;
                            for (fi, (fid, flabel)) in all_fonts.iter().enumerate() {
                                let col = (fi as i32) % cols;
                                let row = (fi as i32) / cols;
                                let fx = x1 + col * (cwid + gap);
                                let fy = if stacked { ry + 28 } else { ry + 6 } + row * (ctrl_h + 6);
                                let sel = s.font == *fid;
                                self.chip(p, pal, tok, fx, fy, cwid, ctrl_h, flabel, sel, true, visible, Action::SetFont(fid.clone()));
                            }
                        }
                        1 => {
                            let val = format!("{} px", s.font_size.round() as i32);
                            self.stepper(
                                p, pal, tok, x1, cy, cw, ctrl_h, &val,
                                Action::FontDelta(-1), Action::FontDelta(1),
                                s.font_size > FONT_SIZE_RANGE.0, s.font_size < FONT_SIZE_RANGE.1, visible,
                            );
                        }
                        2 => {
                            let val = format!("{:.2}", s.line_height);
                            self.stepper(
                                p, pal, tok, x1, cy, cw, ctrl_h, &val,
                                Action::LineHeightDelta(-1), Action::LineHeightDelta(1),
                                s.line_height > LINE_HEIGHT_RANGE.0 + 1e-6, s.line_height < LINE_HEIGHT_RANGE.1 - 1e-6, visible,
                            );
                        }
                        17 => {
                            let val = format!("{:+.1}", s.letter_spacing);
                            self.stepper(
                                p, pal, tok, x1, cy, cw, ctrl_h, &val,
                                Action::LetterSpacingDelta(-1), Action::LetterSpacingDelta(1),
                                s.letter_spacing > LETTER_SPACING_RANGE.0 + 1e-6, s.letter_spacing < LETTER_SPACING_RANGE.1 - 1e-6, visible,
                            );
                        }
                        24 => {
                            let lbl = if s.full_width { "На всю ширину" } else { "Колонка" };
                            self.chip(p, pal, tok, x1, cy, 150.min(cw), ctrl_h, lbl, s.full_width, true, visible, Action::ToggleFullWidth);
                        }
                        3 => {
                            let val = if s.full_width {
                                "Вся ширина".to_string()
                            } else {
                                format!("{} симв.", s.measure.round() as i32)
                            };
                            self.stepper(
                                p, pal, tok, x1, cy, cw, ctrl_h, &val,
                                Action::MeasureDelta(-2), Action::MeasureDelta(2),
                                !s.full_width && s.measure > MEASURE_RANGE.0,
                                !s.full_width && s.measure < MEASURE_RANGE.1,
                                visible,
                            );
                        }
                        4 => {
                            let val = format!("{} px", s.margin_x.round() as i32);
                            self.stepper(
                                p, pal, tok, x1, cy, cw, ctrl_h, &val,
                                Action::MarginDelta(-4), Action::MarginDelta(4),
                                s.margin_x > MARGIN_X_RANGE.0, s.margin_x < MARGIN_X_RANGE.1, visible,
                            );
                        }
                        5 => {
                            let val = format!("{} px", s.pad_v.round() as i32);
                            self.stepper(
                                p, pal, tok, x1, cy, cw, ctrl_h, &val,
                                Action::PadDelta(-4), Action::PadDelta(4),
                                s.pad_v > PAD_V_RANGE.0, s.pad_v < PAD_V_RANGE.1, visible,
                            );
                        }
                        6 => {
                            let cols = 4;
                            let gap = 6;
                            let cwid = (cw - (cols - 1) * gap) / cols;
                            for (ti, (tid, tlabel, _)) in THEMES.iter().enumerate() {
                                let col = (ti as i32) % cols;
                                let row = (ti as i32) / cols;
                                let tx = x1 + col * (cwid + gap);
                                let ty = if stacked { ry + 28 } else { ry + 6 } + row * (ctrl_h + 6);
                                let sel = !s.auto_theme && s.theme == *tid;
                                let tpal = palette(tid, if sel { s.theme_shade } else { 0 });
                                p.round_rect(tx, ty, cwid, ctrl_h, tok.radius_btn, tpal.bg);
                                p.border_round_rect(tx, ty, cwid, ctrl_h, tok.radius_btn, if sel { pal.accent } else { tpal.border }, if sel { 2 } else { 1 });
                                p.text_box(tlabel, tx + 3, ty, cwid - 6, ctrl_h, sans(12, sel), tpal.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
                                if visible {
                                    self.hit(tx, ty, cwid, ctrl_h, tok.radius_btn, Action::SetTheme(ti));
                                }
                            }
                        }
                        19 => {
                            let cur_theme = self.effective_theme().to_string();
                            let labels = theme_shade_labels(&cur_theme);
                            let gap = 6;
                            let count = THEME_SHADE_COUNT as i32;
                            let cwid = (cw - (count - 1) * gap) / count;
                            for sh in 0..THEME_SHADE_COUNT {
                                let sel = s.theme_shade == sh;
                                let sx = x1 + sh as i32 * (cwid + gap);
                                let spal = palette(&cur_theme, sh);
                                p.round_rect(sx, cy, cwid, ctrl_h, tok.radius_btn, spal.bg);
                                p.border_round_rect(sx, cy, cwid, ctrl_h, tok.radius_btn, if sel { spal.accent } else { spal.border }, if sel { 2 } else { 1 });
                                p.text_box(labels[sh as usize], sx + 3, cy, cwid - 6, ctrl_h, sans(11, sel), spal.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
                                if visible {
                                    self.hit(sx, cy, cwid, ctrl_h, tok.radius_btn, Action::SetThemeShade(sh));
                                }
                            }
                        }
                        18 => {
                            let lbl = if s.auto_theme { "Вкл" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 96.min(cw), ctrl_h, lbl, s.auto_theme, true, visible, Action::ToggleAutoTheme);
                        }
                        26 => {
                            // Масштаб страниц PDF/DjVu: − / значение / +.
                            let cwid = (cw - 2 * 6) / 3;
                            self.chip(p, pal, tok, x1, cy, cwid, ctrl_h, "−", false, true, visible, Action::PdfZoomOut);
                            let zx = x1 + cwid + 6;
                            let zlbl = pdf_zoom_label(&s);
                            // Средняя кнопка переключает «По ширине» ⇄ «Страница целиком».
                            self.chip(p, pal, tok, zx, cy, cwid, ctrl_h, &zlbl, true, true, visible, Action::TogglePdfFitPage);
                            let zx2 = x1 + 2 * (cwid + 6);
                            self.chip(p, pal, tok, zx2, cy, cwid, ctrl_h, "+", false, true, visible, Action::PdfZoomIn);
                        }
                        27 => {
                            let labels = ["Оригинал", "Приглушённый", "Ночной"];
                            let cwid = (cw - 2 * 6) / 3;
                            for (mi, mlabel) in labels.iter().enumerate() {
                                let sel = s.pdf_color_mode == mi as u8;
                                let mx = x1 + mi as i32 * (cwid + 6);
                                self.chip(p, pal, tok, mx, cy, cwid, ctrl_h, mlabel, sel, true, visible, Action::SetPdfColorMode(mi as u8));
                            }
                            let ay = cy + ctrl_h + 6;
                            let albl = if s.pdf_auto_crop { "Обрезка полей: Вкл" } else { "Обрезка полей: Выкл" };
                            self.chip(p, pal, tok, x1, ay, cw, ctrl_h, albl, s.pdf_auto_crop, true, visible, Action::TogglePdfAutoCrop);
                        }
                        7 => {
                            let labels = ["0%", "5%", "10%", "15%", "20%"];
                            let cwid = (cw - 4 * 6) / 5;
                            for (oi, olabel) in labels.iter().enumerate() {
                                let sel = (s.overlap - OVERLAPS[oi]).abs() < 1e-9;
                                let ox = x1 + oi as i32 * (cwid + 6);
                                self.chip(p, pal, tok, ox, cy, cwid, ctrl_h, olabel, sel, true, visible, Action::SetOverlap(oi));
                            }
                        }
                        8 => {
                            let lbl = if s.justify { "Вкл" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 96.min(cw), ctrl_h, lbl, s.justify, true, visible, Action::ToggleJustify);
                        }
                        9 => {
                            let lbl = if s.hyphens { "Вкл" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 96.min(cw), ctrl_h, lbl, s.hyphens, true, visible, Action::ToggleHyphens);
                        }
                        10 => {
                            let lbl = if s.autoformat { "Вкл" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 96.min(cw), ctrl_h, lbl, s.autoformat, true, visible, Action::ToggleAutoformat);
                        }
                        11 => {
                            let cwid = (cw - 6) / 2;
                            for (zi, (zid, zlabel, _)) in ZONES.iter().enumerate() {
                                let sel = s.zones == *zid;
                                let zx = x1 + zi as i32 * (cwid + 6);
                                self.chip(p, pal, tok, zx, cy, cwid, ctrl_h, zlabel, sel, true, visible, Action::SetZones(zi));
                            }
                        }
                        20 => {
                            let labels = ["40%", "50%", "60%"];
                            let cwid = (cw - 2 * 6) / 3;
                            for (ri, rlabel) in labels.iter().enumerate() {
                                let sel = (s.right_zone_pct - RIGHT_ZONES[ri]).abs() < 1e-6;
                                let rx2 = x1 + ri as i32 * (cwid + 6);
                                self.chip(p, pal, tok, rx2, cy, cwid, ctrl_h, rlabel, sel, true, visible, Action::SetRightZone(ri));
                            }
                        }
                        21 => {
                            let lbl = if s.touch_scroll { "Плавная 1:1" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 136.min(cw), ctrl_h, lbl, s.touch_scroll, true, visible, Action::ToggleTouchScroll);
                        }
                        25 => {
                            let lbl = if s.single_bar { "Одна (иконки)" } else { "Две панели" };
                            self.chip(p, pal, tok, x1, cy, 150.min(cw), ctrl_h, lbl, s.single_bar, true, visible, Action::ToggleSingleBar);
                        }
                        29 => {
                            let cwid = (cw.min(300) - 6) / 2;
                            self.chip(p, pal, tok, x1, cy, cwid, ctrl_h, "1 лист", !s.pdf_spread, true, visible, Action::TogglePdfSpread);
                            self.chip(p, pal, tok, x1 + cwid + 6, cy, cwid, ctrl_h, "2 листа", s.pdf_spread, true, visible, Action::TogglePdfSpread);
                        }
                        28 => {
                            let on = s.single_bar;
                            let cwid = (cw.min(300) - 6) / 2;
                            self.chip(p, pal, tok, x1, cy, cwid, ctrl_h, "Сверху", on && !s.single_bar_bottom, on, visible, Action::ToggleBarBottom);
                            self.chip(p, pal, tok, x1 + cwid + 6, cy, cwid, ctrl_h, "Снизу", on && s.single_bar_bottom, on, visible, Action::ToggleBarBottom);
                        }
                        22 => {
                            let lbl = if s.show_nav_buttons { "Показывать" } else { "Скрыты" };
                            self.chip(p, pal, tok, x1, cy, 136.min(cw), ctrl_h, lbl, s.show_nav_buttons && !s.single_bar, !s.single_bar, visible, Action::ToggleShowNavButtons);
                        }
                        23 => {
                            let lbl = if s.confirm_exit { "Спрашивать" } else { "Сразу" };
                            self.chip(p, pal, tok, x1, cy, 136.min(cw), ctrl_h, lbl, s.confirm_exit, true, visible, Action::ToggleConfirmExit);
                        }
                        12 => {
                            let lbl = if s.panels { "Вкл" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 96.min(cw), ctrl_h, lbl, s.panels, true, visible, Action::TogglePanelsDefault);
                        }
                        14 => {
                            let cwid = (cw - 12) / 3;
                            for (ii, (iid, ilabel)) in INPUTS.iter().enumerate() {
                                let sel = s.input == *iid;
                                let ix = x1 + ii as i32 * (cwid + 6);
                                let short = if cwid < 110 && *iid == "mouse" { "Мышь" } else { *ilabel };
                                self.chip(p, pal, tok, ix, cy, cwid, ctrl_h, short, sel, true, visible, Action::SetInput(ii));
                            }
                        }
                        32 => {
                            let lbl = if s.instant_turn { "Мгновенно" } else { "Плавно" };
                            self.chip(p, pal, tok, x1, cy, 140.min(cw), ctrl_h, lbl, s.instant_turn, true, visible, Action::ToggleInstantTurn);
                        }
                        31 => {
                            let lbl = if s.select_text { "Вкл" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 96.min(cw), ctrl_h, lbl, s.select_text, true, visible, Action::ToggleSelectText);
                        }
                        30 => {
                            let lbl = format!("v{} · что нового, инструкция", crate::update::current_version());
                            self.chip(p, pal, tok, x1, cy, cw.min(320), ctrl_h, &lbl, false, true, visible, Action::OpenAbout);
                        }
                        15 => {
                            let lbl = if s.updates { "Вкл" } else { "Выкл" };
                            self.chip(p, pal, tok, x1, cy, 96.min(cw), ctrl_h, lbl, s.updates, true, visible, Action::ToggleUpdates);
                        }
                        _ => {
                            let (ulabel, action, primary) = match &self.update {
                                Some(info) => (format!("Установить версию {}", info.version), Action::AskInstallUpdate, true),
                                None => ("Проверить обновления".to_string(), Action::CheckUpdates, false),
                            };
                            let bwid = cw.min(280).max(150);
                            let (bg, fg) = self.btn_fill(pal, x1, cy, bwid, ctrl_h, primary, !self.update_installing);
                            p.round_rect(x1, cy, bwid, ctrl_h, tok.radius_btn, bg);
                            p.text_box(&ulabel, x1 + 8, cy, bwid - 16, ctrl_h, sans(14, true), fg, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
                            if visible && !self.update_installing {
                                self.hit(x1, cy, bwid, ctrl_h, tok.radius_btn, action);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{THEMES, THEME_SHADE_COUNT};

    fn lum(c: u32) -> f64 {
        let ch = |v: u32| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch((c >> 16) & 0xff) + 0.7152 * ch((c >> 8) & 0xff) + 0.0722 * ch(c & 0xff)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (la, lb) = (lum(a), lum(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// ТЗ §4.2: у каждой пары «текст/фон» контраст не ниже 4.5:1 (WCAG AA).
    #[test]
    fn all_theme_shades_meet_contrast_aa() {
        let mut bad = Vec::new();
        for (id, _, _) in THEMES.iter() {
            for shade in 0..THEME_SHADE_COUNT {
                let p = palette(id, shade);
                for (name, fg, bg) in [
                    ("text/bg", p.text, p.bg),
                    ("text/surface", p.text, p.surface),
                    ("muted/bg", p.muted, p.bg),
                    ("muted/surface", p.muted, p.surface),
                    ("on_accent/accent", p.on_accent, p.accent),
                    ("accent/surface", p.accent, p.surface),
                ] {
                    let c = contrast(fg, bg);
                    if c < 4.5 {
                        bad.push(format!("{} shade {} {}: {:.2}", id, shade, name, c));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "контраст < 4.5:1\n{}", bad.join("\n"));
    }
}
