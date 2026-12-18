// DjVu через динамически загружаемый libdjvulibre.dll (без крейтов, только std).
// Реализует PageDocument из src/fixed.rs.

use crate::fixed::{PageDocument, PageOutlineItem, RenderedPage};
use std::ffi::{c_char, c_int, c_ulong, c_void, CStr, CString};
use std::sync::Mutex;

type Handle = *mut c_void;
type Job = *mut c_void;
type MiniExp = usize;

extern "system" {
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
    fn MultiByteToWideChar(cp: u32, flags: u32, src: *const c_char, src_len: c_int, dst: *mut u16, dst_len: c_int) -> c_int;
}

fn to_wide(s: &str) -> Vec<u16> {
    let c = CString::new(s).unwrap_or_default();
    let len = unsafe { MultiByteToWideChar(65001, 0, c.as_ptr(), -1, std::ptr::null_mut(), 0) };
    if len <= 0 {
        return Vec::new();
    }
    let mut w = vec![0u16; len as usize];
    unsafe { MultiByteToWideChar(65001, 0, c.as_ptr(), -1, w.as_mut_ptr(), len) };
    w.truncate(w.iter().position(|&x| x == 0).unwrap_or(w.len()));
    w
}

#[repr(C)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct PageInfo {
    width: c_int,
    height: c_int,
    dpi: c_int,
    rotation: c_int,
}

struct Api {
    context_create: unsafe extern "system" fn(*const c_char) -> Handle,
    context_release: unsafe extern "system" fn(Handle),
    doc_create: unsafe extern "system" fn(Handle, *const c_char, c_int) -> Handle,
    doc_release: unsafe extern "system" fn(Handle),
    doc_get_pagenum: unsafe extern "system" fn(Handle) -> c_int,
    doc_get_pageinfo: unsafe extern "system" fn(Handle, c_int, *mut PageInfo) -> c_int,
    page_create: unsafe extern "system" fn(Handle, c_int) -> Handle,
    page_release: Option<unsafe extern "system" fn(Job)>,
    page_set_size: unsafe extern "system" fn(Handle, c_int, c_int) -> Job,
    page_render: unsafe extern "system" fn(Handle, c_int, *const Rect, *const Rect, Handle, c_ulong, *mut c_char) -> c_int,
    format_create: unsafe extern "system" fn(c_int, c_int, *const c_ulong) -> Handle,
    format_set_row_order: unsafe extern "system" fn(Handle, c_int),
    format_release: unsafe extern "system" fn(Handle),
    job_wait: unsafe extern "system" fn(Handle, Job),
    // Необязательные.
    doc_get_pagetext: Option<unsafe extern "system" fn(Handle, c_int, *const c_char) -> MiniExp>,
    doc_get_outline: Option<unsafe extern "system" fn(Handle) -> MiniExp>,
    miniexp_car: Option<unsafe extern "system" fn(MiniExp) -> MiniExp>,
    miniexp_cdr: Option<unsafe extern "system" fn(MiniExp) -> MiniExp>,
    miniexp_stringp: Option<unsafe extern "system" fn(MiniExp) -> c_int>,
    miniexp_to_str: Option<unsafe extern "system" fn(MiniExp) -> *const c_char>,
    miniexp_release: Option<unsafe extern "system" fn(ddjvu_doc: Handle, e: MiniExp)>,
}

fn get_proc<T>(lib: Handle, name: &str) -> Option<T> {
    let cname = CString::new(name).ok()?;
    let addr = unsafe { GetProcAddress(lib, cname.as_ptr()) };
    if addr.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&addr) })
}

macro_rules! require {
    ($lib:expr, $name:expr) => {
        match get_proc($lib, $name) {
            Some(f) => f,
            None => return Err(format!("libdjvulibre.dll: не найдена функция {}", $name)),
        }
    };
}

fn find_dll(name: &str) -> Option<String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for d in [dir.to_path_buf(), dir.join("libs"), crate::store::data_dir().join("libs")] {
                let p = d.join(name);
                if p.exists() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
    }
    let h = unsafe { LoadLibraryW(to_wide(name).as_ptr()) };
    if !h.is_null() {
        return Some(name.to_string());
    }
    None
}

/// Кандидаты кодов формата DDJVU_FORMAT_RGBMASK32 в разных сборках заголовка.
/// Реальный код определяется один раз пробным рендером (см. `calibrate`).
const FORMAT_CANDIDATES: &[c_int] = &[1, 0, 2, 3, 4, 5, 6, 7];

