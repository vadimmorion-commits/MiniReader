// Тонкий слой над Win32: окно, DPI, GDI-рисование с двойной буферизацией,
// загрузка встроенных и пользовательских шрифтов (%APPDATA%\MiniReader\fonts\),
// GDI+ обложки с защитой от огромных изображений и перекрашиваемые иконки (ColorMatrix),
// курсор-рука над кнопками, различение мыши и сенсора, мышь/касания/колесо/клавиатура.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AddFontResourceExW, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, GetMonitorInfoW, ReleaseDC,
    GetTextExtentPoint32W, GetTextMetricsW, IntersectClipRect, InvalidateRect, LineTo, MoveToEx, RestoreDC,
    SaveDC, SelectObject, SetBkMode, SetMapMode, SetTextCharacterExtra, SetTextColor, SetViewportExtEx,
    SetWindowExtEx, TextOutW, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS,
    CLEARTYPE_QUALITY, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FW_BOLD, FW_NORMAL, HDC, HFONT, MM_ANISOTROPIC, MM_TEXT,
    MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, OUT_DEFAULT_PRECIS, PS_SOLID, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OPENFILENAMEW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST,
};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_SHIFT,
};
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageExtraInfo, GetMessageW,
    GetSystemMetrics, GetWindowLongW, GetWindowPlacement, KillTimer, LoadCursorW, LoadImageW, MessageBoxW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetCursor, SetTimer, SetWindowLongW, SetWindowPlacement, SetWindowPos,
    ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, GWL_STYLE, HWND_TOP, IDC_ARROW, IDC_HAND, MB_ICONERROR,
    MB_OK, MINMAXINFO, MSG, SM_CXSCREEN, SM_CYSCREEN, SM_DIGITIZER, SM_MAXIMUMTOUCHES, SWP_FRAMECHANGED,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW, WINDOWPLACEMENT, WM_CHAR, WM_CLOSE,
    WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WM_SIZE, WM_TIMER, WNDCLASSEXW,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
/// Сигнатура Windows для синтетических мышиных событий от сенсорного экрана/пера.
const MI_WP_SIGNATURE: usize = 0xFF51_5700;
const SIGNATURE_MASK: usize = 0xFFFF_FF00;

use crate::app::App;
use crate::layout::{FAMILY_CUSTOM_BASE, FAMILY_GEORGIA, FAMILY_LITERATA, FAMILY_LORA, FAMILY_MERRIWEATHER, FAMILY_PLEX, FAMILY_SANS, FAMILY_SEGOE, FAMILY_SERIF};

#[derive(Clone)]
pub enum Event {
    Resize(i32, i32),
    DpiChanged(u32, Option<RECT>),
    /// (x, y, from_touch)
    PointerDown(f32, f32, bool),
    PointerMove(f32, f32),
    /// Реальное наведение мыши (не от касания).
    Hover(f32, f32, bool),
    PointerUp(f32, f32),
    PointerLeave,
    Wheel(i32),
    Key(u32),
    Char(char),
    DropFiles(Vec<String>),
    Timer(usize),
    UpdateFound(bool),
    UpdateInstalled(bool),
    CloseRequested,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FontKey {
    pub family: u8,
    pub px: i32,
    pub bold: bool,
    pub italic: bool,
}

pub fn font_key_for(family: u8, px: i32, bold: bool, italic: bool) -> FontKey {
    FontKey { family, px: px.max(6), bold, italic }
}

static APP_PTR: AtomicPtr<App> = AtomicPtr::new(ptr::null_mut());
static mut HWND_MAIN: HWND = ptr::null_mut();
static HOVER_HAND: AtomicBool = AtomicBool::new(false);
static CUSTOM_FONTS: OnceLock<Vec<String>> = OnceLock::new();

pub fn set_hover_hand(hand: bool) {
    HOVER_HAND.store(hand, Ordering::Relaxed);
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_no_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn is_touch_event() -> bool {
    let extra = unsafe { GetMessageExtraInfo() } as usize;
    (extra & SIGNATURE_MASK) == MI_WP_SIGNATURE
}

// ---------------------------------------------------------------- шрифты

thread_local! {
    static FONTS: RefCell<HashMap<FontKey, usize>> = RefCell::new(HashMap::new());
    static METRICS_CACHE: RefCell<HashMap<FontKey, (i32, i32)>> = RefCell::new(HashMap::new());
    static WIDTH_CACHE: RefCell<HashMap<(FontKey, String), i32>> = RefCell::new(HashMap::new());
    static MEASURE_DC: RefCell<usize> = RefCell::new(0);
    static BRUSHES: RefCell<HashMap<u32, usize>> = RefCell::new(HashMap::new());
    static ICONS: RefCell<HashMap<String, Option<Image>>> = RefCell::new(HashMap::new());
}

const MAX_WIDTH_CACHE: usize = 12_000;

const FONT_FILES: [(&str, &[u8]); 8] = [
    ("ptserif-regular.ttf", include_bytes!("../assets/fonts/ttf/PT_Serif-Web-Regular.ttf")),
    ("ptserif-italic.ttf", include_bytes!("../assets/fonts/ttf/PT_Serif-Web-Italic.ttf")),
    ("ptserif-bold.ttf", include_bytes!("../assets/fonts/ttf/PT_Serif-Web-Bold.ttf")),
    ("ptserif-bolditalic.ttf", include_bytes!("../assets/fonts/ttf/PT_Serif-Web-BoldItalic.ttf")),
    ("ptsans-regular.ttf", include_bytes!("../assets/fonts/ttf/PT_Sans-Web-Regular.ttf")),
    ("ptsans-italic.ttf", include_bytes!("../assets/fonts/ttf/PT_Sans-Web-Italic.ttf")),
    ("ptsans-bold.ttf", include_bytes!("../assets/fonts/ttf/PT_Sans-Web-Bold.ttf")),
    ("ptsans-bolditalic.ttf", include_bytes!("../assets/fonts/ttf/PT_Sans-Web-BoldItalic.ttf")),
];

/// Извлекает имя семейства (nameID = 1) из таблицы `name` файла TTF/OTF без внешних крейтов.
pub fn parse_ttf_family_name(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 12 {
        return None;
    }
    let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
    let mut name_off = None;
    for i in 0..num_tables {
        let rec = 12 + i * 16;
        if rec + 16 > bytes.len() {
            break;
        }
        if &bytes[rec..rec + 4] == b"name" {
            let off = u32::from_be_bytes([bytes[rec + 8], bytes[rec + 9], bytes[rec + 10], bytes[rec + 11]]) as usize;
            let len = u32::from_be_bytes([bytes[rec + 12], bytes[rec + 13], bytes[rec + 14], bytes[rec + 15]]) as usize;
            if off + len <= bytes.len() && len >= 6 {
                name_off = Some((off, len));
            }
            break;
        }
    }
    let (off, len) = name_off?;
    let tbl = &bytes[off..off + len];
    let count = u16::from_be_bytes([tbl[2], tbl[3]]) as usize;
    let str_off = u16::from_be_bytes([tbl[4], tbl[5]]) as usize;
    let mut fallback: Option<String> = None;
    for i in 0..count {
        let r = 6 + i * 12;
        if r + 12 > tbl.len() {
            break;
        }
        let platform_id = u16::from_be_bytes([tbl[r], tbl[r + 1]]);
        let name_id = u16::from_be_bytes([tbl[r + 6], tbl[r + 7]]);
        if name_id != 1 {
            continue;
        }
        let slen = u16::from_be_bytes([tbl[r + 8], tbl[r + 9]]) as usize;
        let soff = str_off + u16::from_be_bytes([tbl[r + 10], tbl[r + 11]]) as usize;
        if soff + slen > tbl.len() || slen == 0 {
            continue;
        }
        let slice = &tbl[soff..soff + slen];
        if platform_id == 3 || platform_id == 0 {
            let u16s: Vec<u16> = slice
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            let s = String::from_utf16_lossy(&u16s).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        } else if platform_id == 1 && fallback.is_none() {
            let s = String::from_utf8_lossy(slice).trim().to_string();
            if !s.is_empty() {
                fallback = Some(s);
            }
        }
    }
    fallback
}

/// Список пользовательских шрифтов, загруженных из %APPDATA%\MiniReader\fonts\.
pub fn custom_fonts() -> &'static [String] {
    CUSTOM_FONTS.get().map(|v| v.as_slice()).unwrap_or(&[])
}

/// Распаковывает встроенные шрифты и подключает пользовательские TTF/OTF из
/// %APPDATA%\MiniReader\fonts\ (FR_PRIVATE — только для текущего процесса).
pub fn init_fonts() {
    init_gdiplus();
    let dir = bundled_fonts_dir();
    let _ = std::fs::create_dir_all(&dir);
    for (name, bytes) in FONT_FILES {
        let path = dir.join(name);
        let stale = std::fs::metadata(&path).map(|m| m.len() != bytes.len() as u64).unwrap_or(true);
        if stale {
            let _ = std::fs::write(&path, bytes);
        }
        register_font_file(&path);
    }

    // Пользовательские шрифты: %APPDATA%\MiniReader\fonts\*.{ttf,otf}
    let user_dir = crate::store::user_fonts_dir();
    let _ = std::fs::create_dir_all(&user_dir);
    let mut loaded: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&user_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "ttf" | "otf") {
                continue;
            }
            if register_font_file(&path) {
                let family = std::fs::read(&path)
                    .ok()
                    .and_then(|b| parse_ttf_family_name(&b))
                    .or_else(|| path.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()));
                if let Some(fam) = family {
                    if !loaded.iter().any(|x| x.eq_ignore_ascii_case(&fam)) && loaded.len() < 32 {
                        loaded.push(fam);
                    }
                }
            }
        }
    }
    loaded.sort();
    let _ = CUSTOM_FONTS.set(loaded);
}

