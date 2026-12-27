// Mêmes cas que les tests de pc/src/reco/cuts.rs.
import assert from 'node:assert/strict';
import test from 'node:test';

const kept = new Map();
globalThis.localStorage = { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v), removeItem: (k) => kept.delete(k) };
globalThis.location ??= { origin: 'http://localhost' };
globalThis.document ??= { addEventListener() {} };
globalThis.addEventListener ??= () => {};
const cuts = await import('../public/js/cuts.js');
const { valid } = await import('../public/js/shared.js');
const { settings } = await import('../public/js/store.js');

const hard = { id: 'a' }, techno = { id: 'b' }, unknown = { id: 'c' };
cuts.remember({ a: ['Hard techno', 'Techno'], b: ['Techno'], c: [] });
const choose = (styles, until = Date.now() + 60_000) => { settings.set(cuts.STYLES, styles); settings.set(cuts.UNTIL, until); };

test('un titre d’un style coupé est sauté', () => {
  choose('Hard techno');
  assert.deepEqual([hard, techno, unknown, { id: 'd' }].map(cuts.why), ['Hard techno', null, null, null]);
  choose('Rap|Techno');
  assert.deepEqual([hard, techno].map(cuts.why), ['Techno', 'Techno']);
});

test('le lecteur montre le style le plus précis, rien s’il est inconnu', () => {
  assert.deepEqual([hard, techno, unknown, { id: 'd' }, { id: 'radio:a' }].map(cuts.styleOf), ['Hard techno', 'Techno', '', '', '']);
});

test('lancé exprès, il passe', () => {
  choose('Techno');
  assert.equal(cuts.why({ ...hard, chosen: true }), null);
});

test('tout revient à l’heure dite, les styles restent choisis', () => {
  choose('Techno', Date.now() - 1);
  assert.equal(cuts.why(techno), null);
  assert.deepEqual(cuts.chosen(), ['Techno']);
});

test('les plus écoutés sont proposés, et ceux déjà choisis', () => {
  const all = ['A', 'B', 'C', 'D'];
  assert.deepEqual(cuts.offer(all, false, ['D'], 2), ['A', 'B', 'D']);
  assert.deepEqual(cuts.offer(all, true, [], 2), all);
  assert.deepEqual(cuts.offer([], false, ['D'], 2), ['D']);
});

test('une valeur invalide est ignorée', () => {
  assert.equal(valid(cuts.STYLES, 'Hard techno|Techno'), 'Hard techno|Techno');
  assert.equal(valid(cuts.STYLES, 3), null);
  assert.equal(valid(cuts.UNTIL, 1_798_344_000_000), 1_798_344_000_000);
  assert.equal(valid(cuts.UNTIL, true), null);
});

test('réglage « Style des titres » coupé : plus rien n’est montré, la coupure des styles marche encore', () => {
  choose('Techno');
  settings.set(cuts.SHOW, false);
  assert.equal(cuts.styleOf(hard), '');
  assert.equal(cuts.why(hard), 'Techno');
  settings.set(cuts.SHOW, true);
  assert.equal(cuts.styleOf(hard), 'Hard techno');
});
