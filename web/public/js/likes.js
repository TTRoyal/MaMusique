// Les titres likés connus de l'app : cœurs des listes et compte de la bibliothèque, sur grand écran.
import * as api from './api.js';
import * as log from './log.js';

let ids = null;
let loading = null;
const listeners = new Set();
const tell = () => listeners.forEach((fn) => fn());

export const onLikes = (fn) => listeners.add(fn);
export const has = (id) => !!ids?.has(id);
/** Nombre de titres likés, ou `null` tant qu'on ne sait pas. */
export const count = () => ids && ids.size;

/** Lit la liste et retient ce qu'elle contient. */
export async function tracks() {
  const list = await api.likedTracks();
  ids = new Set(list.map((t) => t.id));
  tell();
  return list;
}
export const learn = () => (ids ? null : (loading ||= tracks().catch((e) => console.warn('titres likés', e)).finally(() => { loading = null; })));

/** Change le cœur tout de suite, et le remet si SB'Music refuse. */
export async function set(track, on) {
  const { id } = track;
  mark(id, on);
  try { await api.setLiked([id], on); } catch (e) { mark(id, !on); throw e; }
  // SB'Music garde les likes mais pas leur date.
  log.add('like', { track: log.trackJson(track), on }).catch((e) => console.warn('like non noté', e));
}
export function mark(id, on) {
  if (!ids || ids.has(id) === on) return;
  if (on) ids.add(id); else ids.delete(id);
  tell();
}
