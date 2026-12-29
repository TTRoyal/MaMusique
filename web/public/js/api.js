// API SB'Music v1. Mêmes appels et mêmes replis que pc/src/api/mod.rs.
import * as auth from './auth.js';
import * as find from './find.js';
import * as genres from './genres.js';
import * as homerows from './homerows.js';
import * as log from './log.js';
import * as n from './normalize.js';
import { isOutage, outage } from './outage.js';
import { shared as quota } from './quota.js';
import { ordered } from './ready.js';

const BASE = 'https://sb-music.com/api/v1';
const enc = encodeURIComponent;
const FORMAT = new Set([400, 404, 405, 415, 422]);
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const uniq = (list, key = (x) => x.id) => n.uniqBy(list, key);

export class ApiError extends Error {
  constructor(status, message) { super(message); this.status = status; }
}

/** Appel authentifié. 401 : rafraîchit puis réessaie ; 429 : attend Retry-After puis réessaie. */
export async function call(path, method = 'GET', body, retry = true, urgent = method !== 'GET') {
  const token = await auth.token();
  if (!token) throw new ApiError(401, 'Non connecté');
  // Un appui (aimer, ajouter…) n'attend pas derrière les pages.
  await quota.wait(urgent);
  let res;
  try {
    res = await fetch('/sb/api' + path, {
      method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Accept: 'application/json', Authorization: `Bearer ${token}`, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) },
    });
  } catch { outage.report(); throw new ApiError(0, navigator.onLine ? 'Connexion impossible, réessaie.' : 'Tu es hors ligne.'); }
  if (res.status === 401 && retry && (await auth.refresh(token))) return call(path, method, body, false, urgent);
  if (res.status === 429 && retry) {
    quota.refused(res.headers.get('Retry-After'));
    return call(path, method, body, false, urgent);
  }
  const text = await res.text();
  let v = null;
  try { v = JSON.parse(text); } catch { /* corps vide ou texte */ }
  if (!res.ok) {
    if (isOutage(res.status)) outage.report();
    const parts = [v?.error, v?.error_description ?? v?.message ?? v?.detail].filter((s) => typeof s === 'string');
    throw new ApiError(res.status, [...new Set(parts)].join(' : ') || (res.status === 429 ? "SB'Music demande de patienter un peu." : `Erreur ${res.status}`));
  }
  return v;
}

const quiet = (p, fallback) => p.catch(() => fallback);

/* ---------- Pages ---------- */

/** Toutes les pages d'une liste : suit `next`, sinon avance l'offset ; s'arrête sur `total`,
 *  une page vide ou une page sans rien de nouveau. */
async function allPages(path, keys, firstPage) {
  const sep = path.includes('?') ? '&' : '?';
  let withLimit = true;
  let page = firstPage;
  if (!page) {
    try { page = await call(`${path}${sep}limit=50`); } catch (e) {
      if (e.status !== 400 && e.status !== 422) throw e;
      withLimit = false;
      page = await call(path);
    }
  }
  // Un titre porte aussi un « album » : on ne déballe que ce qui n'a pas son propre identifiant.
  const keyOf = (v) => String(v?.id ?? (v?.track || v?.album || v?.artist || v?.playlist)?.id ?? JSON.stringify(v));
  const seen = new Set();
  const all = [];
  for (let i = 0; i < 200; i++) {
    const list = n.items(page, keys);
    const before = all.length;
    for (const it of list) { const k = keyOf(it); if (!seen.has(k)) { seen.add(k); all.push(it); } }
    const holder = keys.map((k) => page?.[k]).find((v) => v && !Array.isArray(v) && typeof v === 'object') || page;
    const total = holder?.total ?? page?.total;
    const next = holder?.next !== undefined ? holder.next : page?.next;
    const known = typeof total === 'number';
    if (!list.length || all.length === before || (next !== undefined && !next) || (known && all.length >= total) || (!known && !next && list.length < 20)) break;
    const url = typeof next === 'string' && next
      ? next.replace(BASE, '')
      : `${path}${sep}${withLimit ? 'limit=50&' : ''}offset=${all.length}`;
    if (!url.startsWith('/')) break;
    try { page = await call(url); } catch { break; } // on garde ce qu'on a déjà
  }
  return all;
}