fn register_font_file(path: &Path) -> bool {
    let Some(p) = path.to_str() else { return false };
    let w = to_wide(p);
    unsafe { AddFontResourceExW(w.as_ptr(), 0x10 /* FR_PRIVATE */, ptr::null()) > 0 }
}

fn bundled_fonts_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("MiniReader").join("fonts")
}

fn face_name_for(family: u8) -> &'static str {
    match family {
        FAMILY_SERIF => "PT Serif",
        FAMILY_SANS => "PT Sans",
        FAMILY_LITERATA => "Cambria",
        FAMILY_GEORGIA => "Georgia",
        FAMILY_SEGOE => "Segoe UI",
        FAMILY_LORA => "Palatino Linotype",
        FAMILY_MERRIWEATHER => "Bookman Old Style",
        FAMILY_PLEX => "Constantia",
        id if id >= FAMILY_CUSTOM_BASE => {
            let idx = (id - FAMILY_CUSTOM_BASE) as usize;
            custom_fonts().get(idx).map(|s| s.as_str()).unwrap_or("PT Serif")
        }
        _ => "PT Serif",
    }
}

fn get_font(key: FontKey) -> HFONT {
    FONTS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(h) = cache.get(&key) {
            return *h as HFONT;
        }
        let face = face_name_for(key.family);
        let face_w = to_wide(face);
        let weight = if key.bold { FW_BOLD } else { FW_NORMAL } as i32;
        let h = unsafe {
            CreateFontW(
                -key.px.max(4),
                0,
                0,
                0,
                weight,
                if key.italic { 1 } else { 0 },
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                0,
                face_w.as_ptr(),
            )
        };
        cache.insert(key, h as usize);
        h
    })
}

fn measure_dc() -> HDC {
    MEASURE_DC.with(|dc| {
        let mut d = dc.borrow_mut();
        if *d == 0 {
            *d = unsafe { CreateCompatibleDC(ptr::null_mut()) } as usize;
        }
        *d as HDC
    })
}

thread_local! {
    static MEASURE_SPACING: RefCell<i32> = RefCell::new(0);
}

pub fn set_measure_letter_spacing(px: i32) {
    MEASURE_SPACING.with(|s| {
        let mut cur = s.borrow_mut();
        if *cur != px {
            *cur = px;
            WIDTH_CACHE.with(|c| c.borrow_mut().clear());
        }
    });
}

/// Ширина строки в логических пикселях (с кэшированием частых слов для быстрой вёрстки).
pub fn measure_text(key: FontKey, text: &str) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let extra = MEASURE_SPACING.with(|s| *s.borrow());
    let cacheable = text.len() <= 32;
    if cacheable {
        let hit = WIDTH_CACHE.with(|c| c.borrow().get(&(key, text.to_string())).copied());
        if let Some(w) = hit {
            return w;
        }
    }
    let dc = measure_dc();
    let w = wide_no_nul(text);
    let cx = unsafe {
        let font = get_font(key);
        let old = SelectObject(dc, font as _);
        if extra != 0 {
            SetTextCharacterExtra(dc, extra);
        }
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut size);
        if extra != 0 {
            SetTextCharacterExtra(dc, 0);
        }
        SelectObject(dc, old);
        size.cx
    };
    if cacheable {
        WIDTH_CACHE.with(|c| {
            let mut m = c.borrow_mut();
            if m.len() >= MAX_WIDTH_CACHE {
                m.clear();
            }
            m.insert((key, text.to_string()), cx);
        });
    }
    cx
}

