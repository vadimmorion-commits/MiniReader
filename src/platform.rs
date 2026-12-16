// Тонкий слой над Win32: окно, DPI, GDI-рисование с двойной буферизацией,
// загрузка шрифтов, мышь/касания/колесо/клавиатура, диалог выбора файла.
// Вся отрисовка идёт в логических пикселях (96 dpi), GDI масштабирует их сам.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AddFontResourceExW, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetStockObject, GetTextExtentPoint32W, GetTextMetricsW,
    IntersectClipRect, InvalidateRect, RestoreDC, RoundRect, SaveDC, SelectObject, SetBkMode, SetMapMode,
    SetTextColor, SetViewportExtEx, SetWindowExtEx, TextOutW, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DT_WORDBREAK, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, FW_BOLD, FW_NORMAL, HDC, HFONT, MM_ANISOTROPIC,
    MM_TEXT, NULL_BRUSH, NULL_PEN, OUT_DEFAULT_PRECIS, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OPENFILENAMEW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW, GetSystemMetrics,
    KillTimer, LoadCursorW, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SetTimer, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, IDC_ARROW,
    MB_ICONERROR, MB_OK, MSG, SW_SHOW, WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
use windows_sys::Win32::UI::WindowsAndMessaging::{MINMAXINFO, SM_CXSCREEN, SM_CYSCREEN, SM_DIGITIZER, SM_MAXIMUMTOUCHES};

use crate::app::App;

#[derive(Clone)]
pub enum Event {
    Resize(i32, i32),
    DpiChanged(u32, Option<RECT>),
    PointerDown(f32, f32),
    PointerMove(f32, f32),
    Hover(f32, f32),
    PointerUp(f32, f32),
    PointerLeave,
    Wheel(i32),
    Key(u32),
    DropFiles(Vec<String>),
    Timer(usize),
    UpdateFound(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FontKey {
    pub family: u8, // 0 — PT Serif, 1 — PT Sans
    pub px: i32,
    pub bold: bool,
    pub italic: bool,
}

pub fn font_key_for(family: u8, px: i32, bold: bool, italic: bool) -> FontKey {
    FontKey { family, px: px.max(6), bold, italic }
}

static APP_PTR: AtomicPtr<App> = AtomicPtr::new(ptr::null_mut());
static mut HWND_MAIN: HWND = ptr::null_mut();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_no_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

// ---------------------------------------------------------------- шрифты

thread_local! {
    static FONTS: RefCell<HashMap<FontKey, usize>> = RefCell::new(HashMap::new());
    static MEASURE_DC: RefCell<usize> = RefCell::new(0);
    static BRUSHES: RefCell<HashMap<u32, usize>> = RefCell::new(HashMap::new());
}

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

/// Распаковывает встроенные шрифты во временную папку пользователя и
/// регистрирует их для текущего процесса (FR_PRIVATE).
pub fn init_fonts() {
    init_gdiplus();
    let dir = fonts_dir();
    let _ = std::fs::create_dir_all(&dir);
    for (name, bytes) in FONT_FILES {
        let path = dir.join(name);
        let stale = std::fs::metadata(&path).map(|m| m.len() != bytes.len() as u64).unwrap_or(true);
        if stale {
            let _ = std::fs::write(&path, bytes);
        }
        if let Some(p) = path.to_str() {
            let w = to_wide(p);
            unsafe {
                AddFontResourceExW(w.as_ptr(), 0x10 /* FR_PRIVATE */, ptr::null());
            }
        }
    }
}

fn fonts_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("MiniReader").join("fonts")
}

fn get_font(key: FontKey) -> HFONT {
    FONTS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(h) = cache.get(&key) {
            return *h as HFONT;
        }
        let face = if key.family == 0 { "PT Serif" } else { "PT Sans" };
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
                DEFAULT_QUALITY as u32,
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

/// Ширина строки в логических пикселях.
pub fn measure_text(key: FontKey, text: &str) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let dc = measure_dc();
    let w = wide_no_nul(text);
    unsafe {
        let font = get_font(key);
        let old = SelectObject(dc, font as _);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut size);
        SelectObject(dc, old);
        size.cx
    }
}

