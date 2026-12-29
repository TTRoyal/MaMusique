// Mêmes cas que les tests de pc/src/home_rows.rs.
import test from 'node:test';
import assert from 'node:assert/strict';
import { artistsToWatch, dayOf, findRelease, findSong, heardFirst, heardPlaylists, homeShows, lastOfAlbum, nextIn, releaseId, releaseOf, releasesOf, resumeOrder, songQueries, topCount, topSongs, when } from '../public/js/homerows.js';

const T = (id, title = id, artist = 'X', album = '', albumId = '') => ({ id, title, artist, album, albumId });
const DAY = 86_400_000;

test('album à reprendre : deux titres de suite du même album', () => {
  const now = 100 * DAY;
  const e = (id, albumId, ago, played = 200) => ({ track: T(id, id, 'X', 'A', albumId), at: now - ago * 60_000, played });
  assert.equal(lastOfAlbum([e('1', 'a', 50), e('2', 'a', 40), e('3', 'b', 30)], now).id, '2');
  assert.equal(lastOfAlbum([e('1', 'a', 50), e('1', 'a', 40), e('3', 'b', 30)], now), null);
  assert.equal(lastOfAlbum([e('1', 'a', 50), e('9', 'b', 45, 5), e('2', 'a', 40), e('3', 'a', 30, 10)], now).id, '2');
  assert.equal(lastOfAlbum([e('1', 'a', 11_000), e('2', 'a', 10_990)], now), null);
  assert.equal(lastOfAlbum([e('1', '', 50), e('2', '', 40)], now), null);
});

test('raccourcis : dernières playlists écoutées d’abord', () => {
  const e = (at, id, played = 200) => ({ at, played, ...(id ? { playlist: { id } } : {}) });
  const heard = heardPlaylists([e(1, 'a'), e(4, 'b'), e(3, 'a'), e(5, 'c', 10), e(6)], null);
  assert.deepEqual(heard, ['b', 'a']);
  assert.deepEqual(heardPlaylists([e(1, 'a'), e(4, 'b')], 'a'), ['a', 'b']);
  assert.deepEqual(heardFirst(['x', 'a', 'y', 'b'].map((id) => ({ id })), heard).map((p) => p.id), ['b', 'a', 'x', 'y']);
});

test('podcasts : les tiens, puis les plus écoutés sans doublon', () => {
  const l = (...ids) => ids.map((id) => ({ id }));
  assert.deepEqual(homeShows(l('b', 'x'), l('a', 'b', 'c')), l('b', 'x', 'a', 'c'));
  assert.equal(homeShows([], Array.from({ length: 20 }, (_, i) => ({ id: i }))).length, 12);
  assert.deepEqual(homeShows([], []), []);
});

test('titre suivant de l’album, sauf s’il est fini', () => {
  const l = ['1', '2', '3'].map((id) => T(id));
  assert.equal(nextIn(l, '2'), 2);
  assert.equal(nextIn(l, '3'), -1);
  assert.equal(nextIn(l, '9'), -1);
  assert.equal(nextIn(l.slice(0, 2), '1'), -1);
});

test('reprendre : un de chaque, puis des épisodes, puis des radios', () => {
  assert.deepEqual(resumeOrder(['e1', 'e2', 'e3'], ['a'], ['r1', 'r2']), ['e1', 'a', 'r1']);
  assert.deepEqual(resumeOrder(['e1', 'e2'], [], ['r1', 'r2']), ['e1', 'r1', 'e2']);
  assert.deepEqual(resumeOrder([], [], ['r1', 'r2']), ['r1', 'r2']);
});

test('artistes à suivre : suivis et préférés alternent, sans doublon', () => {
  assert.deepEqual(artistsToWatch(['Ninho', 'Tiësto'], ['tiesto', 'PNL', '']), ['Ninho', 'tiesto', 'PNL']);
  assert.equal(artistsToWatch([...'abcdefghijklm'], []).length, 10);
});

test('sorties : récentes, pas à venir, deux par artiste, sans doublon', () => {
  const day = dayOf('2026-12-25');
  const a = (title, release_date, cover_xl = null) => ({ title, release_date, cover_xl });
  const lists = [
    { artist: 'X', albums: [a('Vieux', '2026-10-01'), a('Un', '2026-12-01', 'u'), a('Deux', '2026-12-25'), a('Trois', '2026-12-18'), a('Demain', '2026-12-26'), a('Sans date', '0000-00-00')] },
    { artist: 'Y', albums: [a('deux', '2026-12-25'), a('Quatre', '2026-12-24')] },
  ];
  assert.deepEqual(releasesOf(lists, day).map((r) => [r.title, r.artist, r.day - day]), [['Deux', 'X', 0], ['Quatre', 'Y', -1], ['Trois', 'X', -7]]);
  assert.deepEqual([0, 1, 2, 6, 7].map((n) => when(day - n, day)), ['aujourd’hui', 'hier', 'mercredi', 'samedi', '18 déc.']);
});

test('une sortie se retrouve sur SB’Music par son artiste et son titre', () => {
  const wanted = { artist: 'Ninho', title: 'M.I.L.S 4 (feat. Z)' };
  assert.deepEqual(releaseOf(releaseId(wanted)), wanted);
  assert.equal(releaseOf('al4'), null);
  const album = { id: 'al', title: 'MILS 4', artist: 'Ninho' };
  assert.deepEqual(findRelease(wanted, { albums: [{ ...album, artist: 'Autre' }, album], tracks: [] }), { album });
  const inAlbum = T('1', 'Intro', 'Ninho, Z', 'M.I.L.S 4'), single = T('2', 'mils 4', 'Ninho', 'Autre');
  assert.deepEqual(findRelease(wanted, { albums: [], tracks: [single, inAlbum] }), { track: inAlbum });
  assert.deepEqual(findRelease(wanted, { albums: [], tracks: [single] }), { track: single });
  assert.equal(findRelease(wanted, { albums: [], tracks: [T('3', 'M.I.L.S 4', 'Copie')] }), null);
});

test('top : le bon titre du bon artiste, ou rien', () => {
  const [s] = topSongs({ data: [{ title: 'Come and Get Your Love (Single Version)', title_short: 'Come and Get Your Love', artist: { name: 'Redbone' }, album: { cover_xl: 'c' } }, { title: 'Sans artiste' }] });
  assert.deepEqual(s, { title: 'Come and Get Your Love (Single Version)', short: 'Come and Get Your Love', artist: 'Redbone', image: 'c' });
  const long = T('1', 'Come And Get Your Love (Single Version)', 'Redbone'), short = T('2', 'Come and Get Your Love', 'Redbone'), remaster = T('3', 'Come and Get Your Love - Remastered', 'Redbone');
  assert.equal(findSong(s, [remaster, short, long]).id, '1');
  assert.equal(findSong(s, [remaster, short]).id, '2');
  assert.equal(findSong(s, [remaster]).id, '3');
  assert.equal(findSong(s, [T('4', 'Come and Get Your Love', 'Reprise'), T('5', 'Autre', 'Redbone')]), null);
  assert.deepEqual([0, 9, 32].map(topCount), [1, 3, 8]);
  assert.deepEqual(songQueries(s), ['Come and Get Your Love Redbone', 'Come and Get Your Love', 'Redbone']);
});