/** Complète les titres dont SB'Music n'a donné que l'identifiant. */
async function hydrate(list) {
  const missing = [...new Set(list.filter((t) => t.id && t.title === n.UNTITLED && !t.artist).map((t) => t.id))];
  if (!missing.length) return list;
  const found = new Map();
  for (let i = 0; i < missing.length; i += 50) {
    const v = await quiet(call(`/tracks?ids=${missing.slice(i, i + 50).map(enc).join(',')}`), null);
    for (const t of n.items(v, ['tracks']).map(n.track)) if (t.title !== n.UNTITLED) found.set(t.id, t);
  }
  await Promise.all(missing.filter((id) => !found.has(id)).slice(0, 15).map(async (id) => {
    const v = await quiet(call(`/tracks/${enc(id)}`), null);
    if (v) { const t = n.track(n.unwrap(v, 'track')); if (t.title !== n.UNTITLED) found.set(id, t); }
  }));
  return list.map((t) => (found.has(t.id) ? { ...found.get(t.id), id: t.id } : t));
}

const tracksOf = (v, ...keys) => hydrate(n.items(v, ['tracks', ...keys]).map(n.track).filter((t) => t.id));

/* ---------- Recherche et catalogue ---------- */

export async function search(q, limit = 20) {
  const base = `/search?q=${enc(q)}&limit=${limit}`;
  const empty = (r) => !r.tracks.length && !r.artists.length && !r.albums.length;
  let r = n.searchResults(await call(`${base}&type=track,artist,album`));
  if (empty(r)) {
    const all = await Promise.all(['track', 'artist', 'album'].map((t) => quiet(call(`${base}&type=${t}`).then(n.searchResults), null)));
    for (const k of ['tracks', 'artists', 'albums']) r[k] = uniq(all.flatMap((x) => x?.[k] || []));
  }
  if (empty(r)) r = await quiet(call(base).then(n.searchResults), r);
  return r;
}

/** Recherche de la page Recherche. `search` reste la réponse brute (pages artistes par leur nom). */
export async function searchAll(q) {
  const [r, known] = await Promise.all([search(q, 50), deezerArtists(q)]);
  const artists = find.artistsFor(q, r.artists, r.tracks, known);
  // Photos manquantes : une recherche publique par nom, en parallèle.
  await Promise.all(artists.filter((a) => !a.image).map(async (a) => { a.image = await artistPhoto(a.name); }));
  return { tracks: uniq(r.tracks), artists, albums: find.albumsFor(q, r.albums, r.tracks) };
}

export async function searchPlaylists(q) {
  const v = await quiet(call(`/search?q=${enc(q)}&type=playlist&limit=20`), null);
  return n.items(n.unwrap(v, 'playlists'), ['playlists']).map(n.playlist).filter((p) => p.id && !log.isHidden(p.id));
}

async function albumById(id) {
  const [a, list] = await Promise.all([call(`/albums/${enc(id)}`), quiet(allPages(`/albums/${enc(id)}/tracks`, ['tracks']), [])]);
  const inner = n.unwrap(a, 'album');
  const album = n.album(inner);
  album.id ||= id;
  const raw = list.length ? list : n.items(inner?.tracks, ['tracks']);
  const read = raw.map(n.track).filter((t) => t.id);
  if (album.title === n.UNNAMED_ALBUM) album.title = read.find((t) => t.album)?.album || album.title;
  const tracks = read.map((t) => ({ ...t, album: t.album || album.title, albumId: t.albumId || album.id, thumbnail: t.thumbnail || album.image, artist: t.artist || album.artist || '' }));
  return { album, tracks };
}

