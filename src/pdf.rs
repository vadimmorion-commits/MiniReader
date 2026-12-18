// PDF через динамически загружаемый pdfium.dll (без крейтов, только std).
// Реализует PageDocument из src/fixed.rs.

use crate::fixed::{PageDocument, PageOutlineItem, RenderedPage};
use std::ffi::{c_char, c_int, c_long, c_ulong, c_void, CString};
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
    bm_get_dest: Option<unsafe extern "system" fn(Handle, Handle) -> Handle>,
    dest_get_page_index: Option<unsafe extern "system" fn(Handle, Handle) -> c_int>,
    text_char_at: Option<unsafe extern "system" fn(Handle, f64, f64, f64, f64) -> c_int>,
    text_count_rects: Option<unsafe extern "system" fn(Handle, c_int, c_int) -> c_int>,
    text_get_rect: Option<unsafe extern "system" fn(Handle, c_int, *mut f64, *mut f64, *mut f64, *mut f64) -> c_int>,
    bm_get_action: Option<unsafe extern "system" fn(Handle) -> Handle>,
    action_get_type: Option<unsafe extern "system" fn(Handle) -> c_ulong>,
    action_get_dest: Option<unsafe extern "system" fn(Handle, Handle) -> Handle>,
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
    /// Загружает текстовую страницу, вызывает `f` и всё освобождает.
    fn with_text_page<R>(&self, page: usize, f: impl FnOnce(Handle) -> R) -> Option<R> {
        let (tp_load, tp_close) = (self.api.text_load_page?, self.api.text_close_page?);
        let doc = self.doc.lock().ok()?;
        unsafe {
            let pg = (self.api.load_page)(*doc, page as c_int);
            if pg.is_null() {
                return None;
            }
            let tp = tp_load(pg);
            if tp.is_null() {
                (self.api.close_page)(pg);
                return None;
            }
            let r = f(tp);
            tp_close(tp);
            (self.api.close_page)(pg);
            Some(r)
        }
    }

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
            text_char_at: get_opt(lib, "FPDFText_GetCharIndexAtPos"),
            text_count_rects: get_opt(lib, "FPDFText_CountRects"),
            text_get_rect: get_opt(lib, "FPDFText_GetRect"),
            bm_get_action: get_opt(lib, "FPDFBookmark_GetAction"),
            action_get_type: get_opt(lib, "FPDFAction_GetType"),
            action_get_dest: get_opt(lib, "FPDFAction_GetDest"),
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
        let fns = OutlineFns { first: bm_first, next: bm_next, title: bm_title, get_dest: bm_dest, dest_page: dest_idx };
        walk_outline(self.api, *doc, &fns, std::ptr::null_mut(), &mut out, 0);
        out
    }

    fn supports_selection(&self) -> bool {
        self.api.text_load_page.is_some() && self.api.text_char_at.is_some() && self.api.text_get_rect.is_some()
    }

    fn char_at(&self, page: usize, fx: f32, fy: f32) -> Option<usize> {
        let char_at = self.api.text_char_at?;
        let (pw, ph) = self.page_size(page);
        self.with_text_page(page, |tp| unsafe {
            // Страница в пунктах, начало координат — левый нижний угол.
            let (x, y) = (fx as f64 * pw as f64, (1.0 - fy as f64) * ph as f64);
            let mut i = char_at(tp, x, y, 6.0, 6.0);
            if i < 0 {
                i = char_at(tp, x, y, 30.0, 30.0);
            }
            (i >= 0).then_some(i as usize)
        })
        .flatten()
    }

    fn selection_rects(&self, page: usize, start: usize, end: usize) -> Vec<[f32; 4]> {
        let (Some(count_rects), Some(get_rect)) = (self.api.text_count_rects, self.api.text_get_rect) else {
            return Vec::new();
        };
        let (pw, ph) = self.page_size(page);
        if pw <= 0.0 || ph <= 0.0 || end < start {
            return Vec::new();
        }
        self.with_text_page(page, |tp| unsafe {
            // end == usize::MAX — до конца страницы (в PDFium count = -1).
            let count = if end == usize::MAX { -1 } else { (end - start + 1) as c_int };
            let n = count_rects(tp, start as c_int, count);
            let mut out = Vec::new();
            for i in 0..n.max(0) {
                let (mut l, mut t, mut r, mut b) = (0f64, 0f64, 0f64, 0f64);
                if get_rect(tp, i, &mut l, &mut t, &mut r, &mut b) != 0 {
                    out.push([
                        (l as f32 / pw).clamp(0.0, 1.0),
                        (1.0 - t as f32 / ph).clamp(0.0, 1.0),
                        (r as f32 / pw).clamp(0.0, 1.0),
                        (1.0 - b as f32 / ph).clamp(0.0, 1.0),
                    ]);
                }
            }
            out
        })
        .unwrap_or_default()
    }

    fn text_range(&self, page: usize, start: usize, end: Option<usize>) -> Option<String> {
        let (count_chars, get_text) = (self.api.text_count_chars?, self.api.text_get_text?);
        self.with_text_page(page, |tp| unsafe {
            let n = count_chars(tp).max(0) as usize;
            let e = end.unwrap_or(n).min(n);
            if start >= e {
                return String::new();
            }
            let mut buf = vec![0u16; e - start + 1];
            let got = get_text(tp, start as c_int, (e - start) as c_int, buf.as_mut_ptr());
            if got <= 0 {
                return String::new();
            }
            buf.truncate(got as usize);
            String::from_utf16_lossy(&buf).trim_end_matches('\0').replace("\r\n", "\n")
        })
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

struct OutlineFns {
    first: unsafe extern "system" fn(Handle, Handle) -> Handle,
    next: unsafe extern "system" fn(Handle, Handle) -> Handle,
    title: unsafe extern "system" fn(Handle, *mut u16, c_long) -> c_long,
    get_dest: unsafe extern "system" fn(Handle, Handle) -> Handle,
    dest_page: unsafe extern "system" fn(Handle, Handle) -> c_int,
}

/// Страница, на которую ведёт закладка: прямой /Dest или действие GoTo (/A).
fn bookmark_page(api: &Api, doc: Handle, f: &OutlineFns, bm: Handle) -> i32 {
    unsafe {
        let mut dest = (f.get_dest)(doc, bm);   // FPDFBookmark_GetDest(document, bookmark)
        if dest.is_null() {
            // Многие генераторы PDF пишут переход как /A << /S /GoTo /D ... >> без /Dest.
            if let (Some(get_action), Some(action_type), Some(action_dest)) =
                (api.bm_get_action, api.action_get_type, api.action_get_dest)
            {
                let act = get_action(bm);
                const PDFACTION_GOTO: c_ulong = 1;
                if !act.is_null() && action_type(act) == PDFACTION_GOTO {
                    dest = action_dest(doc, act);
                }
            }
        }
        if dest.is_null() {
            -1
        } else {
            (f.dest_page)(doc, dest)
        }
    }
}

/// Обходит детей закладки `parent` (NULL — корень дерева), затем рекурсивно — их детей.
fn walk_outline(api: &Api, doc: Handle, f: &OutlineFns, parent: Handle, out: &mut Vec<PageOutlineItem>, depth: usize) {
    if depth > 16 {
        return;
    }
    let mut bm = unsafe { (f.first)(doc, parent) };
    let mut guard = 0;
    while !bm.is_null() && guard < 4096 {
        guard += 1;
        let t = Self_::title_utf16(api, bm, f.title);
        let page = bookmark_page(api, doc, f, bm);
        if !t.is_empty() && page >= 0 {
            out.push(PageOutlineItem { title: t, page: page as usize, level: depth });
        }
        // Дети именно этой закладки.
        walk_outline(api, doc, f, bm, out, depth + 1);
        bm = unsafe { (f.next)(doc, bm) };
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
