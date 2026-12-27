import { test } from 'node:test';
import assert from 'node:assert/strict';
import { aurora, best, share, span, told, veils } from '../public/js/aurora.js';

const total = Array.from({ length: 24 }, (_, h) => (h === 18 ? 1 : h >= 9 && h < 23 ? ((h * 7) % 10) / 10 + 0.1 : 0));
const layers = [{ name: 'Les autres', color: '#5F8FC4', v: total, max: 3600 }, { name: 'Tiësto', color: '#965AFF', v: total.map((v) => v * 0.5), max: 3600 }, { name: 'Onlynumbers', color: '#4696FF', v: total.map((v) => v * 0.2), max: 3600 }];

test('les voiles : la part de chaque artiste, adoucie, le plus écouté d’abord', () => {
  const v = veils(layers);
  assert.equal(v.length, 3);
  assert.ok(v.every((d) => d.length === 256 && d.every((x) => x >= 0 && x <= 0.5)));
  assert.ok(v[0][192] > 0.05 && v[0][192] < v[2][192]);
  assert.ok(v[2][40] < 1e-6);
});

// Les mêmes points que server/src/aurora.rs, pc/src/aurora.rs et le banc Android.
const SAMPLES = [[4, 4], [74, 12], [74, 40], [74, 46], [74, 58], [3, 46], [40, 30]];
const CALM = [[4, 7, 22], [15, 18, 41], [162, 173, 230], [165, 149, 219], [4, 7, 22], [19, 21, 49], [12, 14, 36]];
const LIT = [[4, 7, 22], [39, 42, 82], [201, 209, 247], [176, 200, 240], [4, 7, 22], [21, 25, 56], [7, 11, 28]];
test('l’image : la nuit en haut, la lumière au-dessus de l’horizon', () => {
  const at = (img, x, y) => [...img.slice((y * 96 + x) * 4, (y * 96 + x) * 4 + 3)];
  const calm = aurora(layers, 96, 64, 4, 0.5, 0, '#040716'), lit = aurora(layers, 96, 64, 9.5, 0.77, 1, '#040716');
  assert.deepEqual(SAMPLES.map(([x, y]) => at(calm, x, y)), CALM);
  assert.deepEqual(SAMPLES.map(([x, y]) => at(lit, x, y)), LIT);
  assert.equal(aurora([], 2, 2, 4, 0, 0, '#040716')[3], 255);
});

test('les durées, la part de chaque artiste et ce qu’on lit en grand', () => {
  assert.deepEqual([span(38 * 60), span(3600), span(84 * 60)], ['38\u00a0min', '1\u00a0h', '1\u00a0h\u00a024']);
  assert.equal(best(layers), 17);
  assert.equal(Math.round(share(layers, 0, 18)), 1800);
  assert.equal(Math.round(share(layers, 2, 18)), 720);
  assert.equal(Math.round(share(layers, 0, null) + share(layers, 1, null) + share(layers, 2, null)), Math.round(total.reduce((a, b) => a + b) * 3600));
  assert.deepEqual(told(layers, 18), ['1\u00a0h', 'de 18\u00a0h à 19\u00a0h, surtout Tiësto']);
  assert.deepEqual(told(layers, 3), ['Silence', 'de 3\u00a0h à 4\u00a0h']);
  // L'aurore d'une année : le nom de la tranche vient du serveur.
  const year = [{ ...layers[0], slots: Array.from({ length: 24 }, (_, i) => `tranche ${i}`) }, ...layers.slice(1)];
  assert.deepEqual([told(year, 18), told(year, 3)], [['1\u00a0h', 'tranche 18, surtout Tiësto'], ['Silence', 'tranche 3']]);
  assert.deepEqual(told(layers, null), ['7\u00a0h\u00a036', 'au total']);
  assert.deepEqual(told(layers.map(({ max, ...l }) => l), 18), ['', 'de 18\u00a0h à 19\u00a0h, surtout Tiësto']);
});
