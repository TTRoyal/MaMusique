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
  const mix = (share) => compose(p, [...candidates(fresh, 0.5), ...candidates(p.known, 0)], 'mix:20809', { size: MIX_SIZE, share }).map((x) => x.id).join(' ');
  assert.equal(mix(),
    'k27 k37 k42 n47 k26 k43 n31 k14 k40 n32 k39 k41 k32 n45 k30 k36 n2 k44 k35 n46 k34 k29 k13 n15 k10 k38 n1 k12 k33 n30');
  // Avec les goûts par style et par moment, et le curseur à moitié.
  const fit = (i) => [((i % 5) - 2) / 2, (i % 3) - 1];
  p.fits = new Map([...range(12, (i) => [`artiste ${i}`, fit(i)]), ...range(15, (i) => [`nouveau ${i}`, fit(i)])]);
  assert.equal(mix(0.5), 'k11 n47 k23 n23 k53 n31 k26 n8 k14 n49 k43 n41 k40 n32 k41 n53 k32 n2 k44 n34 k35 n46 k34 n29 k29 n14 k13 n59 k38 n1');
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
  'Découvertes | Des titres nouveaux pour toi | n30 n1 n38 n14 n48 n46 n56 n49 n32 n13 n24 n25 n44 n18 n43 n26 n52 n35 n53 n27 n23 n54 n19 n47 n58',
  'Mix Artiste 0 | Avec Artiste 3, Artiste 11 et d’autres | k3 k11 k8 n8 k24 k1 n5 k13 k4 n7 k19 k12 k14 n10 k15 k17 n2 k48 k7 n9 k6 k5 k2 n6 k16',
  'Mix Artiste 1 | Avec Artiste 5, Artiste 9 et d’autres | k29 k21 k35 n29 k33 k13 n15 k26 k39 n17 k37 k24 k25 n20 k36 k22 n16 k30 k38 n21 k23 k28 k34 n22 k20',
  'Tes favoris du moment | Ce que tu aimes et écoutes le plus | k1 k35 k16 k18 k20 k3 k42 k15 k2 k9 k7 k4 k43 k11 k24 k23 k8 k17 k12 k14 k21 k22 k6 k19 k13',
  'À redécouvrir | Des titres aimés, pas écoutés récemment | k45 k34 k37 k38 k41 k49 k32 k25 k31 k28 k5 k39 k47 k30 k40 k27 k33 k44 k29 k48 k46 k36',
];

// Même jeu de données et même résultat attendu que `artist_mix_stays_close` dans pc/src/reco/algo.rs.
test('un mix d’artiste reste proche de ce que tu écoutes', () => {
  const p = new Profile({ liked: library.slice(0, 30), dislikedTracks: range(3, () => t('z', 'Nouveau 9')), now: NOW });
  p.fits = new Map(range(15, (i) => [`nouveau ${i}`, [((i % 5) - 2) / 2, 0]]));
  const artist = (name) => ({ id: `id ${name}`, name });
  const related = [...range(12, (i) => artist(`Nouveau ${i}`)), artist('Artiste 1'), artist('Artiste 9')];
  assert.equal(p.closest(related, 'week:1').map((a) => a.name).join(', '), CLOSEST);
  const close = range(40, (i) => t(`c${i}`, `Nouveau ${i % 8}`));
  const mix = weekly(p, { near: [{ artist: artist('Artiste 1'), own: range(10, (i) => t(`o${i}`, 'Artiste 1')), close, recs: [] }], recs: [] }, 'week:1').find((w) => w.id === 'artiste-1').tracks;
  const heardOnce = mix.map((x) => x.artist).filter((a) => a.startsWith('Nouveau'));
  assert.ok(heardOnce.length > 2);
  assert.equal(new Set(heardOnce).size, heardOnce.length);
  assert.equal(mix.map((x) => x.id).join(' '), CLOSE_MIX);
});
const CLOSEST = 'Artiste 1, Artiste 9, Nouveau 4, Nouveau 8, Nouveau 3, Nouveau 7';
const CLOSE_MIX = 'k25 c5 k13 c33 k1 c19 c10 o2 c39 c14 c32 c4';

// Même jeu de données et même résultat attendu que `best_artists_without_ids` dans pc/src/reco/algo.rs.
test('artistes préférés quand SB’Music ne donne pas leur identifiant', () => {
  const p = new Profile({ liked: library.slice(0, 27), dislikedTracks: range(3, () => t('z', 'Artiste 2')), now: NOW });
  const names = (ranked) => p.bestArtists(ranked, 5).map((a) => a.id).join(' ');
  assert.equal(names([]), 'name:Artiste 0 name:Artiste 1 name:Artiste 10 name:Artiste 11 name:Artiste 3');
  assert.equal(names([{ id: 'a1', name: 'Artiste 1' }]), 'a1 name:Artiste 0 name:Artiste 10 name:Artiste 11 name:Artiste 3');
  assert.equal(names(range(6, (i) => ({ id: `a${i}`, name: `Artiste ${i}` }))), 'a0 a1 a2 a3 a4');
});

test('les mêmes titres ne reviennent pas sans arrêt', () => {
  // Six semaines de mix du jour, dont on écoute à chaque fois les douze premiers titres.
  const liked = range(200, (i) => t(`k${i}`, `Artiste ${i % 40}`));
  const listens = [], proposed = new Map(), openings = new Set(), plays = new Map();
  for (let day = 1; day <= 42; day++) {
    const p = new Profile({ listens, liked, top: liked.slice(0, 30), now: day * DAY });
    const news = range(60, (i) => t(`n${day}-${i}`, `Nouveau ${i % 20}`));
    const ago = new Map([...proposed].map(([id, d]) => [id, day - d]));
    const mix = compose(p, [...candidates(news, 0.5), ...candidates(p.known, 0)], `mix:${day}`, { size: MIX_SIZE, proposed: ago });
    assert.ok(mix.every((x, i) => !i || x.artist !== mix[i - 1].artist));
    openings.add(mix[0].id);
    for (const x of mix) proposed.set(x.id, day);
    for (const x of mix.slice(0, 12)) {
      plays.set(x.id, (plays.get(x.id) || 0) + 1);
      listens.push({ track: x, at: day * DAY, played: 200, duration: 200, end: 'done' });
    }
  }
  assert.ok(openings.size >= 35, `${openings.size} ouvertures différentes`);
  assert.ok(Math.max(...plays.values()) <= 5, `${Math.max(...plays.values())} fois le même titre`);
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