pub struct DjVuDoc {
    ctx: Handle,
    doc: Mutex<Handle>,
    sizes: Vec<(f32, f32)>,
    api: &'static Api,
    format_code: Mutex<Option<c_int>>,
    _lib: Handle,
}

unsafe impl Send for DjVuDoc {}
unsafe impl Sync for DjVuDoc {}

impl DjVuDoc {
    pub fn open(path: &str) -> Result<DjVuDoc, String> {
        let dll = find_dll("libdjvulibre.dll").ok_or_else(|| {
            "Не найден libdjvulibre.dll. Положите его рядом с minireader.exe (или в папку libs/) — он нужен для чтения DjVu.".to_string()
        })?;
        let lib = unsafe { LoadLibraryW(to_wide(&dll).as_ptr()) };
        if lib.is_null() {
            return Err("Не удалось загрузить libdjvulibre.dll".into());
        }
        let api = Box::leak(Box::new(Api {
            context_create: require!(lib, "ddjvu_context_create"),
            context_release: require!(lib, "ddjvu_context_release"),
            doc_create: require!(lib, "ddjvu_document_create_by_filename"),
            doc_release: require!(lib, "ddjvu_document_release"),
            doc_get_pagenum: require!(lib, "ddjvu_document_get_pagenum"),
            doc_get_pageinfo: require!(lib, "ddjvu_document_get_pageinfo"),
            page_create: require!(lib, "ddjvu_page_create_by_pageno"),
            page_release: get_proc(lib, "ddjvu_page_release"),
            page_set_size: require!(lib, "ddjvu_page_set_size"),
            page_render: require!(lib, "ddjvu_page_render"),
            format_create: require!(lib, "ddjvu_format_create"),
            format_set_row_order: require!(lib, "ddjvu_format_set_row_order"),
            format_release: require!(lib, "ddjvu_format_release"),
            job_wait: require!(lib, "ddjvu_job_wait"),
            doc_get_pagetext: get_proc(lib, "ddjvu_document_get_pagetext"),
            doc_get_outline: get_proc(lib, "ddjvu_document_get_outline"),
            miniexp_car: get_proc(lib, "miniexp_car"),
            miniexp_cdr: get_proc(lib, "miniexp_cdr"),
            miniexp_stringp: get_proc(lib, "miniexp_stringp"),
            miniexp_to_str: get_proc(lib, "miniexp_to_str"),
            miniexp_release: get_proc(lib, "ddjvu_miniexp_release"),
        }));
        let ctx_name = CString::new("minireader").unwrap();
        let ctx = unsafe { (api.context_create)(ctx_name.as_ptr()) };
        if ctx.is_null() {
            return Err("Не удалось создать контекст DjVu".into());
        }
        let cpath = CString::new(path).map_err(|_| "Некорректный путь к файлу".to_string())?;
        let doc = unsafe { (api.doc_create)(ctx, cpath.as_ptr(), 1) };
        if doc.is_null() {
            unsafe { (api.context_release)(ctx) };
            return Err("Не удалось открыть DjVu-файл. Возможно, он повреждён.".into());
        }
        let n = unsafe { (api.doc_get_pagenum)(doc) }.max(0);
        let mut sizes = Vec::with_capacity(n as usize);
        for i in 0..n {
            let mut info = PageInfo::default();
            let st = unsafe { (api.doc_get_pageinfo)(doc, i, &mut info) };
            let dpi = if info.dpi > 0 { info.dpi as f32 } else { 72.0 };
            if st == 0 && info.width > 0 && info.height > 0 {
                sizes.push((info.width as f32 * 72.0 / dpi, info.height as f32 * 72.0 / dpi));
            } else {
                sizes.push((595.0, 842.0));
            }
        }
        Ok(DjVuDoc {
            ctx,
            doc: Mutex::new(doc),
            sizes,
            api,
            format_code: Mutex::new(None),
            _lib: lib,
        })
    }

    /// Формат BGRA (3 маски, младший байт — синий), row_order = 1 (сверху вниз).
    fn make_format(&self, code: c_int) -> Handle {
        let masks: [c_ulong; 3] = [0x0000_00FF, 0x0000_FF00, 0x00FF_0000];
        let fmt = unsafe { (self.api.format_create)(code, 3, masks.as_ptr()) };
        if !fmt.is_null() {
            unsafe { (self.api.format_set_row_order)(fmt, 1) };
        }
        fmt
    }

