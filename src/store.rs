// Хранилище библиотеки: книги и обложки сохраняются на диск, прогресс чтения
// (якорь + страница + активность), закладки и настройки — в library.json (v2).
// Устойчивость к сбоям: резервная копия library.json.bak и восстановление книг
// из каталога books/ при повреждении library.json.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::formats::{base_name, parse_book};
use crate::json::{num, obj, s, Json};
use crate::layout::Anchor;
use crate::model::Book;
use crate::settings::Settings;

/// Максимальный размер файла книги (1 ГБ) и обложки (8 МБ) для защиты от OOM.
pub const MAX_BOOK_BYTES: u64 = 1024 * 1024 * 1024;
/// Лимит для постраничных форматов (PDF/DjVu), которые не читаются в память.
pub const MAX_PAGED_BYTES: u64 = 512 * 1024 * 1024;

/// Постраничный формат (движок pdfium/djvulibre).
pub fn is_paged_ext(ext: &str) -> bool {
    matches!(ext, "pdf" | "djvu" | "djv")
}
pub const MAX_COVER_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct BookRecord {
    pub id: String,
    pub title: String,
    pub author: String,
    pub format: String,
    pub source_name: String,
    pub size: u64,
    pub added_at: i64,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub anchor: Anchor,
    pub percent: i64,
    pub page: i64,
    pub pages: i64,
    pub active: bool,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
pub struct Bookmark {
    pub id: String,
    pub anchor: Anchor,
    pub percent: i64,
    pub quote: String,
    pub created_at: i64,
}

pub struct Store {
    pub dir: PathBuf,
    pub settings: Settings,
    pub books: Vec<BookRecord>,
    pub progress: Vec<(String, Progress)>,
    pub bookmarks: Vec<(String, Vec<Bookmark>)>,
    /// Книга, открытая последней (для автопродолжения при запуске).
    pub last_book: Option<String>,
    /// Сообщение о восстановлении, если library.json был повреждён.
    pub recovery_notice: Option<String>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn data_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("MiniReader");
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MiniReader-data")
}

pub fn user_fonts_dir() -> PathBuf {
    data_dir().join("fonts")
}

pub fn user_icons_dir() -> PathBuf {
    data_dir().join("icons")
}

fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn anchor_to_json(a: &Anchor) -> Json {
    obj(vec![("chapter", num(a.chapter as f64)), ("block", num(a.block as f64)), ("offset", num(a.offset as f64))])
}

fn anchor_from_json(v: Option<&Json>) -> Anchor {
    let get = |k: &str| v.and_then(|x| x.get(k)).and_then(|x| x.as_i64()).unwrap_or(0).max(0) as usize;
    Anchor { chapter: get("chapter"), block: get("block"), offset: get("offset") }
}

impl Store {
    fn populate_from_json(&mut self, root: &Json) {
        self.settings = Settings::sanitize(root.get("settings"));
        self.last_book = root.get("lastBook").and_then(|v| v.as_str()).map(|x| x.to_string());
        if let Some(arr) = root.get("books").and_then(|v| v.as_arr()) {
            for b in arr {
                let id = b.str_or("id", "");
                if id.is_empty() {
                    continue;
                }
                self.books.push(BookRecord {
                    id,
                    title: b.str_or("title", "Без названия"),
                    author: b.str_or("author", ""),
                    format: b.str_or("format", "txt"),
                    source_name: b.str_or("sourceName", ""),
                    size: b.get("size").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as u64,
                    added_at: b.get("addedAt").and_then(|v| v.as_i64()).unwrap_or(0),
                });
            }
        }
        if let Some(Json::Obj(items)) = root.get("progress") {
            for (id, p) in items {
                let percent = p.get("percent").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 100);
                let page = p.get("page").and_then(|v| v.as_i64()).unwrap_or(1).max(1);
                let pages = p.get("pages").and_then(|v| v.as_i64()).unwrap_or(1).max(1);
                let active = p.get("active").and_then(|v| v.as_bool()).unwrap_or(percent > 0 || page > 1);
                self.progress.push((
                    id.clone(),
                    Progress {
                        anchor: anchor_from_json(p.get("anchor")),
                        percent,
                        page,
                        pages,
                        active,
                        updated_at: p.get("updatedAt").and_then(|v| v.as_i64()).unwrap_or(0),
                    },
                ));
            }
        }
        if let Some(Json::Obj(items)) = root.get("bookmarks") {
            for (id, list) in items {
                let mut marks = Vec::new();
                if let Some(arr) = list.as_arr() {
                    for m in arr {
                        marks.push(Bookmark {
                            id: m.str_or("id", "m"),
                            anchor: anchor_from_json(m.get("anchor")),
                            percent: m.get("percent").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 100),
                            quote: m.str_or("quote", ""),
                            created_at: m.get("createdAt").and_then(|v| v.as_i64()).unwrap_or(0),
                        });
                    }
                }
                self.bookmarks.push((id.clone(), marks));
            }
        }
    }

    /// Восстанавливает записи о книгах из файлов в books/, если library.json был повреждён.
    fn recover_books_from_disk(&mut self) -> usize {
        let books_dir = self.dir.join("books");
        let Ok(entries) = fs::read_dir(&books_dir) else { return 0 };
        let mut recovered = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_else(|| "txt".into());
            if !matches!(ext.as_str(), "fb2" | "epub" | "txt" | "pdf" | "djvu" | "djv") {
                continue;
            }
            if self.books.iter().any(|b| b.id == stem) {
                continue;
            }
            let Ok(meta) = fs::metadata(&path) else { continue };
            let file_name = format!("{}.{}", stem, ext);
            if is_paged_ext(&ext) {
                // Постраничные форматы не читаем в память: только запись в библиотеку.
                self.books.push(BookRecord {
                    id: stem.to_string(),
                    title: stem.to_string(),
                    author: String::new(),
                    format: ext,
                    source_name: file_name,
                    size: meta.len(),
                    added_at: now_ms(),
                });
                recovered += 1;
                continue;
            }
            if meta.len() > MAX_BOOK_BYTES {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else { continue };
            let (title, author) = match parse_book(&file_name, &bytes, None, None) {
                Ok(parsed) => {
                    self.write_cover(stem, parsed.cover.as_deref());
                    let t = if parsed.title.trim().is_empty() { stem.to_string() } else { parsed.title };
                    (t, parsed.author.unwrap_or_default())
                }
                Err(_) => (stem.to_string(), String::new()),
            };
            self.books.push(BookRecord {
                id: stem.to_string(),
                title,
                author,
                format: ext,
                source_name: file_name,
                size: meta.len(),
                added_at: now_ms(),
            });
            recovered += 1;
        }
        recovered
    }

    pub fn open(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(dir.join("books"));
        let _ = fs::create_dir_all(dir.join("covers"));
        let _ = fs::create_dir_all(dir.join("fonts"));

        let path = dir.join("library.json");
        let bak_path = dir.join("library.json.bak");
        let file_existed = path.exists();
        let text = fs::read_to_string(&path).ok();
        let parsed = text.as_deref().and_then(Json::parse);

        let mut store = Store {
            dir: dir.clone(),
            settings: Settings::default(),
            books: Vec::new(),
            progress: Vec::new(),
            bookmarks: Vec::new(),
            last_book: None,
            recovery_notice: None,
        };

        if let Some(root) = &parsed {
            store.populate_from_json(root);
        } else if file_existed {
            // library.json существует, но повреждён: делаем резервную копию и восстанавливаемся.
            let corrupt_name = format!("library.json.corrupt.{}", now_ms());
            let _ = fs::copy(&path, dir.join(corrupt_name));
            let bak_parsed = fs::read_to_string(&bak_path).ok().as_deref().and_then(Json::parse);
            if let Some(bak_root) = bak_parsed {
                store.populate_from_json(&bak_root);
                store.recovery_notice = Some("Библиотека восстановлена из резервной копии".into());
                store.save();
            } else {
                let n = store.recover_books_from_disk();
                if n > 0 {
                    store.recovery_notice = Some(format!("Восстановлено книг из папки: {}", n));
                    store.save();
                }
            }
        }

        // Первый запуск: библиотека пустая (встроенных демо-книг нет), но книги, оставшиеся
        // на диске от прежней установки, подхватываются.
        if !file_existed && parsed.is_none() && store.books.is_empty() {
            store.recover_books_from_disk();
            store.save();
        }
        // Недокопированные временные файлы прерванного импорта (выдернутая флешка, закрытие окна).
        if let Ok(rd) = fs::read_dir(store.dir.join("books")) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(".import-") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        // Догружаем обложки для книг, у которых их ещё нет на диске.
        store.ensure_covers();
        store
    }

    pub fn book_path(&self, rec: &BookRecord) -> PathBuf {
        self.dir.join("books").join(format!("{}.{}", rec.id, rec.format))
    }

    pub fn cover_path(&self, id: &str) -> PathBuf {
        self.dir.join("covers").join(format!("{}.img", id))
    }

    /// Обложка PDF/DjVu — отрисованная первая страница (BMP ~360 px). `Err` — движок
    /// (pdfium/djvulibre) недоступен, попытку стоит повторить позже; `Ok(None)` — рендер не удался.
    fn render_paged_cover(&self, rec_path: &Path, fmt: &str) -> Result<Option<Vec<u8>>, ()> {
        use crate::fixed::PageDocument;
        let path = rec_path.to_string_lossy().into_owned();
        let doc: Box<dyn PageDocument> = if fmt == "pdf" {
            Box::new(crate::pdf::PdfiumDoc::open(&path).map_err(|_| ())?)
        } else {
            Box::new(crate::djvu::DjVuDoc::open(&path).map_err(|_| ())?)
        };
        if doc.page_count() == 0 {
            return Ok(None);
        }
        Ok(doc.render_page_native(0, 360).ok().map(|p| crate::fixed::encode_bmp24(&p)))
    }

    /// Создаёт обложку постраничной книги. Маркер «нет обложки» (.pnone) ставится только если
    /// движок работает, но первая страница не отрисовалась.
    fn ensure_paged_cover(&self, rec: &BookRecord) {
        if self.cover_path(&rec.id).exists() || self.cover_path_none(&rec.id).exists() {
            return;
        }
        match self.render_paged_cover(&self.book_path(rec), &rec.format) {
            Ok(Some(bytes)) => {
                let _ = fs::create_dir_all(self.dir.join("covers"));
                let _ = fs::write(self.cover_path(&rec.id), bytes);
                let _ = fs::remove_file(self.no_cover_marker(&rec.id));
            }
            Ok(None) => {
                let _ = fs::write(self.cover_path_none(&rec.id), b"");
            }
            Err(()) => {}
        }
    }

    fn cover_path_none(&self, id: &str) -> PathBuf {
        self.dir.join("covers").join(format!("{}.pnone", id))
    }

    fn no_cover_marker(&self, id: &str) -> PathBuf {
        self.dir.join("covers").join(format!("{}.none", id))
    }

    fn write_cover(&self, id: &str, cover: Option<&[u8]>) {
        let _ = fs::create_dir_all(self.dir.join("covers"));
        if let Some(bytes) = cover {
            if !bytes.is_empty() && bytes.len() <= MAX_COVER_BYTES {
                let _ = fs::write(self.cover_path(id), bytes);
                let _ = fs::remove_file(self.no_cover_marker(id));
                return;
            }
        }
        // Помечаем, что у книги нет обложки, чтобы не перепарсивать большой файл при каждом старте.
        let _ = fs::write(self.no_cover_marker(id), b"");
    }

    /// Для книг, добавленных до появления обложек (или без них), извлекает
    /// обложку из файла книги в covers/<id>.img один раз.
    fn ensure_covers(&self) {
        for rec in &self.books {
            if is_paged_ext(&rec.format) {
                self.ensure_paged_cover(rec);
                continue;
            }
            if self.cover_path(&rec.id).exists() || self.no_cover_marker(&rec.id).exists() {
                continue;
            }
            if rec.format == "txt" {
                let _ = fs::write(self.no_cover_marker(&rec.id), b"");
                continue;
            }
            let Ok(bytes) = self.read_book_bytes(rec) else { continue };
            if let Ok(book) = parse_book(&rec.source_name, &bytes, Some(&rec.title), Some(&rec.author)) {
                self.write_cover(&rec.id, book.cover.as_deref());
            } else {
                let _ = fs::write(self.no_cover_marker(&rec.id), b"");
            }
        }
    }

    pub fn read_book_bytes(&self, rec: &BookRecord) -> Result<Vec<u8>, String> {
        let path = self.book_path(rec);
        let meta = fs::metadata(&path).map_err(|e| format!("Не удалось открыть файл книги: {}", e))?;
        if meta.len() > MAX_BOOK_BYTES {
            return Err("Файл книги слишком большой (более 80 МБ)".into());
        }
        fs::read(&path).map_err(|e| format!("Не удалось открыть файл книги: {}", e))
    }

    pub fn book_record(&self, id: &str) -> Option<&BookRecord> {
        self.books.iter().find(|b| b.id == id)
    }

    pub fn has_duplicate(&self, name: &str, size: u64) -> bool {
        let lower = name.to_lowercase();
        self.books.iter().any(|b| {
            let same_name = b.source_name.to_lowercase() == lower;
            same_name && (size == 0 || b.size == size)
        })
    }

    /// Синхронный импорт (тесты и вспомогательные вызовы); приложение использует `stage_import` в фоне.
    pub fn import_path(&mut self, path: &str) -> Result<String, String> {
        let staged = stage_import(&self.dir, path, 0);
        self.finish_import(staged)
    }

    /// Завершает импорт, подготовленный `stage_import` (быстрая часть: разбор, запись в библиотеку).
    pub fn finish_import(&mut self, staged: Staged) -> Result<String, String> {
        match staged {
            Staged::Err(e) => Err(e),
            Staged::Bytes { name, bytes } => {
                if self.has_duplicate(&name, bytes.len() as u64) {
                    return Err(format!("«{}» уже есть в библиотеке", name));
                }
                self.import_bytes(&name, &bytes, None, None)
            }
            Staged::Paged { name, fmt, size, tmp } => {
                if self.has_duplicate(&name, size) {
                    let _ = fs::remove_file(&tmp);
                    return Err(format!("«{}» уже есть в библиотеке", name));
                }
                let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.clone());
                let mut id = format!("b{:x}{:x}", now_ms(), hash_str(&name) & 0xfffff);
                while self.books.iter().any(|b| b.id == id) {
                    id.push('x');
                }
                let rec = BookRecord {
                    id: id.clone(),
                    title: stem,
                    author: String::new(),
                    format: fmt,
                    source_name: name,
                    size,
                    added_at: now_ms(),
                };
                if let Err(e) = fs::rename(&tmp, self.book_path(&rec)) {
                    let _ = fs::remove_file(&tmp);
                    return Err(format!("Не удалось сохранить книгу: {}", e));
                }
                self.ensure_paged_cover(&rec);
                self.books.push(rec);
                self.save();
                Ok(id)
            }
        }
    }

    pub fn import_bytes(&mut self, name: &str, bytes: &[u8], fallback_title: Option<&str>, author: Option<&str>) -> Result<String, String> {
        let fmt = crate::formats::detect_format(name, bytes);
        let parsed: Book = parse_book(name, bytes, fallback_title, author)?;
        let mut id = format!("b{:x}{:x}", now_ms(), hash_str(name) & 0xfffff);
        while self.books.iter().any(|b| b.id == id) {
            id.push('x');
        }
        let rec = BookRecord {
            id: id.clone(),
            title: if parsed.title.trim().is_empty() { fallback_title.unwrap_or("Без названия").to_string() } else { parsed.title.clone() },
            author: parsed.author.clone().unwrap_or_else(|| author.unwrap_or("").to_string()),
            format: fmt,
            source_name: name.to_string(),
            size: bytes.len() as u64,
            added_at: now_ms(),
        };
        fs::create_dir_all(self.dir.join("books")).map_err(|e| e.to_string())?;
        fs::write(self.book_path(&rec), bytes).map_err(|e| format!("Не удалось сохранить книгу: {}", e))?;
        self.write_cover(&id, parsed.cover.as_deref());
        self.books.push(rec);
        self.save();
        Ok(id)
    }

    pub fn remove_book(&mut self, id: &str) {
        if let Some(pos) = self.books.iter().position(|b| b.id == id) {
            let rec = self.books.remove(pos);
            let _ = fs::remove_file(self.book_path(&rec));
        }
        let _ = fs::remove_file(self.cover_path(id));
        let _ = fs::remove_file(self.no_cover_marker(id));
        let _ = fs::remove_file(self.cover_path_none(id));
        self.progress.retain(|(bid, _)| bid != id);
        self.bookmarks.retain(|(bid, _)| bid != id);
        if self.last_book.as_deref() == Some(id) {
            self.last_book = None;
        }
        self.save();
    }

    pub fn progress_of(&self, id: &str) -> Option<&Progress> {
        self.progress.iter().find(|(bid, _)| bid == id).map(|(_, p)| p)
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.progress_of(id).map(|p| p.active).unwrap_or(false)
    }

    pub fn set_progress(&mut self, id: &str, anchor: Anchor, percent: i64, page: i64, pages: i64) {
        let now = now_ms();
        if let Some((_, p)) = self.progress.iter_mut().find(|(bid, _)| bid == id) {
            p.anchor = anchor;
            p.percent = percent;
            p.page = page;
            p.pages = pages;
            p.active = true;
            p.updated_at = now;
        } else {
            self.progress.push((id.to_string(), Progress { anchor, percent, page, pages, active: true, updated_at: now }));
        }
    }

    /// Закрывает книгу: сбрасывает прогресс, страницу и активность.
    pub fn close_book(&mut self, id: &str) {
        self.progress.retain(|(bid, _)| bid != id);
        if self.last_book.as_deref() == Some(id) {
            self.last_book = None;
        }
        self.save();
    }

    pub fn set_last_book(&mut self, id: Option<&str>) {
        self.last_book = id.map(|x| x.to_string());
    }

    pub fn bookmarks_of(&self, id: &str) -> &[Bookmark] {
        self.bookmarks.iter().find(|(bid, _)| bid == id).map(|(_, m)| m.as_slice()).unwrap_or(&[])
    }

    pub fn add_bookmark(&mut self, id: &str, anchor: Anchor, percent: i64, quote: String) -> Bookmark {
        let now = now_ms();
        let mark = Bookmark { id: format!("m{:x}", now), anchor, percent, quote, created_at: now };
        match self.bookmarks.iter_mut().find(|(bid, _)| bid == id) {
            Some((_, list)) => list.push(mark.clone()),
            None => self.bookmarks.push((id.to_string(), vec![mark.clone()])),
        }
        self.save();
        mark
    }

    pub fn remove_bookmark(&mut self, id: &str, mark_id: &str) {
        if let Some((_, list)) = self.bookmarks.iter_mut().find(|(bid, _)| bid == id) {
            list.retain(|m| m.id != mark_id);
        }
        self.save();
    }

    pub fn save(&self) {
        let mut books = Vec::new();
        for b in &self.books {
            books.push(obj(vec![
                ("id", s(&b.id)),
                ("title", s(&b.title)),
                ("author", s(&b.author)),
                ("format", s(&b.format)),
                ("sourceName", s(&b.source_name)),
                ("size", num(b.size as f64)),
                ("addedAt", num(b.added_at as f64)),
            ]));
        }
        let progress = Json::Obj(
            self.progress
                .iter()
                .map(|(id, p)| {
                    (
                        id.clone(),
                        obj(vec![
                            ("anchor", anchor_to_json(&p.anchor)),
                            ("percent", num(p.percent as f64)),
                            ("page", num(p.page as f64)),
                            ("pages", num(p.pages as f64)),
                            ("active", Json::Bool(p.active)),
                            ("updatedAt", num(p.updated_at as f64)),
                        ]),
                    )
                })
                .collect(),
        );
        let bookmarks = Json::Obj(
            self.bookmarks
                .iter()
                .map(|(id, list)| {
                    let arr = list
                        .iter()
                        .map(|m| {
                            obj(vec![
                                ("id", s(&m.id)),
                                ("anchor", anchor_to_json(&m.anchor)),
                                ("percent", num(m.percent as f64)),
                                ("quote", s(&m.quote)),
                                ("createdAt", num(m.created_at as f64)),
                            ])
                        })
                        .collect();
                    (id.clone(), Json::Arr(arr))
                })
                .collect(),
        );
        let root = obj(vec![
            ("version", num(2.0)),
            ("settings", self.settings.to_json()),
            ("lastBook", self.last_book.as_deref().map(s).unwrap_or(Json::Null)),
            ("books", Json::Arr(books)),
            ("progress", progress),
            ("bookmarks", bookmarks),
        ]);
        let _ = fs::create_dir_all(&self.dir);
        let tmp = self.dir.join("library.json.tmp");
        let dst = self.dir.join("library.json");
        let bak = self.dir.join("library.json.bak");
        let serialized = root.to_string();
        if fs::write(&tmp, &serialized).is_ok() {
            if dst.exists() {
                let _ = fs::copy(&dst, &bak);
            }
            if fs::rename(&tmp, &dst).is_err() {
                // Фолбэк для Windows, если антивирус/индексатор держит дескриптор.
                let _ = fs::write(&dst, &serialized);
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

pub fn display_title(rec: &BookRecord) -> String {
    if !rec.title.trim().is_empty() {
        rec.title.clone()
    } else {
        base_name(&rec.source_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("minireader-test-{}-{}", tag, now_ms()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn corrupt_library_json_recovers_from_backup() {
        let dir = temp_store_dir("bak");
        {
            let mut st = Store::open(dir.clone());
            st.import_bytes("test.txt", "Привет, книга!".as_bytes(), Some("Тест"), Some("Автор"))
                .unwrap();
            st.save();
            // Второе сохранение гарантирует наличие .bak
            st.save();
        }
        fs::write(dir.join("library.json"), "{broken json!!!").unwrap();
        let recovered = Store::open(dir.clone());
        assert!(recovered.books.iter().any(|b| b.title == "Тест"));
        assert!(recovered.recovery_notice.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_library_without_bak_recovers_disk_books() {
        let dir = temp_store_dir("disk");
        fs::create_dir_all(dir.join("books")).unwrap();
        fs::write(dir.join("books").join("mybook.txt"), "Глава 1\nСодержимое книги.".as_bytes()).unwrap();
        fs::write(dir.join("library.json"), "not-json").unwrap();
        let recovered = Store::open(dir.clone());
        assert_eq!(recovered.books.len(), 1);
        assert_eq!(recovered.books[0].id, "mybook");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Подготовленный к добавлению файл: тяжёлое чтение/копирование уже сделано (в фоновом потоке).
pub enum Staged {
    Bytes { name: String, bytes: Vec<u8> },
    Paged { name: String, fmt: String, size: u64, tmp: PathBuf },
    Err(String),
}

/// Читает (или копирует во временный файл) книгу с внешнего носителя. Не трогает библиотеку,
/// поэтому безопасно вызывается из фонового потока; сбой носителя даёт `Staged::Err`.
pub fn stage_import(dir: &Path, path: &str, seq: u64) -> Staged {
    let p = Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
    let meta = match fs::metadata(p) {
        Ok(m) => m,
        Err(e) => return Staged::Err(format!("Не удалось прочитать файл «{}»: {}", name, e)),
    };
    if meta.len() == 0 {
        return Staged::Err(format!("«{}» — пустой файл", name));
    }
    let fmt = p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if is_paged_ext(&fmt) {
        if meta.len() > MAX_PAGED_BYTES {
            return Staged::Err(format!("«{}» превышает лимит 512 МБ", name));
        }
        let books = dir.join("books");
        if let Err(e) = fs::create_dir_all(&books) {
            return Staged::Err(e.to_string());
        }
        let tmp = books.join(format!(".import-{}-{}.tmp", now_ms(), seq));
        return match fs::copy(p, &tmp) {
            Ok(_) => Staged::Paged { name, fmt, size: meta.len(), tmp },
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Staged::Err(format!("Не удалось скопировать «{}»: {}", name, e))
            }
        };
    }
    if meta.len() > MAX_BOOK_BYTES {
        return Staged::Err(format!("«{}» превышает лимит 80 МБ", name));
    }
    match fs::read(p) {
        Ok(bytes) => Staged::Bytes { name, bytes },
        Err(e) => Staged::Err(format!("Не удалось прочитать файл «{}»: {}", name, e)),
    }
}