/// (ascent, descent) шрифта в логических пикселях.
pub fn font_metrics(key: FontKey) -> (i32, i32) {
    let dc = measure_dc();
    unsafe {
        let font = get_font(key);
        let old = SelectObject(dc, font as _);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        (tm.tmAscent, tm.tmDescent)
    }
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

    pub fn round_rect(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            let old_brush = SelectObject(self.hdc, self.brush(color) as _);
            let old_pen = SelectObject(self.hdc, GetStockObject(NULL_PEN));
            let r = radius.min(w / 2).min(h / 2).max(0);
            RoundRect(self.hdc, x, y, x + w, y + h, r * 2, r * 2);
            SelectObject(self.hdc, old_pen);
            SelectObject(self.hdc, old_brush);
        }
    }

    pub fn border_rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32, t: i32) {
        self.fill_rect(x, y, w, t, color);
        self.fill_rect(x, y + h - t, w, t, color);
        self.fill_rect(x, y, t, h, color);
        self.fill_rect(x + w - t, y, t, h, color);
    }

    pub fn border_round_rect(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32, t: i32) {
        // Внешний скруглённый прямоугольник цветом рамки, внутренний — фоном
        // вызывающего; здесь только внешний контур через рамку без заливки.
        unsafe {
            let old_brush = SelectObject(self.hdc, GetStockObject(NULL_BRUSH));
            let pen = windows_sys::Win32::Graphics::Gdi::CreatePen(
                windows_sys::Win32::Graphics::Gdi::PS_SOLID,
                t,
                rgb(color),
            );
            let old_pen = SelectObject(self.hdc, pen as _);
            let r = radius.min(w / 2).min(h / 2).max(0);
            RoundRect(self.hdc, x + t / 2, y + t / 2, x + w - t / 2, y + h - t / 2, r * 2, r * 2);
            SelectObject(self.hdc, old_pen);
            SelectObject(self.hdc, old_brush);
            DeleteObject(pen as _);
        }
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

    /// Рисует строку с выравниванием/переносом внутри прямоугольника.
    /// flags — комбинация DT_* (DT_WORDBREAK, DT_CENTER, DT_VCENTER, DT_SINGLELINE, DT_END_ELLIPSIS, DT_RIGHT).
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

    /// Строка, выровненная по вертикали и горизонтали в прямоугольнике (одной строкой).
    pub fn text_center(&self, text: &str, x: i32, y: i32, w: i32, h: i32, key: FontKey, color: u32) {
        self.text_box(text, x, y, w, h, key, color, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }

    /// Строка с обрезкой многоточием по левому краю в прямоугольнике (одной строкой, по центру по вертикали).
    pub fn text_left_clip(&self, text: &str, x: i32, y: i32, w: i32, h: i32, key: FontKey, color: u32) -> i32 {
        self.text_box(text, x, y, w, h, key, color, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS)
    }

    /// Текст с верхней привязкой (для многострочного текста с переносом).
    pub fn text_wrap_top(&self, text: &str, x: i32, y: i32, w: i32, h: i32, key: FontKey, color: u32) -> i32 {
        self.text_box(text, x, y, w, h, key, color, DT_WORDBREAK | DT_LEFT | DT_EDITCONTROL)
    }

    /// Точное рисование слова на базовой линии (для текста книги).
    pub fn word_at(&self, text: &str, x: i32, baseline: i32, key: FontKey, color: u32) {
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
            TextOutW(self.hdc, x, baseline - ascent, wtext.as_ptr(), wtext.len() as i32);
            SelectObject(self.hdc, old);
        }
    }
}

pub fn rgb(color: u32) -> COLORREF {
    ((color & 0xff) << 16) | (color & 0xff00) | ((color >> 16) & 0xff)
}

// ---------------------------------------------------------------- картинки (GDI+)

