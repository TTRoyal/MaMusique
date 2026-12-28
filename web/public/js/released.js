// Date de sortie d'un titre. SB'Music n'en donne pas : elle vient du catalogue public Deezer.
// Mêmes règles que pc/src/api/released.rs et api/Released.kt : les modifier ensemble.
import * as log from './log.js';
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
  if (date) fresh[t.id] = date;
  keep({ [t.id]: date });
  return date;
}

/** « 2014 » pour un titre d'une liste, '' tant que sa date n'est pas connue. */
export const knownText = (t) => outText(cache.get(t.id) || '');

function keep(dates) {
  for (const [id, date] of Object.entries(dates)) {
    if (cache.size >= KEPT) cache.delete(cache.keys().next().value);
    cache.set(id, date);
  }
  if (Object.values(dates).some(Boolean)) settings.set('released', [...cache].filter(([, d]) => d));
}

/** Deezer accepte 50 demandes toutes les 5 s : on part tout de suite, et on n'attend qu'au bout de 40 (le reste sert aux photos). */
const BURST = 40, WINDOW = 5000;
const sent = [];
let gate = Promise.resolve();
export const turn = () => gate = gate.then(async () => {
  const rest = sent.length < BURST ? 0 : sent.shift() + WINDOW - Date.now();
  if (rest > 0) await sleep(rest);
  sent.push(Date.now());
});
const sleep = (ms) => new Promise((go) => setTimeout(go, ms));

/** Titres cherchés en même temps, et attente après une panne. */
const TOGETHER = 8, AFTER_FAIL = 5000;
let wanted = [], working = 0, looking = Promise.resolve();
const busy = new Set(), asked = new Set();
/** Dates trouvées ici, pas encore envoyées au serveur. */
let fresh = {};

/**
 * Dates des titres à l'écran (`tracks`) : celles que le serveur connaît déjà, pour toute la liste (`all`), puis Deezer.
 * Un nouvel appel remplace la liste : ce qui n'est plus affiché n'est plus demandé.
 */
export function want(tracks, all, onFound, afterFail = AFTER_FAIL) {
  const missing = (t) => !cache.has(t.id) && !isOnAir(t);
  wanted = tracks.filter(missing);
  if (!wanted.length) return;
  const ask = [...new Set([...wanted, ...all].filter((t) => missing(t) && !asked.has(t.id)).map((t) => t.id))].slice(0, 1500);
  if (ask.length) {
    for (const id of ask) asked.add(id);
    looking = share({ ask }).then((dates) => { if (Object.keys(dates).length) { keep(dates); onFound(); } });
  }
  looking.then(() => { for (let n = Math.min(TOGETHER - working, wanted.length); n > 0; n--) work(onFound, afterFail); });
}

async function work(onFound, afterFail) {
  working++;
  while (wanted.length) {
    const t = wanted.shift();
    if (cache.has(t.id) || busy.has(t.id)) continue;
    busy.add(t.id);
    const ok = await releasedOn(t).then(() => true, () => false);
    if (ok) onFound(); else { wanted = []; await sleep(afterFail); }
    busy.delete(t.id);
  }
  if (!--working && Object.keys(fresh).length) { const found = fresh; fresh = {}; share({ found }); }
}

/** Dates communes à tes appareils. Sans serveur, chacun cherche les siennes. */
async function share(body) {
  try {
    const res = await log.server('/v1/released', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body), signal: AbortSignal.timeout(3000) });
    return (await res.json()).dates || {};
  } catch (e) { console.warn('dates de sortie', e); return {}; }
}

async function get(path) {
  await turn();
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
