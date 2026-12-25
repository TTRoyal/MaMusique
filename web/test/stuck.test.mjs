import assert from 'node:assert/strict';
import { test } from 'node:test';
import { watcher } from '../public/js/stuck.js';

const run = (w, secs, at) => {
  const seen = [];
  for (let s = 1; s <= secs; s++) { const r = w(at(s)); if (r) seen.push([s, r]); }
  return seen;
};
const playing = (heard, extra = {}) => ({ playing: true, loading: false, radio: false, heard, sign: `${heard}`, ...extra });

test('une lecture normale ou en pause est laissée tranquille', () => {
  assert.deepEqual(run(watcher(), 300, (s) => playing(s)), []);
  assert.deepEqual(run(watcher(), 300, () => playing(0, { playing: false })), []);
});

test('un son figé est relancé, puis on arrête si rien n’y fait', () => {
  const seen = run(watcher(), 41, () => playing(12));
  assert.deepEqual(seen, [[9, 'again'], [17, 'again'], [25, 'again'], [33, 'again'], [41, 'stop']]);
});

test('un chargement lent mais qui avance n’est pas relancé', () => {
  assert.deepEqual(run(watcher(), 120, (s) => playing(0, { loading: true, sign: `tampon ${Math.floor(s / 10)}` })), []);
  assert.deepEqual(run(watcher(), 30, () => playing(0, { loading: true })), [[26, 'again']]);
  assert.deepEqual(run(watcher(), 44, () => playing(0, { loading: true, radio: true })), []);
});

test('une relance qui marche remet les essais à zéro', () => {
  const w = watcher();
  run(w, 33, () => playing(12));
  run(w, 5, (s) => playing(12 + s));
  assert.deepEqual(run(w, 9, () => playing(17)).map((x) => x[1]), ['again']);
});
