// PDF через динамически загружаемый pdfium.dll (без крейтов, только std).
// Реализует PageDocument из src/fixed.rs.

use crate::fixed::{PageDocument, PageOutlineItem, RenderedPage};
use std::ffi::{c_char, c_int, c_long, c_void, CString};
use std::sync::{Mutex, OnceLock};

type Handle = *mut c_void;

extern "system" {
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
    fn MultiByteToWideChar(cp: u32, flags: u32, src: *const c_char, src_len: c_int, dst: *mut u16, dst_len: c_int) -> c_int;
}

const CP_UTF8: u32 = 65001;

fn to_wide(s: &str) -> Vec<u16> {
    let c = CString::new(s).unwrap_or_default();
    let len = unsafe { MultiByteToWideChar(CP_UTF8, 0, c.as_ptr(), -1, std::ptr::null_mut(), 0) };
    if len <= 0 {
        return Vec::new();
    }
    let mut w = vec![0u16; len as usize];
    unsafe { MultiByteToWideChar(CP_UTF8, 0, c.as_ptr(), -1, w.as_mut_ptr(), len) };
    w.truncate(w.iter().position(|&x| x == 0).unwrap_or(w.len()));
    w
}

struct Api {
    init_library: unsafe extern "system" fn(),
    get_last_error: unsafe extern "system" fn() -> c_long,
    load_document: unsafe extern "system" fn(*const c_char, *const c_char) -> Handle,
    close_document: unsafe extern "system" fn(Handle),
    get_page_count: unsafe extern "system" fn(Handle) -> c_int,
    load_page: unsafe extern "system" fn(Handle, c_int) -> Handle,
    close_page: unsafe extern "system" fn(Handle),
    get_page_width_f: unsafe extern "system" fn(Handle) -> f32,
    get_page_height_f: unsafe extern "system" fn(Handle) -> f32,
    /// FPDFBitmap_CreateEx(width, height, format, first_scan, stride)
    bitmap_create_ex: unsafe extern "system" fn(c_int, c_int, c_int, *mut u8, c_int) -> Handle,
    bitmap_fill_rect: unsafe extern "system" fn(Handle, c_int, c_int, c_int, c_int, c_long),
    render_page_bitmap: unsafe extern "system" fn(Handle, Handle, c_int, c_int, c_int, c_int, c_int, c_int),
    bitmap_destroy: unsafe extern "system" fn(Handle),
    // Необязательные (могут отсутствовать).
    get_page_size_by_index: Option<unsafe extern "system" fn(Handle, c_int, *mut [f32; 2]) -> c_int>,
    text_load_page: Option<unsafe extern "system" fn(Handle) -> Handle>,
    text_close_page: Option<unsafe extern "system" fn(Handle)>,
    text_count_chars: Option<unsafe extern "system" fn(Handle) -> c_int>,
    text_get_text: Option<unsafe extern "system" fn(Handle, c_int, c_int, *mut u16) -> c_int>,
    bm_get_first_child: Option<unsafe extern "system" fn(Handle, Handle) -> Handle>,
    bm_get_next_sibling: Option<unsafe extern "system" fn(Handle, Handle) -> Handle>,
    bm_get_title: Option<unsafe extern "system" fn(Handle, *mut u16, c_long) -> c_long>,
    bm_get_dest: Option<unsafe extern "system" fn(Handle) -> Handle>,
    dest_get_page_index: Option<unsafe extern "system" fn(Handle, Handle) -> c_int>,
}

const FPDF_BITMAP_BGRA: c_int = 4;
const FPDF_ANNOT: c_int = 1;

/// Адрес экспорта, приведённый к типу; при отсутствии — функция-заглушка.
macro_rules! require {
    ($lib:expr, $name:expr) => {
        match get_proc($lib, $name) {
            Some(f) => f,
            None => return Err(format!("pdfium.dll: не найдена функция {}", $name)),
        }
    };
}

