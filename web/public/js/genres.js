// Page de recherche avant la frappe : les styles à parcourir et ce que leur page propose.
// SB'Music ne connaît pas les styles : les playlists publiques de Deezer disent quels artistes en
// jouer. Mêmes styles et mêmes règles que pc/src/genres.rs et api/Genres.kt : les modifier ensemble.
import { fold, matches } from './find.js';

/** [adresse, nom, couleur, motif de la cover, ce qu'on cherche sur Deezer] */
export const GENRES = [
  ['hard-techno', 'Hard techno', '#3D78C2', 'barres', 'hard techno'],
  ['techno', 'Techno', '#2E7D6B', 'disque', 'techno'],
  ['house', 'House', '#B5562B', 'vagues', 'house'],
  ['trance', 'Trance', '#3F5F9E', 'bandes', 'trance'],
  ['rap', 'Rap', '#983A3A', 'damier', 'rap français'],
  ['hardstyle', 'Hardstyle', '#8A6420', 'sommets', 'hardstyle'],
  ['synth-pop', 'Synth-pop', '#35708F', 'disque', 'synthpop'],
  ['variete-francaise', 'Variété française', '#4A628F', 'vagues', 'variété française'],
  ['drum-and-bass', 'Drum and bass', '#7A4A2C', 'bandes', 'drum and bass'],
  ['disco', 'Disco', '#2F6B4F', 'damier', 'disco'],
  ['afro', 'Afro', '#9A5B1E', 'sommets', 'afro'],
  ['rock', 'Rock', '#4B566B', 'barres', 'rock'],
].map(([id, name, color, motif, query]) => ({ id, name, color, motif, query }));
export const genre = (id) => GENRES.find((g) => g.id === id);

const LISTS = 3;
const MIN_TITLES = 20;
export const ARTISTS = 8;
const PER_ARTIST = 4;
/** Les artistes changent d'un jour à l'autre et reviennent tous les trois jours. */
const TURNS = 3;

/** Réponse Deezer → les playlists à lire : celles qui portent le nom du style, sinon les premières. */
export function listsFor(v, query) {
  const all = (v?.data || []).filter((p) => p?.id && p.nb_tracks >= MIN_TITLES);
  const named = all.filter((p) => matches(p.title, query));
  return (named.length ? named : all).slice(0, LISTS).map((p) => p.id);
}

/** Titres d'une playlist Deezer : [{ title, artist }]. */
export const songsIn = (v) => (v?.data || []).filter((t) => t?.title && t.artist?.name).map((t) => ({ title: t.title, artist: t.artist.name }));

/** Artistes du jour : d'abord ceux que plusieurs playlists partagent, puis ceux qui y ont le plus de titres. */
export function artistsOf(lists, day) {
  const found = new Map();
  lists.forEach((songs, i) => songs.forEach(({ artist }) => {
    const key = fold(artist);
    if (!key || key === 'various artists') return;
    if (!found.has(key)) found.set(key, { name: artist, lists: new Set(), count: 0 });
    const a = found.get(key);
    a.lists.add(i);
    a.count++;
  }));
  const ranked = [...found.values()].sort((a, b) => b.lists.size - a.lists.size || b.count - a.count).map((a) => a.name);
  const turn = day % TURNS;
  const today = (i) => i % TURNS === turn;
  return [...ranked.filter((_, i) => today(i)), ...ranked.filter((_, i) => !today(i))].slice(0, ARTISTS);
}

/** Un titre de chaque artiste, puis un deuxième… sans doublon. */
export function mixOf(byArtist) {
  const ids = new Set(), names = new Set(), out = [];
  const lists = byArtist.map((l) => l.filter((t) => {
    const key = `${fold(t.title)}|${fold(t.artist)}`;
    return !ids.has(t.id) && !names.has(key) && ids.add(t.id) && names.add(key);
  }).slice(0, PER_ARTIST));
  for (let i = 0; i < PER_ARTIST; i++) for (const l of lists) if (l[i]) out.push(l[i]);
  return out;
}

/* ---------- Recherches récentes ---------- */

const MAX_RECENT = 10;
/** Événement qui efface toutes les recherches d'avant lui. */
export const ALL = 'all';

/** Les recherches récentes, la dernière d'abord, d'après les événements `search` du journal. */
export function recentSearches(events) {
  const wiped = events.find((e) => e.search.id === ALL)?.at || 0;
  return events.filter((e) => e.on && e.search.id !== ALL && e.at > wiped).sort((a, b) => b.at - a.at).slice(0, MAX_RECENT).map((e) => e.search);
}