/** Page album ; si l'id est en fait celui d'un titre (404), ouvre son album ou le titre seul. */
export async function album(id) {
  const wanted = homerows.releaseOf(id);
  if (wanted) return releaseAlbum(wanted);
  try { return await albumById(id); } catch (e) {
    if (e.status !== 404) throw e;
    const v = await quiet(call(`/tracks/${enc(id)}`), null);
    if (!v) throw e;
    const t = { ...n.track(n.unwrap(v, 'track')), id };
    if (t.albumId && t.albumId !== id) { const p = await quiet(albumById(t.albumId), null); if (p) return p; }
    return { album: { id, title: t.album || t.title, artist: t.artist, image: t.thumbnail }, tracks: await albumTracksByName(t) };
  }
}

/** Page d'une sortie vue sur l'accueil, connue par son artiste et son titre. */
async function releaseAlbum(wanted) {
  const look = async (q) => homerows.findRelease(wanted, await search(q, 50));
  // Le titre seul peut sortir quand le titre et l'artiste ensemble ne donnent rien.
  const found = (await look(`${wanted.title} ${wanted.artist}`)) || (await look(wanted.title));
  if (!found) throw new Error(`SB’Music n’a pas encore « ${wanted.title} » de ${wanted.artist}.`);
  return album(found.album?.id || found.track.albumId || found.track.id);
}

/** Titres du même album que `t`, trouvés par la recherche (au moins `t`). */
async function albumTracksByName(t) {
  if (!t.album?.trim()) return [t];
  const artist = n.splitArtists(t.artist)[0] || '';
  const r = await quiet(search(`${t.album} ${artist}`, 50), { tracks: [] });
  const same = find.songsOf(artist, r.tracks).filter((x) => find.fold(x.album) === find.fold(t.album));
  return uniq(same.some((x) => x.id === t.id) ? same : [t, ...same]);
}

/** Page d'un artiste, titres du plus au moins populaire. */
export async function artist(id) {
  const p = await artistUnsorted(id);
  return { ...p, tracks: find.byPopularity(p.tracks, await popularTitles(p.artist.name)) };
}

/** Toutes ses chansons : celles de sa page, la suite de la recherche sur son nom, puis ses albums.
 *  Seulement quand on déplie la liste : jusqu'à une vingtaine de requêtes (limite : 40 par 30 s). */
export async function allArtistTracks({ artist: a, tracks: top, albums: shown }) {
  const found = [...top];
  const seen = new Set();
  for (let i = 0; i < 4; i++) {
    const v = await quiet(call(`/search?q=${enc(a.name)}&type=track&limit=50&offset=${i * 50}`), null);
    const list = n.searchResults(v).tracks;
    found.push(...list);
    // `offset` n'est pas documenté : s'il est ignoré, la même page revient et on s'arrête.
    if (!list.filter((t) => !seen.has(t.id) && seen.add(t.id)).length) break;
  }
  const more = a.id.startsWith('name:') ? [] : (await quiet(allPages(`/artists/${enc(a.id)}/albums`, ['albums']), [])).map(n.album);
  const albums = uniq(uniq([...shown, ...more, ...find.albumsFor('', [], find.songsOf(a.name, found))].filter((x) => x.id)), (x) => find.fold(x.title)).slice(0, 15);
  for (let i = 0; i < albums.length; i += 4) {
    const lists = await Promise.all(albums.slice(i, i + 4).map((x) => {
      // Album connu par un de ses titres : une seule recherche, au lieu des quatre requêtes de la page album.
      const song = found.find((t) => t.id === x.id);
      return quiet(song ? albumTracksByName(song) : album(x.id).then((p) => p.tracks), []);
    }));
    found.push(...lists.flat().map((t) => (t.artist ? t : { ...t, artist: a.name })));
  }
  const songs = uniq(uniq([...top, ...find.songsOf(a.name, await hydrate(found))]), (t) => find.fold(t.title));
  return find.byPopularity(songs, await popularTitles(a.name));
}

