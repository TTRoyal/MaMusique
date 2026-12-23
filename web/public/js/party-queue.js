// La file pendant une soirée, comme pc/src/player/party_queue.rs et GuestQueue.kt.
// `s` : {queue, pos}. `placed` : titre mis à cette place par toi, les ajouts passent après lui.

/** Place `t` après les titres des invités (`guests` : ids) et ceux que tu as placés, avant la suite
 *  automatique ; déjà à venir plus loin, il avance. Rend sa place à venir (1 = le prochain). */
export function insertGuest(s, t, guests) {
  const from = s.pos + 1;
  s.queue = s.queue.filter((x, i) => i < from || x.id !== t.id);
  const last = s.queue.findLastIndex((x, i) => i >= from && (guests.has(x.id) || x.placed));
  const auto = s.queue.findIndex((x, i) => i >= from && x.auto);
  const at = Math.max(from, Math.min(last + 1, auto < 0 ? s.queue.length : auto));
  s.queue.splice(at, 0, t);
  return at - s.pos;
}

/** `list[index]` devient le titre en cours ; les titres choisis restent, la suite de `list` devient des suggestions. */
export function playOver(s, list, index) {
  const chosen = { ...list[index], auto: false };
  const known = new Set([chosen.id]);
  const fresh = (t) => !known.has(t.id) && known.add(t.id);
  s.queue = [
    ...s.queue.slice(0, s.pos + 1), chosen,
    ...s.queue.slice(s.pos + 1).filter((t) => !t.auto && fresh(t)),
    ...list.slice(index + 1, index + 101).filter(fresh).map((t) => ({ ...t, auto: true })),
  ];
  s.pos++;
}

/** Déplace le titre `key` à la place `to`. Il garde ensuite cette place, sauf une suggestion restée parmi les autres. */
export function shift(s, key, to) {
  const from = s.queue.findIndex((t) => t.key === key);
  if (from <= s.pos || from === to) return false;
  const [t] = s.queue.splice(from, 1);
  const at = Math.min(Math.max(to, s.pos + 1), s.queue.length);
  const among = t.auto && at > s.pos + 1 && s.queue[at - 1].auto;
  s.queue.splice(at, 0, among ? t : { ...t, auto: false, placed: true });
  return true;
}

/** La file mise de côté `old` revient sans couper le titre en cours. */
export function resumeAfterCurrent(s, old) {
  const cur = { ...s.queue[s.pos], auto: false, placed: false };
  const queue = [...old.queue];
  queue.splice(old.pos, queue[old.pos]?.id === cur.id ? 1 : 0, cur);
  Object.assign(s, { queue, pos: old.pos });
}
