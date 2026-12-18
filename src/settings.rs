// Настройки чтения. Санитизируются при каждой загрузке, чтобы старое или
// отредактированное значение не сломало вёрстку.
// Совместимо с library.json v2 (новые поля опциональны и имеют безопасные значения по умолчанию).

use crate::json::Json;

/// (id, отображаемое название, цвет превью-фона)
pub const THEMES: [(&str, &str, u32); 8] = [
    ("paper", "Бумага", 0xf3ede0),
    ("sepia", "Сепия", 0xead9b7),
    ("day", "День", 0xf8f8f6),
    ("sage", "Шалфей", 0xe4ece3),
    ("dusk", "Сумерки", 0x25272b),
    ("night", "Ночь", 0x171513),
    ("amber", "Янтарь", 0x18120c),
    ("oled", "OLED", 0x000000),
];

/// В каждой теме доступно 4 синхронных оттенка (фон + текст + поверхности + акцент).
pub const THEME_SHADE_COUNT: u8 = 4;

pub fn theme_shade_labels(theme: &str) -> [&'static str; 4] {
    match theme {
        "paper" => ["Классика", "Слоновая кость", "Льняная", "Контраст"],
        "sepia" => ["Пергамент", "Светлый чай", "Карамель", "Старая книга"],
        "day" => ["Чистый лист", "Матовый", "Прохладный", "Яркий контраст"],
        "sage" => ["Лист шалфея", "Мятный туман", "Мох и бумага", "Хвойный контраст"],
        "dusk" => ["Графит", "Тёплый сланец", "Дымка", "Антрацит"],
        "night" => ["Тёплая ночь", "Уголь", "Полночь", "Щадящий"],
        "amber" => ["Янтарь", "Мёд и какао", "Уголёк", "Золотой контраст"],
        "oled" => ["Тёплый белый", "Тихий серый", "Янтарный OLED", "Максимум"],
        _ => ["Классика", "Слоновая кость", "Льняная", "Контраст"],
    }
}

/// Встроенные и подобранные кириллические шрифты для чтения.
/// Пользовательские TTF/OTF из %APPDATA%\MiniReader\fonts\ имеют префикс "custom:".
pub const FONTS: [(&str, &str); 8] = [
    ("serif", "PT Serif"),
    ("literata", "Literata"),
    ("lora", "Lora"),
    ("merriweather", "Merriweather"),
    ("plex", "IBM Plex Serif"),
    ("georgia", "Georgia"),
    ("sans", "PT Sans"),
    ("segoe", "Segoe UI"),
];

pub const LIBRARY_VIEWS: [(&str, &str); 3] = [
    ("large", "Крупные"),
    ("medium", "Средние"),
    ("compact", "Мелкие"),
];

pub const LIBRARY_SORTS: [(&str, &str); 3] = [
    ("recent", "Недавние"),
    ("title", "Название"),
    ("author", "Автор"),
];

pub const RIGHT_ZONES: [f64; 3] = [0.40, 0.50, 0.60];

pub const INPUTS: [(&str, &str); 3] = [
    ("auto", "Авто"),
    ("touch", "Сенсор"),
    ("mouse", "Мышь и клавиатура"),
];

pub const OVERLAPS: [f64; 5] = [0.0, 0.05, 0.10, 0.15, 0.20];

pub const ZONES: [(&str, &str, &str); 2] = [
    ("wide", "Широкие зоны", "левая треть — назад, правая — вперёд, центр — панели"),
    ("buttons", "Только кнопки", "касания по тексту ничего не листают"),
];

