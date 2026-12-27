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
export const stationTrack = (s) => ({ id: RADIO + s.id, title: s.name, artist: s.about || '', album: s.about || '', thumbnail: logo(s.name, s.image), url: s.url });
export const stationOf = (t) => ({ id: t.id.slice(RADIO.length), name: t.title, url: t.url, image: t.thumbnail || null, about: t.album || '' });
/** Le podcast d'un épisode. */
export const showOf = (t) => ({ id: (t.albumId || '').slice(SHOW.length), name: t.album || '', author: '', image: t.thumbnail || null });

export const keep = (s, on) => log.add('station', { station: { id: s.id, name: s.name, url: s.url, image: s.image || null, about: s.about || '' }, on });
export const follow = (s, on) => log.add('show', { show: { id: s.id, name: s.name, author: s.author || '', image: s.image || null }, on });
/** Le cœur du lecteur : garder la radio, ou suivre le podcast. */
export const like = (t, on) => (isRadio(t) ? keep(stationOf(t), on) : follow(showOf(t), on));

/* ---------- Logos : l'annuaire n'a souvent qu'une petite icône ---------- */

let logos = [];
/** À lire avant d'afficher : `texte` est le contenu de /radios/logos.txt. */
export function setLogos(text) {
  logos = text.split('\n').filter((l) => l && !l.startsWith('#')).flatMap((l) => {
    const names = l.trim().split(/\s+/), url = names.pop();
    return names.map((n) => ({ exact: n.startsWith('='), name: n.replace('=', ''), url }));
  }).sort((a, b) => b.name.length - a.name.length);
}
export const loadLogos = () => fetch('/radios/logos.txt').then((r) => (r.ok ? r.text() : '')).then(setLogos).catch(() => {});

const plain = (s) => s.normalize('NFD').toLowerCase().replace(/[^a-z0-9]/g, '');
/** Grand logo connu de cette radio, sinon l'image de l'annuaire. Mêmes règles que `logo` dans pc/src/onair.rs. */
export function logo(name, image) {
  // L'annuaire a parfois un logo propre à la webradio, assez grand.
  if (Number(/(\d{2,4})x\1(?!\d)/.exec(image || '')?.[1]) >= 300) return image;
  const key = plain(name);
  for (const k of [key, key.replace(/^(radio|le)/, '')]) {
    const found = logos.find((l) => (l.exact ? k === l.name : k.startsWith(l.name)));
    if (found) return found.url;
  }
  return image || null;
}

/** Adresse à donner à la balise audio. Un épisode est lu chez son hébergeur, ou par notre serveur si ça échoue. */
export function source(t, relayed) {
  if (isPodcast(t) && !relayed && t.url.startsWith('https:')) return t.url;
  return `/stream/onair/${isRadio(t) ? 'radio' : 'episode'}?url=${encodeURIComponent(t.url)}`;
}

/* ---------- Où tu en es dans chaque épisode, partagé entre tes appareils ---------- */

/** Pendant la lecture, les autres appareils sont prévenus à ce rythme (et à chaque pause). */
const SHARE_EVERY = 120_000;
/** `sent` : dernière position connue des autres appareils. */
let progress = settings.get('episodes', {}) || {};
let lastShared = { id: null, at: 0 };
let onMoved = () => {};
/** `fn(id)` : un autre appareil a avancé dans cet épisode. */
export const whenMoved = (fn) => { onMoved = fn; };
export const isDone = (p) => p.duration > 0 && p.position >= p.duration - 30;
export const progressOf = (id) => progress[id] || null;
/** Épisodes commencés, le plus récent d'abord. */
export const started = () => Object.values(progress).filter((p) => !isDone(p)).sort((a, b) => b.at - a.at).slice(0, 12);

function store() {
  const extra = Object.values(progress).sort((a, b) => b.at - a.at).slice(MAX_PROGRESS);
  for (const p of extra) delete progress[p.track.id];
  settings.set('episodes', progress);
}

/** `settled` : pause ou changement, à partager tout de suite. `closing` : la page se ferme. */
export function note(t, position, duration, { settled = false, closing = false } = {}) {
  if (!isPodcast(t) || position < 5) return;
  const old = progress[t.id];
  if (!old || Math.abs(old.position - position) >= (settled ? 0.5 : 3)) {
    progress[t.id] = { track: log.trackJson(t), position, duration, at: Date.now(), sent: old?.sent };
    store();
  }
  if (settled || lastShared.id !== t.id || Date.now() - lastShared.at >= SHARE_EVERY) {
    lastShared = { id: t.id, at: Date.now() };
    share(progress[t.id], { closing, least: settled ? 0.5 : 5 });
  }
}

const tenth = (x) => Math.round(x * 10) / 10;
/** Envoie aux autres appareils où tu en es, s'ils ne le savent pas déjà à `least` secondes près. */
function share(p, { closing = false, least = 5 } = {}) {
  if (Math.abs((p.sent ?? -5) - p.position) < least) return;
  p.sent = p.position;
  settings.set('episodes', progress);
  log.add('episode', { at: p.at, track: p.track, position: tenth(p.position), duration: tenth(p.duration || 0) }, { closing }).catch((e) => console.warn('épisode', e));
}

/** Un autre appareil joue l'épisode `t` et en est là maintenant : plus frais que le journal, qui ne le dit pas en continu. */
export function live(t, position, duration = 0) {
  if (!isPodcast(t) || !(position > 0)) return;
  progress[t.id] = { track: log.trackJson(t), position, duration, at: Date.now(), sent: progress[t.id]?.sent };
  store();
}

/** Reprend du journal ce que les autres appareils ont écouté : la position la plus récente gagne. */
export function receive() {
  const moved = log.episodes().filter((e) => isPodcast(e.track) && e.position >= 0 && (progress[e.track.id]?.at || 0) < e.at);
  if (!moved.length) return;
  for (const { track, position, duration, at } of moved) progress[track.id] = { track, position, duration: duration || 0, at, sent: position };
  store();
  moved.forEach((e) => onMoved(e.track.id));
}

/** Au lancement, une fois le journal lu. */
export function init() {
  receive();
  // Ce qui n'est pas parti : épisodes d'avant le partage, ou page fermée brutalement.
  Object.values(progress).forEach((p) => share(p));
  log.onChange((type) => { if (type === 'episode') receive(); });
}

/** Là où tu l'as laissé, ou au début s'il est fini. */
export const resumeAt = (id) => { const p = progress[id]; return p && !isDone(p) ? p.position : 0; };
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