/// (ascent, descent) шрифта в логических пикселях (кэшируется по FontKey).
pub fn font_metrics(key: FontKey) -> (i32, i32) {
    METRICS_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(&m) = cache.get(&key) {
            return m;
        }
        let dc = measure_dc();
        let m = unsafe {
            let font = get_font(key);
            let old = SelectObject(dc, font as _);
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            (tm.tmAscent, tm.tmDescent)
        };
        cache.insert(key, m);
        m
    })
}

// Проверяет системную тему Windows (HKCU\...\Personalize\AppsUseLightTheme == 0).
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        hkey: usize,
        lp_sub_key: *const u16,
        lp_value: *const u16,
        dw_flags: u32,
        pdw_type: *mut u32,
        pv_data: *mut c_void,
        pcb_data: *mut u32,
    ) -> i32;
}

pub fn system_prefers_dark() -> bool {
    const HKEY_CURRENT_USER: usize = 0x8000_0001;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    let sub = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let val = to_wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size: u32 = 4;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            &mut data as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    status == 0 && data == 0
}

// ---------------------------------------------------------------- перо

pub struct Painter {
    pub hdc: HDC,
    pub scale: f32,
}

impl Painter {
    fn brush(&self, color: u32) -> usize {
        BRUSHES.with(|b| {
            let mut b = b.borrow_mut();
            if let Some(h) = b.get(&color) {
                return *h;
            }
            let h = unsafe { CreateSolidBrush(rgb(color)) } as usize;
            b.insert(color, h);
            h
        })
    }

    pub fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let rc = RECT { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            FillRect(self.hdc, &rc, self.brush(color) as _);
        }
    }

    /// Рисование GDI+ в координатах устройства: на время вызова DC переводится
    /// в MM_TEXT, иначе GDI+ сам применит масштаб MM_ANISOTROPIC повторно.
    fn with_gp_device(&self, f: impl FnOnce(*mut c_void)) {
        unsafe {
            let saved = SaveDC(self.hdc);
            SetMapMode(self.hdc, MM_TEXT);
            let mut g: *mut c_void = ptr::null_mut();
            if GdipCreateFromHDC(self.hdc, &mut g) == 0 && !g.is_null() {
                f(g);
                GdipDeleteGraphics(g);
            }
            RestoreDC(self.hdc, saved);
        }
    }

    /// Сглаженная (GDI+) отрисовка скруглённой фигуры в координатах устройства.
    fn aa_round_shape(&self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<u32>, stroke: Option<(u32, f32)>) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
        self.with_gp_device(|g| unsafe {
            GdipSetSmoothingMode(g, 4 /* AntiAlias */);
            GdipSetPixelOffsetMode(g, 4 /* Half */);
            let mut path: *mut c_void = ptr::null_mut();
            if GdipCreatePath(0, &mut path) != 0 || path.is_null() {
                return;
            }
            // Замкнутый контур: четыре дуги по углам + прямые стороны.
            if r > 0.0 {
                let d = r * 2.0;
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            } else {
                GdipAddPathEllipse(path, x, y, w, h);
            }
            GdipClosePathFigure(path);
            if let Some(col) = fill {
                let mut br: *mut c_void = ptr::null_mut();
                if GdipCreateSolidFill(0xFF00_0000 | col, &mut br) == 0 && !br.is_null() {
                    GdipFillPath(g, br, path);
                    GdipDeleteBrush(br);
                }
            }
            if let Some((col, thickness)) = stroke {
                let mut pen: *mut c_void = ptr::null_mut();
                if GdipCreatePen1(0xFF00_0000 | col, thickness.max(1.0), 2 /* UnitPixel */, &mut pen) == 0 && !pen.is_null() {
                    GdipDrawPath(g, pen, path);
                    GdipDeletePen(pen);
                }
            }
            GdipDeletePath(path);
        });
    }

    pub fn round_rect(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let s = self.scale;
        self.aa_round_shape(
            x as f32 * s,
            y as f32 * s,
            w as f32 * s,
            h as f32 * s,
            radius as f32 * s,
            Some(color & 0xffffff),
            None,
        );
    }

    pub fn border_rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32, t: i32) {
        self.fill_rect(x, y, w, t, color);
        self.fill_rect(x, y + h - t, w, t, color);
        self.fill_rect(x, y, t, h, color);
        self.fill_rect(x + w - t, y, t, h, color);
    }

    pub fn border_round_rect(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32, t: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let s = self.scale;
        let th = t.max(1) as f32 * s;
        self.aa_round_shape(
            x as f32 * s + th / 2.0,
            y as f32 * s + th / 2.0,
            w as f32 * s - th,
            h as f32 * s - th,
            (radius as f32 * s - th / 2.0).max(0.0),
            None,
            Some((color & 0xffffff, th)),
        );
    }

    pub fn line(&self, x1: i32, y1: i32, x2: i32, y2: i32, color: u32, width: i32) {
        unsafe {
            let pen = CreatePen(PS_SOLID, width.max(1), rgb(color));
            let old_pen = SelectObject(self.hdc, pen as _);
            MoveToEx(self.hdc, x1, y1, ptr::null_mut());
            LineTo(self.hdc, x2, y2);
            SelectObject(self.hdc, old_pen);
            DeleteObject(pen as _);
        }
    }

    pub fn circle_outline(&self, cx: i32, cy: i32, r: i32, color: u32, width: i32) {
        if r <= 0 {
            return;
        }
        let s = self.scale;
        let th = width.max(1) as f32 * s;
        let rr = r as f32 * s;
        self.aa_round_shape(
            cx as f32 * s - rr + th / 2.0,
            cy as f32 * s - rr + th / 2.0,
            rr * 2.0 - th,
            rr * 2.0 - th,
            rr,
            None,
            Some((color & 0xffffff, th)),
        );
    }

    pub fn circle_fill(&self, cx: i32, cy: i32, r: i32, color: u32) {
        if r <= 0 {
            return;
        }
        let s = self.scale;
        let rr = r as f32 * s;
        self.aa_round_shape(cx as f32 * s - rr, cy as f32 * s - rr, rr * 2.0, rr * 2.0, rr, Some(color & 0xffffff), None);
    }

    pub fn push_clip(&self, x: i32, y: i32, w: i32, h: i32) -> i32 {
        unsafe {
            let saved = SaveDC(self.hdc);
            IntersectClipRect(self.hdc, x, y, x + w, y + h);
            saved
        }
    }

    pub fn pop_clip(&self, saved: i32) {
        unsafe {
            RestoreDC(self.hdc, saved);
        }
    }

    pub fn text_box(&self, text: &str, x: i32, y: i32, w: i32, h: i32, key: FontKey, color: u32, flags: u32) -> i32 {
        if text.is_empty() || w <= 0 || h <= 0 {
            return 0;
        }
        let wtext = wide_no_nul(text);
        let mut rc = RECT { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            let font = get_font(key);
            let old = SelectObject(self.hdc, font as _);
            SetBkMode(self.hdc, TRANSPARENT as i32);
            SetTextColor(self.hdc, rgb(color));
            let res = DrawTextW(self.hdc, wtext.as_ptr(), wtext.len() as i32, &mut rc, flags | DT_NOPREFIX);
            SelectObject(self.hdc, old);
            res
        }
    }

    pub fn text_center(&self, text: &str, x: i32, y: i32, w: i32, h: i32, key: FontKey, color: u32) {
        self.text_box(text, x, y, w, h, key, color, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }

    pub fn text_left_clip(&self, text: &str, x: i32, y: i32, w: i32, h: i32, key: FontKey, color: u32) -> i32 {
        self.text_box(text, x, y, w, h, key, color, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS)
    }

    pub fn text_wrap_top(&self, text: &str, x: i32, y: i32, w: i32, h: i32, key: FontKey, color: u32) -> i32 {
        self.text_box(text, x, y, w, h, key, color, DT_WORDBREAK | DT_LEFT | DT_EDITCONTROL)
    }

    /// Точное рисование слова на базовой линии (с опциональным межбуквенным интервалом).
    pub fn word_at_spaced(&self, text: &str, x: i32, baseline: i32, key: FontKey, color: u32, extra_px: i32) {
        if text.is_empty() {
            return;
        }
        let ascent = font_metrics(key).0;
        let wtext = wide_no_nul(text);
        unsafe {
            let font = get_font(key);
            let old = SelectObject(self.hdc, font as _);
            SetBkMode(self.hdc, TRANSPARENT as i32);
            SetTextColor(self.hdc, rgb(color));
            if extra_px != 0 {
                SetTextCharacterExtra(self.hdc, extra_px);
            }
            TextOutW(self.hdc, x, baseline - ascent, wtext.as_ptr(), wtext.len() as i32);
            if extra_px != 0 {
                SetTextCharacterExtra(self.hdc, 0);
            }
            SelectObject(self.hdc, old);
        }
    }

    pub fn word_at(&self, text: &str, x: i32, baseline: i32, key: FontKey, color: u32) {
        self.word_at_spaced(text, x, baseline, key, color, 0);
    }
}

