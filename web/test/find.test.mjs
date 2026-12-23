// Mêmes cas que les tests de pc/src/api/search.rs.
import test from 'node:test';
import assert from 'node:assert/strict';
import { albumsFor, artistsFor, bestArtist, byPopularity, matches, publicArtists, songsOf } from '../public/js/find.js';

const t = (id, title, artist, album = '') => ({ id, title, artist, album });
const p = (name, fans) => ({ name, fans, image: `img:${name}` });
const names = (l) => l.map((x) => x.name);

test('la recherche ignore accents et ordre des mots', () => {
  assert.ok(matches("Soirée d'été", 'soiree') && matches("Soirée d'été", 'dete soi') && matches('Beyoncé', 'BEYONCE'));
  assert.ok(!matches('Rap FR', 'rock') && !matches('Rap FR', '  '));
});

test('artistes tirés des titres et du catalogue', () => {
  const a = artistsFor('daft', [], [t('1', 'Get Lucky', 'Daft Punk & Pharrell Williams'), t('2', 'Daft', 'Autre')],
    [p('Daft Punk', 4e6), p('Daft Punk Tribute', 12), p('Daft Hands', 5000)]);
  assert.deepEqual(names(a), ['Daft Punk', 'Daft Hands', 'Pharrell Williams', 'Autre']);
  assert.deepEqual(a[0], { id: 'name:Daft Punk', name: 'Daft Punk', image: 'img:Daft Punk' });
  assert.deepEqual(names(artistsFor('tyler', [], [t('1', 'E', 'Tyler, The Creator')], [p('Tyler, The Creator', 9e6)])), ['Tyler, The Creator']);
});

test('albums tirés des titres', () => {
  const l = [t('1', 'A', 'Daft Punk', 'Discovery'), t('2', 'B', 'Daft Punk', 'Discovery'), t('3', 'C', 'Daft Punk', 'Homework')];
  assert.deepEqual(albumsFor('homework', [], l).map((a) => [a.id, a.title]), [['3', 'Homework'], ['1', 'Discovery']]);
});

test('meilleur résultat', () => {
  const best = (q) => {
    const tracks = [t('1', 'Hello', 'Adele', '25')];
    return bestArtist(q, { tracks, artists: artistsFor(q, [], tracks, [p('Hello', 2000), p('Adele', 9e6)]) })?.name;
  };
  assert.deepEqual([best('hello'), best('adele'), best('ade')], [undefined, 'Adele', 'Adele']);
});

test('chansons par popularité', () => {
  const l = ['Inconnu', 'Blah (feat. X) [Remix]', 'Aulos', 'Elevation', 'Autre'].map((x, i) => t(String(i), x, 'V & Z'));
  assert.deepEqual(byPopularity(l, ['Élévation (feat. 6ix9ine)', 'Aulos', 'Blah [Remix]']).map((x) => x.title),
    ['Elevation', 'Aulos', 'Blah (feat. X) [Remix]', 'Inconnu', 'Autre']);
  assert.equal(songsOf('z', l).length, 5);
});

test('réponse de Deezer', () => {
  const a = publicArtists({ data: [{ id: 1, name: 'Ninho', nb_fan: 10, picture_xl: 'https://x/artist/abc/1.jpg' }, { id: 2, name: 'Vide', picture_xl: 'https://x/artist//1.jpg' }] });
  assert.deepEqual(a.map((x) => [x.fans, !!x.image]), [[10, true], [0, false]]);
  assert.deepEqual(publicArtists(null), []);
});
