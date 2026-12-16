// Reading preferences live in localStorage and are sanitized on every load,
// so an old or hand-edited value can never break the layout.

const KEY = 'minireader.settings.v1';

export const THEMES = [
  { id: 'paper', label: 'Бумага', swatch: '#f4eee1' },
  { id: 'sepia', label: 'Сепия', swatch: '#efdfbe' },
  { id: 'day', label: 'День', swatch: '#fbfbf9' },
  { id: 'night', label: 'Ночь', swatch: '#15171b' },
];

export const FONTS = [
  { id: 'serif', label: 'С засечками' },
  { id: 'sans', label: 'Без засечек' },
];

export const OVERLAPS = [0, 0.05, 0.1, 0.15, 0.2];
export const ZONE_PRESETS = [
  { id: 'wide', label: 'Широкие зоны', hint: 'левая треть — назад, правая — вперёд, центр — панели' },
  { id: 'buttons', label: 'Только кнопки', hint: 'касания по тексту ничего не листают' },
];

export const LIMITS = {
  fontSize: [16, 48],
  lineHeight: [1.25, 2.2],
  measure: [24, 64],
};

export const DEFAULT_SETTINGS = {
  fontSize: 24,
  lineHeight: 1.6,
  measure: 38,
  font: 'serif',
  theme: 'paper',
  justify: true,
  hyphens: true,
  overlap: 0.1,
  zones: 'wide',
  panels: true,
  hintSeen: false,
};

const clampNum = (v, [min, max], fallback) => {
  const n = Number(v);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, n));
};

export function sanitizeSettings(raw) {
  const s = raw && typeof raw === 'object' ? raw : {};
  const d = DEFAULT_SETTINGS;
  return {
    fontSize: Math.round(clampNum(s.fontSize, LIMITS.fontSize, d.fontSize)),
    lineHeight: Math.round(clampNum(s.lineHeight, LIMITS.lineHeight, d.lineHeight) * 100) / 100,
    measure: Math.round(clampNum(s.measure, LIMITS.measure, d.measure)),
    font: FONTS.some((f) => f.id === s.font) ? s.font : d.font,
    theme: THEMES.some((t) => t.id === s.theme) ? s.theme : d.theme,
    justify: typeof s.justify === 'boolean' ? s.justify : d.justify,
    hyphens: typeof s.hyphens === 'boolean' ? s.hyphens : d.hyphens,
    overlap: OVERLAPS.includes(s.overlap) ? s.overlap : d.overlap,
    zones: ZONE_PRESETS.some((z) => z.id === s.zones) ? s.zones : d.zones,
    panels: typeof s.panels === 'boolean' ? s.panels : d.panels,
    hintSeen: typeof s.hintSeen === 'boolean' ? s.hintSeen : d.hintSeen,
  };
}

export function loadSettings() {
  try {
    const raw = localStorage.getItem(KEY);
    return sanitizeSettings(raw ? JSON.parse(raw) : null);
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

export function saveSettings(settings) {
  const clean = sanitizeSettings(settings);
  try { localStorage.setItem(KEY, JSON.stringify(clean)); } catch { /* storage may be full or blocked */ }
  return clean;
}
