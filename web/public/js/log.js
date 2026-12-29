// Journal des écoutes et des choix (« Je n'aime pas », artistes suivis, playlists), au format commun
// décrit dans pc/src/reco/log.rs, partagé avec les autres appareils par le serveur MaMusique.
import * as auth from './auth.js';
import { recentSearches } from './genres.js';
import { cleanName, recentTracks } from './normalize.js';
import { isOutage, outage } from './outage.js';
import { kv, settings, tx } from './store.js';

const KEEP = 3000;
const BATCH = 200;
let listens = [];
/** Pour chaque choix (« type:cible »), son événement le plus récent. */
const choices = new Map();
const changed = new Set();
export const onChange = (fn) => changed.add(fn);

function deviceId() {
  let id = settings.get('device_id');
  if (!id) settings.set('device_id', (id = crypto.randomUUID()));
  return id;
}

function choiceKey(e) {
  switch (e.type) {
    case 'dislike': return e.track?.id && `dislike:${e.track.id}`;
    case 'hide': return e.playlist?.id && `hide:${e.playlist.id}`;
    case 'playlist': return e.playlist?.id && `playlist:${e.playlist.id}`;
    case 'station': return e.station?.id && `station:${e.station.id}`;
    case 'show': return e.show?.id && `show:${e.show.id}`;
    case 'search': return e.search?.id && `search:${e.search.id}`;
    case 'setting': return e.setting?.id && `setting:${e.setting.id}`;
    case 'episode': return e.track?.id && `episode:${e.track.id}`;
    case 'follow': return e.artist?.name && `follow:${cleanName(e.artist.name).toLowerCase()}`;
  }
}

/** Range un événement ; rend vrai s'il change un choix. */
function take(e) {
  if (e.type === 'listen') { if (e.track?.id) listens.push(e); return false; }
  const key = choiceKey(e);
  if (!key) return false;
  const old = choices.get(key);
  // À la même date, le plus grand `uid` gagne : tous les appareils gardent le même.
  if (old && ((old.at || 0) - (e.at || 0) || (old.uid > e.uid ? 1 : -1)) > 0) return false;
  choices.set(key, e);
  return true;
}

export async function init() {
  const all = await tx('events', 'readonly', (s) => s.getAll());
  all.forEach(take);
  listens.sort((a, b) => a.at - b.at);
  const old = listens.splice(0, Math.max(0, listens.length - KEEP));
  // Les positions d'épisode et les recherches remplacées par une plus récente ne servent plus.
  old.push(...all.filter((e) => (e.type === 'episode' || e.type === 'search') && choices.get(choiceKey(e)) !== e));
  if (old.length) await tx('events', 'readwrite', (s) => { old.forEach((e) => s.delete(e.uid)); });
}

/** Un titre tel que le journal, le mix et le lecteur partagé l'écrivent : sans champ vide. */
export const trackJson = (t) => Object.fromEntries(
  ['id', 'title', 'artist', 'artistId', 'album', 'albumId', 'thumbnail', 'duration', 'url'].map((k) => [k, t[k]]).filter(([, v]) => v !== null && v !== undefined && v !== ''));

/** `hold` : gardé ici sans partir, jusqu'à `release`. `closing` : la page se ferme, l'envoi part tout de suite. */
export async function add(type, data, { hold = false, closing = false } = {}) {
  const e = { v: 1, uid: crypto.randomUUID(), device: 'web', deviceId: deviceId(), type, at: Date.now(), ...data };
  const isChoice = take(e);
  // Renvoyé à la prochaine ouverture : le serveur ignore ce qu'il a déjà.
  if (closing) farewell('/v1/sync', { cursor: settings.get('sync_cursor', 0), events: [e] });
  await tx(['events', 'outbox'], 'readwrite', (s, out) => { s.put(e); if (!hold) out.add(e); });
  if (isChoice) changed.forEach((fn) => fn(type));
  wake();
  return e;
}
/** Décalage avec l'heure universelle, en minutes : l'heure qu'il était là où tu étais. */
export const zone = () => -new Date().getTimezoneOffset();
export async function release(uid) {
  const e = await tx('events', 'readonly', (s) => s.get(uid));
  if (e) await tx('outbox', 'readwrite', (s) => s.add(e));
}