async function artistUnsorted(id) {
  if (id.startsWith('name:')) return artistByName(n.cleanName(id.slice(5)));
  const e = enc(id);
  const [a, top, albums, related] = await Promise.all([
    call(`/artists/${e}`), quiet(artistTopTracks(id), []), quiet(call(`/artists/${e}/albums`), null), quiet(relatedArtists(id), []),
  ]);
  return {
    artist: { ...n.artist(n.unwrap(a, 'artist')), id }, tracks: top,
    albums: uniq(n.items(albums, ['albums']).map(n.album).filter((x) => x.id)), related: related.filter((x) => x.id && x.id !== id),
  };
}

/** Artiste connu seulement par son nom (SB'Music ne donne souvent pas son identifiant). */
async function artistByName(name) {
  const same = (s) => s.trim().toLowerCase() === name.toLowerCase();
  const r = await search(name, 50);
  const real = r.artists.find((a) => same(a.name));
  if (real) { const p = await quiet(artistUnsorted(real.id), null); if (p) return p; }
  const has = (s) => n.splitArtists(s || '').some(same);
  const tracks = uniq(r.tracks.filter((t) => has(t.artist)));
  const albums = uniq([
    ...r.albums.filter((a) => has(a.artist)),
    // Sans id d'album, l'id du titre suffit : `album` retrouve l'album à partir de lui.
    ...uniq(tracks.filter((t) => t.album?.trim()).map((t) => ({ id: t.albumId || t.id, title: t.album, artist: name, image: t.thumbnail })), (a) => find.fold(a.title)),
  ]);
  const others = tracks.flatMap((t) => n.splitArtists(t.artist)).filter((s) => !same(s));
  const related = uniq(others.map((s) => ({ id: `name:${s}`, name: s, image: null })), (a) => a.id.toLowerCase());
  const image = real?.image || (await artistPhoto(name)) || tracks.find((t) => t.thumbnail)?.thumbnail || null;
  return { artist: { id: `name:${name}`, name, image }, tracks, albums, related };
}

/** Catalogue public Deezer, par notre serveur. Vide en cas d'échec : il ne fait que compléter. */
async function deezer(path) {
  try {
    const res = await fetch(path, { signal: AbortSignal.timeout(4000) });
    return res.ok ? await res.json() : null;
  } catch { return null; }
}
const deezerArtists = async (q) => find.publicArtists(await deezer(`/artist-photo?q=${enc(q)}`));
/** L'artiste qui porte exactement ce nom, le plus suivi s'il y a des homonymes. */
const deezerArtist = async (name) => (await deezerArtists(name)).filter((a) => find.fold(a.name) === find.fold(name)).sort((a, b) => b.fans - a.fans)[0];
const artistPhoto = async (name) => (await deezerArtist(name))?.image || null;

/** Titres d'un artiste du plus au moins écouté (SB'Music ne donne pas de popularité). */
async function popularTitles(name) {
  const a = await deezerArtist(name);
  const v = a && await deezer(`/artist-top?id=${a.id}`);
  return (v?.data || []).filter((t) => t.title).sort((x, y) => (y.rank || 0) - (x.rank || 0)).map((t) => t.title);
}

/** Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data » : on redemande une fois. */
async function deezerList(path) {
  const v = await deezer(path);
  if (Array.isArray(v?.data)) return v;
  await new Promise((r) => setTimeout(r, 1500));
  return deezer(path);
}

/** Façons de demander des titres, la forme documentée d'abord. SB'Music répond `{}` à certaines. */
const FORMS = ['&type=track,artist,album', '&type=track', ''];
/** La forme qui a donné des titres, et la recherche en train de la trouver. */
let form = null, learning = Promise.resolve();
let received = 0;
/** Titres reçus de SB'Music depuis l'ouverture : dit si un échec vient d'une réponse vide. */
export const receivedCount = () => received;

/**
 * Titres trouvés pour ces mots, avec la forme qui marche. Tant qu'elle n'est pas connue, une seule
 * recherche à la fois essaie toutes les formes et les autres l'attendent, pour ménager le quota.
 * `every` : essayer toutes les formes même si elle est connue.
 */
