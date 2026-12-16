import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_OVERLAP, MAX_OVERLAP, computeStep, maxScroll, nextTarget, prevTarget,
  pageInfo, zoneAction, easeOutCubic,
} from '../src/core/paging.js';

test('one press moves 90% of the viewport and keeps 10% overlap', () => {
  assert.equal(DEFAULT_OVERLAP, 0.1);
  assert.equal(computeStep(1000, DEFAULT_OVERLAP), 900);
  assert.equal(computeStep(464, DEFAULT_OVERLAP), 417);

  for (const height of [300, 464, 600, 800, 1080]) {
    const step = computeStep(height, DEFAULT_OVERLAP);
    const visibleOverlap = height - step;
    assert.ok(step >= height * 0.895 && step <= height * 0.9, `step ${step} of ${height}`);
    assert.ok(visibleOverlap >= height * 0.095 && visibleOverlap <= height * 0.105, `overlap ${visibleOverlap} of ${height}`);
  }
});

test('overlap setting is clamped to a sane range', () => {
  assert.equal(computeStep(1000, 0), 1000);
  assert.equal(computeStep(1000, 0.25), 750);
  assert.equal(computeStep(1000, 0.9), computeStep(1000, MAX_OVERLAP));
  assert.equal(computeStep(1000, -1), 1000);
  assert.ok(computeStep(10, 0.1) >= 1);
});

test('page sequence from start to end with partial last step', () => {
  // viewport 500, content 2000, overlap 10%: step 450, max scroll 1500 → 5 pages.
  const geometry = { scrollHeight: 2000, viewportHeight: 500, overlap: 0.1 };
  const first = pageInfo({ ...geometry, scrollTop: 0 });
  assert.equal(first.step, 450);
  assert.equal(first.max, 1500);
  assert.equal(first.pages, 5);
  assert.equal(first.page, 1);
  assert.equal(first.percent, 0);
  assert.equal(first.atStart, true);
  assert.equal(first.atEnd, false);

  let top = 0;
  const seen = [pageInfo({ ...geometry, scrollTop: top }).page];
  for (let i = 0; i < 10; i++) {
    const info = pageInfo({ ...geometry, scrollTop: top });
    top = nextTarget(top, info.step, info.max);
    seen.push(pageInfo({ ...geometry, scrollTop: top }).page);
  }
  assert.deepEqual(seen.slice(0, 6), [1, 2, 3, 4, 5, 5]);
  assert.equal(top, 1500);
  const last = pageInfo({ ...geometry, scrollTop: top });
  assert.equal(last.page, 5);
  assert.equal(last.percent, 100);
  assert.equal(last.atEnd, true);

  // Going back lands on every page start again.
  top = 1500;
  const back = [];
  for (let i = 0; i < 6; i++) {
    back.push(pageInfo({ ...geometry, scrollTop: top }).page);
    top = prevTarget(top, 450);
  }
  assert.deepEqual(back, [5, 4, 3, 2, 1, 1]);
  assert.equal(top, 0);
});

test('without overlap pages advance by the full viewport', () => {
  const g = { scrollHeight: 2000, viewportHeight: 500, overlap: 0 };
  const info = pageInfo({ ...g, scrollTop: 0 });
  assert.equal(info.step, 500);
  assert.equal(info.pages, 4);
  assert.equal(pageInfo({ ...g, scrollTop: 500 }).page, 2);
  assert.equal(pageInfo({ ...g, scrollTop: 1000 }).page, 3);
  assert.equal(pageInfo({ ...g, scrollTop: 1500 }).page, 4);
});

test('text shorter than the viewport is a single finished page', () => {
  const info = pageInfo({ scrollTop: 0, scrollHeight: 300, viewportHeight: 500, overlap: 0.1 });
  assert.equal(info.max, 0);
  assert.equal(info.pages, 1);
  assert.equal(info.page, 1);
  assert.equal(info.percent, 100);
  assert.equal(info.atStart, true);
  assert.equal(info.atEnd, true);
});

test('page number follows manual scrolling', () => {
  const g = { scrollHeight: 2000, viewportHeight: 500, overlap: 0.1 };
  assert.equal(pageInfo({ ...g, scrollTop: 100 }).page, 1);
  assert.equal(pageInfo({ ...g, scrollTop: 460 }).page, 2);
  assert.equal(pageInfo({ ...g, scrollTop: 900 }).page, 3);
  assert.equal(pageInfo({ ...g, scrollTop: 2900 }).page, 5);
  assert.equal(pageInfo({ ...g, scrollTop: -50 }).page, 1);
  assert.equal(pageInfo({ ...g, scrollTop: 700 }).percent, 47);
  assert.equal(maxScroll(2000, 500), 1500);
  assert.equal(maxScroll(300, 500), 0);
});

test('touch zones: left is back, right is forward, middle toggles panels', () => {
  const width = 1000;
  assert.equal(zoneAction(0, width, 'wide'), 'prev');
  assert.equal(zoneAction(279, width, 'wide'), 'prev');
  assert.equal(zoneAction(280, width, 'wide'), 'toggle');
  assert.equal(zoneAction(500, width, 'wide'), 'toggle');
  assert.equal(zoneAction(599, width, 'wide'), 'toggle');
  assert.equal(zoneAction(600, width, 'wide'), 'next');
  assert.equal(zoneAction(999, width, 'wide'), 'next');
  assert.equal(zoneAction(500, width, 'buttons'), 'none');
  assert.equal(zoneAction(-40, width, 'wide'), 'prev');
  assert.equal(zoneAction(5000, width, 'wide'), 'next');
  assert.equal(zoneAction(500, 0, 'wide'), 'none');
});

test('easing is monotonic and bounded', () => {
  assert.equal(easeOutCubic(0), 0);
  assert.equal(easeOutCubic(1), 1);
  let prev = 0;
  for (let t = 0; t <= 1.0001; t += 0.05) {
    const v = easeOutCubic(t);
    assert.ok(v >= prev - 1e-12 && v <= 1 + 1e-12);
    prev = v;
  }
});
