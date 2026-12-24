import assert from 'node:assert/strict';
import test from 'node:test';
import { expect, pack, parse } from '../public/js/playback.js';
import { after, level, read, short, write } from '../public/js/sleep.js';

test('le son baisse sur les dernières secondes', () => {
  const s = after(15, 0);
  assert.equal(level(s, 5, 0), 1); // la fin du titre ne compte pas
  assert.equal(level(s, null, 870_000), 1);
  assert.equal(level(s, null, 885_000), 0.25);
  assert.equal(level(s, null, 990_000), 0);
  assert.deepEqual([60, 5, 0, null].map((rest) => level({ end: true }, rest)), [1, 0.25, 0, 1]);
  assert.equal(level(null, 1), 1);
});

test('le minuteur passe d’un appareil à l’autre malgré des horloges différentes', () => {
  const sent = write(after(30, 1000), 61_000);
  assert.deepEqual(sent, { left: 1740 });
  assert.deepEqual(read(sent, 5000, 9_000_000), { until: 9_000_000 + 1_735_000 });
  assert.equal(read({ left: 3 }, 5000), null); // déjà passé
  assert.deepEqual(read(write({ end: true })), { end: true });
  for (const v of [null, undefined, {}, { left: 'x' }]) assert.equal(read(v), null);
});

test('il fait partie du lecteur partagé', () => {
  const state = pack({ queue: [], index: 0, sleep: after(15) }, (t) => t);
  assert.ok(state.sleep.left > 899);
  assert.ok(parse(state).sleep.until > Date.now());
  assert.equal(parse({}).sleep, null);
  assert.deepEqual(expect(parse({}), { action: 'sleep', value: { end: true } }).sleep, { end: true });
  assert.equal(expect(parse(state), { action: 'sleep', value: null }).sleep, null);
});

test('étiquette', () => {
  assert.deepEqual([short(null), short({ end: true }), short(after(15, 0), 0), short(after(15, 0), 899_000)], ['', 'Fin', '15 min', '1 min']);
});
