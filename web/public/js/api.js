// API SB'Music v1. Mêmes appels et mêmes replis que pc/src/api/mod.rs.
import * as auth from './auth.js';
import * as log from './log.js';
import * as n from './normalize.js';

const BASE = 'https://sb-music.com/api/v1';
const enc = encodeURIComponent;
const FORMAT = new Set([400, 404, 405, 415, 422]);
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const uniq = (list, key = (x) => x.id) => n.uniqBy(list, key);

export class ApiError extends Error {
  constructor(status, message) { super(message); this.status = status; }
}

/** Appel authentifié. 401 : rafraîchit puis réessaie ; 429 : attend Retry-After puis réessaie. */
export async function call(path, method = 'GET', body, retry = true) {
  const token = await auth.token();
  if (!token) throw new ApiError(401, 'Non connecté');
  let res;
  try {
    res = await fetch('/sb/api' + path, {
      method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Accept: 'application/json', Authorization: `Bearer ${token}`, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) },
    });
  } catch { throw new ApiError(0, navigator.onLine ? 'Connexion impossible, réessaie.' : 'Tu es hors ligne.'); }
  if (res.status === 401 && retry && (await auth.refresh(token))) return call(path, method, body, false);
  if (res.status === 429 && retry) {
    await sleep(Math.min(30, Math.max(1, Number(res.headers.get('Retry-After')) || 5)) * 1000);
    return call(path, method, body, false);
  }
  const text = await res.text();
  let v = null;
  try { v = JSON.parse(text); } catch { /* corps vide ou texte */ }
  if (!res.ok) {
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
  const tracks = raw.map(n.track).filter((t) => t.id).map((t) => ({ ...t, album: t.album || album.title, albumId: t.albumId || album.id, thumbnail: t.thumbnail || album.image, artist: t.artist || album.artist || '' }));
  return { album, tracks };
}

/** Page album ; si l'id est en fait celui d'un titre (404), ouvre son album ou le titre seul. */
export async function album(id) {
  try { return await albumById(id); } catch (e) {
    if (e.status !== 404) throw e;
    const v = await quiet(call(`/tracks/${enc(id)}`), null);
    if (!v) throw e;
    const t = { ...n.track(n.unwrap(v, 'track')), id };
    if (t.albumId && t.albumId !== id) { const p = await quiet(albumById(t.albumId), null); if (p) return p; }
    return { album: { id, title: t.album || t.title, artist: t.artist, image: t.thumbnail }, tracks: [t] };
  }
}

export async function artist(id) {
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
  if (real) { const p = await quiet(artist(real.id), null); if (p) return p; }
  const has = (s) => n.splitArtists(s || '').some(same);
  const tracks = uniq(r.tracks.filter((t) => has(t.artist)));
  const albums = uniq([
    ...r.albums.filter((a) => has(a.artist)),
    ...tracks.filter((t) => t.albumId && t.album).map((t) => ({ id: t.albumId, title: t.album, artist: name, image: t.thumbnail })),
  ]);
  const others = tracks.flatMap((t) => n.splitArtists(t.artist)).filter((s) => !same(s));
  const related = uniq(others.map((s) => ({ id: `name:${s}`, name: s, image: null })), (a) => a.id.toLowerCase());
  const image = real?.image || (await quiet(artistPhoto(name), null)) || tracks.find((t) => t.thumbnail)?.thumbnail || null;
  return { artist: { id: `name:${name}`, name, image }, tracks, albums, related };
}

/** Photo tirée du catalogue public de Deezer, seulement si le nom correspond exactement. */
async function artistPhoto(name) {
  const res = await fetch(`/artist-photo?q=${enc(name)}`);
  const v = await res.json();
  const url = v.data?.find((a) => a.name?.trim().toLowerCase() === name.toLowerCase())?.picture_xl;
  return url && !url.includes('/artist//') ? url : null;
}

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

/** Le corps attendu n'est pas documenté : on essaie plusieurs formats. */
export function addToPlaylist(id, trackId) {
  const add = (body) => () => call(`/playlists/${enc(id)}/tracks`, 'POST', body);
  return firstWorking([
    { ids: [trackId] }, { trackId }, { track_id: trackId }, { trackIds: [trackId] }, { track_ids: [trackId] },
    { tracks: [trackId] }, { tracks: [{ id: trackId }] }, { id: trackId },
  ].map(add));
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
