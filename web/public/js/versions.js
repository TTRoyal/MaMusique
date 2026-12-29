// Les versions d'un titre dans le catalogue Deezer, pour sa date de sortie. Sans rien de propre au
// navigateur : le serveur s'en sert aussi (claude-api.mjs).
import { cleanTitle, norm } from './lyrics.js';
import { splitArtists } from './normalize.js';

/** Un titre ressort sur des compilations : on lit la date de quelques versions et on garde la première. */
const VERSIONS = 4;

/** Les numéros Deezer de ce titre : même titre, même artiste, un seul par album. Un remix n'est pas l'original. */
export function versions(list, t) {
  const title = norm(cleanTitle(t.title)), artists = splitArtists(t.artist).map(norm), albums = new Set();
  return list
    .filter((x) => x?.id && norm(cleanTitle(x.title || '')) === title && splitArtists(x.artist?.name || '').some((a) => artists.includes(norm(a))))
    .filter((x) => !albums.has(x.album?.id) && albums.add(x.album?.id))
    .slice(0, VERSIONS).map((x) => x.id);
}

/** La plus ancienne des dates, sans celles que Deezer ne connaît pas (« 0000-00-00 »). */
export const earliest = (dates) => dates.filter((d) => /^(19|20)\d\d-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/.test(d || '')).sort()[0] || '';