pub fn rgb(color: u32) -> COLORREF {
    ((color & 0xff) << 16) | (color & 0xff00) | ((color >> 16) & 0xff)
}

// ---------------------------------------------------------------- картинки и иконки (GDI+)

#[repr(C)]
struct GdiplusStartupInput {
    version: u32,
    debug_callback: *const c_void,
    suppress_background: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
struct ColorMatrix {
    m: [[f32; 5]; 5],
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    fn GdipCreateBitmapFromFile(filename: *const u16, bitmap: *mut *mut c_void) -> i32;
    fn GdipCreateBitmapFromScan0(
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        scan0: *mut u8,
        bitmap: *mut *mut c_void,
    ) -> i32;
    fn GdipGetImageGraphicsContext(image: *mut c_void, graphics: *mut *mut c_void) -> i32;
    fn GdipGetImageWidth(image: *mut c_void, width: *mut u32) -> i32;
    fn GdipGetImageHeight(image: *mut c_void, height: *mut u32) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
    fn GdipCreateFromHDC(hdc: HDC, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipSetInterpolationMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipCreateImageAttributes(attrs: *mut *mut c_void) -> i32;
    fn GdipDisposeImageAttributes(attrs: *mut c_void) -> i32;
    fn GdipSetImageAttributesColorMatrix(
        attrs: *mut c_void,
        adjust_type: i32,
        enable_flag: i32,
        color_matrix: *const ColorMatrix,
        gray_matrix: *const ColorMatrix,
        flags: i32,
    ) -> i32;
    fn GdipDrawImageRectRectI(
        graphics: *mut c_void,
        image: *mut c_void,
        dx: i32,
        dy: i32,
        dw: i32,
        dh: i32,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        unit: i32,
        attrs: *const c_void,
        callback: *const c_void,
        callback_data: *const c_void,
    ) -> i32;
    fn GdipSetSmoothingMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipSetPixelOffsetMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipCreatePath(fill_mode: i32, path: *mut *mut c_void) -> i32;
    fn GdipDeletePath(path: *mut c_void) -> i32;
    fn GdipClosePathFigure(path: *mut c_void) -> i32;
    fn GdipAddPathArc(path: *mut c_void, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipAddPathEllipse(path: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreateSolidFill(argb: u32, brush: *mut *mut c_void) -> i32;
    fn GdipDeleteBrush(brush: *mut c_void) -> i32;
    fn GdipFillPath(graphics: *mut c_void, brush: *mut c_void, path: *mut c_void) -> i32;
    fn GdipCreatePen1(argb: u32, width: f32, unit: i32, pen: *mut *mut c_void) -> i32;
    fn GdipDeletePen(pen: *mut c_void) -> i32;
    fn GdipDrawPath(graphics: *mut c_void, pen: *mut c_void, path: *mut c_void) -> i32;
}

static GDIP_TOKEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn init_gdiplus() {
    if GDIP_TOKEN.load(Ordering::Relaxed) != 0 {
        return;
    }
    unsafe {
        let input = GdiplusStartupInput {
            version: 1,
            debug_callback: ptr::null(),
            suppress_background: 0,
            suppress_external_codecs: 0,
        };
        let mut token: usize = 0;
        let status = GdiplusStartup(&mut token, &input, ptr::null_mut());
        if status == 0 {
            GDIP_TOKEN.store(token, Ordering::Relaxed);
        }
    }
}

/// Декодированная картинка (JPEG/PNG/BMP/GIF) в GDI+.
pub struct Image {
    ptr: *mut c_void,
    pub w: i32,
    pub h: i32,
}

impl Drop for Image {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                GdipDisposeImage(self.ptr);
            }
        }
    }
}

/// Загружает картинку обложки с защитой от битых/огромных файлов и автоматическим
/// даунскейлом до 256x360, чтобы не раздувать рабочий набор ОЗУ.
pub fn load_image(path: &Path) -> Option<Image> {
    init_gdiplus();
    if GDIP_TOKEN.load(Ordering::Relaxed) == 0 {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > 10 * 1024 * 1024 {
        return None;
    }
    let p = path.to_str()?;
    let wide = to_wide(p);
    unsafe {
        let mut bitmap: *mut c_void = ptr::null_mut();
        if GdipCreateBitmapFromFile(wide.as_ptr(), &mut bitmap) != 0 || bitmap.is_null() {
            return None;
        }
        let mut w: u32 = 0;
        let mut h: u32 = 0;
        GdipGetImageWidth(bitmap, &mut w);
        GdipGetImageHeight(bitmap, &mut h);
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            GdipDisposeImage(bitmap);
            return None;
        }
        // Сжимаем крупные обложки сразу при загрузке, освобождая исходный большой буфер.
        const MAX_W: u32 = 256;
        const MAX_H: u32 = 360;
        if w > MAX_W || h > MAX_H {
            let scale = (MAX_W as f32 / w as f32).min(MAX_H as f32 / h as f32);
            let tw = ((w as f32 * scale).round() as i32).max(1);
            let th = ((h as f32 * scale).round() as i32).max(1);
            let mut thumb: *mut c_void = ptr::null_mut();
            // PixelFormat32bppARGB = 0x26200A
            if GdipCreateBitmapFromScan0(tw, th, 0, 0x26200A, ptr::null_mut(), &mut thumb) == 0 && !thumb.is_null() {
                let mut g: *mut c_void = ptr::null_mut();
                if GdipGetImageGraphicsContext(thumb, &mut g) == 0 && !g.is_null() {
                    GdipSetInterpolationMode(g, 7 /* HighQualityBicubic */);
                    GdipDrawImageRectRectI(g, bitmap, 0, 0, tw, th, 0, 0, w as i32, h as i32, 2, ptr::null(), ptr::null(), ptr::null());
                    GdipDeleteGraphics(g);
                    GdipDisposeImage(bitmap);
                    return Some(Image { ptr: thumb, w: tw, h: th });
                }
                GdipDisposeImage(thumb);
            }
        }
        Some(Image { ptr: bitmap, w: w as i32, h: h as i32 })
    }
}

/// Встроенные PNG-иконки интерфейса (сгенерированы tools/make-ui-icons.mjs из набора AI Studio).
const ICONS_EMBED: &[(&str, &[u8])] = &[
    ("add-book", include_bytes!("../assets/icons/add-book.png")),
    ("delete", include_bytes!("../assets/icons/delete.png")),
    ("back-library", include_bytes!("../assets/icons/back-library.png")),
    ("toc", include_bytes!("../assets/icons/toc.png")),
    ("bookmarks", include_bytes!("../assets/icons/bookmarks.png")),
    ("bookmark-add", include_bytes!("../assets/icons/bookmark-add.png")),
    ("settings", include_bytes!("../assets/icons/settings.png")),
    ("close-book", include_bytes!("../assets/icons/close-book.png")),
    ("prev", include_bytes!("../assets/icons/prev.png")),
    ("next", include_bytes!("../assets/icons/next.png")),
    ("font-minus", include_bytes!("../assets/icons/font-minus.png")),
    ("font-plus", include_bytes!("../assets/icons/font-plus.png")),
    ("theme", include_bytes!("../assets/icons/theme.png")),
    ("margins", include_bytes!("../assets/icons/margins.png")),
    ("autoformat", include_bytes!("../assets/icons/autoformat.png")),
    ("confirm", include_bytes!("../assets/icons/confirm.png")),
    ("library", include_bytes!("../assets/icons/library.png")),
    ("search", include_bytes!("../assets/icons/search.png")),
    ("fullscreen", include_bytes!("../assets/icons/fullscreen.png")),
];

/// Ищет PNG-иконку по имени в %APPDATA%\MiniReader\icons\<name>.png, рядом с exe в assets/icons/<name>.png,
/// а если файлов нет — распаковывает встроенную иконку в %APPDATA%\MiniReader\icons\builtin\<name>.png.
fn resolve_icon_path(name: &str) -> Option<PathBuf> {
    let fname = format!("{}.png", name);
    let user_p = crate::store::user_icons_dir().join(&fname);
    if user_p.exists() {
        return Some(user_p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let local = dir.join("assets").join("icons").join(&fname);
            if local.exists() {
                return Some(local);
            }
        }
    }
    let cwd = PathBuf::from("assets").join("icons").join(&fname);
    if cwd.exists() {
        return Some(cwd);
    }
    if let Some((_, bytes)) = ICONS_EMBED.iter().find(|(n, _)| *n == name) {
        let dir = crate::store::user_icons_dir().join("builtin");
        let path = dir.join(&fname);
        let ok = std::fs::metadata(&path).map(|m| m.len() == bytes.len() as u64).unwrap_or(false);
        if ok || (std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&path, bytes).is_ok()) {
            return Some(path);
        }
    }
    None
}