    fn render_with(&self, doc: Handle, page: usize, w: i32, h: i32, code: c_int) -> Option<Vec<u8>> {
        let fmt = self.make_format(code);
        if fmt.is_null() {
            return None;
        }
        let mut px = vec![0u8; (w as usize) * (h as usize) * 4];
        let ok = unsafe {
            let page_h = (self.api.page_create)(doc, page as c_int);
            if page_h.is_null() {
                (self.api.format_release)(fmt);
                return None;
            }
            let job = (self.api.page_set_size)(page_h, w, h);
            (self.api.job_wait)(self.ctx, job);
            let rect = Rect { x: 0, y: 0, w: w as u32, h: h as u32 };
            // DDJVU_ROTATE_0 = 0; рендер цветной, буфер BGRA/ARGB32.
            let ok = (self.api.page_render)(
                page_h,
                0,
                &rect,
                &rect,
                fmt,
                (w * 4) as c_ulong,
                px.as_mut_ptr() as *mut c_char,
            );
            if let Some(rel) = self.api.page_release {
                rel(page_h);
            }
            (self.api.format_release)(fmt);
            ok != 0
        };
        if !ok {
            return None;
        }
        Some(px)
    }

    /// Правдоподобность рендера: есть и тёмные, и светлые пиксели (страница не пустая).
    fn plausible(px: &[u8], stride: usize) -> bool {
        let mut dark = 0usize;
        let mut light = 0usize;
        let mut total = 0usize;
        for (i, p) in px.chunks_exact(4).enumerate() {
            if i % stride != 0 {
                continue; // выборка по строкам (каждая stride-я точка)
            }
            total += 1;
            let luma = (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
            if luma < 64 {
                dark += 1;
            } else if luma > 180 {
                light += 1;
            }
        }
        total > 0 && dark * 4 > total / 200 && light * 4 > total / 200
    }
}

impl PageDocument for DjVuDoc {
    fn page_count(&self) -> usize {
        self.sizes.len()
    }

    fn page_size(&self, page: usize) -> (f32, f32) {
        *self.sizes.get(page).unwrap_or(&(595.0, 842.0))
    }

    fn render_page_native(&self, page: usize, width_px: i32) -> Result<RenderedPage, String> {
        let (pw, ph) = self.page_size(page);
        let w = width_px.max(16);
        let h = ((w as f32) * ph / pw).round().max(1.0) as i32;
        let doc = self.doc.lock().map_err(|_| "DjVu занят".to_string())?;
        if doc.is_null() {
            return Err("Документ DjVu закрыт".into());
        }
        let cached = *self.format_code.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(code) = cached {
            if let Some(px) = self.render_with(*doc, page, w, h, code) {
                return Ok(RenderedPage { w, h, px });
            }
        }
        // Калибровка кода формата: берём первый, чей рендер выглядит как страница.
        let mut last: Option<Vec<u8>> = None;
        for &code in FORMAT_CANDIDATES {
            if let Some(px) = self.render_with(*doc, page, w, h, code) {
                if Self::plausible(&px, 17) {
                    if let Ok(mut g) = self.format_code.lock() {
                        *g = Some(code);
                    }
                    return Ok(RenderedPage { w, h, px });
                }
                if last.is_none() {
                    last = Some(px);
                }
            }
        }
        match last {
            Some(px) => Ok(RenderedPage { w, h, px }),
            None => Err(format!("Не удалось отрисовать страницу {}", page + 1)),
        }
    }

    fn outline(&self) -> Vec<PageOutlineItem> {
        let (Some(get_outline), Some(car), Some(cdr), Some(stringp), Some(to_str)) = (
            self.api.doc_get_outline,
            self.api.miniexp_car,
            self.api.miniexp_cdr,
            self.api.miniexp_stringp,
            self.api.miniexp_to_str,
        ) else {
            return Vec::new();
        };
        let Ok(doc) = self.doc.lock() else { return Vec::new() };
        let mut out = Vec::new();
        unsafe {
            let ex = get_outline(*doc);
            if ex != 0 {
                let mut last_title: Option<String> = None;
                walk_outline(ex, car, cdr, stringp, to_str, &mut last_title, &mut out, 0);
                if let Some(rel) = self.api.miniexp_release {
                    rel(*doc, ex);
                }
            }
        }
        out
    }