async function tracksNamed(name, every, urgent) {
  if (form !== null) return ask(name, every, urgent);
  const mine = learning.then(() => ask(name, every || form === null, urgent));
  learning = mine.catch(() => {});
  return mine;
}
async function ask(name, every, urgent) {
  const first = form ?? 0;
  for (const i of every ? [first, ...FORMS.keys()].filter((x, k, l) => l.indexOf(x) === k) : [first]) {
    const answer = call(`/search?q=${enc(name)}&limit=50${FORMS[i]}`, 'GET', undefined, true, urgent);
    // Seule l'erreur de la première forme compte : les autres peuvent être refusées.
    const { tracks } = n.searchResults(await (i === first ? answer : quiet(answer, null)));
    if (tracks.length) { form = i; received += tracks.length; return tracks; }
  }
  return [];
}

const styles = new Map();
/** Page d'un style : ses artistes du jour et leurs titres. Gardée jusqu'au lendemain (une recherche par artiste). */
export function style(g, day) {
  const key = `${g.id}:${day}`;
  if (!styles.has(key)) styles.set(key, readStyle(g, day).catch((e) => { styles.delete(key); throw e; }));
  return styles.get(key);
}
async function readStyle(g, day) {
  const ids = genres.listsFor(await deezerList(`/style-lists?q=${enc(g.query)}`), g.query);
  const lists = (await Promise.all(ids.map((id) => deezerList(`/style-songs?id=${id}`)))).map(genres.songsIn);
  const known = lists.flat().map((t) => t.title);
  const today = genres.artistsOf(lists, day);
  let error, received = 0;
  const found = await Promise.all(genres.artistsNow(today.length ? today : g.usual, quota.free()).map(async (raw) => {
    const name = n.cleanName(raw);
    const [songs, image] = await Promise.all([
      tracksNamed(name, false, false).then((l) => { received += l.length; return find.songsOf(name, l); }, (e) => { error = e; return []; }),
      artistPhoto(name),
    ]);
    return { artist: { id: `name:${name}`, name, image }, songs: find.byPopularity(songs, known) };
  }));
  let kept = found.filter((x) => x.songs.length);
  if (!kept.length) {
    // Aucun titre par artiste : on se contente de ce que SB'Music trouve avec le nom du style.
    const tracks = await tracksNamed(g.query, true, false).catch((e) => { error = e; return []; });
    received += tracks.length;
    kept = await Promise.all(genres.groupsOf(tracks).map(async ({ name, songs }) => ({ artist: { id: `name:${name}`, name, image: await artistPhoto(name) }, songs })));
  }
  if (!kept.length) {
    if (error) throw error;
    const { version } = await fetch('/config.json').then((r) => r.json()).catch(() => ({}));
    throw new Error(`SB’Music n’a trouvé aucun titre pour ce style. Réessaie plus tard. (${lists.length} playlists, ${found.length} artistes, ${received} titres reçus, version ${version || '?'})`);
  }
  return { artists: kept.map((x) => x.artist), tracks: genres.mixOf(kept.map((x) => x.songs)) };
}

/** Dernières sorties de ces artistes (noms), d'après Deezer. */
export async function releases(names, day) {
  const lists = await Promise.all(names.map(async (raw) => {
    const artist = n.cleanName(raw), known = await deezerArtist(artist);
    return { artist, albums: (known && (await deezer(`/artist-albums?id=${known.id}`))?.data) || [] };
  }));
  return homerows.releasesOf(lists, day);
}

