// La doc SB'Music ne décrit que la réponse de /search : on accepte plusieurs formes courantes.
// Mêmes règles que pc/src/api/normalize.rs.

export const UNTITLED = 'Sans titre';
const isObj = (v) => !!v && typeof v === 'object' && !Array.isArray(v);
/** Titre d'un album dont SB'Music ne donne pas le nom. */
export const UNNAMED_ALBUM = 'Album';
/** Un texte vide compte comme absent : SB'Music envoie parfois `"title": ""`. */
const given = (v) => v !== undefined && v !== null && !(typeof v === 'string' && !v.trim());
const first = (o, keys) => { for (const k of keys) if (given(o?.[k])) return o[k]; };
const str = (v) => (typeof v === 'string' || typeof v === 'number' ? String(v) : null);
const num = (v) => { const n = typeof v === 'number' ? v : typeof v === 'string' && v.trim() ? Number(v) : NaN; return Number.isFinite(n) ? n : null; };

function name(v) {
  if (Array.isArray(v)) return v.map(name).filter((s) => s?.trim()).join(', ') || null;
  return isObj(v) ? str(first(v, ['name', 'title'])) : given(v) ? str(v) : null;
}

function largest(list) {
  const dim = (e) => (num(e?.width) || 0) * (num(e?.height) || 0);
  return list.some((e) => dim(e) > 0) ? list.reduce((a, b) => (dim(b) >= dim(a) ? b : a)) : list.at(-1);
}

const IMAGE_KEYS = ['image_xl', 'cover_xl', 'image_large', 'cover_large', 'thumbnail_large', 'cover_big', 'artwork_large', 'image_big',
  'thumbnail', 'image', 'cover', 'artwork', 'picture', 'avatar'];
function image(o) {
  let img = first(o, IMAGE_KEYS) ?? first(o, ['images', 'thumbnails']);
  if (Array.isArray(img)) img = largest(img);
  const url = isObj(img) ? str(img.url) : str(img);
  return url && /^https?:/i.test(url) ? url.replace(/^http:/i, 'https:') : null;
}

const id = (o) => str(first(o, ['id', '_id'])) || '';

export function items(res, keys = []) {
  if (Array.isArray(res)) return res;
  if (!isObj(res)) return [];
  for (const k of [...keys, 'items', 'data', 'results']) {
    if (Array.isArray(res[k])) return res[k];
    if (isObj(res[k]) && Array.isArray(res[k].items)) return res[k].items;
  }
  return [];
}

export const unwrap = (res, key) => res?.[key] ?? res;

export function track(raw) {
  const inner = first(raw, ['track', 'song', 'item', 'media']);
  const o = isObj(inner) ? inner : raw;
  let duration = num(first(o, ['duration', 'duration_s'])) ?? (num(o?.duration_ms) !== null ? num(o.duration_ms) / 1000 : null);
  if (duration > 10_000) duration /= 1000;
  const album = o?.album;
  return {
    id: str(first(raw, ['track_id', 'trackId', 'song_id', 'songId'])) || str(raw?.track) || str(first(o, ['track_id', 'trackId'])) || id(o),
    title: name(first(o, ['title', 'name', 'track_name', 'trackName'])) || UNTITLED,
    artist: name(first(o, ['artist', 'artists', 'artist_name', 'artistName'])) || '',
    artistId: str(o?.artistId) || str(o?.artist?.id) || str(o?.artists?.[0]?.id) || null,
    album: name(album),
    albumId: str(o?.albumId) || str(album?.id) || null,
    duration,
    thumbnail: image(o) || (isObj(album) ? image(album) : null),
  };
}

export const artist = (o) => ({ id: id(o), name: name(first(o, ['name', 'title'])) || 'Artiste', image: image(o) });

const KINDS = { single: 'Single', ep: 'EP', compilation: 'Compilation' };

export function album(o) {
  const year = str(first(o, ['year', 'release_date', 'releaseDate', 'released_at', 'date']))?.slice(0, 4);
  return {
    id: id(o), title: name(first(o, ['title', 'name'])) || UNNAMED_ALBUM, artist: name(first(o, ['artist', 'artists'])),
    artistId: str(o?.artistId) || str(o?.artist?.id) || str(o?.artists?.[0]?.id) || null,
    image: image(o), year: /^\d{4}$/.test(year || '') ? year : null,
    kind: KINDS[str(first(o, ['album_type', 'albumType', 'type']))?.toLowerCase()] || 'Album',
  };
}