fn get_proc<T>(lib: Handle, name: &str) -> Option<T> {
    let cname = CString::new(name).ok()?;
    let addr = unsafe { GetProcAddress(lib, cname.as_ptr()) };
    if addr.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&addr) })
}

fn get_opt<T>(lib: Handle, name: &str) -> Option<T> {
    get_proc(lib, name)
}

/// Ищет DLL рядом с exe, в libs/ и по PATH.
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
    let bare = to_wide(name);
    let h = unsafe { LoadLibraryW(bare.as_ptr()) };
    if !h.is_null() {
        return Some(name.to_string());
    }
    None
}

pub struct PdfiumDoc {
    doc: Mutex<Handle>,
    sizes: Vec<(f32, f32)>,
    api: &'static Api,
    _lib: Handle,
}

unsafe impl Send for PdfiumDoc {}
unsafe impl Sync for PdfiumDoc {}

impl PdfiumDoc {
    pub fn open(path: &str) -> Result<PdfiumDoc, String> {
        let dll = find_dll("pdfium.dll").ok_or_else(|| {
            "Не найден pdfium.dll. Положите его рядом с minireader.exe (или в папку libs/) — он нужен для чтения PDF.".to_string()
        })?;
        let lib = unsafe { LoadLibraryW(to_wide(&dll).as_ptr()) };
        if lib.is_null() {
            return Err("Не удалось загрузить pdfium.dll".into());
        }
        let init_library: unsafe extern "system" fn() = require!(lib, "FPDF_InitLibrary");
        let api = Box::leak(Box::new(Api {
            init_library,
            get_last_error: require!(lib, "FPDF_GetLastError"),
            load_document: require!(lib, "FPDF_LoadDocument"),
            close_document: require!(lib, "FPDF_CloseDocument"),
            get_page_count: require!(lib, "FPDF_GetPageCount"),
            load_page: require!(lib, "FPDF_LoadPage"),
            close_page: require!(lib, "FPDF_ClosePage"),
            get_page_width_f: require!(lib, "FPDF_GetPageWidthF"),
            get_page_height_f: require!(lib, "FPDF_GetPageHeightF"),
            bitmap_create_ex: require!(lib, "FPDFBitmap_CreateEx"),
            bitmap_fill_rect: require!(lib, "FPDFBitmap_FillRect"),
            render_page_bitmap: require!(lib, "FPDF_RenderPageBitmap"),
            bitmap_destroy: require!(lib, "FPDFBitmap_Destroy"),
            get_page_size_by_index: get_opt(lib, "FPDF_GetPageSizeByIndexF"),
            text_load_page: get_opt(lib, "FPDFText_LoadPage"),
            text_close_page: get_opt(lib, "FPDFText_ClosePage"),
            text_count_chars: get_opt(lib, "FPDFText_CountChars"),
            text_get_text: get_opt(lib, "FPDFText_GetText"),
            bm_get_first_child: get_opt(lib, "FPDFBookmark_GetFirstChild"),
            bm_get_next_sibling: get_opt(lib, "FPDFBookmark_GetNextSibling"),
            bm_get_title: get_opt(lib, "FPDFBookmark_GetTitle"),
            bm_get_dest: get_opt(lib, "FPDFBookmark_GetDest"),
            dest_get_page_index: get_opt(lib, "FPDFDest_GetDestPageIndex"),
        }));
        static INIT: OnceLock<()> = OnceLock::new();
        INIT.get_or_init(|| unsafe { (api.init_library)() });

        let cpath = CString::new(path).map_err(|_| "Некорректный путь к файлу".to_string())?;
        let doc = unsafe { (api.load_document)(cpath.as_ptr(), std::ptr::null()) };
        if doc.is_null() {
            let code = unsafe { (api.get_last_error)() };
            return Err(format!("Не удалось открыть PDF (код {}). Возможно, файл повреждён или защищён паролем.", code));
        }
        let n = unsafe { (api.get_page_count)(doc) }.max(0) as usize;
        // Размеры страниц: быстрый вызов без разбора содержимого страницы (иначе открытие
        // большого PDF «висит»). Если его нет — берём размер первой страницы для всех.
        let mut sizes = Vec::with_capacity(n);
        let mut default_size = (595.0f32, 842.0f32);
        if n > 0 {
            let first = unsafe { (api.load_page)(doc, 0) };
            if !first.is_null() {
                default_size = unsafe { ((api.get_page_width_f)(first), (api.get_page_height_f)(first)) };
                unsafe { (api.close_page)(first) };
            }
        }
        for i in 0..n {
            let mut sz = [0f32; 2];
            let ok = match api.get_page_size_by_index {
                Some(f) => (unsafe { f(doc, i as c_int, &mut sz) }) != 0,
                None => false,
            };
            if ok && sz[0] > 1.0 && sz[1] > 1.0 {
                sizes.push((sz[0], sz[1]));
            } else {
                sizes.push(default_size);
            }
        }
        Ok(PdfiumDoc { doc: Mutex::new(doc), sizes, api, _lib: lib })
    }

}

