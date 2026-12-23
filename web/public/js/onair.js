// Radios en direct et podcasts, comme pc/src/onair.rs et onair/OnAir.kt. Une station ou un épisode
// circule comme un titre dont l'id a un préfixe et qui porte l'adresse du son (`url`). Tout ce qui
// touche aux titres SB'Music (recommandations, likes, playlists, fondu) doit les laisser de côté.
import * as log from './log.js';
import { settings } from './store.js';

const RADIO = 'radio:', PODCAST = 'podcast:', SHOW = 'show:';
const MAX_PROGRESS = 300;

export const isRadio = (t) => !!t?.id?.startsWith(RADIO);
export const isPodcast = (t) => !!t?.id?.startsWith(PODCAST);
export const isOnAir = (t) => isRadio(t) || isPodcast(t);
export const glyph = (t) => (isRadio(t) ? 'radio' : isPodcast(t) ? 'podcast' : 'note');

/** Genres de radios : nom affiché, étiquette de l'annuaire. */
export const RADIO_GENRES = [['Tout', ''], ['Pop', 'pop'], ['Rock', 'rock'], ['Rap', 'hip hop'], ['Électro', 'electro'],
  ['Jazz', 'jazz'], ['Classique', 'classical'], ['Infos', 'news'], ['Années 80', '80s']];
/** Catégories de podcasts : nom affiché, numéro chez Apple. */
export const PODCAST_GENRES = [['Tout', 0], ['Humour', 1303], ['Infos', 1489], ['Société', 1324], ['Histoire', 1487],
  ['True crime', 1488], ['Sport', 1545], ['Science', 1533], ['Tech', 1318]];

/* ---------- Annuaires, par notre serveur ---------- */

async function read(path, query) {
  let res;
  try { res = await fetch(`/onair/${path}?${new URLSearchParams(query)}`, { signal: AbortSignal.timeout(45_000) }); } catch { throw new Error('Pas de réponse. Vérifie ta connexion.'); }
  const body = await res.json().catch(() => null);
  if (!res.ok || !body) throw new Error(body?.error || `Erreur ${res.status}`);
  return body;
}
export const stations = (tag) => read('stations', { tag });
export const searchStations = (q) => read('stations', { q });
export const topShows = (genre) => read('shows', genre ? { genre } : {});
export const searchShows = (q) => read('shows', { q });
export const show = (id) => read('show', { id });
/** Titre qui passe à l'antenne, si la radio le donne. */
export const titleOf = async (t) => (await read('title', { url: t.url })).title;

/* ---------- Stations et podcasts ---------- */

// `artist` laisse la place au titre qui passe à l'antenne ; `album` reste.
export const stationTrack = (s) => ({ id: RADIO + s.id, title: s.name, artist: s.about || '', album: s.about || '', thumbnail: s.image || null, url: s.url });
export const stationOf = (t) => ({ id: t.id.slice(RADIO.length), name: t.title, url: t.url, image: t.thumbnail || null, about: t.album || '' });
/** Le podcast d'un épisode. */
export const showOf = (t) => ({ id: (t.albumId || '').slice(SHOW.length), name: t.album || '', author: '', image: t.thumbnail || null });

export const keep = (s, on) => log.add('station', { station: { id: s.id, name: s.name, url: s.url, image: s.image || null, about: s.about || '' }, on });
export const follow = (s, on) => log.add('show', { show: { id: s.id, name: s.name, author: s.author || '', image: s.image || null }, on });
/** Le cœur du lecteur : garder la radio, ou suivre le podcast. */
export const like = (t, on) => (isRadio(t) ? keep(stationOf(t), on) : follow(showOf(t), on));

/** Adresse à donner à la balise audio. Un épisode est lu chez son hébergeur, ou par notre serveur si ça échoue. */
export function source(t, relayed) {
  if (isPodcast(t) && !relayed && t.url.startsWith('https:')) return t.url;
  return `/stream/onair/${isRadio(t) ? 'radio' : 'episode'}?url=${encodeURIComponent(t.url)}`;
}

/* ---------- Où tu en es dans chaque épisode, sur cet appareil ---------- */

let progress = settings.get('episodes', {}) || {};
export const isDone = (p) => p.duration > 0 && p.position >= p.duration - 30;
export const progressOf = (id) => progress[id] || null;
/** Épisodes commencés, le plus récent d'abord. */
export const started = () => Object.values(progress).filter((p) => !isDone(p)).sort((a, b) => b.at - a.at).slice(0, 12);

export function note(t, position, duration) {
  const old = progress[t.id];
  if (!isPodcast(t) || position < 5 || (old && Math.abs(old.position - position) < 1)) return;
  progress[t.id] = { track: log.trackJson(t), position, duration, at: Date.now() };
  const all = Object.values(progress);
  if (all.length > MAX_PROGRESS) delete progress[all.reduce((a, b) => (b.at < a.at ? b : a)).track.id];
  settings.set('episodes', progress);
}
/** Là où tu l'as laissé, ou au début s'il est fini. */
export const resumeAt = (id) => { const p = progress[id]; return p && !isDone(p) ? Math.max(0, p.position - 2) : 0; };
export function forget() { progress = {}; settings.set('episodes', null); }

/* ---------- Textes ---------- */

export function minutes(secs) {
  const m = Math.max(1, Math.round(secs / 60));
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')}`;
}
const MONTHS = ['janv.', 'févr.', 'mars', 'avr.', 'mai', 'juin', 'juil.', 'août', 'sept.', 'oct.', 'nov.', 'déc.'];
/** « 23 déc. 2026 » */
export function niceDate(iso) {
  const [y, m, d] = (iso || '').split('-').map(Number);
  return d && MONTHS[m - 1] ? `${d} ${MONTHS[m - 1]} ${y}` : '';
}
