// Rangées de l'accueil : ce qu'on peut reprendre, les sorties de tes artistes et le top du moment.
// Mêmes règles que pc/src/home_rows.rs et api/HomeRows.kt : les modifier ensemble.
import { fold, plays, songKey } from './find.js';

const DAY = 86_400_000;

/* ---------- Raccourcis ---------- */

/** Identifiants des playlists écoutées, la dernière d'abord ; `playing` : celle qui joue, pas encore au journal. */
export function heardPlaylists(listens, playing) {
  const heard = listens.filter((e) => e.playlist?.id && e.played >= HEARD).sort((a, b) => b.at - a.at).map((e) => e.playlist.id);
  return [...new Set(playing ? [playing, ...heard] : heard)];
}

/** Les playlists écoutées passent devant, les autres gardent leur ordre. */
export function heardFirst(playlists, heard) {
  const place = (p) => { const i = heard.indexOf(p.id); return i < 0 ? heard.length : i; };
  return [...playlists].sort((a, b) => place(a) - place(b));
}

/* ---------- Podcasts ---------- */

/** Réglage partagé : la rangée « Podcasts », éteinte par défaut. */
export const PODCASTS = 'home_podcasts';
const SHOWS = 12;
/** Tes podcasts d'abord, puis les plus écoutés que tu ne suis pas. */
export const homeShows = (mine, top) => [...mine, ...top.filter((s) => !mine.some((m) => m.id === s.id))].slice(0, SHOWS);

/* ---------- Reprendre ---------- */

export const RESUME = 3;
const ALBUM_DAYS = 7;
/** En dessous, un titre passé trop vite ne compte pas (secondes). */
const HEARD = 30;
const MIN_ALBUM = 3;

/** Le dernier titre écouté d'un album suivi : deux titres différents du même album, l'un après l'autre. */
export function lastOfAlbum(listens, now) {
  const heard = listens.filter((e) => e.played >= HEARD && now - e.at < ALBUM_DAYS * DAY);
  for (let i = heard.length - 1; i > 0; i--) {
    const a = heard[i - 1].track, b = heard[i].track;
    if (b.albumId && a.albumId === b.albumId && a.id !== b.id) return b;
  }
  return null;
}

/** Place du titre à jouer après `lastId`, ou -1 si l'album est fini, trop court ou n'a pas ce titre. */
export function nextIn(tracks, lastId) {
  const i = tracks.findIndex((t) => t.id === lastId);
  return i < 0 || i + 1 >= tracks.length || tracks.length < MIN_ALBUM ? -1 : i + 1;
}

/** Un de chaque d'abord (épisode, album, radio), puis d'autres épisodes, puis d'autres radios. */
export const resumeOrder = (episodes, albums, stations) =>
  [...episodes.slice(0, 1), ...albums.slice(0, 1), ...stations.slice(0, 1), ...episodes.slice(1), ...stations.slice(1)].slice(0, RESUME);

/* ---------- Nouveautés de tes artistes ---------- */

const ARTISTS = 10;
const RELEASES = 12;
const RELEASE_DAYS = 60;
/** Un artiste qui sort un album par semaine ne remplit pas la rangée. */
const PER_ARTIST = 2;

/** Les noms à suivre : un artiste suivi, un artiste préféré, et ainsi de suite. */
export function artistsToWatch(followed, top) {
  const out = new Map();
  for (let i = 0; i < Math.max(followed.length, top.length); i++) {
    for (const name of [followed[i], top[i]]) if (fold(name) && !out.has(fold(name))) out.set(fold(name), name);
  }
  return [...out.values()].slice(0, ARTISTS);
}

/** « 2026-12-18 » → numéro du jour, ou NaN. */
export const dayOf = (date) => (/^\d{4}-\d\d-\d\d$/.test(date || '') ? Date.parse(`${date}T00:00:00Z`) / DAY : NaN);