impl PageDocument for PdfiumDoc {
    fn page_count(&self) -> usize {
        self.sizes.len()
    }

    fn page_size(&self, page: usize) -> (f32, f32) {
        *self.sizes.get(page).unwrap_or(&(595.0, 842.0))
    }

    fn render_page_native(&self, page: usize, width_px: i32) -> Result<RenderedPage, String> {
        self.render_page_clip(page, width_px, 0, width_px)
    }

    /// Рисует страницу шириной `full_w`, но только столбцы `[x0, x0 + out_w)`: без лишней памяти и работы.
    fn render_page_clip(&self, page: usize, full_w: i32, x0: i32, out_w: i32) -> Result<RenderedPage, String> {
        let (pw, ph) = self.page_size(page);
        if pw <= 0.0 || ph <= 0.0 {
            return Err("Некорректные размеры страницы".into());
        }
        let full_w = full_w.max(16);
        let h = ((full_w as f32) * ph / pw).round().max(1.0) as i32;
        let x0 = x0.clamp(0, full_w - 1);
        let w = out_w.clamp(1, full_w - x0);
        let mut px = vec![0u8; (w as usize) * (h as usize) * 4];
        let doc = self.doc.lock().map_err(|_| "PDF занят".to_string())?;
        unsafe {
            let bmp = (self.api.bitmap_create_ex)(w, h, FPDF_BITMAP_BGRA, px.as_mut_ptr(), w * 4);
            if bmp.is_null() {
                return Err("Не удалось создать растровую страницу PDF".into());
            }
            (self.api.bitmap_fill_rect)(bmp, 0, 0, w, h, 0xFFFF_FFFFu32 as c_long);
            let page_h = (self.api.load_page)(*doc, page as c_int);
            if page_h.is_null() {
                (self.api.bitmap_destroy)(bmp);
                return Err(format!("Не удалось загрузить страницу {}", page + 1));
            }
            (self.api.render_page_bitmap)(bmp, page_h, -x0, 0, full_w, h, 0, FPDF_ANNOT);
            (self.api.close_page)(page_h);
            (self.api.bitmap_destroy)(bmp);
        }
        Ok(RenderedPage { w, h, px })
    }

    fn outline(&self) -> Vec<PageOutlineItem> {
        let (Some(bm_first), Some(bm_next), Some(bm_title), Some(bm_dest), Some(dest_idx)) = (
            self.api.bm_get_first_child,
            self.api.bm_get_next_sibling,
            self.api.bm_get_title,
            self.api.bm_get_dest,
            self.api.dest_get_page_index,
        ) else {
            return Vec::new();
        };
        let doc = self.doc.lock().ok();
        let Some(doc) = doc.as_deref() else { return Vec::new() };
        let mut out = Vec::new();
        walk_outline(self.api, *doc, bm_first, bm_next, bm_title, bm_dest, dest_idx, &mut out, 0);
        out
    }

