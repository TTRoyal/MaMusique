import fs from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
import { Readable } from 'node:stream';
import { icy, isPublic, pageFrom, showsFrom, stationsFrom, topFrom } from '../onair.mjs';

const station = (o) => ({ stationuuid: 'a', name: 'FIP', url: 'http://x/a', codec: 'MP3', hls: 0, tags: '', country: 'France', ...o });

test('stations : lisibles, une par nom, MP3 plutôt que AAC+', () => {
  const l = stationsFrom([
    station({ stationuuid: '1', codec: 'AAC+' }), station({ stationuuid: '2', name: 'F.I.P', url_resolved: 'https://x/b', tags: 'jazz, world,pop' }),
    station({ stationuuid: '3', name: 'HLS', hls: 1 }), station({ stationuuid: '4', name: 'Ogg', codec: 'OGG' }), station({ stationuuid: '5', name: 'Rien', url: 'ftp://x' }),
    station({ stationuuid: '6', name: 'NRJ', favicon: 'data:x' }), null,
  ]);
  assert.deepEqual(l, [
    { id: '2', name: 'F.I.P', url: 'https://x/b', image: null, about: 'Jazz, World' },
    { id: '6', name: 'NRJ', url: 'http://x/a', image: null, about: 'France' },
  ]);
  assert.deepEqual(stationsFrom({ error: 1 }), []);
});

test('podcasts : recherche, classement, épisodes', () => {
  assert.deepEqual(showsFrom({ results: [{ collectionId: 7, collectionName: 'A', artistName: 'B', artworkUrl100: 'https://i/1' }, { collectionId: 7, collectionName: 'A' }, {}] }),
    [{ id: '7', name: 'A', author: 'B', image: 'https://i/1' }]);
  const entry = { id: { attributes: { 'im:id': '9' } }, 'im:name': { label: 'N' }, 'im:artist': { label: 'Z' }, 'im:image': [{ label: 'https://i/a/55x55bb.png' }, { label: 'https://i/a/170x170bb.png' }] };
  const wanted = [{ id: '9', name: 'N', author: 'Z', image: 'https://i/a/600x600bb.png' }];
  assert.deepEqual(topFrom({ feed: { entry } }), wanted);
  assert.deepEqual(topFrom({ feed: { entry: [entry, entry] } }), wanted);
  assert.deepEqual(topFrom({ feed: {} }), []);
  const ep = (trackId, releaseDate, more) => ({ kind: 'podcast-episode', trackId, trackName: `E${trackId}`, episodeUrl: 'https://e/x', releaseDate, trackTimeMillis: 61000, description: ' a\n b ', ...more });
  const p = pageFrom({ results: [{ kind: 'podcast', collectionId: 7, collectionName: 'A', artworkUrl600: 'https://i/6' }, ep(1, '2026-01-01T00:00:00Z'), ep(2, '2026-02-01T00:00:00Z'), ep(3, '2026-03-01', { episodeContentType: 'video' }), ep(4, '', { episodeUrl: '' })] });
  assert.deepEqual(p.episodes.map((e) => [e.track.id, e.date, e.about, e.track.duration, e.track.albumId, e.track.thumbnail]), [
    ['podcast:2', '2026-02-01', 'a b', 61, 'show:7', 'https://i/6'], ['podcast:1', '2026-01-01', 'a b', 61, 'show:7', 'https://i/6'],
  ]);
  assert.equal(pageFrom({ results: [] }), null);
});

test('le relais refuse les adresses internes', () => {
  for (const ip of ['127.0.0.1', '10.1.2.3', '172.17.0.1', '192.168.1.1', '169.254.169.254', '100.64.0.1', '0.0.0.0', '::1', '::', '::ffff:10.0.0.1', 'fe80::1', 'fd00::1', '2002:7f00:1::', 'x']) assert.equal(isPublic(ip), false, ip);
  for (const ip of ['8.8.8.8', '172.32.0.1', '2a00:1450::1']) assert.equal(isPublic(ip), true, ip);
});

test("titres à l'antenne retirés du son, quel que soit le découpage", async () => {
  const meta = (s) => { const b = Buffer.from(s); const n = Math.ceil(b.length / 16); return Buffer.concat([Buffer.from([n]), b, Buffer.alloc(n * 16 - b.length)]); };
  const all = Buffer.concat([Buffer.from('abcd'), meta("StreamTitle='L'été - Aujourd'hui';StreamUrl='';"), Buffer.from('efgh'), meta(''), Buffer.from('ijkl'), meta("StreamTitle=' - ';"), Buffer.from('mn')]);
  for (const size of [1, 3, 7, 1000]) {
    const seen = [], out = [];
    const parts = Array.from({ length: Math.ceil(all.length / size) }, (_, i) => all.subarray(i * size, (i + 1) * size));
    for await (const c of Readable.from(parts).pipe(icy(4, (t) => seen.push(t)))) out.push(c);
    assert.equal(Buffer.concat(out).toString(), 'abcdefghijklmn');
    assert.deepEqual(seen, ["L'été - Aujourd'hui", '']);
  }
});

test('grands logos des radios : mêmes règles que l’app PC', async () => {
  globalThis.location ??= { origin: 'http://localhost' };
  globalThis.document ??= { addEventListener() {} };
  globalThis.addEventListener ??= () => {};
  const { logo, setLogos } = await import('../public/js/onair.js');
  setLogos(fs.readFileSync(new URL('../public/radios/logos.txt', import.meta.url), 'utf8'));
  const l = (n) => logo(n, 'https://x/favicon.ico');
  assert.match(l('France Inter (128k)'), /france-inter/);
  assert.match(l('Le Mouv’'), /mouv/);
  assert.match(l('Chérie FM'), /4cd4ae07/);
  assert.match(l('Radio Nostalgie France'), /80875ba5/);
  assert.notEqual(l('RTL'), l('RTL 2'));
  assert.equal(l('RTL 102.5'), 'https://x/favicon.ico');
  assert.equal(logo('Inconnue', ''), null);
  const own = 'https://players.nrjaudio.fm/logos/640x640/NOSTA-WR--80-90.jpg';
  assert.equal(logo('Nostalgie 80 90', own), own);
});