impl Painter {
    /// Рисует картинку в логических координатах (x, y, w, h).
    pub fn draw_image(&self, img: &Image, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 || img.ptr.is_null() {
            return;
        }
        let s = self.scale;
        let (dx, dy, dw, dh) = (
            (x as f32 * s).round() as i32,
            (y as f32 * s).round() as i32,
            (w as f32 * s).round().max(1.0) as i32,
            (h as f32 * s).round().max(1.0) as i32,
        );
        self.with_gp_device(|g| unsafe {
            GdipSetInterpolationMode(g, 7 /* HighQualityBicubic */);
            GdipDrawImageRectRectI(g, img.ptr, dx, dy, dw, dh, 0, 0, img.w, img.h, 2 /* UnitPixel */, ptr::null(), ptr::null(), ptr::null());
        });
    }

    /// Рисует буфер BGRA (страница PDF/DjVu) с источником в пикселях
    /// `(sx, sy, sw, sh)` и назначением в логических координатах.
    pub fn draw_bgra(&self, px: &[u8], w: i32, h: i32, src: (i32, i32, i32, i32), dst: (i32, i32, i32, i32)) {
        let (sx, sy, sw, sh) = src;
        let (x, y, dw, dh) = dst;
        if w <= 0 || h <= 0 || dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 || px.len() < (w * h * 4) as usize {
            return;
        }
        let s = self.scale;
        let (dx, dy, dwd, dhd) = (
            (x as f32 * s).round() as i32,
            (y as f32 * s).round() as i32,
            (dw as f32 * s).round().max(1.0) as i32,
            (dh as f32 * s).round().max(1.0) as i32,
        );
        let mut bmp: *mut c_void = ptr::null_mut();
        let st = unsafe {
            GdipCreateBitmapFromScan0(w, h, w * 4, 0x0026200A /* PixelFormat32bppARGB */, px.as_ptr() as *mut u8, &mut bmp)
        };
        if st != 0 || bmp.is_null() {
            return;
        }
        self.with_gp_device(|g| unsafe {
            GdipSetInterpolationMode(g, 7 /* HighQualityBicubic */);
            GdipDrawImageRectRectI(g, bmp, dx, dy, dwd, dhd, sx, sy, sw, sh, 2 /* UnitPixel */, ptr::null(), ptr::null(), ptr::null());
            GdipDisposeImage(bmp);
        });
    }

