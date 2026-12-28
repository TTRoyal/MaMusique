// Date de sortie d'un titre. SB'Music n'en donne pas : elle vient du catalogue public Deezer.
// Mêmes règles que pc/src/api/released.rs et api/Released.kt : les modifier ensemble.
import { cleanTitle, norm } from './lyrics.js';
import { splitArtists } from './normalize.js';
import { isOnAir, niceDate } from './onair.js';
import { settings } from './store.js';

/** Un titre ressort sur des compilations : on lit la date de quelques versions et on garde la première. */
const VERSIONS = 4;
/** Dates gardées d'une visite à l'autre. Un titre introuvable ('') sera redemandé à la prochaine : Deezer peut l'ajouter. */
const KEPT = 3000;
const cache = new Map(settings.get('released', []));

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
  if (cache.size >= KEPT) cache.delete(cache.keys().next().value);
  cache.set(t.id, date);
  if (date) settings.set('released', [...cache].filter(([, d]) => d));
  return date;
}

/** « 2014 » pour un titre d'une liste, '' tant que sa date n'est pas connue. */
export const knownText = (t) => outText(cache.get(t.id) || '');

/** Deezer limite les demandes (50 toutes les 5 s, un titre en coûte 5 au plus) : un titre à la fois, avec une pause ; bien plus longue après une panne. */
const PAUSE = 700, AFTER_FAIL = 20_000;
let wanted = [], busy = false;

/** Cherche les dates des titres à l'écran. Un nouvel appel remplace la liste : ce qui n'est plus affiché n'est plus demandé. */
export async function want(tracks, onFound, pause = PAUSE, afterFail = AFTER_FAIL) {
  wanted = tracks.filter((t) => !cache.has(t.id) && !isOnAir(t));
  if (busy) return;
  busy = true;
  while (wanted.length) {
    const t = wanted.shift();
    if (cache.has(t.id)) continue;
    const ok = await releasedOn(t).then(() => true, () => false);
    if (ok) onFound();
    await new Promise((go) => setTimeout(go, ok ? pause : afterFail));
  }
  busy = false;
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
