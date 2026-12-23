import test from 'node:test';
import assert from 'node:assert/strict';
import { cleanTitle, fetchLyrics, lineAt, parseLrc, pick } from '../public/js/lyrics.js';

// Mêmes cas que pc/src/api/lyrics.rs.
test('titres nettoyés', () => {
  for (const [from, to] of [
    ['Get Lucky (feat. Pharrell Williams)', 'Get Lucky'],
    ['Song [Official Video]', 'Song'],
    ['Heroes - 2017 Remaster', 'Heroes'],
    ['Titre ft. Untel', 'Titre'],
    ['Titre (Remix)', 'Titre (Remix)'],
    ["(I Can't Get No) Satisfaction", "(I Can't Get No) Satisfaction"],
    ['Été (feat. Zoé', 'Été (feat. Zoé'],
  ]) assert.equal(cleanTitle(from), to);
});

test('paroles datées', () => {
  const l = parseLrc('[ar:Untel]\n[00:10.50] Un\r\n[00:20.00][01:00.00]Refrain\n[00:15.00]\n');
  assert.deepEqual(l.map((x) => [x.at, x.text]), [[10.5, 'Un'], [15, ''], [20, 'Refrain'], [60, 'Refrain']]);
  assert.equal(lineAt(l, 3), -1);
  assert.equal(lineAt(l, 10.5), 0);
  assert.equal(lineAt(l, 999), 3);
});

const r = (artistName, duration, syncedLyrics, plainLyrics) => ({ trackName: 'Été', artistName, duration, instrumental: false, syncedLyrics, plainLyrics });
const t = { title: 'Ete (feat. B)', artist: 'A & B', duration: 200 };
const list = [r('A', 240, '[00:01.00]long', 'long'), r('A feat. B', 201, '[00:01.00]bon', 'bon')];

test('choix de la réponse', () => {
  assert.equal(pick([r('Z', 200, '[00:01.00]x', null)], t).kind, 'none');
  assert.deepEqual(pick(list, t), { kind: 'synced', lines: [{ at: 1, text: 'bon' }] });
  assert.deepEqual(pick(list.slice(0, 1), t), { kind: 'plain', lines: ['long'] });
  assert.equal(pick([{ trackName: 'Été', artistName: 'A', duration: 200, instrumental: true }], t).kind, 'instrumental');
  assert.equal(pick(null, t).kind, 'none');
});

test('deux essais, et une panne n’est pas « introuvable »', async (c) => {
  const answers = [];
  const mock = c.mock.method(globalThis, 'fetch', async () => {
    const a = answers.shift();
    return new Response(JSON.stringify(a ?? {}), { status: a ? 200 : 502 });
  });
  answers.push([], list);
  assert.equal((await fetchLyrics(t)).kind, 'synced');
  assert.equal(mock.mock.callCount(), 2);
  answers.push(list.slice(0, 1), null);
  assert.equal((await fetchLyrics(t)).kind, 'plain');
  answers.push([], []);
  assert.equal((await fetchLyrics(t)).kind, 'none');
  answers.push([], null);
  await assert.rejects(fetchLyrics(t));
});