export const topSongs = async () => homerows.topSongs(await deezerList(`/style-songs?id=${homerows.TOP_LIST}`));
const readyPages = new Map();
/** Titres Deezer d'une playlist toute prête, gardés jusqu'au lendemain. */
export function readySongs(r, day) {
  const key = `${r.id}:${day}`;
  if (!readyPages.has(key)) readyPages.set(key, readReady(r, day).catch((e) => { readyPages.delete(key); throw e; }));
  return readyPages.get(key);
}
async function readReady(r, day) {
  const songs = async (id) => homerows.topSongs(await deezerList(`/style-songs?id=${id}`), 100);
  let list = await songs(r.deezer);
  if (!list.length) {
    // Playlist supprimée par Deezer : une autre du même nom.
    const [other] = genres.listsFor(await deezerList(`/style-lists?q=${enc(r.name)}`), r.name);
    if (other) list = await songs(other);
  }
  if (!list.length) throw new Error('Cette playlist ne répond pas. Réessaie plus tard.');
  return ordered(r, list, day);
}
const topFound = new Map();
const topKey = (s) => `${s.title}|${s.artist}`;
/** Ce titre sur SB'Music, null si absent. Un titre pas trouvé n'est pas retenu : il sera cherché de nouveau au prochain appui. */
export async function findSong(s, urgent) {
  const key = topKey(s);
  if (topFound.has(key)) return topFound.get(key);
  for (const q of homerows.songQueries(s)) {
    const t = homerows.findSong(s, await tracksNamed(q, urgent, urgent));
    if (t) { topFound.set(key, t); return t; }
  }
  return null;
}
/** Les titres du top à partir de `i`, trouvés sur SB'Music (null si absent). Le premier passe devant les pages, et son erreur est rendue. */
export function findTop(songs, i) {
  return Promise.all(songs.slice(i, i + homerows.topCount(quota.free())).map(async (s, k) => {
    try { return await findSong(s, !k); } catch (e) { if (!k) throw e; return null; }
  }));
}
export const topId = (s) => topFound.get(topKey(s))?.id || null;

export const newReleases = async () => n.items(await call('/browse/new-releases'), ['albums']).map(n.album).filter((a) => a.id);
export const relatedArtists = async (id) => n.items(await call(`/artists/${enc(id)}/related-artists`), ['artists']).map(n.artist);
export const artistTopTracks = async (id) => tracksOf(await call(`/artists/${enc(id)}/top-tracks`));
export const topTracks = async () => tracksOf(await call('/me/top/tracks'));
export const topArtists = async () => n.items(await call('/me/top/artists'), ['artists']).map(n.artist).filter((a) => a.id);

export async function recommendations(seedTracks, seedArtists, limit) {
  const p = [];
  if (seedTracks.length) p.push(`seed_tracks=${seedTracks.slice(0, 3).map(enc).join(',')}`);
  if (seedArtists.length) p.push(`seed_artists=${seedArtists.slice(0, 2).map(enc).join(',')}`);
  const no = log.disliked();
  for (const q of [[...p, `limit=${limit}`].join('&'), `limit=${limit}`]) {
    const v = await quiet(call(`/recommendations?${q}`), null);
    const list = uniq(n.items(v, ['tracks', 'recommendations']).map(n.track).filter((t) => t.id && !no.has(t.id)));
    if (list.length) return hydrate(list);
  }
  return [];
}

/* ---------- Bibliothèque ---------- */

export const me = async () => n.user(await call('/me'));
export const likedTracks = async () => hydrate((await allPages('/me/tracks', ['tracks'])).map(n.track).filter((t) => t.id));
export const savedAlbums = async () => (await allPages('/me/albums', ['albums'])).map((v) => n.album(n.unwrap(v, 'album'))).filter((a) => a.id);

export async function recentlyPlayed() {
  const v = await quiet(call('/me/player/recently-played?limit=50'), null);
  return uniq([...log.history(), ...(await tracksOf(v))]);
}

async function firstWorking(variants) {
  let error;
  for (const v of variants) {
    try { return await v(); } catch (e) {
      if (!FORMAT.has(e.status)) throw e;
      error ??= e;
    }
  }
  throw error;
}

const save = (kind) => (ids, on) => {
  const m = on ? 'PUT' : 'DELETE';
  const q = ids.map(enc).join(',');
  return firstWorking([
    () => call(`/me/${kind}?ids=${q}`, m, { ids }),
    () => call(`/me/${kind}?ids=${q}`, m),
    () => call(`/me/${kind}`, m, { ids }),
    async () => { for (const id of ids) await call(`/me/${kind}/${enc(id)}`, m); },
  ]);
};
export const setLiked = save('tracks');
export const setAlbumSaved = save('albums');
export const areLiked = async (ids) => n.booleans(await call(`/me/tracks/contains?ids=${ids.map(enc).join(',')}`), ids);

