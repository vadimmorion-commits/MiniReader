import test from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_SETTINGS, sanitizeSettings, OVERLAPS, LIMITS, THEMES, FONTS } from '../src/store/settings.js';

test('defaults match the requested reading mode: 10% overlap', () => {
  assert.equal(DEFAULT_SETTINGS.overlap, 0.1);
  assert.ok(OVERLAPS.includes(DEFAULT_SETTINGS.overlap));
  assert.equal(DEFAULT_SETTINGS.panels, true);
  assert.equal(DEFAULT_SETTINGS.zones, 'wide');
});

test('sanitize clamps numbers into limits', () => {
  const low = sanitizeSettings({ fontSize: 2, lineHeight: 0.5, measure: 5 });
  assert.equal(low.fontSize, LIMITS.fontSize[0]);
  assert.equal(low.lineHeight, LIMITS.lineHeight[0]);
  assert.equal(low.measure, LIMITS.measure[0]);

  const high = sanitizeSettings({ fontSize: 999, lineHeight: 9, measure: 300 });
  assert.equal(high.fontSize, LIMITS.fontSize[1]);
  assert.equal(high.lineHeight, LIMITS.lineHeight[1]);
  assert.equal(high.measure, LIMITS.measure[1]);

  assert.equal(sanitizeSettings({ fontSize: 'abc' }).fontSize, DEFAULT_SETTINGS.fontSize);
  assert.equal(sanitizeSettings({ fontSize: 23.6 }).fontSize, 24);
  assert.equal(sanitizeSettings({ lineHeight: 1.666 }).lineHeight, 1.67);
});

test('sanitize rejects unknown options and keeps valid ones', () => {
  const bad = sanitizeSettings({ theme: 'neon', font: 'comic', overlap: 0.33, zones: 'random', justify: 'yes', hintSeen: 1 });
  assert.equal(bad.theme, DEFAULT_SETTINGS.theme);
  assert.equal(bad.font, DEFAULT_SETTINGS.font);
  assert.equal(bad.overlap, DEFAULT_SETTINGS.overlap);
  assert.equal(bad.zones, DEFAULT_SETTINGS.zones);
  assert.equal(bad.justify, DEFAULT_SETTINGS.justify);
  assert.equal(bad.hintSeen, DEFAULT_SETTINGS.hintSeen);

  const good = sanitizeSettings({ theme: 'night', font: 'sans', overlap: 0.2, zones: 'buttons', justify: false, hyphens: false, panels: false, hintSeen: true, fontSize: 30 });
  assert.equal(good.theme, 'night');
  assert.equal(good.font, 'sans');
  assert.equal(good.overlap, 0.2);
  assert.equal(good.zones, 'buttons');
  assert.equal(good.justify, false);
  assert.equal(good.hyphens, false);
  assert.equal(good.panels, false);
  assert.equal(good.hintSeen, true);
  assert.equal(good.fontSize, 30);

  for (const t of THEMES) assert.equal(sanitizeSettings({ theme: t.id }).theme, t.id);
  for (const f of FONTS) assert.equal(sanitizeSettings({ font: f.id }).font, f.id);
  for (const o of OVERLAPS) assert.equal(sanitizeSettings({ overlap: o }).overlap, o);
  assert.deepEqual(sanitizeSettings(null), DEFAULT_SETTINGS);
  assert.deepEqual(sanitizeSettings('garbage'), DEFAULT_SETTINGS);
});
