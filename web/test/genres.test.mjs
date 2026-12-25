// Mêmes cas que les tests de pc/src/genres.rs.
import test from 'node:test';
import assert from 'node:assert/strict';
import { GENRES, artistsNow, artistsOf, byTaste, groupsOf, listsFor, mixOf, recentSearches, songsIn } from '../public/js/genres.js';

test('playlists d’un style : celles qui portent son nom, assez longues', () => {
  const p = (id, title, nb_tracks) => ({ id, title, nb_tracks });
  const v = { data: [p(1, 'Best of 2026', 80), p(2, 'Techno Hard 2026', 50), p(3, 'Hard Techno', 5), p(4, 'HARD TECHNO rave', 60), p(5, 'hard techno', 90), p(6, 'Hard techno 4', 90)] };
  assert.deepEqual(listsFor(v, 'hard techno'), [2, 4, 5]);
  assert.deepEqual(listsFor(v, 'trance'), [1, 2, 4]);
  assert.deepEqual(listsFor(null, 'trance'), []);
});

test('titres d’une playlist Deezer', () => {
  assert.deepEqual(songsIn({ data: [{ title: 'A', artist: { name: 'X' } }, { title: 'B' }, { artist: { name: 'Y' } }] }), [{ title: 'A', artist: 'X' }]);
});

test('artistes du jour : partagés d’abord, renouvelés chaque jour', () => {
  const l = (...names) => names.map((artist) => ({ title: 't', artist }));
  const lists = [l('Solo', 'Solo', 'Solo', 'Élan', 'Various Artists'), l('elan', 'Deux', 'Deux', 'Un')];
  assert.deepEqual(artistsOf(lists, 0), ['Élan', 'Un', 'Solo', 'Deux']);
  assert.deepEqual(artistsOf(lists, 1), ['Solo', 'Élan', 'Deux', 'Un']);
  assert.equal(artistsOf([l(...'abcdefghijkl')], 2).length, 8);
});

test('titres : les artistes alternent, sans doublon', () => {
  const t = (id, title, artist) => ({ id, title, artist });
  const a = [t('1', 'A', 'X'), t('2', 'a', 'x'), t('3', 'B', 'X & Y'), t('4', 'C', 'X'), t('5', 'D', 'X'), t('6', 'E', 'X')];
  const b = [t('3', 'B', 'X & Y'), t('7', 'F', 'Y')];
  assert.deepEqual(mixOf([a, b]).map((x) => x.id), ['1', '7', '3', '4', '5', '6']);
  const many = (k) => Array.from({ length: 8 }, (_, a) => Array.from({ length: 9 }, (_, i) => t(`${a}-${i}`, `T${a}-${i}`, `X${a}`))).slice(0, k);
  assert.deepEqual([8, 4].map((k) => mixOf(many(k)).length), [32, 32]);
});

test('moins d’artistes quand il reste peu de recherches', () => {
  const names = [...'abcdefghij'];
  assert.deepEqual([0, 5, 32].map((free) => artistsNow(names, free).length), [3, 5, 8]);
});

test('titres trouvés avec le nom du style : rangés par artiste principal', () => {
  const t = (id, artist) => ({ id, title: id, artist });
  const found = groupsOf([t('1', 'Élan'), t('2', 'Deux & Élan'), t('3', 'elan'), t('', 'Sans id'), t('4', '')]);
  assert.deepEqual(found.map((g) => [g.name, g.songs.map((x) => x.id)]), [['Élan', ['1', '3']], ['Deux', ['2']]]);
  assert.equal(groupsOf([...'abcdefghijkl'].map((x) => t(x, x))).length, 8);
});

test('recherches récentes : dernière d’abord, retirées ou effacées exclues', () => {
  const e = (id, at, on = true) => ({ at, on, search: { id } });
  assert.deepEqual(recentSearches([e('a', 5), e('b', 9), e('c', 7, false), e('d', 2), e('all', 3, false)]).map((s) => s.id), ['b', 'a']);
  assert.equal(recentSearches(Array.from({ length: 30 }, (_, i) => e(`x${i}`, i))).length, 10);
});

test('chaque style a huit artistes de secours', () => {
  for (const g of GENRES) assert.equal(new Set(g.usual).size, 8, g.id);
});

test('styles : les plus écoutés d’abord, les autres dans l’ordre habituel', () => {
  const ids = (names) => byTaste(names).map((g) => g.id);
  assert.deepEqual(ids(['Rap', 'Dance', 'Techno']).slice(0, 4), ['rap', 'techno', 'hard-techno', 'house']);
  assert.deepEqual(ids([]), GENRES.map((g) => g.id));
});