    fn page_text(&self, page: usize) -> Option<String> {
        let (Some(get_text), Some(car), Some(cdr), Some(stringp), Some(to_str)) = (
            self.api.doc_get_pagetext,
            self.api.miniexp_car,
            self.api.miniexp_cdr,
            self.api.miniexp_stringp,
            self.api.miniexp_to_str,
        ) else {
            return None;
        };
        let doc = self.doc.lock().ok()?;
        unsafe {
            let mode = CString::new("txt").unwrap();
            let ex = get_text(*doc, page as c_int, mode.as_ptr());
            if ex == 0 {
                return None;
            }
            let mut parts = Vec::new();
            collect_strings(ex, car, cdr, stringp, to_str, &mut parts, 0);
            if let Some(rel) = self.api.miniexp_release {
                rel(*doc, ex);
            }
            let text = parts.join(" ");
            (!text.trim().is_empty()).then_some(text)
        }
    }
}

unsafe fn mini_string(
    e: MiniExp,
    stringp: unsafe extern "system" fn(MiniExp) -> c_int,
    to_str: unsafe extern "system" fn(MiniExp) -> *const c_char,
) -> Option<String> {
    if stringp(e) == 0 {
        return None;
    }
    let p = to_str(e);
    if p.is_null() {
        return None;
    }
    Some(CStr::from_ptr(p).to_string_lossy().into_owned())
}

/// Обход sexpr-списка: строки "#N" задают страницу, предыдущая строка — её заголовок.
unsafe fn walk_outline(
    ex: MiniExp,
    car: unsafe extern "system" fn(MiniExp) -> MiniExp,
    cdr: unsafe extern "system" fn(MiniExp) -> MiniExp,
    stringp: unsafe extern "system" fn(MiniExp) -> c_int,
    to_str: unsafe extern "system" fn(MiniExp) -> *const c_char,
    last_title: &mut Option<String>,
    out: &mut Vec<PageOutlineItem>,
    depth: usize,
) {
    if depth > 32 || ex == 0 {
        return;
    }
    let mut cur = ex;
    let mut guard = 0;
    while cur != 0 && guard < 4096 {
        guard += 1;
        let head = car(cur);
        let is_atom = car(head) == head; // для атома car(head) == head в miniexp
        if let Some(s) = mini_string(head, stringp, to_str) {
            if let Some(rest) = s.strip_prefix('#') {
                if let Ok(n) = rest.trim().parse::<usize>() {
                    if n >= 1 {
                        let title = last_title.take().unwrap_or_else(|| format!("Страница {}", n));
                        out.push(PageOutlineItem { title, page: n - 1, level: 0 });
                    }
                }
            } else if !s.trim().is_empty() {
                *last_title = Some(s);
            }
        } else if head != 0 && !is_atom {
            walk_outline(head, car, cdr, stringp, to_str, last_title, out, depth + 1);
        }
        cur = cdr(cur);
    }
}

/// Собирает все строковые атомы раздела «txt» (строки текста страницы).
unsafe fn collect_strings(
    ex: MiniExp,
    car: unsafe extern "system" fn(MiniExp) -> MiniExp,
    cdr: unsafe extern "system" fn(MiniExp) -> MiniExp,
    stringp: unsafe extern "system" fn(MiniExp) -> c_int,
    to_str: unsafe extern "system" fn(MiniExp) -> *const c_char,
    parts: &mut Vec<String>,
    depth: usize,
) {
    if depth > 32 || ex == 0 {
        return;
    }
    let mut cur = ex;
    let mut guard = 0;
    while cur != 0 && guard < 8192 {
        guard += 1;
        let head = car(cur);
        if let Some(s) = mini_string(head, stringp, to_str) {
            // В режиме "txt" строки — это текст; служебные атомы-символы строками не являются.
            parts.push(s);
        } else if head != 0 && car(head) != head {
            collect_strings(head, car, cdr, stringp, to_str, parts, depth + 1);
        }
        cur = cdr(cur);
    }
}

impl Drop for DjVuDoc {
    fn drop(&mut self) {
        if let Ok(mut doc) = self.doc.lock() {
            if !doc.is_null() {
                unsafe {
                    (self.api.doc_release)(*doc);
                    (self.api.context_release)(self.ctx);
                }
                *doc = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_missing_file_fails() {
        if find_dll("libdjvulibre.dll").is_none() {
            return;
        }
        assert!(DjVuDoc::open("Z:/no/such/file.djvu").is_err());
    }
}