export const tastes = () => ({
  listens,
  disliked: disliked(),
  dislikedTracks: [...choices.values()].filter((e) => e.type === 'dislike' && e.on).map((e) => ({ title: '', artist: '', ...e.track })),
});
const active = (type) => [...choices.values()].filter((e) => e.type === type && e.on);
export const disliked = () => new Set(active('dislike').map((e) => e.track.id));
export const isDisliked = (id) => choices.get(`dislike:${id}`)?.on === true;
export const isHidden = (id) => choices.get(`hide:${id}`)?.on === true;
export const follows = () => active('follow').sort((a, b) => b.at - a.at).map((e) => { const name = cleanName(e.artist.name); return { id: `name:${name}`, name, image: e.artist.image || null }; });
export const isFollowed = (name) => choices.get(`follow:${cleanName(name).toLowerCase()}`)?.on === true;
/** Radios gardées et podcasts suivis, le dernier ajouté d'abord. */
export const stations = () => active('station').sort((a, b) => b.at - a.at).map((e) => e.station);
export const shows = () => active('show').sort((a, b) => b.at - a.at).map((e) => e.show);
/** Recherches récentes, tous appareils confondus : `{ id, kind, title, by, image, track }`. */
export const searches = () => recentSearches([...choices.values()].filter((e) => e.type === 'search'));
/** Dernière position connue de chaque épisode de podcast, tous appareils confondus. */
export const episodes = () => [...choices.values()].filter((e) => e.type === 'episode');
export const isKept = (id) => choices.get(`station:${id}`)?.on === true;
export const isSubscribed = (id) => choices.get(`show:${id}`)?.on === true;
/** Réglages communs à tous les appareils : [nom, valeur]. */
export const sharedSettings = () => [...choices.values()].filter((e) => e.type === 'setting').map((e) => [e.setting.id, e.value]);
export const playlistSettings = (id) => choices.get(`playlist:${id}`)?.settings || null;
/** Titres écoutés récemment, ici et sur les autres appareils. */
export const history = () => recentTracks(settings.get('started', []), listens);
/** Un titre démarre ici : l'écoute n'entre au journal qu'à sa fin, et la page peut être fermée avant. */
export function started(track) {
  const others = settings.get('started', []).filter((s) => s.track.id !== track.id);
  settings.set('started', [{ track: trackJson(track), at: Date.now() }, ...others].slice(0, 50));
  changed.forEach((fn) => fn('listen'));
}
/** Oublie que ce titre a démarré ici. */
export function unstart(id) {
  settings.set('started', settings.get('started', []).filter((s) => s.track.id !== id));
  changed.forEach((fn) => fn('listen'));
}

/* ---------- Serveur MaMusique ---------- */

export class ServerError extends Error {
  constructor(status) { super(`Serveur MaMusique : ${status}`); this.status = status; }
}

async function request(path, token, options = {}) {
  let res;
  try { res = await fetch(path, { ...options, headers: { ...options.headers, ...(token ? { Authorization: `Bearer ${token}` } : {}) }, signal: options.signal || AbortSignal.timeout(20_000) }); } catch (e) {
    if (e.name !== 'AbortError') outage.report();
    throw e;
  }
  // Serveur arrêté : DevHub peut répondre 404 à sa place.
  if (isOutage(res.status) || (res.status === 404 && path === '/v1/sync')) outage.report();
  if (!res.ok) throw new ServerError(res.status);
  return res;
}
const post = (body) => ({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });

/** Nom montré dans la liste « Appareils » des autres apps. */
function deviceName() {
  const ua = navigator.userAgent;
  const os = [['Android', /Android/], ['iPhone', /iPhone/], ['iPad', /iPad/], ['Windows', /Windows/], ['Mac', /Mac/], ['Linux', /Linux/]].find(([, re]) => re.test(ua));
  return `Site web${os ? ` (${os[0]})` : ''}`;
}

let session = null;
/** Jeton en mémoire : à la fermeture de la page, il est trop tard pour le lire. */
let known = null;
function renew() {
  return session ??= (async () => {
    const sb = await auth.token();
    if (!sb) throw new ServerError(401);
    const device = { id: deviceId(), name: deviceName() };
    const open = async (kind) => {
      const res = await request('/v1/session', null, post({ sb_access_token: sb, device: { ...device, kind } }));
      settings.set('introduced', `${kind}:${device.name}`);
      return res;
    };
    // Un serveur pas encore à jour ne connaît que « pc » et « android ».
    const res = await open('web').catch((e) => { if (e.status !== 400) throw e; return open('pc'); });
    const { token } = await res.json();
    await kv.set('server', token);
    known = token;
    return token;
  })().finally(() => { session = null; });
}

