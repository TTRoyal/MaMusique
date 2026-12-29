// Joue une liste de titres Deezer (playlists toutes prêtes, top du moment) : les premiers titres sont
// cherchés sur SB'Music, puis les suivants par petits lots quand la file se termine, pour ne pas
// dépasser la limite de requêtes. Comme pc/src/player/feed.rs et player/SongFeed.kt.
import * as api from './api.js';
import * as log from './log.js';

/** Lots essayés d'affilée quand SB'Music n'a aucun titre d'un lot. */
const DIGS = 3;
/** Ce qui reste à jouer de la dernière liste lancée : { source, songs, at }. */
let feed = null;

const wanted = (t) => t && !log.isDisliked(t.id);

async function dig(songs, at, skip) {
  for (let i = 0; i < DIGS && at < songs.length; i++) {
    const found = await api.findTop(songs, at);
    at += found.length;
    const tracks = api.uniq(found.filter((t) => wanted(t) && !skip.has(t.id)));
    if (tracks.length) return { tracks, at };
  }
  return { tracks: [], at };
}

const missing = (s) => new Error(`SB’Music n’a pas « ${s.title} ».`);
/** Ce titre seul, pour l'ajouter à la file. */
export async function one(s) {
  const t = await api.findSong(s, true);
  if (!t) throw missing(s);
  return t;
}

/** Les titres à lancer à partir de `i`. `touched` : ce titre-là précisément, sinon le premier trouvé. */
export async function start(source, songs, i = 0, touched = false) {
  let first;
  const before = api.receivedCount();
  if (touched) {
    const found = await api.findTop(songs, i);
    if (!found[0]) throw missing(songs[i]);
    first = { tracks: api.uniq([found[0], ...found.slice(1).filter(wanted)]), at: i + found.length };
  } else {
    first = await dig(songs, i, new Set());
    if (!first.tracks.length) throw new Error(`SB’Music n’a trouvé aucun de ces titres. Réessaie plus tard. (${api.receivedCount() - before} résultats reçus)`);
  }
  feed = { source, songs, at: first.at };
  return first.tracks;
}

/** Reste-t-il des titres de cette liste ? */
export const has = (source) => !!feed && feed.source === source && feed.at < feed.songs.length;

/** Le lot suivant, vide quand la liste est finie. `skip` : identifiants déjà dans la file. */
export async function more(source, skip) {
  if (!has(source)) return [];
  const mine = feed;
  const { tracks, at } = await dig(mine.songs, mine.at, skip);
  mine.at = at;
  return tracks;
}
