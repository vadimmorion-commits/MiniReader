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

#[cfg(windows)]
fn powershell(script: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn powershell(_script: &str) -> bool {
    false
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
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let script = format!(
        "{} try {{ Invoke-WebRequest -UseBasicParsing -Uri {} -Headers @{{'User-Agent'='MiniReader'}} -TimeoutSec 20 -OutFile {} }} catch {{ exit 1 }}",
        PS_PRELUDE,
        ps_quote(&url),
        ps_quote(&out.to_string_lossy())
    );
    if !powershell(&script) {
        return None;
    }
    let text = std::fs::read_to_string(&out).ok()?;
    let json = Json::parse(&text)?;
    let tag = json.str_or("tag_name", "");
    if !is_newer(&tag, current_version()) {
        return None;
    }
    let assets = json.get("assets")?.as_arr()?;
    let mut url = None;
    for a in assets {
        let name = a.str_or("name", "");
        let lower = name.to_lowercase();
        if lower.starts_with("minireader") && lower.ends_with(".exe") {
            if let Some(u) = a.get("browser_download_url").and_then(|v| v.as_str()) {
                url = Some(u.to_string());
                break;
            }
        }
    }
    let notes = json
        .str_or("body", "")
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join(" · ");
    Some(UpdateInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        url: url?,
        notes,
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
    let len = std::fs::metadata(&out).ok()?.len();
    if len < 200 * 1024 {
        let _ = std::fs::remove_file(&out);
        return None;
    }
    Some(out)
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
}
