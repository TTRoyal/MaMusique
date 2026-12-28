// Mix du jour, playlists de la semaine et suite automatique : va chercher les candidats, puis laisse reco.js choisir.
// Même fonctionnement que pc/src/reco/mod.rs.
import * as api from './api.js';
import * as cuts from './cuts.js';
import * as log from './log.js';
import { mainArtist } from './normalize.js';
import { DISCOVERY_REST_DAYS, DISCOVERY_SHARE, MIX_SIZE, Profile, RADIO_SIZE, candidates, compose, noise, weekly } from './reco.js';
import { settings } from './store.js';

let lib = null;
/** Likes, tops et écoutes récentes, relus au plus toutes les 30 min (limite de 40 requêtes / 30 s). */
export function library() {
  if (lib && Date.now() - lib.at < 30 * 60_000) return lib.data;
  const none = (p) => p.catch(() => null);
  const data = Promise.all([none(api.likedTracks()), none(api.topTracks()), none(api.topArtists()), none(api.recentlyPlayed())])
    .then(([liked, top, artists, recent]) => {
      if (!liked || !top) lib = null;
      return { liked: liked || [], top: top || [], artists: artists || [], recent: recent || [] };
    });
  lib = { at: Date.now(), data };
  return data;
}
export const forget = () => { lib = null; today = null; thisWeek = null; settings.set('mix', null); settings.set('week', null); };

const profile = (l) => new Profile({ ...log.tastes(), liked: l.liked, top: l.top, topArtists: l.artists, recent: l.recent, now: Date.now() });
/** Part de découvertes choisie dans les réglages. */
export const discoveryPercent = () => settings.get('discovery_share', DISCOVERY_SHARE * 100);
const discoveryShare = () => discoveryPercent() / 100;

/** Demande au serveur ce que tes écoutes disent des artistes de `tracks`, par style et par moment (`now`,
 *  `today` ou `any`). Sans réponse, on choisit sans. */
async function learn(p, tracks, when, names = []) {
  const artists = [...new Set([...names, ...[...tracks, ...p.known].map(mainArtist)])].slice(0, 1500);
  const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
  try {
    const res = await log.server('/v1/tastes', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ artists, when, tz }), signal: AbortSignal.timeout(10_000) });
    p.fits = new Map(Object.entries((await res.json()).artists));
  } catch (e) { console.warn('goûts', e); }
}
const usable = (id) => id && !id.startsWith('name:');
const byNoise = (list, seed) => [...list].sort((a, b) => noise(seed, a.id) - noise(seed, b.id));

/** Titres phares de deux artistes proches de chacun de `ids`. */
async function nearArtists(ids, seed) {
  const related = await Promise.all(ids.map((id) => api.relatedArtists(id).catch(() => [])));
  return topTracks(api.uniq(related.flatMap((l) => byNoise(l.filter((a) => usable(a.id)), seed).slice(0, 2))));
}
const topTracks = async (artists) => (await Promise.all(artists.map((a) => api.artistTopTracks(a.id).catch(() => [])))).flat();

/** Titres des artistes proches de `id` qui te vont le mieux. */
async function closeTracks(p, id, seed) {
  const related = api.uniq((await api.relatedArtists(id).catch(() => [])).filter((a) => usable(a.id)));
  if (!related.length) return [];
  await learn(p, [], 'any', related.map((a) => a.name.toLowerCase()));
  return topTracks(p.closest(related, seed));
}

export function dayNumber(d = new Date()) {
  return Math.round(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86_400_000);
}

const remote = async (day, options) => {
  const v = await (await log.server(`/v1/mix/${day}`, options)).json();
  const tracks = (v.tracks || []).filter((t) => t?.id).map((t) => ({ title: '', artist: '', ...t }));
  if (!tracks.length) throw new Error('mix vide');
  return { tracks, fromApi: v.fromApi === true };
};
/** Propose ce mix au serveur, qui rend celui du jour : le premier arrivé, peut-être celui d'un autre appareil. */
const share = (day, m) => remote(day, {
  method: 'PUT', headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ day, fromApi: m.fromApi, tracks: m.tracks.map(log.trackJson) }),
}).catch(() => null);

