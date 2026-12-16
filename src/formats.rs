// Определение формата книги и общий вход для парсеров.

use crate::epub::parse_epub;
use crate::fb2::parse_fb2;
use crate::model::Book;
use crate::txt::parse_txt;

pub const SUPPORTED_EXTENSIONS: [&str; 3] = ["fb2", "epub", "txt"];

pub fn base_name(name: &str) -> String {
    let normalized = name.replace('\\', "/");
    let file = normalized.rsplit('/').next().unwrap_or("");
    let stem = match file.rfind('.') {
        Some(idx) if idx + 1 < file.len() => &file[..idx],
        _ => file,
    };
    stem.trim().to_string()
}

fn extension(name: &str) -> String {
    let normalized = name.replace('\\', "/");
    let file = normalized.rsplit('/').next().unwrap_or("");
    match file.rfind('.') {
        Some(idx) if idx + 1 < file.len() => file[idx + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

pub fn detect_format(name: &str, bytes: &[u8]) -> String {
    let ext = extension(name);
    match ext.as_str() {
        "fb2" => return "fb2".to_string(),
        "epub" => return "epub".to_string(),
        "txt" | "text" => return "txt".to_string(),
        _ => {}
    }
    if bytes.len() >= 2 && bytes[0] == b'P' && bytes[1] == b'K' {
        return "epub".to_string();
    }
    let head_len = bytes.len().min(4096);
    let head: Vec<u8> = bytes[..head_len].iter().map(|b| b.to_ascii_lowercase()).collect();
    let needle = b"<fictionbook";
    if head.len() >= needle.len() {
        for i in 0..=head.len() - needle.len() {
            if &head[i..i + needle.len()] == needle {
                if let Some(&next) = head.get(i + needle.len()) {
                    if next == b'>' || next.is_ascii_whitespace() {
                        return "fb2".to_string();
                    }
                }
            }
        }
    }
    "txt".to_string()
}

pub fn parse_book(
    name: &str,
    bytes: &[u8],
    title: Option<&str>,
    author: Option<&str>,
) -> Result<Book, String> {
    let format = detect_format(name, bytes);
    let fallback = {
        let t = title.map(|s| s.trim()).filter(|s| !s.is_empty());
        match t {
            Some(s) => s.to_string(),
            None => {
                let base = base_name(name);
                if base.is_empty() {
                    "Без названия".to_string()
                } else {
                    base
                }
            }
        }
    };
    match format.as_str() {
        "fb2" => parse_fb2(bytes, Some(&fallback)),
        "epub" => parse_epub(bytes, Some(&fallback)),
        _ => parse_txt(bytes, Some(&fallback), author),
    }
}
