// Date de sortie d'un titre. SB'Music n'en donne pas : elle vient du catalogue public Deezer.
// Mêmes règles que pc/src/api/released.rs et api/Released.kt : les modifier ensemble.
import { cleanTitle, norm } from './lyrics.js';
import { splitArtists } from './normalize.js';
import { niceDate } from './onair.js';

/** Un titre ressort sur des compilations : on lit la date de quelques versions et on garde la première. */
const VERSIONS = 4;
const cache = new Map();

/** « 2011-10-28 », ou '' si le titre est introuvable. Une erreur = réseau ou Deezer en panne. */
export async function releasedOn(t) {
  if (cache.has(t.id)) return cache.get(t.id);
  const artist = splitArtists(t.artist)[0] ?? t.artist;
  const found = await get(`/song-search?q=${encodeURIComponent(`${artist} ${cleanTitle(t.title)}`)}`);
  // Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data ».
  if (!Array.isArray(found?.data)) throw new Error('Deezer n’a pas répondu');
  const songs = await Promise.all(versions(found.data, t).map((id) => get(`/song?id=${id}`)));
  if (songs.some((s) => !s?.id)) throw new Error('Deezer n’a pas répondu');
  const date = earliest(songs.map((s) => s.release_date));
  if (cache.size >= 200) cache.clear();
  cache.set(t.id, date);
  return date;
}

async function get(path) {
  const res = await fetch(path, { signal: AbortSignal.timeout(6000) });
  if (!res.ok) throw new Error(`Date de sortie : réponse ${res.status}`);
  return res.json();
}

/** Les numéros Deezer de ce titre : même titre, même artiste, un seul par album. Un remix n'est pas l'original. */
export function versions(list, t) {
  const title = norm(cleanTitle(t.title)), artists = splitArtists(t.artist).map(norm), albums = new Set();
  return list
    .filter((x) => x?.id && norm(cleanTitle(x.title || '')) === title && splitArtists(x.artist?.name || '').some((a) => artists.includes(norm(a))))
    .filter((x) => !albums.has(x.album?.id) && albums.add(x.album?.id))
    .slice(0, VERSIONS).map((x) => x.id);
}

/** La plus ancienne des dates, sans celles que Deezer ne connaît pas (« 0000-00-00 »). */
export const earliest = (dates) => dates.filter((d) => /^(19|20)\d\d-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/.test(d || '')).sort()[0] || '';

/** « 2014 », ou « 12 déc. 2026 » s'il est sorti cette année. '' sans date. */
export function outText(date, year = new Date().getFullYear()) {
  return Number(date.slice(0, 4)) < year ? date.slice(0, 4) : niceDate(date);
}
