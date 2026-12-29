import assert from 'node:assert/strict';
import test from 'node:test';

globalThis.location ??= { origin: 'http://localhost' };
globalThis.localStorage ??= { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.document ??= { addEventListener() {} };
globalThis.addEventListener ??= () => {};
const { DRAWINGS } = await import('../public/js/playlists.js');
const { GROUPS, featured, ordered, readyList } = await import('../public/js/ready.js');

// Mêmes cas que pc/src/ready.rs.
test('l’accueil mélange les familles', () => {
  assert.deepEqual(featured().slice(0, 7).map((r) => r.id), ['top-france', 'nouveautes', 'relax', 'sport', 'annees-80', 'top-monde', 'nouveautes-rap']);
  assert.equal(featured().length, 15);
});

test('le même ordre sur toutes les apps', () => {
  const songs = (n) => Array.from({ length: n }, (_, i) => ({ title: `T${i}`, artist: 'É' }));
  const names = (id, n) => ordered(readyList(id), songs(n), 20_000).map((s) => s.title);
  assert.deepEqual(names('top-france', 4), ['T0', 'T1', 'T2', 'T3']);
  assert.deepEqual(names('relax', 6), ['T3', 'T1', 'T5', 'T4', 'T2', 'T0']);
  assert.equal(names('relax', 100).length, 50);
});

test('chaque playlist a son identifiant, sa source et son dessin', () => {
  const all = GROUPS.flatMap((g) => g.lists);
  for (const key of ['id', 'name', 'deezer']) assert.equal(new Set(all.map((r) => r[key])).size, all.length);
  for (const r of all) assert.ok(DRAWINGS[r.icon] && /^#[0-9A-F]{6}$/.test(r.color), r.id);
});