export async function followedArtists() {
  const mine = log.follows();
  const list = await allPages('/me/following?type=artist', ['artists']).catch((e) => { if (!mine.length) throw e; return []; });
  return [...mine, ...list.map((v) => n.artist(n.unwrap(v, 'artist'))).filter((a) => a.id)];
}

export async function setFollowing(artist, on) {
  if (artist.id.startsWith('name:')) return log.add('follow', { artist: { name: artist.name, ...(artist.image ? { image: artist.image } : {}) }, on });
  const m = on ? 'PUT' : 'DELETE';
  return firstWorking([
    () => call(`/me/following?type=artist&ids=${enc(artist.id)}`, m),
    () => call('/me/following?type=artist', m, { ids: [artist.id] }),
  ]);
}

/* ---------- Playlists ---------- */

export const myPlaylists = async () => uniq((await allPages('/me/playlists', ['playlists'])).map(n.playlist)).filter((p) => p.id && !log.isHidden(p.id));

export async function playlist(id) {
  const res = await call(`/playlists/${enc(id)}`);
  const p = n.unwrap(res, 'playlist');
  let list = n.items(p?.tracks, ['tracks']);
  if (!list.length) list = n.items(res, ['tracks']);
  // Les titres inclus ne sont qu'une première page.
  const total = p?.tracks?.total ?? p?.total_tracks ?? p?.track_count;
  if (list.length >= 20 && (total === undefined || total > list.length)) {
    const more = await quiet(allPages(`/playlists/${enc(id)}/tracks`, ['tracks'], { tracks: list, total }), []);
    if (more.length > list.length) list = more;
  }
  return { playlist: { ...n.playlist(p), id }, tracks: await hydrate(list.map(n.track).filter((t) => t.id)) };
}

export async function createPlaylist(name) {
  const p = n.playlist(n.unwrap(await call('/me/playlists', 'POST', { name, public: false }), 'playlist'));
  return { ...p, name };
}
export const renamePlaylist = (id, name) => call(`/playlists/${enc(id)}`, 'PUT', { name });
export const removeFromPlaylist = (id, trackId) => call(`/playlists/${enc(id)}/tracks/${enc(trackId)}`, 'DELETE');

/** Ajoute un titre ou une liste. Le corps attendu n'est pas documenté : on essaie plusieurs formats. */
export function addToPlaylist(id, trackIds) {
  const ids = [trackIds].flat();
  const add = (body) => call(`/playlists/${enc(id)}/tracks`, 'POST', body);
  const all = (body) => () => add(body);
  const each = (body) => async () => { for (const t of ids) await add(body(t)); };
  return firstWorking([
    all({ ids }), each((t) => ({ trackId: t })), each((t) => ({ track_id: t })), all({ trackIds: ids }), all({ track_ids: ids }),
    all({ tracks: ids }), all({ tracks: ids.map((t) => ({ id: t })) }), each((t) => ({ id: t })),
  ]);
}

/** Aucune route de suppression n'est documentée. Rend `false` si la playlist est seulement vidée et masquée. */
export async function deletePlaylist(id) {
  const e = enc(id);
  let deleted = false;
  for (const [path, body] of [[`/playlists/${e}`], [`/me/playlists/${e}`], [`/me/playlists?ids=${e}`], ['/me/playlists', { ids: [id] }], [`/playlists/${e}/followers`]]) {
    try { await call(path, 'DELETE', body); deleted = true; break; } catch (x) {
      if (x.status === 0 || x.status === 401 || x.status === 429 || (x.status >= 500 && x.status !== 501)) throw x;
    }
  }
  if (!deleted) await quiet(call(`/playlists/${e}/tracks`, 'PUT', { ids: [] }), null);
  await log.add('hide', { playlist: { id }, on: true });
  return deleted;
}