pub const FONT_SIZE_RANGE: (f64, f64) = (16.0, 48.0);
pub const LINE_HEIGHT_RANGE: (f64, f64) = (1.25, 2.2);
pub const MEASURE_RANGE: (f64, f64) = (24.0, 120.0);
pub const MARGIN_X_RANGE: (f64, f64) = (0.0, 96.0);
pub const PAD_V_RANGE: (f64, f64) = (0.0, 64.0);
pub const LETTER_SPACING_RANGE: (f64, f64) = (-1.0, 3.0);

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub font_size: f64,
    pub line_height: f64,
    pub measure: f64,
    pub font: String,
    pub theme: String,
    /// Синхронный оттенок фона и текста внутри выбранной темы (0..=3).
    pub theme_shade: u8,
    pub justify: bool,
    pub hyphens: bool,
    pub overlap: f64,
    pub zones: String,
    pub panels: bool,
    pub hint_seen: bool,
    /// Минимальные боковые поля страницы (логические px).
    pub margin_x: f64,
    /// Отступ страницы сверху и снизу (логические px).
    pub pad_v: f64,
    /// Автоформатирование текста: склейка разорванных строк, типографика.
    pub autoformat: bool,
    /// Автопроверка обновлений на GitHub Releases.
    pub updates: bool,
    /// Версия, для которой уже показывали «Что нового».
    pub last_seen_version: String,
    /// Режим ввода: auto / touch / mouse.
    pub input: String,
    /// Межбуквенный интервал (логические px, -1..=3).
    pub letter_spacing: f64,
    /// Следовать тёмной теме Windows (если включено, в тёмной системе переключает на «Ночь»).
    pub auto_theme: bool,
    /// Вид обложек в библиотеке: large / medium / compact.
    pub library_view: String,
    /// Сортировка библиотеки: recent / title / author.
    pub library_sort: String,
    /// Показывать нижние кнопки «Назад / Вперёд» (если выключено — тонкая строка прогресса 26px).
    pub show_nav_buttons: bool,
    /// Объединить верхнюю и нижнюю панели в одну компактную панель только с иконками.
    pub single_bar: bool,
    /// Единая панель внизу экрана (singleBarPos = "bottom"), иначе вверху.
    pub single_bar_bottom: bool,
    /// Растянуть текст на всю полезную ширину окна (игнорировать ограничение measure).
    pub full_width: bool,
    /// Ширина правой зоны листания вперёд (0.40 / 0.50 / 0.60).
    pub right_zone_pct: f64,
    /// Плавная вертикальная прокрутка текста пальцем 1:1.
    pub touch_scroll: bool,
    /// Запрашивать подтверждение при нажатии на крестик закрытия окна (WM_CLOSE).
    pub confirm_exit: bool,
    /// Цветовой режим PDF/DjVu: 0 — оригинал, 1 — приглушённый (сепия), 2 — ночной (инверсия).
    pub pdf_color_mode: u8,
    /// Масштаб страниц PDF/DjVu (1.0 — по ширине окна).
    pub pdf_zoom: f64,
    /// Автообрезка белых полей страниц PDF/DjVu.
    pub pdf_auto_crop: bool,
    /// true — «Страница целиком» (pdfZoomMode = fit_page), false — «По ширине» (fit_width).
    pub pdf_fit_page: bool,
    /// true — «2 листа» (разворот), false — «1 лист».
    pub pdf_spread: bool,
    /// Выделение и копирование текста (по умолчанию выключено, чтобы не мешать прокрутке).
    pub select_text: bool,
    /// Листание страниц без анимации (текст не «плывёт» и не двоится на экране).
    pub instant_turn: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: 24.0,
            line_height: 1.6,
            measure: 52.0,
            font: "serif".into(),
            theme: "paper".into(),
            theme_shade: 0,
            justify: true,
            hyphens: true,
            overlap: 0.1,
            zones: "wide".into(),
            panels: true,
            hint_seen: false,
            margin_x: 16.0,
            pad_v: 12.0,
            autoformat: true,
            updates: true,
            last_seen_version: String::new(),
            input: "auto".into(),
            letter_spacing: 0.0,
            auto_theme: false,
            library_view: "medium".into(),
            library_sort: "recent".into(),
            show_nav_buttons: true,
            single_bar: false,
            single_bar_bottom: false,
            full_width: false,
            right_zone_pct: 0.50,
            touch_scroll: true,
            confirm_exit: true,
            pdf_color_mode: 0,
            pdf_zoom: 1.0,
            pdf_auto_crop: true,
            pdf_fit_page: false,
            pdf_spread: false,
            select_text: false,
            instant_turn: false,
        }
    }
}