/** Titre affiché d'un album : s'il n'a pas de nom, celui déjà connu à l'ouverture, sinon celui de son seul titre. */
export function albumTitle(title, known, tracks) {
  if (title !== UNNAMED_ALBUM) return title;
  return known?.trim() || (tracks.length === 1 && tracks[0].title) || title;
}

export function playlist(o) {
  const count = num(first(o, ['tracks_count', 'trackCount'])) ?? num(o?.tracks?.total) ?? (Array.isArray(o?.tracks) ? o.tracks.length : null);
  return { id: id(o), name: name(first(o, ['name', 'title'])) || 'Playlist', image: image(o), count: count || null };
}

export function user(raw) {
  const u = unwrap(raw, 'user');
  return { id: id(u), name: name(first(u, ['name', 'username', 'display_name'])) || '', image: image(u) };
}

export function searchResults(res) {
  let root = res;
  for (const k of ['data', 'results', 'result', 'search']) if (isObj(root?.[k])) root = root[k];
  const pick = (...keys) => { for (const k of keys) { const l = items(root?.[k]); if (l.length) return l; } return []; };
  const out = { tracks: pick('tracks', 'track', 'songs').map(track), artists: pick('artists', 'artist').map(artist), albums: pick('albums', 'album').map(album) };
  if (!out.tracks.length && !out.artists.length && !out.albums.length) {
    for (const el of items(root, ['hits'])) {
      const kind = (str(first(el, ['type', 'kind', 'object', '_type'])) || 'track').toLowerCase().replace(/s$/, '');
      if (kind === 'artist') out.artists.push(artist(el));
      else if (kind === 'album') out.albums.push(album(el));
      else if (kind === 'track' || kind === 'song') out.tracks.push(track(el));
    }
  }
  for (const k of ['tracks', 'artists', 'albums']) out[k] = out[k].filter((x) => x.id);
  return out;
}

export function booleans(res, ids) {
  if (Array.isArray(res)) return res.map((v) => v === true);
  return ids.map((i) => res?.[i] === true);
}

/** Version haute résolution d'une pochette, selon les adresses des hébergeurs connus. */
export function hiRes(url) {
  return url
    .replace(/=w\d+-h\d+/, '=w1200-h1200').replace(/=s\d+(?=-|$)/, '=s1200')
    .replace(/\/(mq|hq|sd)?default\./, '/maxresdefault.')
    .replace(/ab67616d0000(4851|1e02)/, 'ab67616d0000b273');
}

/* ---------- Noms d'artistes ---------- */

export const SEPARATOR = / feat\.? | ft\.? | featuring | & |, | x | avec |\(feat\.? /gi;
/** Retire les séparateurs laissés au début ou à la fin (« A, & B » donnait « A, »). */
export const cleanName = (s) => s.replace(/^[\s,;&+/()·–-]+|[\s,;&+/()·–-]+$/g, '');
export const splitArtists = (s) => s.split(new RegExp(SEPARATOR.source, 'i')).map(cleanName).filter(Boolean);
export const mainArtist = (t) => (splitArtists(t.artist)[0] ?? t.artist).toLowerCase();

/**
 * « Récemment écoutés » : ce qui a démarré ici (`started`), réuni avec les écoutes du journal, qui
 * contient aussi celles des autres appareils. Mêmes règles que pc/src/player/history.rs.
 */
export function recentTracks(started, listens, max = 100) {
  // Le journal note la fin de l'écoute : on revient à son début.
  const all = [...started, ...listens.map((e) => ({ track: e.track, at: e.at - (e.played || 0) * 1000 }))]
    .filter((e) => e.track?.id).sort((a, b) => b.at - a.at);
  return uniqBy(all.map((e) => ({ title: '', artist: '', ...e.track })), (t) => t.id).slice(0, max);
}

export const uniqBy = (list, key) => { const seen = new Set(); return list.filter((x) => { const k = key(x); return !seen.has(k) && seen.add(k); }); };
