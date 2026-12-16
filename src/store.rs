// Хранилище библиотеки: книги и обложки сохраняются на диск, прогресс чтения
// (якорь + страница + активность), закладки и настройки — в library.json.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::formats::{base_name, parse_book};
use crate::json::{num, obj, s, Json};
use crate::layout::Anchor;
use crate::model::Book;
use crate::settings::Settings;

const SEED: [(&str, &[u8], &str, &str); 3] = [
    (
        "kapitanskaya-dochka.fb2",
        include_bytes!("../seed/books/kapitanskaya-dochka.fb2"),
        "Капитанская дочка",
        "Александр Сергеевич Пушкин",
    ),
    ("shinel.epub", include_bytes!("../seed/books/shinel.epub"), "Шинель", "Николай Васильевич Гоголь"),
    ("mumu.txt", include_bytes!("../seed/books/mumu.txt"), "Муму", "Иван Сергеевич Тургенев"),
];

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
    pub fn open(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(dir.join("books"));
        let _ = fs::create_dir_all(dir.join("covers"));
        let path = dir.join("library.json");
        let text = fs::read_to_string(&path).ok();
        let parsed = text.as_deref().and_then(Json::parse);

        let mut store = Store {
            dir: dir.clone(),
            settings: Settings::default(),
            books: Vec::new(),
            progress: Vec::new(),
            bookmarks: Vec::new(),
            last_book: None,
        };

        if let Some(root) = &parsed {
            store.settings = Settings::sanitize(root.get("settings"));
            store.last_book = root.get("lastBook").and_then(|v| v.as_str()).map(|x| x.to_string());
            if let Some(arr) = root.get("books").and_then(|v| v.as_arr()) {
                for b in arr {
                    let id = b.str_or("id", "");
                    if id.is_empty() {
                        continue;
                    }
                    store.books.push(BookRecord {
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
                    store.progress.push((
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
                    store.bookmarks.push((id.clone(), marks));
                }
            }
        }

        // Первый запуск: импортируем встроенные демо-книги.
        if parsed.is_none() && store.books.is_empty() {
            for (name, bytes, title, author) in SEED {
                let _ = store.import_bytes(name, bytes, Some(title), Some(author));
            }
            store.save();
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

    fn write_cover(&self, id: &str, cover: Option<&[u8]>) {
        if let Some(bytes) = cover {
            if !bytes.is_empty() {
                let _ = fs::create_dir_all(self.dir.join("covers"));
                let _ = fs::write(self.cover_path(id), bytes);
            }
        }
    }

    /// Для книг, добавленных до появления обложек (или без них), извлекает
    /// обложку из файла книги в covers/<id>.img.
    fn ensure_covers(&self) {
        for rec in &self.books {
            let path = self.cover_path(&rec.id);
            if path.exists() {
                continue;
            }
            let Ok(bytes) = self.read_book_bytes(rec) else { continue };
            if let Ok(book) = parse_book(&rec.source_name, &bytes, Some(&rec.title), Some(&rec.author)) {
                self.write_cover(&rec.id, book.cover.as_deref());
            }
        }
    }

    pub fn read_book_bytes(&self, rec: &BookRecord) -> Result<Vec<u8>, String> {
        fs::read(self.book_path(rec)).map_err(|e| format!("Не удалось открыть файл книги: {}", e))
    }

    pub fn book_record(&self, id: &str) -> Option<&BookRecord> {
        self.books.iter().find(|b| b.id == id)
    }

    pub fn import_path(&mut self, path: &str) -> Result<String, String> {
        let p = Path::new(path);
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
        let bytes = fs::read(p).map_err(|e| format!("Не удалось прочитать файл: {}", e))?;
        self.import_bytes(&name, &bytes, None, None)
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
        if fs::write(&tmp, root.to_string()).is_ok() {
            let _ = fs::rename(&tmp, &dst);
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
