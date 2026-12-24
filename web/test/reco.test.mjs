import test from 'node:test';
import assert from 'node:assert/strict';
import { Profile, candidates, compose, weekly, weight, MIX_SIZE } from '../public/js/reco.js';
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

// Même jeu de données et même résultat attendu que `weekly_is_stable_across_apps` dans pc/src/reco/algo.rs.
test('mêmes playlists de la semaine que les apps PC et Android', () => {
  const listens = range(50, (i) => heard(`k${i % 25}`, `Artiste ${(i % 25) % 12}`, (i * 7) % 60, i % 5 ? 190 : 100, i % 5 ? 'done' : 'stop'));
  const p = new Profile({ listens, disliked: new Set(['n3']), liked: library, now: NOW });
  const near = [0, 1].map((k) => ({
    artist: { id: `a${k}`, name: `Artiste ${k}`, image: k ? 'https://i/1' : null },
    own: [...library.filter((x) => x.artist === `Artiste ${k}`), t(`o${k}`, `Artiste ${k}`)],
    close: fresh.slice(k * 15, k * 15 + 15), recs: library.slice(k * 20, k * 20 + 20),
  }));
  const list = weekly(p, { near, recs: fresh.slice(20), recent: library.slice(50), before: new Set(['n21', 'n22']) }, 'week:20808');
  const by = Object.fromEntries(list.map((w) => [w.id, w.tracks.map((x) => x.id)]));
  const seen = by.favoris.concat(range(10, (i) => `k${i + 50}`));
  assert.ok(by.decouvertes.every((id) => id.startsWith('n') && !['n3', 'n21', 'n22'].includes(id)));
  assert.ok(!by.redecouvrir.some((id) => seen.includes(id)));
  assert.deepEqual(list.map((w) => `${w.name} | ${w.about} | ${w.tracks.map((x) => x.id).join(' ')}`), WEEKLY);
  assert.equal(list[2].image, 'https://i/1');
  // Peu d'écoutes : pas de playlist à moitié vide.
  assert.deepEqual(weekly(new Profile({ liked: library.slice(0, 5), now: NOW }), { near: [], recs: [] }, 'x'), []);
});
const WEEKLY = [
  'Découvertes | Des titres nouveaux pour toi | n46 n49 n38 n56 n52 n43 n30 n58 n53 n35 n26 n23 n47 n54 n44 n25 n48 n27 n32 n24 n18 n55 n14 n41 n31',
  'Mix Artiste 0 | Avec Artiste 7, Nouveau 1 et d’autres | k24 k7 k12 n1 k48 k14 n10 k13 k19 n9 k4 k11 k8 n8 k15 k6 n6 k17 k9 n5 k5 k16 k2 n7 k3',
  'Mix Artiste 1 | Avec Artiste 11, Nouveau 5 et d’autres | k13 k23 k25 n20 k37 k21 n15 k24 k22 n19 k30 k36 k39 n29 k28 k38 n21 k26 k29 n17 k33 k35 k20 n22 k34',
  'Tes favoris du moment | Ce que tu aimes et écoutes le plus | k21 k22 k13 k14 k3 k2 k19 k18 k9 k4 k11 k12 k1 k23 k16 k6 k7 k24 k8 k17 k10 k15 k43 k42 k35',
  'À redécouvrir | Des titres aimés, pas écoutés récemment | k5 k33 k28 k45 k46 k47 k40 k37 k27 k41 k39 k29 k31 k25 k32 k49 k30 k34 k48 k38 k36 k26 k44',
];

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
