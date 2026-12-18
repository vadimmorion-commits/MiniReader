// Автообновление через GitHub Releases.
// Проверка и скачивание идут в фоне; сеть запрашивается у системного PowerShell,
// чтобы не тянуть TLS в бинарник. Протокол:
//   1. release.json — GET /repos/<REPO>/releases/latest
//   2. активный ассет с именем minireader*.exe → update/minireader.new
//   3. install(): текущий exe → minireader.old.exe, новый → на место, перезапуск.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

use crate::json::Json;
use crate::store::data_dir;

pub const REPO: &str = "vadimmorion-commits/MiniReader";

static FOUND: Mutex<Option<UpdateInfo>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    pub notes: String,
    /// Размер файла по данным релиза (0 — неизвестен).
    pub size: u64,
    /// SHA-256 (hex, нижний регистр) по данным релиза, если GitHub его сообщил.
    pub sha256: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn update_dir() -> PathBuf {
    data_dir().join("update")
}

fn parse_ver(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let s = s.split(['-', '+']).next().unwrap_or(s);
    let mut it = s.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    Some((a, b, c))
}

/// true, если версия `latest` новее `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_ver(latest), parse_ver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Windows PowerShell 5.1 по умолчанию может не включать TLS 1.2.
const PS_PRELUDE: &str = "$ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072;";

/// Код выхода PowerShell (-1 — запустить не удалось).
#[cfg(windows)]
fn powershell_code(script: &str) -> i32 {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.code().unwrap_or(-1))
        .unwrap_or(-1)
}

#[cfg(not(windows))]
fn powershell_code(_script: &str) -> i32 {
    -1
}

fn powershell(script: &str) -> bool {
    powershell_code(script) == 0
}

static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Причина неудачи последней проверки (None — проверка прошла, пусть и без новой версии).
pub fn take_error() -> Option<String> {
    LAST_ERROR.lock().ok().and_then(|mut g| g.take())
}

fn set_error(msg: Option<&str>) {
    if let Ok(mut g) = LAST_ERROR.lock() {
        *g = msg.map(|m| m.to_string());
    }
}

/// Адрес описания последнего релиза. `MR_UPDATE_API` — для проверки на своём сервере.
fn release_api_url() -> String {
    std::env::var("MR_UPDATE_API")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| format!("https://api.github.com/repos/{REPO}/releases/latest"))
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Скачивает release.json и возвращает описание обновления, если оно новее текущего.
pub fn check() -> Option<UpdateInfo> {
    let dir = update_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let out = dir.join("release.json");
    let _ = std::fs::remove_file(&out);
    let url = release_api_url();
    // Код 2 — «релизов ещё нет» (404): это не ошибка сети.
    let script = format!(
        "{} try {{ Invoke-WebRequest -UseBasicParsing -Uri {} -Headers @{{'User-Agent'='MiniReader'}} -TimeoutSec 20 -OutFile {} }} catch {{ if ($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 404) {{ exit 2 }}; exit 1 }}",
        PS_PRELUDE,
        ps_quote(&url),
        ps_quote(&out.to_string_lossy())
    );
    set_error(None);
    match powershell_code(&script) {
        0 => {}
        2 => return None,
        _ => {
            set_error(Some("нет связи с GitHub"));
            return None;
        }
    }
    let Some(text) = std::fs::read_to_string(&out).ok() else {
        set_error(Some("пустой ответ сервера"));
        return None;
    };
    let Some(json) = Json::parse(&text) else {
        set_error(Some("не удалось разобрать ответ сервера"));
        return None;
    };
    let tag = json.str_or("tag_name", "");
    if !is_newer(&tag, current_version()) {
        return None;
    }
    let assets = json.get("assets")?.as_arr()?;
    let mut url = None;
    let (mut size, mut sha256) = (0u64, String::new());
    for a in assets {
        let name = a.str_or("name", "");
        let lower = name.to_lowercase();
        if lower.starts_with("minireader") && lower.ends_with(".exe") && !lower.contains("setup") {
            if let Some(u) = a.get("browser_download_url").and_then(|v| v.as_str()) {
                url = Some(u.to_string());
                size = a.get("size").and_then(|v| v.as_f64()).map(|v| v as u64).unwrap_or(0);
                sha256 = a
                    .str_or("digest", "")
                    .strip_prefix("sha256:")
                    .map(|h| h.to_lowercase())
                    .unwrap_or_default();
                break;
            }
        }
    }
    let notes = json
        .str_or("body", "")
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', ' ']).trim())
        .filter(|l| !l.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join(" · ");
    Some(UpdateInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        url: url?,
        notes,
        size,
        sha256,
    })
}

/// Скачивает новый exe в update/minireader.new. Возвращает путь к файлу.
pub fn download(info: &UpdateInfo) -> Option<PathBuf> {
    let dir = update_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let out = dir.join("minireader.new");
    let _ = std::fs::remove_file(&out);
    let script = format!(
        "{} try {{ Invoke-WebRequest -UseBasicParsing -Uri {} -Headers @{{'User-Agent'='MiniReader'}} -TimeoutSec 120 -OutFile {} }} catch {{ exit 1 }}",
        PS_PRELUDE,
        ps_quote(&info.url),
        ps_quote(&out.to_string_lossy())
    );
    if !powershell(&script) {
        return None;
    }
    if verify_download(&out, info) {
        Some(out)
    } else {
        let _ = std::fs::remove_file(&out);
        None
    }
}

/// SHA-256 (FIPS 180-4), без внешних зависимостей.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// Проверка скачанного файла: размер, сигнатура PE и (если известен) SHA-256.
/// Оборванная загрузка не должна заменить рабочую программу.
fn verify_download(path: &std::path::Path, info: &UpdateInfo) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    if bytes.len() < 200 * 1024 || !bytes.starts_with(b"MZ") {
        return false;
    }
    if info.size != 0 && bytes.len() as u64 != info.size {
        return false;
    }
    if !info.sha256.is_empty() {
        return sha256_hex(&bytes) == info.sha256;
    }
    true
}

/// Заменяет текущий exe скачанным и запускает новую версию.
/// Вызывается из фонового потока, чтобы не блокировать окно.
/// Возвращает true, если можно завершать процесс.
pub fn install(info: &UpdateInfo) -> bool {
    let Some(new_exe) = download(info) else { return false };
    let Ok(cur) = std::env::current_exe() else { return false };
    let old = cur.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    if std::fs::rename(&cur, &old).is_err() {
        return false;
    }
    if std::fs::copy(&new_exe, &cur).is_err() {
        let _ = std::fs::rename(&old, &cur);
        return false;
    }
    let _ = std::fs::remove_file(&new_exe);
    let _ = Command::new(&cur).spawn();
    true
}

/// Удаляет старый exe, оставшийся после прошлого обновления.
pub fn cleanup_old() {
    if let Ok(cur) = std::env::current_exe() {
        let old = cur.with_extension("old.exe");
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}

pub fn set_found(info: Option<UpdateInfo>) {
    if let Ok(mut g) = FOUND.lock() {
        *g = info;
    }
}

pub fn take_found() -> Option<UpdateInfo> {
    FOUND.lock().ok().and_then(|mut g| g.take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("v1.2.0", "1.1.9"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(!is_newer("v1.0.0", "1.0.0"));
        assert!(!is_newer("v0.9.9", "1.0.0"));
        assert!(!is_newer("мусор", "1.0.0"));
        assert_eq!(parse_ver("v2.3.4-beta+abc"), Some((2, 3, 4)));
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = vec![b'a'; 1000];
        assert_eq!(sha256_hex(&long), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }
}