async function compute(day, before) {
  const seed = `mix:${day}`;
  const l = await library();
  const p = profile(l);
  const seeds = p.seeds(6, seed).map((t) => t.id);
  const artists = byNoise(l.artists.filter((a) => usable(a.id)), seed).slice(0, 4).map((a) => a.id);
  const [a, b, near] = await Promise.all([
    api.recommendations(seeds.slice(0, 3), artists.slice(0, 2), 30),
    api.recommendations(seeds.slice(3, 6), artists.slice(2, 4), 30),
    nearArtists(artists.slice(0, 2), seed),
  ]);
  const recs = [...a, ...b];
  await learn(p, [...recs, ...near], 'today');
  const proposed = new Map(Object.entries(before).map(([id, d]) => [id, day - d]));
  const tracks = compose(p, [...candidates(recs, 0.5), ...candidates(near, 0.35), ...candidates(p.known, 0)], seed, { size: MIX_SIZE, share: discoveryShare(), proposed });
  return { tracks, fromApi: recs.length > 0, complete: tracks.length >= 10 && recs.length + near.length > 0 };
}

/** Sans les « Je n'aime pas ». */
export const allowed = (tracks) => { const no = log.disliked(); return tracks.filter((t) => !no.has(t.id)); };

let today = null;
async function load(day) {
  const saved = settings.get('mix');
  const before = Object.fromEntries(Object.entries(saved?.proposed || {}).filter(([, d]) => d !== day && day - d < DISCOVERY_REST_DAYS));
  const keep = (m, shared) => {
    settings.set('mix', { day, tracks: m.tracks, fromApi: m.fromApi, shared, proposed: { ...before, ...Object.fromEntries(m.tracks.map((t) => [t.id, day])) } });
    return m;
  };
  if (saved?.day === day) {
    const common = saved.shared ? null : await share(day, saved);
    return common ? keep(common, true) : saved;
  }
  let reachable = true;
  const existing = await remote(day).catch((e) => { reachable = e.status === 404; return null; });
  if (existing) return keep(existing, true);
  const mine = await compute(day, before);
  // SB'Music injoignable : on ne fige pas ce mix pour la journée.
  if (!mine.complete) { today = null; return mine; }
  const common = reachable ? await share(day, mine) : null;
  return keep(common || mine, !!common);
}

/** Le même mix toute la journée et sur tous tes appareils, un nouveau le lendemain. */
export async function mix() {
  const day = dayNumber();
  if (today?.day !== day) today = { day, data: load(day) };
  const m = await today.data.catch((e) => { today = null; throw e; });
  return { fromApi: m.fromApi, tracks: allowed(m.tracks) };
}

/* ---------- Playlists de la semaine ---------- */

/** Le lundi de la semaine d'un jour (nombre de jours depuis le 1er janvier 1970, un jeudi). */
export const mondayOf = (day) => day - ((day + 3) % 7);

const remoteWeek = async (week, options) => {
  const v = await (await log.server(`/v1/week/${week}`, options)).json();
  const list = (v.playlists || []).map((x) => ({ ...x, tracks: (x.tracks || []).filter((t) => t?.id).map((t) => ({ title: '', artist: '', ...t })) }))
    .filter((x) => x.id && x.name && x.tracks.length);
  if (!list.length) throw new Error('semaine vide');
  return list;
};
const shareWeek = (week, list) => remoteWeek(week, {
  method: 'PUT', headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ week, playlists: list.map((x) => ({ ...x, tracks: x.tracks.map(log.trackJson) })) }),
}).catch(() => null);

async function computeWeek(week, before) {
  const seed = `week:${week}`;
  const l = await library();
  const p = profile(l);
  const seeds = p.seeds(6, seed).map((t) => t.id);
  const [a, b] = await Promise.all([api.recommendations(seeds.slice(0, 3), [], 30), api.recommendations(seeds.slice(3, 6), [], 30)]);
  const near = [];
  // Un artiste à la fois : le reste de l'app garde des requêtes disponibles.
  for (const artist of byNoise(p.bestArtists(l.artists.filter((x) => usable(x.id))), seed).slice(0, 3)) {
    const me = artist.name.toLowerCase(), ids = usable(artist.id) ? [artist.id] : [];
    // Sans identifiant, ses titres viennent de la recherche.
    const own = await (ids.length ? api.artistTopTracks(artist.id) : api.search(artist.name, 30).then((r) => r.tracks.filter((t) => mainArtist(t) === me))).catch(() => []);
    const from = [...p.known.filter((t) => mainArtist(t) === me && !p.rejected(t)), ...own].slice(0, 3).map((t) => t.id);
    const [recs, close] = await Promise.all([api.recommendations(from, ids, 30), ids.length ? closeTracks(p, ids[0], seed) : []]);
    near.push({ artist, own, close, recs });
  }
  const recs = [...a, ...b];
  await learn(p, [...recs, ...near.flatMap((n) => [...n.close, ...n.recs, ...n.own])], 'any');
  const list = weekly(p, { near, recs, recent: l.recent, before, share: discoveryShare() }, seed);
  return { list, complete: list.length >= 3 && list[0].id === 'decouvertes' && recs.length + near.reduce((n, x) => n + x.close.length + x.recs.length, 0) > 0 };
}

