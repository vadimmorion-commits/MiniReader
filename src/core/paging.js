// Pure paging math. The reader below the fold only moves scrollTop, so the
// whole "one tap = 90% of the screen, 10% overlap" rule lives here and is tested.

export const DEFAULT_OVERLAP = 0.10;
export const MAX_OVERLAP = 0.4;
export const ZONE_PRESETS = {
  wide: { prev: 0.28, next: 0.6 },
  buttons: null,
};

export function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value));
}

// How far one "forward" press moves: viewport height minus the overlap strip
// that stays on screen, so the last read lines are still visible.
export function computeStep(viewportHeight, overlap = DEFAULT_OVERLAP) {
  const h = Math.max(0, Number(viewportHeight) || 0);
  const o = clamp(Number(overlap) || 0, 0, MAX_OVERLAP);
  return Math.max(1, Math.floor(h * (1 - o)));
}

export function maxScroll(scrollHeight, viewportHeight) {
  return Math.max(0, Math.round(scrollHeight) - Math.round(viewportHeight));
}

export function nextTarget(scrollTop, step, max) {
  return clamp(scrollTop + step, 0, max);
}

// Back always lands on the start of the previous page: stepping down by `step`
// from the clamped end would skip the last partial page (e.g. 1500 → 1050
// instead of 1350).
export function prevTarget(scrollTop, step) {
  if (step <= 0) return 0;
  const s = Math.max(0, scrollTop);
  return Math.max(0, Math.floor((s - 1) / step) * step);
}

export function pageInfo({ scrollTop, scrollHeight, viewportHeight, overlap = DEFAULT_OVERLAP }) {
  const step = computeStep(viewportHeight, overlap);
  const max = maxScroll(scrollHeight, viewportHeight);
  const st = clamp(scrollTop, 0, max);
  const pages = max <= 0 ? 1 : Math.ceil(max / step) + 1;
  const atEnd = max - st <= 0.5;
  const atStart = st <= 0.5;
  const page = max <= 0 ? 1 : atEnd ? pages : clamp(Math.floor(st / step) + 1, 1, pages);
  const percent = max <= 0 ? 100 : clamp(Math.round((st / max) * 100), 0, 100);
  return { step, max, page, pages, percent, atStart, atEnd };
}

// Touch zones across the reading area. Returns what a tap at x should do.
export function zoneAction(x, width, preset = 'wide') {
  const zones = ZONE_PRESETS[preset];
  if (!zones || width <= 0) return 'none';
  const ratio = clamp(x / width, 0, 1);
  if (ratio >= zones.next) return 'next';
  if (ratio < zones.prev) return 'prev';
  return 'toggle';
}

export function easeOutCubic(t) {
  const p = 1 - clamp(t, 0, 1);
  return 1 - p * p * p;
}

export function prefersReducedMotion() {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}

// Where to send the scroll position after the layout changed (rotation, zoom,
// font size) so the anchor line that was at the top stays at the top.
export function scrollForAnchor(anchorTop, anchorBlockTop, currentScrollTop) {
  const top = Number.isFinite(anchorTop) ? anchorTop : anchorBlockTop;
  if (!Number.isFinite(top)) return currentScrollTop;
  return Math.max(0, Math.round(currentScrollTop + top));
}