    /// Рисует PNG-иконку из слота `assets/icons/<name>.png` с перекраской в `tint_color`
    /// по альфа-маске (ColorMatrix — один набор иконок для всех светлых и тёмных тем).
    /// Возвращает `true`, если PNG найден и нарисован; `false` — нужно нарисовать векторный фолбэк.
    pub fn draw_tinted_icon(&self, name: &str, x: i32, y: i32, size: i32, tint_color: u32) -> bool {
        if size <= 0 {
            return false;
        }
        ICONS.with(|cache| {
            let mut cache = cache.borrow_mut();
            if !cache.contains_key(name) {
                let loaded = resolve_icon_path(name).and_then(|p| load_image(&p));
                cache.insert(name.to_string(), loaded);
            }
            let Some(Some(img)) = cache.get(name) else {
                return false;
            };
            let r = ((tint_color >> 16) & 0xff) as f32 / 255.0;
            let g_col = ((tint_color >> 8) & 0xff) as f32 / 255.0;
            let b = (tint_color & 0xff) as f32 / 255.0;
            // Заменяет RGB на целевой цвет, сохраняя альфа-канал прозрачной PNG-иконки.
            let cm = ColorMatrix {
                m: [
                    [0.0, 0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0, 0.0],
                    [r, g_col, b, 0.0, 1.0],
                ],
            };
            let s = self.scale;
            let (dx, dy, dw, dh) = (
                (x as f32 * s).round() as i32,
                (y as f32 * s).round() as i32,
                (size as f32 * s).round().max(1.0) as i32,
                (size as f32 * s).round().max(1.0) as i32,
            );
            let mut ok = false;
            self.with_gp_device(|g| unsafe {
                let mut attrs: *mut c_void = ptr::null_mut();
                if GdipCreateImageAttributes(&mut attrs) == 0 && !attrs.is_null() {
                    GdipSetImageAttributesColorMatrix(attrs, 1 /* Bitmap */, 1, &cm, ptr::null(), 0);
                    GdipSetInterpolationMode(g, 7 /* HighQualityBicubic */);
                    ok = GdipDrawImageRectRectI(g, img.ptr, dx, dy, dw, dh, 0, 0, img.w, img.h, 2, attrs, ptr::null(), ptr::null()) == 0;
                    GdipDisposeImageAttributes(attrs);
                }
            });
            ok
        })
    }
}

// ---------------------------------------------------------------- окно

fn dispatch(ev: Event) {
    let p = APP_PTR.load(Ordering::Relaxed);
    if p.is_null() {
        return;
    }
    let app = unsafe { &mut *p };
    let hwnd = unsafe { HWND_MAIN };
    app.on_event(ev);
    app.flush_actions(hwnd);
    if !hwnd.is_null() {
        unsafe {
            InvalidateRect(hwnd, ptr::null(), 0);
        }
    }
}

/// Сообщения из фоновых потоков: проверка и установка обновления.
pub const WM_APP_UPDATE: u32 = 0x8000 + 1;
pub const WM_APP_UPDATE_INSTALLED: u32 = 0x8000 + 2;

pub fn post_update_found(found: bool) {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_APP_UPDATE, usize::from(found), 0);
        }
    }
}

pub fn post_update_installed(ok: bool) {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_APP_UPDATE_INSTALLED, usize::from(ok), 0);
        }
    }
}

/// Завершает цикл сообщений (используется после перезапуска обновления).
pub fn quit_app() {
    unsafe {
        PostQuitMessage(0);
    }
}

