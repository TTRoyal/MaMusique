import { test } from 'node:test';
import assert from 'node:assert/strict';
import { aurora, best, share, smooth, span, ticks } from '../public/js/aurora.js';

const total = Array.from({ length: 24 }, (_, h) => (h === 18 ? 1 : h >= 9 && h < 23 ? ((h * 7) % 10) / 10 + 0.1 : 0));
const layers = [{ color: '#4A8FE0', v: total, max: 3600 }, { color: '#8B6CF6', v: total.map((v) => v * 0.5), max: 3600 }, { color: '#1FAF8A', v: total.map((v) => v * 0.2), max: 3600 }];

test('la courbe passe par chaque heure et ne descend pas sous zéro', () => {
  const f = smooth(total);
  total.forEach((v, h) => assert.ok(Math.abs(f((h + 0.5) / 24) - v) < 1e-9));
  for (let i = 0; i < 480; i++) assert.ok(f(i / 480) >= 0 && f(i / 480) <= 1);
});

// Les mêmes points que server/src/aurora.rs, pc/src/aurora.rs et AuroraTest.kt.
const SAMPLES = [[4, 4], [74, 12], [74, 40], [74, 58], [74, 62], [40, 60]];
test('l’image : le fond en haut, la lumière sous la courbe', () => {
  const img = aurora(layers, 96, 64, 1, '#0A1330');
  const at = (x, y) => [...img.slice((y * 96 + x) * 4, (y * 96 + x) * 4 + 3)];
  assert.deepEqual(at(4, 4), [10, 19, 48]);
  assert.deepEqual(SAMPLES.map(([x, y]) => at(x, y)), [[10, 19, 48], [87, 140, 207], [202, 169, 255], [91, 255, 215], [41, 113, 103], [10, 20, 46]]);
  assert.equal(aurora([], 2, 2, 1, '#0A1330')[3], 255);
});

test('les durées, l’échelle et la part de chaque artiste', () => {
  assert.deepEqual([span(38 * 60), span(3600), span(84 * 60)], ['38\u00a0min', '1\u00a0h', '1\u00a0h\u00a024']);
  assert.deepEqual(ticks(84 * 60), [1800, 3600]);
  assert.deepEqual(ticks(20 * 60), [600, 1200]);
  assert.deepEqual(ticks(0), []);
  assert.equal(best(layers), 17);
  assert.equal(Math.round(share(layers, 0, 18)), 1800);
  assert.equal(Math.round(share(layers, 2, 18)), 720);
  assert.equal(Math.round(share(layers, 0, null) + share(layers, 1, null) + share(layers, 2, null)), Math.round(total.reduce((a, b) => a + b) * 3600));
});
