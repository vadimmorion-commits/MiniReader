// Окно «О программе»: версия, история изменений и краткая инструкция.
// История берётся из CHANGELOG.md (он вшит в exe), поэтому описание всегда соответствует сборке.

pub const CHANGELOG: &str = include_str!("../CHANGELOG.md");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Заголовок раздела.
    Heading,
    /// Подзаголовок (версия и дата).
    Sub,
    Bullet,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
}

/// Записи истории: `(версия, дата, пункты)`, новые сверху.
/// Страница скачивания последней версии (для QR-кода и кнопки «Копировать ссылку»).
pub const SHARE_URL: &str = "https://github.com/vadimmorion-commits/MiniReader/releases/latest";

pub fn releases(src: &str) -> Vec<(String, String, Vec<String>)> {
    let mut out: Vec<(String, String, Vec<String>)> = Vec::new();
    for raw in src.lines() {
        let l = raw.trim();
        if let Some(h) = l.strip_prefix("## ") {
            let h = h.trim().trim_start_matches('[');
            let (ver, rest) = match h.split_once(|c: char| c == ']' || c.is_whitespace()) {
                Some((v, r)) => (v.trim(), r),
                None => (h, ""),
            };
            let date = rest.trim().trim_start_matches(['—', '-', ']', ' ']).trim().to_string();
            out.push((ver.to_string(), date, Vec::new()));
        } else if let Some(b) = l.strip_prefix("- ") {
            if let Some(last) = out.last_mut() {
                last.2.push(b.trim().to_string());
            }
        }
    }
    out
}

/// Что нового: последние `max` версий.
pub fn whats_new(max: usize) -> Vec<Line> {
    let mut v = Vec::new();
    for (ver, date, items) in releases(CHANGELOG).into_iter().take(max) {
        let title = if date.is_empty() { format!("Версия {ver}") } else { format!("Версия {ver} · {date}") };
        v.push(Line { kind: Kind::Sub, text: title });
        for it in items {
            v.push(Line { kind: Kind::Bullet, text: it });
        }
    }
    v
}

/// Краткая инструкция.
pub fn help() -> Vec<Line> {
    const ITEMS: &[&str] = &[
        "Добавить книгу: кнопка «+ Добавить» в библиотеке или перетащите файл в окно. Форматы: FB2, EPUB, TXT, PDF, DjVu.",
        "Листать: колесо мыши, ←/→, PageUp/PageDown, Пробел; Home/End — начало и конец. На сенсорном экране — касание левой или правой части, либо проведите пальцем.",
        "Касание центра экрана прячет и показывает панели. F11 — полный экран. Esc закрывает окна.",
        "Поиск по книге — Ctrl+F; закладка — кнопка с флажком; оглавление, закладки и настройки — кнопки на панели (клавиша S — настройки).",
        "Размер шрифта: клавиши + и −. Темы (8 штук × 4 оттенка), шрифты, поля и интервалы — в настройках.",
        "PDF и DjVu: масштаб в процентах (100% — по ширине экрана), «Целиком» — страница по высоте, «1 лист / 2 листа» — разворот. Всё это в настройках, в режиме двух панелей и мыши — ещё и кнопками внизу.",
        "Панели: в настройках «Компоновка панелей» — одна компактная панель с иконками (сверху или снизу экрана) или две.",
        "Копирование текста: включите в настройках «Выделение и копирование текста» (по умолчанию выключено, чтобы не мешать прокрутке). Затем выделите фрагмент мышью (протащить) или пальцем (долгое нажатие и вести) и нажмите «Копировать» или Ctrl+C. В DjVu выделение пока недоступно.",
        "Читалка сама открывает последнюю книгу на том месте, где вы остановились. Данные хранятся в папке %APPDATA%\\MiniReader.",
        "Обновления берутся из GitHub Releases: проверка при запуске и по кнопке ниже; установка и перезапуск — одним нажатием.",
    ];
    ITEMS.iter().map(|t| Line { kind: Kind::Bullet, text: (*t).to_string() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_changelog_entry_matches_cargo_version() {
        let r = releases(CHANGELOG);
        assert!(!r.is_empty(), "CHANGELOG.md пуст");
        assert_eq!(r[0].0, env!("CARGO_PKG_VERSION"), "поднимите версию в Cargo.toml или добавьте запись в CHANGELOG.md");
        assert!(!r[0].2.is_empty(), "у верхней версии нет пунктов");
    }

    #[test]
    fn parses_versions_dates_and_items() {
        let r = releases("# x\n\n## 2.0.1 — 2027-01-02\n- a\n- b\n## [1.0.0]\n- c\n");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], ("2.0.1".into(), "2027-01-02".into(), vec!["a".into(), "b".into()]));
        assert_eq!(r[1].0, "1.0.0");
        assert_eq!(r[1].2, vec!["c".to_string()]);
    }
}