fn clamp_num(v: Option<f64>, range: (f64, f64), fallback: f64) -> f64 {
    match v {
        Some(n) if n.is_finite() => n.min(range.1).max(range.0),
        _ => fallback,
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn is_valid_font(font: &str) -> bool {
    if FONTS.iter().any(|(id, _)| *id == font) {
        return true;
    }
    if let Some(name) = font.strip_prefix("custom:") {
        let trimmed = name.trim();
        return !trimmed.is_empty() && trimmed.len() <= 80 && !trimmed.contains('\0');
    }
    false
}

impl Settings {
    pub fn sanitize(raw: Option<&Json>) -> Settings {
        let d = Settings::default();
        let Some(raw) = raw else { return d };
        if !matches!(raw, Json::Obj(_)) {
            return d;
        }
        let font = raw.str_or("font", &d.font);
        let raw_theme = raw.str_or("theme", &d.theme);
        // Поддержка старого идентификатора "dark" → "oled" для обратной совместимости.
        let theme = if raw_theme == "dark" { "oled".to_string() } else { raw_theme };
        let theme_shade = clamp_num(
            raw.get("themeShade").and_then(|v| v.as_f64()),
            (0.0, (THEME_SHADE_COUNT - 1) as f64),
            d.theme_shade as f64,
        )
        .round() as u8;
        let zones = raw.str_or("zones", &d.zones);
        let overlap = raw.get("overlap").and_then(|v| v.as_f64()).unwrap_or(d.overlap);
        Settings {
            font_size: clamp_num(raw.get("fontSize").and_then(|v| v.as_f64()), FONT_SIZE_RANGE, d.font_size).round(),
            line_height: round2(clamp_num(raw.get("lineHeight").and_then(|v| v.as_f64()), LINE_HEIGHT_RANGE, d.line_height)),
            // Старое значение по умолчанию (38) давало слишком узкую колонку — поднимаем до 52.
            measure: {
                let m = clamp_num(raw.get("measure").and_then(|v| v.as_f64()), MEASURE_RANGE, d.measure).round();
                if m == 38.0 { 52.0 } else { m }
            },
            font: if is_valid_font(&font) { font } else { d.font },
            theme: if THEMES.iter().any(|(id, _, _)| *id == theme) { theme } else { d.theme },
            theme_shade,
            justify: raw.get("justify").and_then(|v| v.as_bool()).unwrap_or(d.justify),
            hyphens: raw.get("hyphens").and_then(|v| v.as_bool()).unwrap_or(d.hyphens),
            overlap: if OVERLAPS.iter().any(|o| (o - overlap).abs() < 1e-9) { overlap } else { d.overlap },
            zones: if ZONES.iter().any(|(id, _, _)| *id == zones) { zones } else { d.zones },
            panels: raw.get("panels").and_then(|v| v.as_bool()).unwrap_or(d.panels),
            hint_seen: raw.get("hintSeen").and_then(|v| v.as_bool()).unwrap_or(d.hint_seen),
            margin_x: clamp_num(raw.get("marginX").and_then(|v| v.as_f64()), MARGIN_X_RANGE, d.margin_x).round(),
            pad_v: clamp_num(raw.get("padV").and_then(|v| v.as_f64()), PAD_V_RANGE, d.pad_v).round(),
            autoformat: raw.get("autoformat").and_then(|v| v.as_bool()).unwrap_or(d.autoformat),
            updates: raw.get("updates").and_then(|v| v.as_bool()).unwrap_or(d.updates),
            last_seen_version: raw.get("lastSeenVersion").and_then(|v| v.as_str()).map(|x| x.to_string()).unwrap_or_default(),
            input: {
                let input = raw.str_or("input", &d.input);
                if INPUTS.iter().any(|(id, _)| *id == input) { input } else { d.input }
            },
            letter_spacing: round2(clamp_num(
                raw.get("letterSpacing").and_then(|v| v.as_f64()),
                LETTER_SPACING_RANGE,
                d.letter_spacing,
            )),
            auto_theme: raw.get("autoTheme").and_then(|v| v.as_bool()).unwrap_or(d.auto_theme),
            library_view: {
                let lv = raw.str_or("libraryView", &d.library_view);
                if LIBRARY_VIEWS.iter().any(|(id, _)| *id == lv) { lv } else { d.library_view }
            },
            library_sort: {
                let ls = raw.str_or("librarySort", &d.library_sort);
                if LIBRARY_SORTS.iter().any(|(id, _)| *id == ls) { ls } else { d.library_sort }
            },
            show_nav_buttons: raw.get("showNavButtons").and_then(|v| v.as_bool()).unwrap_or(d.show_nav_buttons),
            single_bar: raw.get("singleBar").and_then(|v| v.as_bool()).unwrap_or(d.single_bar),
            single_bar_bottom: raw.get("singleBarPos").and_then(|v| v.as_str()).map_or(d.single_bar_bottom, |m| m == "bottom"),
            full_width: raw.get("fullWidth").and_then(|v| v.as_bool()).unwrap_or(d.full_width),
            right_zone_pct: {
                let rz = raw.get("rightZonePct").and_then(|v| v.as_f64()).unwrap_or(d.right_zone_pct);
                if RIGHT_ZONES.iter().any(|z| (z - rz).abs() < 1e-6) { rz } else { d.right_zone_pct }
            },
            touch_scroll: raw.get("touchScroll").and_then(|v| v.as_bool()).unwrap_or(d.touch_scroll),
            confirm_exit: raw.get("confirmExit").and_then(|v| v.as_bool()).unwrap_or(d.confirm_exit),
            pdf_color_mode: clamp_num(raw.get("pdfColorMode").and_then(|v| v.as_f64()), (0.0, 2.0), d.pdf_color_mode as f64).round() as u8,
            pdf_zoom: round2(clamp_num(raw.get("pdfZoom").and_then(|v| v.as_f64()), (0.5, 4.0), d.pdf_zoom)),
            pdf_auto_crop: raw.get("pdfAutoCrop").and_then(|v| v.as_bool()).unwrap_or(d.pdf_auto_crop),
            instant_turn: raw.get("instantTurn").and_then(|v| v.as_bool()).unwrap_or(d.instant_turn),
            select_text: raw.get("selectText").and_then(|v| v.as_bool()).unwrap_or(d.select_text),
            pdf_spread: raw.get("pdfSpread").and_then(|v| v.as_bool()).unwrap_or(d.pdf_spread),
            pdf_fit_page: raw.get("pdfZoomMode").and_then(|v| v.as_str()).map_or(d.pdf_fit_page, |m| m == "fit_page"),
        }
    }

    pub fn to_json(&self) -> Json {
        use crate::json::{num, s, Json};
        Json::Obj(vec![
            ("fontSize".into(), num(self.font_size)),
            ("lineHeight".into(), num(self.line_height)),
            ("measure".into(), num(self.measure)),
            ("font".into(), s(&self.font)),
            ("theme".into(), s(&self.theme)),
            ("themeShade".into(), num(self.theme_shade as f64)),
            ("justify".into(), Json::Bool(self.justify)),
            ("hyphens".into(), Json::Bool(self.hyphens)),
            ("overlap".into(), num(self.overlap)),
            ("zones".into(), s(&self.zones)),
            ("panels".into(), Json::Bool(self.panels)),
            ("hintSeen".into(), Json::Bool(self.hint_seen)),
            ("marginX".into(), num(self.margin_x)),
            ("padV".into(), num(self.pad_v)),
            ("autoformat".into(), Json::Bool(self.autoformat)),
            ("updates".into(), Json::Bool(self.updates)),
            ("lastSeenVersion".into(), s(&self.last_seen_version)),
            ("input".into(), s(&self.input)),
            ("letterSpacing".into(), num(self.letter_spacing)),
            ("autoTheme".into(), Json::Bool(self.auto_theme)),
            ("libraryView".into(), s(&self.library_view)),
            ("librarySort".into(), s(&self.library_sort)),
            ("showNavButtons".into(), Json::Bool(self.show_nav_buttons)),
            ("singleBar".into(), Json::Bool(self.single_bar)),
            ("singleBarPos".into(), s(if self.single_bar_bottom { "bottom" } else { "top" })),
            ("fullWidth".into(), Json::Bool(self.full_width)),
            ("rightZonePct".into(), num(self.right_zone_pct)),
            ("touchScroll".into(), Json::Bool(self.touch_scroll)),
            ("confirmExit".into(), Json::Bool(self.confirm_exit)),
            ("pdfColorMode".into(), num(self.pdf_color_mode as f64)),
            ("pdfZoom".into(), num(self.pdf_zoom)),
            ("pdfAutoCrop".into(), Json::Bool(self.pdf_auto_crop)),
            ("pdfSpread".into(), Json::Bool(self.pdf_spread)),
            ("selectText".into(), Json::Bool(self.select_text)),
            ("instantTurn".into(), Json::Bool(self.instant_turn)),
            ("pdfZoomMode".into(), s(if self.pdf_fit_page { "fit_page" } else { "fit_width" })),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let s = Settings::default();
        assert_eq!(s.font_size, 24.0);
        assert_eq!(s.overlap, 0.1);
        assert_eq!(s.theme, "paper");
        assert_eq!(s.theme_shade, 0);
        assert_eq!(s.margin_x, 16.0);
        assert_eq!(s.pad_v, 12.0);
        assert!(s.autoformat);
        assert!(s.updates);
        assert_eq!(s.input, "auto");
        assert_eq!(s.letter_spacing, 0.0);
        assert!(!s.auto_theme);
    }

    #[test]
    fn out_of_range_values_are_fixed() {
        let raw = Json::parse(r#"{"fontSize":999,"lineHeight":0.1,"measure":-5,"font":"x","theme":"neon","themeShade":99,"overlap":0.33,"zones":"magic","justify":"yes","marginX":500,"padV":-10,"autoformat":"no","letterSpacing":99}"#);
        let s = Settings::sanitize(raw.as_ref());
        assert_eq!(s.font_size, 48.0);
        assert_eq!(s.line_height, 1.25);
        assert_eq!(s.measure, 24.0);
        assert_eq!(s.font, "serif");
        assert_eq!(s.theme, "paper");
        assert_eq!(s.theme_shade, 3);
        assert_eq!(s.overlap, 0.1);
        assert_eq!(s.zones, "wide");
        assert!(s.justify);
        assert_eq!(s.margin_x, 96.0);
        assert_eq!(s.pad_v, 0.0);
        assert!(s.autoformat);
        assert_eq!(s.letter_spacing, 3.0);
    }

    #[test]
    fn roundtrip_json() {
        let mut s = Settings::default();
        s.theme = "amber".into();
        s.theme_shade = 2;
        s.font = "lora".into();
        s.font_size = 30.0;
        s.overlap = 0.2;
        s.margin_x = 40.0;
        s.pad_v = 20.0;
        s.autoformat = false;
        s.updates = false;
        s.input = "mouse".into();
        s.letter_spacing = 0.5;
        s.auto_theme = true;
        let back = Settings::sanitize(Json::parse(&s.to_json().to_string()).as_ref());
        assert_eq!(s, back);
    }

    #[test]
    fn legacy_v2_json_remains_compatible() {
        let legacy = Json::parse(r#"{"fontSize":22,"theme":"dark","font":"serif"}"#);
        let s = Settings::sanitize(legacy.as_ref());
        assert_eq!(s.font_size, 22.0);
        assert_eq!(s.theme, "oled");
        assert_eq!(s.theme_shade, 0);
        assert_eq!(s.letter_spacing, 0.0);
        assert!(!s.auto_theme);
        assert_eq!(s.library_view, "medium");
        assert_eq!(s.library_sort, "recent");
        assert!(s.show_nav_buttons);
        assert!(!s.single_bar);
        assert!(!s.full_width);
        assert_eq!(s.right_zone_pct, 0.50);
        assert!(s.touch_scroll);
        assert!(s.confirm_exit);
    }
}
