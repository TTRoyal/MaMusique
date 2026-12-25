import assert from 'node:assert/strict';
import test from 'node:test';
import { quota } from '../public/js/quota.js';

test('les pages laissent de la place à la musique', () => {
  let t = 0;
  const q = quota(() => t);
  for (let i = 0; i < 32; i++) { t = i * 100; assert.equal(q.take(false), 0); }
  t = 10_000;
  assert.equal(q.take(false), 20_000);
  assert.equal(q.take(true), 0);
  t = 30_000;
  assert.equal(q.take(false), 100); // la musique a pris une place
  t = 34_000;
  assert.equal(q.take(false), 0);
});

test('tout attend quand SB’Music le demande', () => {
  let t = 0;
  const q = quota(() => t);
  q.refused('12');
  q.refused(null); // plus court : ne raccourcit pas la pause
  t = 2000;
  assert.equal(q.free(), 0);
  assert.equal(q.take(true), 10_000);
  t = 12_000;
  assert.equal(q.free(), 32);
  assert.equal(q.take(true), 0);
  assert.equal(q.free(), 31);
});

test('le compteur affiche les 30 dernières secondes et la pause', () => {
  let t = 0;
  const q = quota(() => t);
  q.take(false);
  t = 10_000; q.take(true);
  assert.deepEqual(q.used(), { count: 2, pause: 0 });
  t = 30_000;
  assert.deepEqual(q.used(), { count: 1, pause: 0 });
  q.refused('8');
  t = 32_000;
  assert.deepEqual(q.used(), { count: 1, pause: 6_000 });
});
