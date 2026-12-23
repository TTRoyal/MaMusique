// Mix du jour et suite automatique : va chercher les candidats, puis laisse reco.js choisir.
// Même fonctionnement que pc/src/reco/mod.rs.
import * as api from './api.js';
import * as log from './log.js';
import { mainArtist } from './normalize.js';
import { DISCOVERY_REST_DAYS, MIX_SIZE, Profile, RADIO_SIZE, candidates, compose, noise } from './reco.js';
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
export const forget = () => { lib = null; today = null; settings.set('mix', null); };

const profile = (l) => new Profile({ ...log.tastes(), liked: l.liked, top: l.top, topArtists: l.artists, recent: l.recent, now: Date.now() });
const usable = (id) => id && !id.startsWith('name:');
const byNoise = (list, seed) => [...list].sort((a, b) => noise(seed, a.id) - noise(seed, b.id));

/** Titres phares de deux artistes proches de chacun de `ids`. */
async function nearArtists(ids, seed) {
  const related = await Promise.all(ids.map((id) => api.relatedArtists(id).catch(() => [])));
  const near = api.uniq(related.flatMap((l) => byNoise(l.filter((a) => usable(a.id)), seed).slice(0, 2)));
  return (await Promise.all(near.map((a) => api.artistTopTracks(a.id).catch(() => [])))).flat();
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
  const proposed = new Map(Object.entries(before).map(([id, d]) => [id, day - d]));
  const tracks = compose(p, [...candidates(recs, 0.5), ...candidates(near, 0.35), ...candidates(p.known, 0)], seed, { size: MIX_SIZE, proposed });
  return { tracks, fromApi: recs.length > 0, complete: tracks.length >= 10 && recs.length + near.length > 0 };
}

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
  const no = log.disliked();
  return { fromApi: m.fromApi, tracks: m.tracks.filter((t) => !no.has(t.id)) };
}

/** La suite d'une file qui se termine. `heard` : ce qui a été joué, le titre en cours en dernier.
 *  `avoid` : artistes que tu viens de passer ; s'il y en a, on repart de tes goûts. */
export async function next(heard, exclude, avoid) {
  const seed = `radio:${Date.now()}`;
  const l = await library();
  const p = profile(l);
  let from = avoid.size ? [] : heard.slice(-3).reverse().filter((t) => !p.rejected(t));
  if (!from.length) from = p.seeds(3, seed, avoid);
  const artists = [...new Set(from.map((t) => (usable(t.artistId) ? t.artistId : l.artists.find((a) => a.name.toLowerCase() === mainArtist(t) && usable(a.id))?.id)).filter(Boolean))];
  const [recs, near] = await Promise.all([api.recommendations(from.map((t) => t.id), artists, 30), nearArtists(artists.slice(0, 1), seed)]);
  const close = new Set([...from, ...near].map(mainArtist));
  const same = p.known.filter((t) => close.has(mainArtist(t)));
  const other = p.known.filter((t) => !close.has(mainArtist(t)));
  return compose(p, [...candidates(recs, 0.8), ...candidates(near, 0.6), ...candidates(same, 0.8), ...candidates(other, 0)], seed,
    { size: RADIO_SIZE, exclude, avoidArtists: avoid, previous: heard.length ? mainArtist(heard.at(-1)) : null });
}
