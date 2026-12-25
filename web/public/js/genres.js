// Page de recherche avant la frappe : les styles à parcourir et ce que leur page propose.
// SB'Music ne connaît pas les styles : les playlists publiques de Deezer disent quels artistes en
// jouer. Mêmes styles et mêmes règles que pc/src/genres.rs et api/Genres.kt : les modifier ensemble.
import { fold, matches } from './find.js';
import { splitArtists } from './normalize.js';

/** [adresse, nom, couleur, motif de la cover, ce qu'on cherche sur Deezer, artistes joués quand Deezer ne répond pas] */
export const GENRES = [
  ['hard-techno', 'Hard techno', '#3D78C2', 'barres', 'hard techno', 'Sara Landry|Nico Moreno|Klangkuenstler|Kobosil|I Hate Models|999999999|Trym|Charlie Sparks'],
  ['techno', 'Techno', '#2E7D6B', 'disque', 'techno', 'Charlotte de Witte|Adam Beyer|Amelie Lens|Enrico Sangiuliano|Carl Cox|Jeff Mills|Ben Klock|Nina Kraviz'],
  ['house', 'House', '#B5562B', 'vagues', 'house', 'Fisher|Chris Lake|MK|Purple Disco Machine|Kerri Chandler|Frankie Knuckles|Gorgon City|Dom Dolla'],
  ['trance', 'Trance', '#3F5F9E', 'bandes', 'trance', 'Armin van Buuren|Above & Beyond|Paul van Dyk|Ferry Corsten|ATB|Aly & Fila|Cosmic Gate|Gareth Emery'],
  ['rap', 'Rap', '#983A3A', 'damier', 'rap français', 'Ninho|PNL|Nekfeu|Damso|SCH|Booba|Vald|Orelsan'],
  ['hardstyle', 'Hardstyle', '#8A6420', 'sommets', 'hardstyle', 'Headhunterz|Brennan Heart|Wildstylez|Sub Zero Project|Coone|Da Tweekaz|Sound Rush|Noisecontrollers'],
  ['synth-pop', 'Synth-pop', '#35708F', 'disque', 'synthpop', 'Depeche Mode|New Order|Pet Shop Boys|CHVRCHES|M83|The Human League|Eurythmics|a-ha'],
  ['variete-francaise', 'Variété française', '#4A628F', 'vagues', 'variété française', 'Jean-Jacques Goldman|Francis Cabrel|Céline Dion|Michel Sardou|Zaz|Vianney|Indochine|Mylène Farmer'],
  ['drum-and-bass', 'Drum and bass', '#7A4A2C', 'bandes', 'drum and bass', 'Pendulum|Chase & Status|Sub Focus|Netsky|Noisia|Andy C|Wilkinson|Dimension'],
  ['disco', 'Disco', '#2F6B4F', 'damier', 'disco', 'Chic|Donna Summer|Boney M.|Gloria Gaynor|Sister Sledge|Village People|Cerrone|Bee Gees'],
  ['afro', 'Afro', '#9A5B1E', 'sommets', 'afro', 'Burna Boy|Wizkid|Davido|Rema|Tems|Asake|Black Coffee|Ayra Starr'],
  ['rock', 'Rock', '#4B566B', 'barres', 'rock', 'Queen|AC/DC|Foo Fighters|Arctic Monkeys|Nirvana|Red Hot Chili Peppers|The Rolling Stones|Muse'],
].map(([id, name, color, motif, query, usual]) => ({ id, name, color, motif, query, usual: usual.split('|') }));
/** Les styles du plus au moins écouté (`names`, donnés par le serveur), puis les autres dans l'ordre habituel. */
export function byTaste(names) {
  const place = (g) => { const i = names.indexOf(g.name); return i < 0 ? names.length : i; };
  return [...GENRES].sort((a, b) => place(a) - place(b));
}
export const genre = (id) => GENRES.find((g) => g.id === id);

const LISTS = 3;
const MIN_TITLES = 20;
export const ARTISTS = 8;
/** Une page d'environ 32 titres : moins il y a d'artistes, plus chacun en a. */
const TITLES = 32;
const MIN_ARTISTS = 3;
/** Les artistes changent d'un jour à l'autre et reviennent tous les trois jours. */
const TURNS = 3;

/** Réponse Deezer → les playlists à lire : celles qui portent le nom du style, sinon les premières. */
export function listsFor(v, query) {
  const all = (v?.data || []).filter((p) => p?.id && p.nb_tracks >= MIN_TITLES);
  const named = all.filter((p) => matches(p.title, query));
  return (named.length ? named : all).slice(0, LISTS).map((p) => p.id);
}

/** Autant d'artistes que de recherches possibles sans attendre (`free`), de 3 à 8. */
export const artistsNow = (names, free) => names.slice(0, Math.min(ARTISTS, Math.max(MIN_ARTISTS, free)));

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
  const each = Math.ceil(TITLES / Math.max(1, byArtist.length));
  const lists = byArtist.map((l) => l.filter((t) => {
    const key = `${fold(t.title)}|${fold(t.artist)}`;
    return !ids.has(t.id) && !names.has(key) && ids.add(t.id) && names.add(key);
  }).slice(0, each));
  for (let i = 0; i < each; i++) for (const l of lists) if (l[i]) out.push(l[i]);
  return out;
}

/** Titres trouvés avec le seul nom du style, rangés par artiste principal : [{ name, songs }]. */
export function groupsOf(tracks) {
  const groups = new Map();
  for (const t of tracks) {
    const name = splitArtists(t.artist)[0], key = fold(name);
    if (!t.id || !key) continue;
    if (!groups.has(key)) groups.set(key, { name, songs: [] });
    groups.get(key).songs.push(t);
  }
  return [...groups.values()].slice(0, ARTISTS);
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
