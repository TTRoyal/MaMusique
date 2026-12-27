// Mêmes cas que les tests de pc/src/reco/pause.rs et pc/src/shared.rs.
import assert from 'node:assert/strict';
import test from 'node:test';

const kept = new Map();
globalThis.localStorage = { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v), removeItem: (k) => kept.delete(k) };
globalThis.location ??= { origin: 'http://localhost' };
globalThis.document ??= { addEventListener() {} };
globalThis.addEventListener ??= () => {};
const pause = await import('../public/js/pause.js');
const { valid } = await import('../public/js/shared.js');
const { settings } = await import('../public/js/store.js');

test('la pause finit au prochain 5 h du matin', () => {
  for (const [now, end] of [
    ['2026-12-27T01:28:00', '2026-12-27T05:00:00'],
    ['2026-12-27T05:00:00', '2026-12-28T05:00:00'],
    ['2026-12-31T21:00:00', '2027-01-01T05:00:00'],
  ]) assert.equal(pause.resumeAt(new Date(now)), new Date(end).getTime());
});

test('elle s’enlève seule', () => {
  assert.equal(pause.on(), false);
  settings.set(pause.KEY, Date.now() + 1000);
  assert.equal(pause.on(), true);
  settings.set(pause.KEY, Date.now() - 1);
  assert.equal(pause.on(), false);
});

test('une valeur invalide est ignorée', () => {
  assert.equal(valid(pause.KEY, 1_798_344_000_000), 1_798_344_000_000);
  assert.equal(valid(pause.KEY, 0), 0);
  assert.equal(valid(pause.KEY, true), null);
  assert.equal(valid(pause.KEY, -5), null);
});
