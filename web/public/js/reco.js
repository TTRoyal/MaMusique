// Algorithme de recommandation, sans réseau. Même calcul que pc/src/reco/algo.rs et
// app/…/reco/Reco.kt : toute modification doit être reportée dans les trois.
import { mainArtist, splitArtists } from './normalize.js';

/** Part de découvertes quand rien n'est choisi dans les réglages. */
export const DISCOVERY_SHARE = 0.30;
export const MIX_SIZE = 30;
export const RADIO_SIZE = 10;
export const WEEKLY_SIZE = 25;
/** En dessous, une playlist de la semaine n'est pas proposée. */
const WEEKLY_MIN = 10;
export const MAX_PER_ARTIST = 3;
/** Artistes proches demandés pour chaque mix d'artiste. */
export const NEAR_ARTISTS = 6;
export const DISCOVERY_REST_DAYS = 7;
const HALF_LIFE_DAYS = 30;
/** Une valeur sûre déjà proposée, ou un titre déjà écouté, revient peu à peu au bout de ces délais. */
const FAMILIAR_REST_DAYS = 7;
const HEARD_REST_DAYS = 14;
/** Part du hasard dans la note : assez pour que les titres les mieux notés ne sortent pas à chaque fois. */
const CHANCE = 0.6;
const FORGOTTEN_DAYS = 21;
/** Poids du style (pour une découverte) et du moment (pour tous) dans la note : voir `fits`. */
const STYLE = 0.3;
const MOMENT = 0.35;

function ratio(l) {
  if (l.duration > 0) return Math.min(1, Math.max(0, l.played / l.duration));
  return l.end === 'done' ? 1 : 0;
}

/** Passé dans les 30 premières secondes. */
export const earlySkip = (l) => l.end === 'skip' && l.played < 30 && ratio(l) < 0.5;

/** Ce que l'écoute dit de tes goûts : de -1 (passé vite) à 1 (écouté en entier). */
export function weight(l) {
  const r = ratio(l);
  if (r >= 0.8 || (l.end === 'done' && r >= 0.5)) return 1;
  if (earlySkip(l)) return l.played < 3 ? -0.3 : -1;
  return r < 0.3 ? 0 : 0.6 * r;
}

const M64 = (1n << 64n) - 1n;
/** Hasard stable : même graine et même id, même valeur entre 0 et 1 sur toutes les apps. */
export function noise(seed, id) {
  let h = 0xcbf29ce484222325n;
  for (const b of new TextEncoder().encode(`${seed}:${id}`)) h = ((h ^ BigInt(b)) * 0x100000001b3n) & M64;
  h = ((h ^ (h >> 33n)) * 0xff51afd7ed558ccdn) & M64;
  h ^= h >> 33n;
  return Number(h >> 11n) / 2 ** 53;
}

const byId = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const artistsOf = (t) => { const v = splitArtists(t.artist); return v.length ? v : [t.artist]; };

/** 1 juste après, 0 une fois le délai passé. */
const tired = (days, rest) => Math.max(0, 1 - Math.max(0, days) / rest);

