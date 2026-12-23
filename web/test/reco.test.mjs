import test from 'node:test';
import assert from 'node:assert/strict';
import { Profile, candidates, compose, weight, MIX_SIZE } from '../public/js/reco.js';
import { splitArtists, cleanName, hiRes, track, searchResults } from '../public/js/normalize.js';

const DAY = 86_400_000;
const NOW = 1_797_948_000_000;
const t = (id, artist) => ({ id, title: `Titre ${id}`, artist, duration: 200 });
const heard = (id, artist, days, played, end) => ({ track: t(id, artist), at: NOW - days * DAY, played, duration: 200, end });
const range = (n, f) => Array.from({ length: n }, (_, i) => f(i));
const library = range(60, (i) => t(`k${i}`, `Artiste ${i % 12}`));
const fresh = range(60, (i) => t(`n${i}`, `Nouveau ${i % 15}`));

test('poids des écoutes', () => {
  const w = (played, end) => weight(heard('a', 'A', 0, played, end));
  assert.equal(w(200, 'done'), 1);
  assert.equal(w(170, 'skip'), 1);
  assert.equal(w(10, 'skip'), -1);
  assert.equal(w(1, 'skip'), -0.3);
  assert.equal(w(10, 'stop'), 0);
});

// Même jeu de données et même résultat attendu que `stable_across_apps` dans pc/src/reco/algo.rs.
test('même mix que les apps PC et Android', () => {
  const listens = range(80, (i) => heard(`k${i % 25}`, `Artiste ${(i % 25) % 12} & Nouveau ${i % 4}`, i % 40, (i * 37) % 200, ['done', 'skip', 'stop'][i % 3]));
  const p = new Profile({
    listens, disliked: new Set(['k7']), dislikedTracks: [t('z', 'Nouveau 3')], liked: library.slice(5, 45), top: library.slice(10, 20),
    topArtists: range(5, (i) => ({ id: `a${i}`, name: `Artiste ${i}` })), recent: library.slice(40, 60), now: NOW,
  });
  const mix = compose(p, [...candidates(fresh, 0.5), ...candidates(p.known, 0)], 'mix:20809', { size: MIX_SIZE });
  assert.equal(mix.map((x) => x.id).join(' '),
    'k14 k18 k13 n2 k27 k43 n46 k40 k10 n32 k39 k19 k30 n1 k23 k12 n15 k9 k38 n47 k34 k5 k3 n31 k42 k36 n30 k44 k41 n45');
});

test("noms d'artistes", () => {
  assert.deepEqual(splitArtists('Tiësto & Tate McRae'), ['Tiësto', 'Tate McRae']);
  assert.deepEqual(splitArtists('Swedish House Mafia feat. John Martin'), ['Swedish House Mafia', 'John Martin']);
  assert.deepEqual(splitArtists('A, B & C'), ['A', 'B', 'C']);
  assert.deepEqual(splitArtists('Marlon Hoffstadt, & DJ Daddy Trance'), ['Marlon Hoffstadt', 'DJ Daddy Trance']);
  assert.equal(cleanName(' Tyler, The Creator '), 'Tyler, The Creator');
});

test('réponses SB’Music', () => {
  const x = track({ added_at: 1, track: { id: 7, name: 'Dream', artists: [{ id: 'a', name: 'Ninho' }], duration_ms: 187000, album: { id: 'b', title: 'X', images: [{ url: 'https://i/1', width: 60, height: 60 }, { url: 'https://i/2', width: 600, height: 600 }] } } });
  assert.deepEqual(x, { id: '7', title: 'Dream', artist: 'Ninho', artistId: 'a', album: 'X', albumId: 'b', duration: 187, thumbnail: 'https://i/2' });
  assert.equal(searchResults({ results: { tracks: { items: [{ id: '1', title: 'A' }] } } }).tracks.length, 1);
  assert.equal(hiRes('https://x/=w60-h60-l90'), 'https://x/=w1200-h1200-l90');
});
