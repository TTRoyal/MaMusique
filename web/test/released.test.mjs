import test from 'node:test';
import assert from 'node:assert/strict';

globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.location ??= { origin: 'http://localhost' };
globalThis.document ??= { addEventListener() {} };
globalThis.addEventListener ??= () => {};
const { earliest, knownText, outText, releasedOn, versions, want } = await import('../public/js/released.js');

// Mêmes cas que pc/src/api/released.rs.
const song = (id, title, artist, album) => ({ id, title, artist: { name: artist }, album: { id: album } });
const list = [
  song(1, 'Été (Remix)', 'A', 1), song(2, 'Ete', 'Z', 2), song(3, 'Été (feat. B)', 'A', 3), song(4, 'Été', 'A', 3),
  song(5, 'ÉTÉ', 'A', 4), song(6, 'Été', 'A', 5), song(7, 'Été', 'B', 6), song(8, 'Été', 'A', 7),
];

test('même titre, même artiste, un seul par album', () => {
  assert.deepEqual(versions(list, { title: 'Ete', artist: 'A & B' }), [3, 5, 6, 7]);
  assert.deepEqual(versions(list, { title: 'Été (Remix)', artist: 'A' }), [1]);
  assert.deepEqual(versions(list, { title: 'Autre', artist: 'A' }), []);
});

test('la première sortie, sans les dates inconnues', () => {
  assert.equal(earliest(['2014-01-02', '0000-00-00', undefined, '2011-10-28']), '2011-10-28');
  assert.equal(earliest(['0000-00-00', '']), '');
});

test('une panne n’est pas retenue, une réponse l’est', async () => {
  const t = { id: 'x', title: 'Été', artist: 'A' };
  let asked = 0, down = true;
  globalThis.fetch = async (url) => {
    asked++;
    return Response.json(down ? { error: { code: 4 } } : url.startsWith('/song-search') ? { data: list } : { id: 1, release_date: '2011-10-28' });
  };
  await assert.rejects(releasedOn(t));
  down = false;
  assert.equal(await releasedOn(t), '2011-10-28');
  const before = asked;
  assert.equal(await releasedOn(t), '2011-10-28');
  assert.equal(asked, before);
});

test('l’année seule, ou la date exacte si c’est cette année', () => {
  assert.deepEqual(['2014-02-03', '2025-12-31', '2026-01-01', '2026-12-12', ''].map((d) => outText(d, 2026)),
    ['2014', '2025', '1 janv. 2026', '12 déc. 2026', '']);
});

test('liste : un titre à la fois, seulement ceux encore affichés, et la panne est réessayée', async () => {
  const rows = ['l1', 'l2', 'l3'].map((id) => ({ id, title: 'Été', artist: 'A' }));
  let down = true, searches = 0;
  globalThis.fetch = async (url) => {
    if (url.startsWith('/song-search')) searches++;
    return Response.json(down ? { error: { code: 4 } } : url.startsWith('/song-search') ? { data: list } : { id: 1, release_date: '2011-10-28' });
  };
  const wait = (ms) => new Promise((go) => setTimeout(go, ms));
  let shown = 0;
  const first = want(rows, () => shown++, 5, 40);
  await wait(15);
  assert.equal(searches, 1); // après une panne, longue pause avant le suivant
  down = false;
  want([rows[0], rows[2], { id: 'radio:1', title: 'FIP', artist: '' }], () => shown++);
  await first;
  assert.deepEqual([...rows.map(knownText), searches, shown], ['2011', '', '2011', 3, 2]);
});
