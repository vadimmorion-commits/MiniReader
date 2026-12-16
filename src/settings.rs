// Настройки чтения. Санитизируются при каждой загрузке, чтобы старое или
// отредактированное значение не сломало вёрстку.

use crate::json::Json;

pub const THEMES: [(&str, &str, u32); 4] = [
    ("paper", "Бумага", 0xf4eee1),
    ("sepia", "Сепия", 0xefdfbe),
    ("day", "День", 0xfbfbf9),
    ("night", "Ночь", 0x15171b),
];

pub const FONTS: [(&str, &str); 2] = [("serif", "С засечками"), ("sans", "Без засечек")];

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
pub const MEASURE_RANGE: (f64, f64) = (24.0, 64.0);
pub const MARGIN_X_RANGE: (f64, f64) = (0.0, 96.0);
pub const PAD_V_RANGE: (f64, f64) = (0.0, 64.0);

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub font_size: f64,
    pub line_height: f64,
    pub measure: f64,
    pub font: String,
    pub theme: String,
    pub justify: bool,
    pub hyphens: bool,
    pub overlap: f64,
    pub zones: String,
    pub panels: bool,
    pub hint_seen: bool,
    /// Минимальные боковые поля страницы (логические px).
    pub margin_x: f64,
    /// Вертикальные отступы страницы сверху и снизу (логические px).
    pub pad_v: f64,
    /// Автоформатирование текста: склейка разорванных строк, типографика.
    pub autoformat: bool,
    /// Автопроверка обновлений на GitHub Releases.
    pub updates: bool,
    /// Режим ввода: auto / touch / mouse.
    pub input: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: 24.0,
            line_height: 1.6,
            measure: 38.0,
            font: "serif".into(),
            theme: "paper".into(),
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
            input: "auto".into(),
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

impl Settings {
    pub fn sanitize(raw: Option<&Json>) -> Settings {
        let d = Settings::default();
        let Some(raw) = raw else { return d };
        if !matches!(raw, Json::Obj(_)) {
            return d;
        }
        let font = raw.str_or("font", &d.font);
        let theme = raw.str_or("theme", &d.theme);
        let zones = raw.str_or("zones", &d.zones);
        let overlap = raw.get("overlap").and_then(|v| v.as_f64()).unwrap_or(d.overlap);
        Settings {
            font_size: clamp_num(raw.get("fontSize").and_then(|v| v.as_f64()), FONT_SIZE_RANGE, d.font_size).round(),
            line_height: round2(clamp_num(raw.get("lineHeight").and_then(|v| v.as_f64()), LINE_HEIGHT_RANGE, d.line_height)),
            measure: clamp_num(raw.get("measure").and_then(|v| v.as_f64()), MEASURE_RANGE, d.measure).round(),
            font: if FONTS.iter().any(|(id, _)| *id == font) { font } else { d.font },
            theme: if THEMES.iter().any(|(id, _, _)| *id == theme) { theme } else { d.theme },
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
            input: {
                let input = raw.str_or("input", &d.input);
                if INPUTS.iter().any(|(id, _)| *id == input) { input } else { d.input }
            },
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
            ("input".into(), s(&self.input)),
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
        assert_eq!(s.margin_x, 16.0);
        assert_eq!(s.pad_v, 12.0);
        assert!(s.autoformat);
        assert!(s.updates);
        assert_eq!(s.input, "auto");
    }

    #[test]
    fn out_of_range_values_are_fixed() {
        let raw = Json::parse(r#"{"fontSize":999,"lineHeight":0.1,"measure":-5,"font":"x","theme":"neon","overlap":0.33,"zones":"magic","justify":"yes","marginX":500,"padV":-10,"autoformat":"no"}"#);
        let s = Settings::sanitize(raw.as_ref());
        assert_eq!(s.font_size, 48.0);
        assert_eq!(s.line_height, 1.25);
        assert_eq!(s.measure, 24.0);
        assert_eq!(s.font, "serif");
        assert_eq!(s.theme, "paper");
        assert_eq!(s.overlap, 0.1);
        assert_eq!(s.zones, "wide");
        assert!(s.justify);
        assert_eq!(s.margin_x, 96.0);
        assert_eq!(s.pad_v, 0.0);
        assert!(s.autoformat);
    }

    #[test]
    fn roundtrip_json() {
        let mut s = Settings::default();
        s.theme = "night".into();
        s.font_size = 30.0;
        s.overlap = 0.2;
        s.margin_x = 40.0;
        s.pad_v = 20.0;
        s.autoformat = false;
        s.updates = false;
        s.input = "mouse".into();
        let back = Settings::sanitize(Json::parse(&s.to_json().to_string()).as_ref());
        assert_eq!(s, back);
    }
}