/// Есть ли на устройстве сенсорный ввод (тачскрин/дигитайзер).
pub fn has_touch() -> bool {
    unsafe {
        let digitizer = GetSystemMetrics(SM_DIGITIZER);
        let touches = GetSystemMetrics(SM_MAXIMUMTOUCHES);
        (digitizer & 0x01) != 0 && touches > 0
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_UPDATE => {
            dispatch(Event::UpdateFound(wparam != 0));
            0
        }
        WM_APP_UPDATE_INSTALLED => {
            dispatch(Event::UpdateInstalled(wparam != 0));
            0
        }
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            // Курсор-рука над кликабельными элементами в клиентской области (HTCLIENT == 1).
            let hit_test = (lparam & 0xffff) as u32;
            if hit_test == 1 {
                let id = if HOVER_HAND.load(Ordering::Relaxed) { IDC_HAND } else { IDC_ARROW };
                SetCursor(LoadCursorW(ptr::null_mut(), id));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SIZE => {
            let w = (lparam & 0xffff) as i16 as i32;
            let h = ((lparam >> 16) & 0xffff) as i16 as i32;
            if w > 0 && h > 0 {
                dispatch(Event::Resize(w, h));
            }
            0
        }
        WM_DPICHANGED => {
            let dpi = ((wparam >> 16) & 0xffff) as u32;
            let rect = lparam as *const RECT;
            let suggested = if rect.is_null() { None } else { Some(*rect) };
            dispatch(Event::DpiChanged(dpi, suggested));
            0
        }
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            let x = (lparam & 0xffff) as i16 as f32;
            let y = ((lparam >> 16) & 0xffff) as i16 as f32;
            dispatch(Event::PointerDown(x, y, is_touch_event()));
            0
        }
        WM_MOUSEMOVE => {
            let state = wparam & 0x0001; // MK_LBUTTON
            let x = (lparam & 0xffff) as i16 as f32;
            let y = ((lparam >> 16) & 0xffff) as i16 as f32;
            if state != 0 {
                dispatch(Event::PointerMove(x, y));
            } else {
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
                dispatch(Event::Hover(x, y, is_touch_event()));
            }
            0
        }
        WM_MOUSELEAVE => {
            set_hover_hand(false);
            dispatch(Event::PointerLeave);
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let x = (lparam & 0xffff) as i16 as f32;
            let y = ((lparam >> 16) & 0xffff) as i16 as f32;
            dispatch(Event::PointerUp(x, y));
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xffff) as i16 as i32;
            dispatch(Event::Wheel(delta));
            0
        }
        WM_KEYDOWN => {
            dispatch(Event::Key(wparam as u32));
            0
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32) {
                dispatch(Event::Char(ch));
            }
            0
        }
        WM_DROPFILES => {
            let hdrop = wparam as windows_sys::Win32::UI::Shell::HDROP;
            let count = DragQueryFileW(hdrop, 0xffffffff, ptr::null_mut(), 0);
            let mut files = Vec::new();
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, ptr::null_mut(), 0);
                let mut buf = vec![0u16; len as usize + 1];
                DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                let s = String::from_utf16_lossy(&buf[..len as usize]);
                files.push(s);
            }
            DragFinish(hdrop);
            dispatch(Event::DropFiles(files));
            0
        }
        WM_TIMER => {
            dispatch(Event::Timer(wparam));
            0
        }
        WM_GETMINMAXINFO => {
            let info = lparam as *mut MINMAXINFO;
            if !info.is_null() {
                let dpi = GetDpiForWindow(hwnd) as i32;
                let dpi = if dpi <= 0 { 96 } else { dpi };
                (*info).ptMinTrackSize = POINT { x: 460 * dpi / 96, y: 420 * dpi / 96 };
            }
            0
        }
        WM_CLOSE => {
            dispatch(Event::CloseRequested);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn snapshot(path: &str, pw: i32, ph: i32, dpi: i32) {
    unsafe {
        let app = &mut *APP_PTR.load(Ordering::Relaxed);
        app.on_event(Event::DpiChanged(dpi as u32, None));
        app.on_event(Event::Resize(pw, ph));
        if let Ok(keys) = std::env::var("MR_SNAPSHOT_KEYS") {
            for k in keys.split(',').filter_map(|s| s.trim().parse::<u32>().ok()) {
                app.on_event(Event::Key(k));
                app.on_event(Event::Timer(0));
            }
        }
        let scr = GetDC(ptr::null_mut());
        let mem = CreateCompatibleDC(scr);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = pw;
        bmi.bmiHeader.biHeight = -ph;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut c_void = ptr::null_mut();
        let dib = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if !dib.is_null() {
            let old = SelectObject(mem, dib as _);
            SetMapMode(mem, MM_ANISOTROPIC);
            SetWindowExtEx(mem, 96, 96, ptr::null_mut());
            SetViewportExtEx(mem, dpi, dpi, ptr::null_mut());
            let mut painter = Painter { hdc: mem, scale: dpi as f32 / 96.0 };
            app.paint(&mut painter);
            SetMapMode(mem, MM_TEXT);
            let src = std::slice::from_raw_parts(bits as *const u8, (pw * ph * 4) as usize);
            let mut out = Vec::with_capacity(54 + src.len());
            let file_size = 54u32 + src.len() as u32;
            out.extend_from_slice(b"BM");
            out.extend_from_slice(&file_size.to_le_bytes());
            out.extend_from_slice(&[0, 0, 0, 0]);
            out.extend_from_slice(&54u32.to_le_bytes());
            out.extend_from_slice(&40u32.to_le_bytes());
            out.extend_from_slice(&pw.to_le_bytes());
            out.extend_from_slice(&ph.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&32u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(src.len() as u32).to_le_bytes());
            out.extend_from_slice(&[0u8; 16]);
            for y in (0..ph).rev() {
                let row = &src[(y * pw * 4) as usize..((y + 1) * pw * 4) as usize];
                out.extend_from_slice(row);
            }
            let _ = std::fs::write(path, out);
            SelectObject(mem, old);
            DeleteObject(dib as _);
        }
        DeleteDC(mem);
        ReleaseDC(ptr::null_mut(), scr);
    }
}

/// Переиспользуемый буфер кадра: (ширина, высота, memDC, DIB, старый объект).
static mut BACKBUF: (i32, i32, isize, isize, isize) = (0, 0, 0, 0, 0);

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps: windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(hwnd, &mut rc);
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w > 0 && h > 0 {
            let bb = ptr::addr_of_mut!(BACKBUF);
            let mut st = *bb;
            if st.0 != w || st.1 != h || st.2 == 0 {
                if st.2 != 0 {
                    SelectObject(st.2 as _, st.4 as _);
                    DeleteObject(st.3 as _);
                    DeleteDC(st.2 as _);
                }
                st = (0, 0, 0, 0, 0);
                let scr = GetDC(ptr::null_mut());
                let mem = CreateCompatibleDC(scr);
                let mut bmi: BITMAPINFO = std::mem::zeroed();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = w;
                bmi.bmiHeader.biHeight = -h;
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB;
                let mut bits: *mut c_void = ptr::null_mut();
                let dib = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
                ReleaseDC(ptr::null_mut(), scr);
                if !dib.is_null() {
                    let old = SelectObject(mem, dib as _);
                    st = (w, h, mem as isize, dib as isize, old as isize);
                } else {
                    DeleteDC(mem);
                }
                *bb = st;
            }
            if st.2 != 0 {
                let mem = st.2 as _;
                let dpi = {
                    let d = GetDpiForWindow(hwnd);
                    if d <= 0 { 96 } else { d }
                } as i32;
                SetMapMode(mem, MM_ANISOTROPIC);
                SetWindowExtEx(mem, 96, 96, ptr::null_mut());
                SetViewportExtEx(mem, dpi, dpi, ptr::null_mut());

                let p = APP_PTR.load(Ordering::Relaxed);
                if !p.is_null() {
                    let app = &mut *p;
                    let mut painter = Painter { hdc: mem, scale: dpi as f32 / 96.0 };
                    app.paint(&mut painter);
                }

                SetMapMode(mem, MM_TEXT);
                BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            }
        }
        EndPaint(hwnd, &ps);
    }
}

