import test from 'node:test';
import assert from 'node:assert/strict';
import { insertGuest, playOver, resumeAfterCurrent, shift } from '../public/js/party-queue.js';
import { qr } from '../public/js/qr.js';

// Mêmes cas que pc/src/player/party_queue.rs.
const t = (id, x = {}) => ({ id, key: id, ...x });
const file = (...ids) => ({ queue: ids.map((i) => (typeof i === 'string' ? t(i) : i)), pos: 0 });
const auto = (id) => t(id, { auto: true });
const next = (s) => s.queue.slice(s.pos + 1).map((x) => x.id).join(' ');

test('les invités passent chacun leur tour, avant le reste', () => {
  const s = file('a', 'b', 'c'), guests = new Set();
  for (const [id, place] of [['x', 1], ['c', 2], ['y', 3]]) { assert.equal(insertGuest(s, t(id), guests), place); guests.add(id); }
  assert.equal(next(s), 'x c y b');
});

test('l’ordre choisi par l’hôte est gardé', () => {
  const s = file('a', auto('s1'), auto('s2'), auto('s3')), guests = new Set();
  assert.equal(insertGuest(s, t('g1'), guests), 1);
  guests.add('g1');
  assert.ok(shift(s, 's2', 1));
  assert.equal(insertGuest(s, t('g2'), guests), 3);
  assert.equal(next(s), 's2 g1 g2 s1 s3');
  assert.ok(!shift(s, 'a', 2));
});

test('une suggestion déplacée parmi les autres le reste', () => {
  const s = file('a', 'g1', auto('s1'), auto('s2'), auto('s3'));
  assert.ok(shift(s, 's1', 3));
  assert.equal(insertGuest(s, t('g2'), new Set(['g1'])), 2);
  assert.equal(next(s), 'g1 g2 s2 s1 s3');
  shift(s, 's3', 2);
  assert.ok(!s.queue[2].auto && s.queue[5].auto);
});

test('un titre lancé garde ceux des invités', () => {
  const s = file('a', 'g1', 'g2', auto('s1'));
  playOver(s, [t('p1'), t('p2'), t('g2'), t('p3')], 1);
  assert.equal(`${s.queue[s.pos].id} | ${next(s)}`, 'p2 | g1 g2 p3');
  playOver(s, [t('g2')], 0);
  assert.equal(`${s.queue[s.pos].id} | ${next(s)}`, 'g2 | g1');
  const empty = { queue: [], pos: -1 };
  playOver(empty, [t('a'), t('b')], 0);
  assert.equal(`${empty.queue[empty.pos].id} | ${next(empty)}`, 'a | b');
});

test('la file d’avant revient après le titre en cours', () => {
  const old = { queue: ['a', 'b', 'c'].map((i) => t(i)), pos: 1 };
  const s = file('g1', 'g2');
  resumeAfterCurrent(s, old);
  assert.equal(`${s.queue[s.pos].id} | ${next(s)}`, 'g1 | b c');
  const same = file('b', 'g2');
  resumeAfterCurrent(same, old);
  assert.equal(`${same.queue[same.pos].id} | ${next(same)} | ${same.queue.length}`, 'b | c | 3');
});

test('QR code', () => {
  const m = qr('https://mamusique.dev.tweastly.com/p/abcdefghijkl');
  assert.equal(m.length, 33); // version 4
  assert.ok(m.every((row) => row.length === 33 && row.every((x) => typeof x === 'boolean')));
  assert.throws(() => qr('x'.repeat(214)));
});