export class Profile {
  /** listens, disliked (Set d'ids), dislikedTracks, liked, top, topArtists, recent, now (ms) */
  constructor({ listens = [], disliked = new Set(), dislikedTracks = [], liked = [], top = [], topArtists = [], recent = [], now }) {
    Object.assign(this, { known: [], knownIds: new Set(), disliked, rawTrack: new Map(), rawArtist: new Map(), heard: new Map(), now });
    /** Artiste → [style, moment], de -1 à 1 : ce que le serveur sait de tes goûts (server/src/taste.rs). */
    this.fits = new Map();
    for (const l of listens) {
      const w = weight(l) * 0.5 ** (Math.max(0, this.#days(l.at)) / HALF_LIFE_DAYS);
      this.#track(l.track, w);
      this.#artists(l.track, w);
      this.heard.set(l.track.id, Math.max(l.at, this.heard.get(l.track.id) || 0));
    }
    const likes = new Map();
    for (const t of liked) {
      this.#track(t, 1.2);
      // Au-delà de 6 likes, un artiste ne prend pas plus de poids.
      const n = (likes.get(mainArtist(t)) || 0) + 1;
      likes.set(mainArtist(t), n);
      if (n <= 6) this.#artists(t, 0.5);
    }
    for (const t of top) { this.#track(t, 1); this.#artists(t, 0.3); }
    for (const t of recent) { this.#track(t, 0.2); this.#artists(t, 0.2); }
    topArtists.forEach((a, i) => this.#artist(a.name, 1.5 - i / topArtists.length));
    for (const t of dislikedTracks) if (t.artist) this.#artists(t, -1.5);
  }

  #days(at) { return (this.now - at) / 86_400_000; }
  #track(t, w) {
    if (!t.id) return;
    if (!this.knownIds.has(t.id)) { this.knownIds.add(t.id); this.known.push(t); }
    this.rawTrack.set(t.id, (this.rawTrack.get(t.id) || 0) + w);
  }
  #artist(name, w) { const k = name.toLowerCase(); this.rawArtist.set(k, (this.rawArtist.get(k) || 0) + w); }
  #artists(t, w) { for (const a of artistsOf(t)) this.#artist(a, w); }

  isKnown(id) { return this.knownIds.has(id); }
  trackScore(id) { return Math.tanh((this.rawTrack.get(id) || 0) / 2); }
  artistScore(t) { return Math.tanh((this.rawArtist.get(mainArtist(t)) || 0) / 4); }
  /** Les artistes proches à mettre dans un mix : ceux que tu écoutes, puis ceux de tes styles, sans ceux que tu rejettes. */
  closest(related, seed, n = NEAR_ARTISTS) {
    return related
      .map((a) => {
        const own = Math.tanh((this.rawArtist.get(a.name.toLowerCase()) || 0) / 4), fit = this.fits.get(a.name.toLowerCase());
        return { a, own, s: (own > 0 ? 1 + own : fit ? fit[0] : 0) + 0.2 * noise(seed, a.id) };
      })
      .filter((x) => x.own >= -0.5)
      .sort((x, y) => y.s - x.s || byId(x.a.id, y.a.id))
      .slice(0, n).map((x) => x.a);
  }

  /** Jamais proposé : « Je n'aime pas », titre passé trop souvent, artiste rejeté. */
  rejected(t) { return !t.id || this.disliked.has(t.id) || this.trackScore(t.id) < -0.3 || this.artistScore(t) < -0.5; }

  score(t, prior, seed) {
    let s = prior + 0.5 * this.artistScore(t) + CHANCE * noise(seed, t.id);
    const fit = this.fits.get(mainArtist(t));
    if (fit) s += MOMENT * fit[1] + (this.isKnown(t.id) ? 0 : STYLE * fit[0]);
    if (this.isKnown(t.id)) {
      const ts = this.trackScore(t.id);
      s += ts;
      const d = this.heard.has(t.id) ? this.#days(this.heard.get(t.id)) : null;
      if (ts > 0.3 && (d === null || d > FORGOTTEN_DAYS)) s += 0.25;
      if (d !== null) s -= 1.2 * tired(d, HEARD_REST_DAYS);
    }
    return s;
  }

  /** Aimé et pas entendu depuis longtemps. */
  forgotten(t) {
    return this.trackScore(t.id) > 0.3 && (!this.heard.has(t.id) || this.#days(this.heard.get(t.id)) > FORGOTTEN_DAYS);
  }

  /** Artistes dont partir : ceux que SB'Music classe en tête s'il donne leur identifiant, complétés par
   *  tes préférés d'après tes titres, connus seulement par leur nom (`name:…`). */
  bestArtists(ranked, n = 10) {
    const out = ranked.slice(0, n), seen = new Set(out.map((a) => a.name.toLowerCase())), more = [];
    if (out.length >= 3) return out;
    for (const t of this.known) {
      const key = mainArtist(t), name = artistsOf(t)[0];
      if (!key || seen.has(key) || this.rejected(t)) continue;
      seen.add(key);
      more.push({ key, s: this.artistScore(t), a: { id: `name:${name}`, name, image: null } });
    }
    return [...out, ...more.sort((x, y) => y.s - x.s || byId(x.key, y.key)).slice(0, n - out.length).map((x) => x.a)];
  }

  /** Titres dont partir pour demander des recommandations. */
  seeds(n, seed, avoid = new Set()) {
    return this.known
      .filter((t) => !this.rejected(t) && this.trackScore(t.id) > 0 && !avoid.has(mainArtist(t)))
      .map((t) => ({ t, s: this.trackScore(t.id) + 0.8 * noise(seed, t.id) }))
      .sort((a, b) => b.s - a.s || byId(a.t.id, b.t.id))
      .slice(0, n).map((x) => x.t);
  }
}

export const candidates = (tracks, prior) => tracks.map((track) => ({ track, prior }));

const wantsNew = (i, share) => Math.floor((i + 1) * share + 1e-9) > Math.floor(i * share + 1e-9);

/** Ordre de lecture des titres choisis : au hasard, pour que la liste ne s'ouvre pas toujours sur les
 *  mieux notés. Les découvertes restent réparties et un artiste ne se suit pas lui-même. */
function arrange(p, picked, seed, share, previous) {
  const rest = picked.map((t) => ({ t, artist: mainArtist(t), at: noise(`${seed}:ordre`, t.id) }))
    .sort((a, b) => a.at - b.at || byId(a.t.id, b.t.id));
  const left = new Map();
  for (const r of rest) left.set(r.artist, (left.get(r.artist) || 0) + 1);
  const out = [];
  let last = previous;
  while (rest.length) {
    const fresh = wantsNew(out.length, share);
    const find = (ok) => rest.find((r) => r.artist !== last && ok(r));
    // Un artiste qui remplit plus de la moitié du reste passe d'abord, sinon il finirait par se suivre.
    const c = find((r) => left.get(r.artist) * 2 > rest.length) || find((r) => p.isKnown(r.t.id) !== fresh) || find(() => true) || rest[0];
    rest.splice(rest.indexOf(c), 1);
    left.set(c.artist, left.get(c.artist) - 1);
    last = c.artist;
    out.push(c.t);
  }
  return out;
}

/** Choisit `size` titres : dosage découvertes / valeurs sûres, jamais deux fois de suite le même
 *  artiste, au plus MAX_PER_ARTIST titres par artiste tant qu'il y a du choix. `onceIfNew` : un seul titre par artiste
 *  que tu n'as jamais écouté. */
export function compose(p, cands, seed, { size, share = DISCOVERY_SHARE, proposed = new Map(), exclude = new Set(), avoidArtists = new Set(), previous = null, onceIfNew = false }) {
  const best = new Map();
  for (const c of cands) if (!best.has(c.track.id) || best.get(c.track.id).prior < c.prior) best.set(c.track.id, c);
  const ago = (id) => proposed.get(id) ?? 99;
  const names = new Set();
  const ranked = [...best.values()]
    .map((c) => ({ t: c.track, prior: c.prior, artist: mainArtist(c.track) }))
    .filter((r) => !p.rejected(r.t) && !exclude.has(r.t.id) && !avoidArtists.has(r.artist))
    .map((r) => ({ ...r, score: p.score(r.t, r.prior, seed) - (p.isKnown(r.t.id) ? 1.5 * tired(ago(r.t.id), FAMILIAR_REST_DAYS) : 0) }))
    .sort((a, b) => b.score - a.score || byId(a.t.id, b.t.id))
    // Le même morceau existe souvent sous plusieurs ids (single, album…).
    .filter((r) => { const k = `${r.t.title.toLowerCase()}|${r.artist}`; return !names.has(k) && names.add(k); });
  const familiar = ranked.filter((r) => p.isKnown(r.t.id));
  const unknown = ranked.filter((r) => !p.isKnown(r.t.id));
  const stale = unknown.filter((r) => ago(r.t.id) < DISCOVERY_REST_DAYS);
  const discovery = unknown.filter((r) => ago(r.t.id) >= DISCOVERY_REST_DAYS);

  const out = [];
  const used = new Set();
  const count = new Map();
  let last = previous;
  while (out.length < size) {
    const order = (wantsNew(out.length, share) ? [discovery, familiar, stale] : [familiar, discovery, stale]).flat();
    const room = (r, max) => (count.get(r.artist) || 0) < (onceIfNew && p.artistScore(r.t) <= 0 ? 1 : max);
    const pick = (max, adjacent) => order.find((r) => !used.has(r.t.id) && (adjacent || r.artist !== last) && room(r, max));
    const c = pick(MAX_PER_ARTIST, false) || pick(Infinity, false) || (out.length ? null : pick(Infinity, true));
    if (!c) break;
    used.add(c.t.id);
    count.set(c.artist, (count.get(c.artist) || 0) + 1);
    last = c.artist;
    out.push(c.t);
  }
  return arrange(p, out, seed, share, previous);
}

/** Les playlists de la semaine. `near` : pour chaque artiste choisi, ses titres phares (`own`), ceux
 *  d'artistes proches (`close`) et des recommandations (`recs`). `before` : ids des découvertes de la
 *  semaine d'avant. `share` : part de découvertes des mix d'artiste. Celles qui seraient trop courtes sont laissées de côté. */
export function weekly(p, { near, recs, recent = [], before = new Set(), share = DISCOVERY_SHARE }, seed) {
  const idsOf = (list) => new Set(list.map((t) => t.id));
  const make = (id, cands, share, exclude, onceIfNew = false) => compose(p, cands, `${seed}:${id}`, { size: WEEKLY_SIZE, share, exclude, onceIfNew });
  const unknown = (list) => list.filter((t) => !p.isKnown(t.id));

  const fresh = make('decouvertes', [...candidates(unknown(recs), 0.5), ...near.flatMap((n) => candidates(unknown([...n.close, ...n.recs]), 0.35))], 1, before);
  const taken = idsOf(fresh);
  const mixes = near.map((n, i) => {
    const id = `artiste-${i + 1}`, me = n.artist.name.toLowerCase();
    const around = new Set([me, ...n.close.map(mainArtist)]);
    const tracks = make(id, [...candidates(n.own, 1), ...candidates(p.known.filter((t) => around.has(mainArtist(t))), 0.8), ...candidates(n.close, 0.6), ...candidates(n.recs, 0.5)], share, taken, true);
    const others = [...new Map(tracks.filter((t) => mainArtist(t) !== me).map((t) => [mainArtist(t), artistsOf(t)[0]])).values()].slice(0, 2);
    return { id, name: `Mix ${n.artist.name}`, about: others.length ? `Avec ${others.join(', ')} et d’autres` : `Autour de ${n.artist.name}`, image: n.artist.image || tracks.find((t) => t.thumbnail)?.thumbnail || null, tracks };
  });
  const loved = p.known.filter((t) => p.trackScore(t.id) > 0.3);
  const favorites = make('favoris', loved.map((track) => ({ track, prior: 4 * p.trackScore(track.id) })), 0, new Set());
  const again = make('redecouvrir', candidates(loved.filter((t) => p.forgotten(t)), 0), 0, new Set([...idsOf(favorites), ...idsOf(recent)]));
  return [
    { id: 'decouvertes', name: 'Découvertes', about: 'Des titres nouveaux pour toi', image: 'drawn:bandes:eclair:#2E7D6B', tracks: fresh },
    ...mixes,
    { id: 'favoris', name: 'Tes favoris du moment', about: 'Ce que tu aimes et écoutes le plus', image: 'drawn:vagues:coeur:#983A3A', tracks: favorites },
    { id: 'redecouvrir', name: 'À redécouvrir', about: 'Des titres aimés, pas écoutés récemment', image: 'drawn:disque:lune:#4A5A8A', tracks: again },
  ].filter((x) => x.tracks.length >= WEEKLY_MIN);
}