/** Appel au serveur ; un appareil refusé se reconnecte une fois. */
export async function server(path, options) {
  if (!auth.loggedIn()) throw new ServerError(401);
  const token = (await kv.get('server')) || (await renew());
  known = token;
  try { return await request(path, token, options); } catch (e) {
    if (e.status !== 401) throw e;
    return request(path, await renew(), options);
  }
}

/** Les styles du plus au moins écouté, selon la dernière réponse du serveur. */
export const heardStyles = () => settings.get('heard_styles', []);
/** Tous les styles connus, les plus écoutés devant. */
export const allStyles = () => settings.get('all_styles', []);
let asked = -Infinity;
/** Les redemande, au plus toutes les dix minutes : l'ordre sert à la prochaine ouverture de la page, sans bouger sous le doigt. */
export async function askStyles() {
  if (performance.now() - asked < 600_000) return;
  asked = performance.now();
  try {
    const { styles, all } = await (await server('/v1/styles', { signal: AbortSignal.timeout(20_000) })).json();
    if (Array.isArray(styles)) settings.set('heard_styles', styles);
    if (Array.isArray(all)) settings.set('all_styles', all);
  } catch (e) { asked = -Infinity; console.warn('styles', e); }
}

/** Le serveur garde le type et le nom donnés à la connexion : on se reconnecte s'ils ont changé. */
export async function introduce() {
  if (auth.loggedIn() && settings.get('introduced') !== `web:${deviceName()}`) await renew();
}

/** Dernier envoi, pendant que la page se ferme. */
export function farewell(path, body) {
  if (known) fetch(path, { ...post(body), headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${known}` }, keepalive: true }).catch(() => {});
}

let before = async () => {};
/** À faire avant chaque synchro (photos dont dépendent des événements). */
export const beforeSync = (fn) => { before = fn; };

/** Dernière position du journal où cet appareil a envoyé quelque chose, publiée avec le lecteur. */
let sent = 0;
let onSent = () => {};
export const journal = () => sent;
export const whenSent = (fn) => { onSent = fn; };
/** Un autre appareil a envoyé des événements jusqu'à `position` : on les prend sans attendre 5 min. */
export function catchUp(position) { if (position > settings.get('sync_cursor', 0)) wake(300); }

async function exchange() {
  await before();
  for (;;) {
    const keys = await tx('outbox', 'readonly', (s) => s.getAllKeys(null, BATCH));
    const events = await tx('outbox', 'readonly', (s) => s.getAll(null, BATCH));
    const cursor = settings.get('sync_cursor', 0);
    const v = await (await server('/v1/sync', post({ cursor, events }))).json();
    const stored = new Set(await tx('events', 'readonly', (s) => s.getAllKeys()));
    const fresh = (v.events || []).filter((e) => e?.uid && !stored.has(e.uid));
    await tx(['events', 'outbox'], 'readwrite', (s, out) => {
      fresh.forEach((e) => s.put(e));
      keys.forEach((k) => out.delete(k));
    });
    // Seulement une fois les événements écrits.
    settings.set('sync_cursor', v.cursor);
    if (keys.length) { sent = v.cursor; onSent(); }
    const types = new Set(fresh.filter((e) => take(e) || e.type === 'listen').map((e) => e.type));
    listens.sort((a, b) => a.at - b.at);
    types.forEach((t) => changed.forEach((fn) => fn(t)));
    if (!v.more && keys.length < BATCH) return;
  }
}

let timer = 0;
let running = null;
let refused = false;
export function sync() {
  if (refused || !auth.loggedIn()) return Promise.resolve();
  return running ??= exchange()
    .catch((e) => { if (e.status === 403) refused = true; console.warn('synchro', e.message); })
    .finally(() => { running = null; });
}
/** Envoie bientôt ce qui vient d'être noté. */
export function wake(ms = 2000) {
  clearTimeout(timer);
  timer = setTimeout(sync, ms);
}

/** À la déconnexion : rien ne doit rester pour le compte suivant. */
export async function forget() {
  await server('/v1/session', { method: 'DELETE' }).catch(() => {});
  await tx(['events', 'outbox', 'kv'], 'readwrite', (a, b, c) => { a.clear(); b.clear(); c.clear(); });
  settings.set('sync_cursor', null);
  settings.set('device_id', null);
  settings.set('introduced', null);
  settings.set('started', null);
  settings.set('heard_styles', null);
  for (const k of ['profile_name', 'profile_photo', 'profile_color']) settings.set(k, null);
  asked = -Infinity;
  known = null;
  sent = 0;
  listens = [];
  choices.clear();
  refused = false;
}