pub fn run(mut app: App) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    init_fonts();
    set_timer_precise();
    app.startup();

    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let class_name = to_wide("MiniReaderWindow");
    let title = to_wide("MiniReader");

    unsafe {
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinstance;
        wc.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
        wc.hbrBackground = ptr::null_mut();
        wc.lpszClassName = class_name.as_ptr();
        // Иконка приложения из ресурса №1 (assets/minireader-icon.ico, вшит в exe через build.rs):
        // hIcon — панель задач и Alt+Tab, hIconSm — заголовок окна.
        const IMAGE_ICON: u32 = 1;
        const LR_DEFAULTCOLOR: u32 = 0;
        wc.hIcon = LoadImageW(hinstance, 1 as _, IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR);
        wc.hIconSm = LoadImageW(hinstance, 1 as _, IMAGE_ICON, 16, 16, LR_DEFAULTCOLOR);
        RegisterClassExW(&wc);

        let boxed = Box::new(app);
        let ptr = Box::into_raw(boxed);
        APP_PTR.store(ptr, Ordering::Relaxed);

        if let Some(spec) = std::env::var_os("MR_SNAPSHOT") {
            let parts: Vec<String> = spec.to_string_lossy().split(',').map(|s| s.trim().to_string()).collect();
            if parts.len() >= 4 {
                let w: i32 = parts[1].parse().unwrap_or(1200);
                let h: i32 = parts[2].parse().unwrap_or(700);
                let dpi: i32 = parts[3].parse().unwrap_or(96);
                snapshot(&parts[0], w, h, dpi);
            }
            let _ = Box::from_raw(ptr);
            APP_PTR.store(ptr::null_mut(), Ordering::Relaxed);
            return;
        }

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let w = (screen_w * 85 / 100).min(1280 * 2).min(screen_w - 16);
        let h = (screen_h * 80 / 100).min(900 * 2).min(screen_h - 40);
        let x = (screen_w - w) / 2;
        let y = (screen_h - h) / 2;

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            x,
            y,
            w,
            h,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        HWND_MAIN = hwnd;
        DragAcceptFiles(hwnd, 1);
        ShowWindow(hwnd, SW_SHOW);
        let dpi = GetDpiForWindow(hwnd);
        if dpi > 0 {
            dispatch(Event::DpiChanged(dpi, None));
        }
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let app = Box::from_raw(ptr);
        app.shutdown();
        APP_PTR.store(ptr::null_mut(), Ordering::Relaxed);
    }
}

/// Показывает системный диалог открытия книги. None — пользователь отменил.
pub fn pick_book_file() -> Option<String> {
    unsafe {
        let hwnd = HWND_MAIN;
        let filter: Vec<u16> = "Книги (*.fb2;*.epub;*.txt;*.pdf;*.djvu;*.djv)\0*.fb2;*.epub;*.txt;*.pdf;*.djvu;*.djv\0Все файлы (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title: Vec<u16> = "Добавить книгу в MiniReader\0".encode_utf16().collect();
        let def_ext: Vec<u16> = "fb2\0".encode_utf16().collect();
        let mut buf = vec![0u16; 2048];
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrDefExt = def_ext.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        let ok = GetOpenFileNameW(&mut ofn);
        if ok == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

pub fn set_timer(ms: u32) {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            SetTimer(hwnd, 1, ms, None);
        }
    }
}

pub fn kill_timer() {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            KillTimer(hwnd, 1);
        }
    }
}

pub fn set_anim_timer(ms: u32) {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            SetTimer(hwnd, 2, ms, None);
        }
    }
}

pub fn kill_anim_timer() {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            KillTimer(hwnd, 2);
        }
    }
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
}

pub fn set_timer_precise() {
    unsafe {
        timeBeginPeriod(1);
    }
}

pub fn error_box(text: &str) {
    unsafe {
        let t = to_wide(text);
        let cap = to_wide("MiniReader");
        MessageBoxW(HWND_MAIN, t.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

pub fn close_window() {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            DestroyWindow(hwnd);
        }
    }
}

pub fn is_ctrl_down() -> bool {
    unsafe { (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 }
}

pub fn is_shift_down() -> bool {
    unsafe { (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 }
}

static FULLSCREEN_ACTIVE: AtomicBool = AtomicBool::new(false);
thread_local! {
    static SAVED_PLACEMENT: RefCell<Option<WINDOWPLACEMENT>> = const { RefCell::new(None) };
}

pub fn is_fullscreen() -> bool {
    FULLSCREEN_ACTIVE.load(Ordering::Relaxed)
}

/// Переключает полноэкранный режим без рамки (borderless fullscreen по F11).
pub fn toggle_fullscreen() -> bool {
    unsafe {
        let hwnd = HWND_MAIN;
        if hwnd.is_null() {
            return false;
        }
        let currently_fs = FULLSCREEN_ACTIVE.load(Ordering::Relaxed);
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        if !currently_fs {
            let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
            wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            let got_wp = GetWindowPlacement(hwnd, &mut wp) != 0;
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
            if got_wp && GetMonitorInfoW(mon, &mut mi) != 0 {
                SAVED_PLACEMENT.with(|c| *c.borrow_mut() = Some(wp));
                SetWindowLongW(hwnd, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW as i32));
                let rc = mi.rcMonitor;
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                );
                FULLSCREEN_ACTIVE.store(true, Ordering::Relaxed);
                return true;
            }
            false
        } else {
            SetWindowLongW(hwnd, GWL_STYLE, style | (WS_OVERLAPPEDWINDOW as i32));
            SAVED_PLACEMENT.with(|c| {
                if let Some(wp) = *c.borrow() {
                    SetWindowPlacement(hwnd, &wp);
                }
            });
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
            FULLSCREEN_ACTIVE.store(false, Ordering::Relaxed);
            false
        }
    }
}

#[repr(C)]
struct WinSystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(st: *mut WinSystemTime);
}

/// Текущее локальное время в формате «ЧЧ:ММ» для статусной строки читалки.
pub fn local_time_hm() -> String {
    unsafe {
        let mut st: WinSystemTime = std::mem::zeroed();
        GetLocalTime(&mut st);
        format!("{:02}:{:02}", st.hour, st.minute)
    }
}

#[allow(dead_code)]
pub fn unused(_: POINT, _: WNDCLASSEXW, _: HDC, _: HFONT, _: LPARAM, _: LRESULT) {}