/** `lists` : pour chaque artiste, { artist, albums } (albums tels que Deezer les donne). Les plus récents d'abord. */
export function releasesOf(lists, day) {
  const found = lists.flatMap(({ artist, albums }) => albums
    .map((a) => ({ title: a.title || '', artist, image: a.cover_xl || a.cover_big || null, day: dayOf(a.release_date) }))
    .filter((a) => a.title && a.day <= day && a.day > day - RELEASE_DAYS)
    .sort((a, b) => b.day - a.day)
    .filter(once((a) => fold(a.title)))
    .slice(0, PER_ARTIST));
  return found.sort((a, b) => b.day - a.day).filter(once((a) => fold(a.title))).slice(0, RELEASES);
}
function once(key) {
  const seen = new Set();
  return (x) => !seen.has(key(x)) && seen.add(key(x));
}

const WEEKDAYS = ['dimanche', 'lundi', 'mardi', 'mercredi', 'jeudi', 'vendredi', 'samedi'];
const MONTHS = ['janv.', 'févr.', 'mars', 'avr.', 'mai', 'juin', 'juil.', 'août', 'sept.', 'oct.', 'nov.', 'déc.'];
/** « aujourd’hui », « hier », « mardi », « 18 déc. » */
export function when(day, today) {
  const d = new Date(day * DAY);
  if (today - day < 2) return today === day ? 'aujourd’hui' : 'hier';
  return today - day < 7 ? WEEKDAYS[d.getUTCDay()] : `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}`;
}

/* SB'Music ne connaît pas les albums de Deezer : la page d'une sortie s'ouvre par son artiste et son titre. */
const FIND = 'find:';
export const releaseId = (r) => `${FIND}${r.artist}\t${r.title}`;
/** { artist, title } d'un identifiant fait par `releaseId`, sinon null. */
export function releaseOf(id) {
  if (!id.startsWith(FIND)) return null;
  const [artist, title = ''] = id.slice(FIND.length).split('\t');
  return { artist, title };
}
/** Cette sortie dans une recherche SB'Music : { album }, { track } (un de ses titres), ou null. */
export function findRelease({ artist, title }, { albums, tracks }) {
  const key = songKey(title);
  const album = albums.find((a) => a.id && songKey(a.title) === key && plays({ artist: a.artist || '' }, artist));
  if (album) return { album };
  const mine = tracks.filter((t) => t.id && plays(t, artist));
  // Un single peut être rangé dans un album d'un autre nom.
  const track = mine.find((t) => t.album && songKey(t.album) === key) || mine.find((t) => songKey(t.title) === key);
  return track ? { track } : null;
}

/* ---------- Le top du moment ---------- */

/** Playlist « Top France » de Deezer. */
export const TOP_LIST = 1109890291;
export const TOP_ALL = 30;
/** Titres cherchés d'un coup sur SB'Music : celui qu'on touche et les suivants. */
const TOP_QUEUE = 8;

/** Réponse Deezer → [{ title, short, artist, image }]. */
export const topSongs = (v, max = TOP_ALL) => (v?.data || []).filter((t) => t?.title && t.artist?.name).slice(0, max)
  .map((t) => ({ title: t.title, short: t.title_short || t.title, artist: t.artist.name, image: t.album?.cover_xl || t.album?.cover_big || null }));

/** Combien en chercher, selon les requêtes libres : au moins le titre touché. */
export const topCount = (free) => Math.min(TOP_QUEUE, Math.max(1, Math.floor(free / TRIES)));

/**
 * Recherches à essayer l'une après l'autre jusqu'à trouver le titre : SB'Music peut ne pas le rendre
 * quand on tape le titre et l'artiste ensemble, alors qu'il le rend pour le titre seul.
 */
const TRIES = 3;
export const songQueries = (song) => [`${song.short} ${song.artist}`, song.short, song.artist];

/** Ce titre parmi ceux trouvés sur SB'Music, ou null : jamais un autre titre du même artiste. */
export function findSong(song, tracks) {
  const mine = tracks.filter((t) => t.id && plays(t, song.artist));
  const long = songKey(song.title), short = songKey(song.short);
  return mine.find((t) => songKey(t.title) === long) || mine.find((t) => songKey(t.title) === short)
    || mine.find((t) => short && songKey(t.title).startsWith(`${short} `)) || null;
}