const PARTIAL_MS = 60 * 60_000;
let thisWeek = null;
async function loadWeek(week) {
  const saved = settings.get('week');
  const keep = (list, shared) => { settings.set('week', { week, list, shared }); return list; };
  const partial = saved?.week === week && saved.partial ? saved : null;
  // Sélection incomplète : gardée telle quelle une heure, pour que ses playlists s'ouvrent, puis recalculée.
  if (partial && Date.now() - partial.partial < PARTIAL_MS) { thisWeek = null; return partial.list; }
  if (saved?.week === week && !partial) {
    const common = saved.shared ? null : await shareWeek(week, saved.list);
    return common ? keep(common, true) : saved.list;
  }
  let reachable = true;
  const existing = await remoteWeek(week).catch((e) => { reachable = e.status === 404; return null; });
  if (existing) return keep(existing, true);
  const before = new Set((partial ? [] : saved?.list || []).find((x) => x.id === 'decouvertes')?.tracks.map((t) => t.id));
  const mine = await computeWeek(week, before);
  // SB'Music injoignable : on ne fige pas ces playlists pour la semaine.
  if (!mine.complete) {
    thisWeek = null;
    const list = [...mine.list, ...(partial?.list || []).filter((x) => !mine.list.some((y) => y.id === x.id))];
    if (list.length) settings.set('week', { week, list, shared: false, partial: Date.now() });
    return list;
  }
  const common = reachable ? await shareWeek(week, mine.list) : null;
  return keep(common || mine.list, !!common);
}

/** Playlists proposées, les mêmes toute la semaine et sur tous tes appareils ; de nouvelles chaque lundi. */
export async function week() {
  const monday = mondayOf(dayNumber());
  if (thisWeek?.monday !== monday) thisWeek = { monday, data: loadWeek(monday) };
  return thisWeek.data.catch((e) => { thisWeek = null; throw e; });
}
/** La suite d'une file qui se termine. `heard` : ce qui a été joué, le titre en cours en dernier.
 *  `avoid` : artistes que tu viens de passer ; s'il y en a, on repart de tes goûts. */
export async function next(heard, exclude, avoid) {
  const seed = `radio:${Date.now()}`;
  const l = await library();
  const p = profile(l);
  let from = avoid.size ? [] : heard.slice(-3).reverse().filter((t) => !p.rejected(t) && !cuts.why({ ...t, chosen: false }));
  if (!from.length) from = p.seeds(3, seed, avoid);
  const artists = [...new Set(from.map((t) => (usable(t.artistId) ? t.artistId : l.artists.find((a) => a.name.toLowerCase() === mainArtist(t) && usable(a.id))?.id)).filter(Boolean))];
  const [recs, near] = await Promise.all([api.recommendations(from.map((t) => t.id), artists, 30), nearArtists(artists.slice(0, 1), seed)]);
  await learn(p, [...recs, ...near], 'now');
  const close = new Set([...from, ...near].map(mainArtist));
  const same = p.known.filter((t) => close.has(mainArtist(t)));
  const other = p.known.filter((t) => !close.has(mainArtist(t)));
  // Des styles coupés : on en choisit plus, pour qu'il en reste assez.
  const size = RADIO_SIZE * (cuts.on() ? 4 : 1);
  const tracks = compose(p, [...candidates(recs, 0.8), ...candidates(near, 0.6), ...candidates(same, 0.8), ...candidates(other, 0)], seed,
    { size, share: discoveryShare(), exclude, avoidArtists: avoid, previous: heard.length ? mainArtist(heard.at(-1)) : null });
  await cuts.learn(tracks);
  return tracks.filter((t) => !cuts.why(t)).slice(0, RADIO_SIZE);
}
