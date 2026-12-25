// Artistes et albums de la recherche, et chansons d'un artiste.
// SB'Music ne renvoie en pratique que des titres : on en déduit les albums et les artistes, et le
// catalogue public Deezer complète. Mêmes règles que pc/src/api/search.rs et SearchExtras.kt.
import { cleanName, splitArtists, uniqBy } from './normalize.js';

const MAX_ARTISTS = 10;
const MAX_ALBUMS = 20;
/** En dessous, un artiste Deezer absent des titres trouvés est ignoré (homonymes, reprises). */
const MIN_FANS = 1000;

/** Texte comparable : minuscules, sans accents, ponctuation remplacée par une espace. */
export const fold = (s) => (s || '').toLowerCase().normalize('NFD').replace(/\p{Mn}+/gu, '')
  .replace(/ø/g, 'o').replace(/œ/g, 'oe').replace(/æ/g, 'ae')
  .replace(/['’.]/g, '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** Le nom contient-il tous les mots cherchés (début de mot, ou texte tel quel) ? */
export function matches(name, q) {
  const n = fold(name), f = fold(q);
  return !!f && (n.includes(f) || f.split(' ').every((w) => n.split(' ').some((x) => x.startsWith(w))));
}

/** 0 = nom exact, 1 = commence par la recherche, 2 = la contient, 3 = sans rapport direct. */
function rank(name, q) {
  const n = fold(name), f = fold(q);
  return n === f ? 0 : n.startsWith(f) ? 1 : matches(name, q) ? 2 : 3;
}

export const plays = (t, name) => fold(t.artist) === fold(name) || splitArtists(t.artist).some((a) => fold(a) === fold(name));

/** Réponse Deezer → [{ id, name, image, fans }]. */
export const publicArtists = (v) => (v?.data || []).filter((a) => a?.name).map((a) => ({
  id: a.id, name: a.name, fans: a.nb_fan || 0, image: a.picture_xl && !a.picture_xl.includes('/artist//') ? a.picture_xl : null,
}));

/** Artistes : ceux de l'API, puis ceux des titres trouvés, puis le catalogue public. */
export function artistsFor(q, fromApi, tracks, known) {
  const out = fromApi.map((a) => ({ ...a }));
  const add = (raw) => {
    const name = cleanName(raw), key = fold(name);
    if (key && key !== 'various artists' && !out.some((a) => fold(a.name) === key)) out.push({ id: `name:${name}`, name, image: null });
  };
  // Un nom connu qui contient un séparateur reste entier (« Tyler, The Creator »).
  const inTracks = tracks.flatMap((t) => (known.some((k) => fold(k.name) === fold(t.artist)) ? [t.artist] : splitArtists(t.artist)));
  inTracks.filter((n) => rank(n, q) < 3).forEach(add);
  known.filter((k) => k.fans >= MIN_FANS && rank(k.name, q) < 3).forEach((k) => add(k.name));
  inTracks.forEach(add);
  for (const a of out) a.image ||= known.find((k) => fold(k.name) === fold(a.name))?.image || null;
  return uniqBy(out, (a) => a.id).sort((a, b) => rank(a.name, q) - rank(b.name, q)).slice(0, MAX_ARTISTS);
}

/** Albums : ceux de l'API, sinon ceux des titres trouvés. Sans id d'album, l'id du titre suffit :
 *  `api.album` retrouve l'album à partir du titre. */
export function albumsFor(q, fromApi, tracks) {
  const list = fromApi.length ? fromApi : uniqBy(
    tracks.filter((t) => t.album?.trim()).map((t) => ({ id: t.albumId || t.id, title: t.album, artist: splitArtists(t.artist)[0] || t.artist, image: t.thumbnail })),
    (a) => `${fold(a.title)}|${fold(a.artist)}`,
  ).sort((a, b) => rank(a.title, q) - rank(b.title, q));
  return uniqBy(list, (a) => a.id).slice(0, MAX_ALBUMS);
}

/** Artiste du « Meilleur résultat » : nom exact, ou début du nom de l'artiste du premier titre. Il
 *  doit avoir un titre trouvé, sinon un homonyme obscur passerait devant le morceau cherché. */
export function bestArtist(q, { tracks, artists }) {
  if (!tracks.length) return artists[0];
  return artists.find((a) => rank(a.name, q) === 0 && tracks.some((t) => plays(t, a.name)))
    || artists.find((a) => fold(q).length >= 3 && rank(a.name, q) === 1 && plays(tracks[0], a.name));
}

/** Les titres où joue l'artiste (seul ou avec d'autres). */
export const songsOf = (name, tracks) => tracks.filter((t) => t.id && plays(t, name));

/** Titre sans la mention des invités, écrite différemment selon les catalogues. */
export const songKey = (title) => fold(title.toLowerCase().replace(/\((feat|ft|avec |with )[^)]*\)?|\[(feat|ft)[^\]]*\]?|\s(feat|ft)\.?\s.*/g, ' '));

/** Les titres classés d'abord, du plus au moins populaire ; les autres gardent leur ordre à la suite. */
export function byPopularity(tracks, popular) {
  const place = new Map();
  popular.forEach((t, i) => { const k = songKey(t); if (!place.has(k)) place.set(k, i); });
  const at = (t) => place.get(songKey(t.title)) ?? popular.length;
  return [...tracks].sort((a, b) => at(a) - at(b));
}