    fn page_text(&self, page: usize) -> Option<String> {
        let (Some(tp_load), Some(tp_close), Some(count_chars), Some(get_text)) = (
            self.api.text_load_page,
            self.api.text_close_page,
            self.api.text_count_chars,
            self.api.text_get_text,
        ) else {
            return None;
        };
        let doc = self.doc.lock().ok()?;
        unsafe {
            // FPDFText_LoadPage принимает уже загруженную страницу (FPDF_PAGE), а не документ.
            let pg = (self.api.load_page)(*doc, page as c_int);
            if pg.is_null() {
                return None;
            }
            let tp = tp_load(pg);
            if tp.is_null() {
                (self.api.close_page)(pg);
                return None;
            }
            let n = count_chars(tp);
            let mut out = String::new();
            if n > 0 {
                // GetText требует буфер на n+1 символов UTF-16.
                let mut buf = vec![0u16; (n + 1) as usize];
                let got = get_text(tp, 0, n, buf.as_mut_ptr());
                if got > 0 {
                    buf.truncate(got as usize);
                    out = String::from_utf16_lossy(&buf);
                }
            }
            tp_close(tp);
            (self.api.close_page)(pg);
            (!out.trim().is_empty()).then_some(out)
        }
    }
}

fn walk_outline(
    api: &Api,
    doc: Handle,
    first: unsafe extern "system" fn(Handle, Handle) -> Handle,
    next: unsafe extern "system" fn(Handle, Handle) -> Handle,
    title: unsafe extern "system" fn(Handle, *mut u16, c_long) -> c_long,
    get_dest: unsafe extern "system" fn(Handle) -> Handle,
    dest_page: unsafe extern "system" fn(Handle, Handle) -> c_int,
    out: &mut Vec<PageOutlineItem>,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    let mut bm = unsafe { first(doc, std::ptr::null_mut()) };
    let mut guard = 0;
    while !bm.is_null() && guard < 4096 {
        guard += 1;
        let t = Self_::title_utf16(api, bm, title);
        let dest = unsafe { get_dest(bm) };
        let page = if dest.is_null() { -1 } else { unsafe { dest_page(doc, dest) } };
        if !t.is_empty() && page >= 0 {
            out.push(PageOutlineItem { title: t, page: page as usize });
        }
        // Дети закладки.
        let child = unsafe { first(doc, bm) };
        if !child.is_null() {
            walk_outline(api, doc, first, next, title, get_dest, dest_page, out, depth + 1);
        }
        bm = unsafe { next(doc, bm) };
    }
}

// Вспомогательный тип только для чтения заголовков без конфликта имён.
struct Self_;

impl Self_ {
    fn title_utf16(
        _api: &Api,
        bm: Handle,
        title: unsafe extern "system" fn(Handle, *mut u16, c_long) -> c_long,
    ) -> String {
        unsafe {
            let need = title(bm, std::ptr::null_mut(), 0);
            if need <= 1 {
                return String::new();
            }
            let mut buf = vec![0u16; need as usize];
            let got = title(bm, buf.as_mut_ptr(), need);
            if got <= 0 {
                return String::new();
            }
            buf.truncate(got as usize);
            String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string()
        }
    }
}

impl Drop for PdfiumDoc {
    fn drop(&mut self) {
        if let Ok(mut doc) = self.doc.lock() {
            if !doc.is_null() {
                unsafe { (self.api.close_document)(*doc) };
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
        if find_dll("pdfium.dll").is_none() {
            return; // Движок не установлен — тихо проходим.
        }
        assert!(PdfiumDoc::open("Z:/no/such/file.pdf").is_err());
    }
}