#[repr(C)]
struct GdiplusStartupInput {
    version: u32,
    debug_callback: *const c_void,
    suppress_background: i32,
    suppress_external_codecs: i32,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    fn GdipCreateBitmapFromFile(filename: *const u16, bitmap: *mut *mut c_void) -> i32;
    fn GdipGetImageWidth(image: *mut c_void, width: *mut u32) -> i32;
    fn GdipGetImageHeight(image: *mut c_void, height: *mut u32) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
    fn GdipCreateFromHDC(hdc: HDC, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipSetInterpolationMode(graphics: *mut c_void, mode: i32) -> i32;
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
    ) -> i32;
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

pub fn load_image(path: &std::path::Path) -> Option<Image> {
    init_gdiplus();
    if GDIP_TOKEN.load(Ordering::Relaxed) == 0 {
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
        if w == 0 || h == 0 {
            GdipDisposeImage(bitmap);
            return None;
        }
        Some(Image { ptr: bitmap, w: w as i32, h: h as i32 })
    }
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
        unsafe {
            let mut g: *mut c_void = ptr::null_mut();
            if GdipCreateFromHDC(self.hdc, &mut g) != 0 || g.is_null() {
                return;
            }
            GdipSetInterpolationMode(g, 7 /* HighQualityBicubic */);
            GdipDrawImageRectRectI(g, img.ptr, dx, dy, dw, dh, 0, 0, img.w, img.h, 2 /* UnitPixel */, ptr::null());
            GdipDeleteGraphics(g);
        }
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

/// Сообщение из фонового потока: проверка обновлений завершена.
pub const WM_APP_UPDATE: u32 = 0x8000 + 1;

pub fn post_update_found(found: bool) {
    unsafe {
        let hwnd = HWND_MAIN;
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_APP_UPDATE, usize::from(found), 0);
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
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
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
            dispatch(Event::PointerDown(x, y));
            0
        }
        WM_MOUSEMOVE => {
            let state = wparam & 0x0001; // MK_LBUTTON
            let x = (lparam & 0xffff) as i16 as f32;
            let y = ((lparam >> 16) & 0xffff) as i16 as f32;
            if state != 0 {
                dispatch(Event::PointerMove(x, y));
            } else {
                // Наведение курсора: нужно для подсветки и режима «мышь».
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
                dispatch(Event::Hover(x, y));
            }
            0
        }
        WM_MOUSELEAVE => {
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
                (*info).ptMinTrackSize = POINT { x: 640 * dpi / 96, y: 480 * dpi / 96 };
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps: windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(hwnd, &mut rc);
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w > 0 && h > 0 {
            let mem = CreateCompatibleDC(hdc);
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = ptr::null_mut();
            let dib = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if !dib.is_null() {
                let old = SelectObject(mem, dib as _);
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
                SelectObject(mem, old);
                DeleteObject(dib as _);
            }
            DeleteDC(mem);
        }
        EndPaint(hwnd, &ps);
    }
}

pub fn run(mut app: App) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    init_fonts();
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
        RegisterClassExW(&wc);

        let boxed = Box::new(app);
        let ptr = Box::into_raw(boxed);
        APP_PTR.store(ptr, Ordering::Relaxed);

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        // GetSystemMetrics возвращает физические пиксели; окно создаём на 85%/80%
        // экрана, но не больше физических габаритов (иначе правый край уедет).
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
        // WM_DPICHANGED при старте не приходит: сообщаем приложению текущий DPI
        // окна, иначе логический размер останется посчитанным для 96 DPI.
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

        // Финальное сохранение прогресса и освобождение состояния.
        let app = Box::from_raw(ptr);
        app.shutdown();
        APP_PTR.store(ptr::null_mut(), Ordering::Relaxed);
    }
}

/// Показывает системный диалог открытия книги. None — пользователь отменил.
pub fn pick_book_file() -> Option<String> {
    unsafe {
        let hwnd = HWND_MAIN;
        let filter: Vec<u16> = "Книги (*.fb2;*.epub;*.txt)\0*.fb2;*.epub;*.txt\0Все файлы (*.*)\0*.*\0\0"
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

/// Таймер тоста: одноразовый сигнал через ms миллисекунд.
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

#[allow(dead_code)]
pub fn unused(_: POINT, _: WNDCLASSEXW, _: HDC, _: HFONT, _: LPARAM, _: LRESULT) {}
