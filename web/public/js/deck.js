// Le lecteur que montre l'interface : celui d'ici (player.js), ou celui de l'appareil choisi derrière le
// bouton « Appareils ». Ses boutons, sa file et les titres lancés n'agissent que sur lui ; les autres
// continuent. Comme pc/src/deck.rs. Toute action nouvelle du lecteur doit passer par ici, sinon elle
// n'agit que sur cet appareil.
import * as devices from './devices.js';
import * as log from './log.js';
import * as player from './player.js';
import { EMPTY, pack, positionOf } from './playback.js';

// Ce qui n'est pas redéfini plus bas ne concerne que cet appareil (volume, transitions…).
export * from './player.js';

/** Clés stables des titres d'un autre appareil. Négatives : jamais celles de la file d'ici. */
const keys = new Map();
const views = new WeakMap();
function view(s) {
  if (!views.has(s)) {
    const count = {};
    views.set(s, s.queue.map((t) => {
      const id = `${t.id}#${(count[t.id] = (count[t.id] || 0) + 1)}`;
      if (!keys.has(id)) keys.set(id, -1 - keys.size);
      return { ...t, key: keys.get(id) };
    }));
  }
  return views.get(s);
}

/** L'autre appareil contrôlé et son lecteur, ou null. */
function there() {
  const d = devices.shown();
  return d && { d, s: d.state || EMPTY };
}
/** Le lecteur d'ici, sur le point de changer. */
function here() {
  devices.settleHere();
  return player;
}

export const state = {
  get queue() { const t = there(); return t ? view(t.s) : player.state.queue; },
  get pos() { const t = there(); return t ? (t.s.track ? t.s.index : -1) : player.state.pos; },
  get loading() { return !there() && player.state.loading; },
  get error() { return there() ? null : player.state.error; },
  /** Celui d'ici : le volume des autres appareils se règle sur eux. */
  get volume() { return player.state.volume; },
};
for (const k of ['playing', 'shuffle', 'repeat', 'source', 'playlist']) {
  Object.defineProperty(state, k, { get: () => (there()?.s || player.state)[k], enumerable: true });
}

export function subscribe(fn) {
  const stops = [player.subscribe(() => fn(state)), devices.subscribe(() => fn(state))];
  return () => stops.forEach((stop) => stop());
}
export const current = () => state.queue[state.pos] || null;
export const upNext = () => state.queue.slice(state.pos + 1);
export const hasNext = () => { const { queue, pos, repeat } = state; return pos + 1 < queue.length || (repeat === 'all' && queue.length > 0); };
export const position = () => { const t = there(); return t ? positionOf(t.s) : player.position(); };
export const duration = () => { const t = there(); return t ? t.s.track?.duration || 0 : player.duration(); };
/** Le mix DJ à l'écran : seulement celui qu'on entend ici. */
export const mixView = () => (there() ? null : player.mixView());
export const playing = (source) => state.source === source && state.playing;
export const playOrToggle = (source, fn) => (state.source === source && current() ? toggle() : fn());

/** Commande à l'appareil contrôlé, sinon `local` sur celui-ci. */
function act(cmd, local) {
  const t = there();
  return t ? devices.send(cmd, t.d) : local(here());
}
/** Fait jouer ou change la file de l'appareil contrôlé. */
const give = ({ d, s }, action, change) =>
  devices.send({ action, state: pack({ playing: s.playing, position: positionOf(s), volume: s.volume, shuffle: s.shuffle, repeat: s.repeat, source: s.source || '', playlist: s.playlist, used: Date.now(), queue: s.queue, index: s.index, ...change }, log.trackJson) }, d);

export function playQueue(tracks, index = 0, options = {}) {
  const t = there();
  if (!t) return here().playQueue(tracks, index, options);
  if (!tracks.length) return;
  const shuffle = options.shuffle ?? t.s.shuffle;
  const [queue, at] = player.arrange(tracks, index, shuffle, options.shuffle === true);
  // En soirée, les titres des invités gardent leur place : c'est l'hôte qui range.
  if (t.d.party) return devices.send({ action: 'party_play', tracks: queue.slice(0, 100).map(log.trackJson), index: at }, t.d);
  give(t, 'take', { queue, index: at, playing: true, position: 0, shuffle, source: options.source || '', playlist: options.playlist || null });
}
export function playNext(track) {
  const t = there();
  if (!t) return here().playNext(track);
  if (t.d.party) return devices.send({ action: 'party_next', tracks: [log.trackJson(track)] }, t.d);
  if (!t.s.track) return playQueue([track]);
  give(t, 'queue', { queue: t.s.queue.toSpliced(t.s.index + 1, 0, track) });
}
/** Après les titres choisis, avant les suggestions. */
export function enqueue(track) {
  const t = there();
  if (!t) return here().enqueue(track);
  if (t.d.party) return devices.send({ action: 'party_add', tracks: [log.trackJson(track)] }, t.d);
  if (!t.s.track) return playQueue([track]);
  const auto = t.s.queue.findIndex((x, i) => i > t.s.index && x.auto);
  give(t, 'queue', { queue: t.s.queue.toSpliced(auto < 0 ? t.s.queue.length : auto, 0, track) });
}

export const toggle = () => { if (current()) act({ action: state.playing ? 'pause' : 'play' }, (p) => p.toggle()); };
export const next = () => { if (hasNext()) act({ action: 'next' }, (p) => p.next()); };
export const previous = () => act({ action: 'previous' }, (p) => p.previous());
export const seek = (secs) => act({ action: 'seek', position: Math.max(0, secs) }, (p) => p.seek(secs));
export const setShuffle = (on) => act({ action: 'shuffle', value: on }, (p) => p.setShuffle(on));
export const cycleRepeat = () => act({ action: 'repeat', value: player.REPEATS[state.repeat] }, (p) => p.cycleRepeat());

const find = (t, key) => view(t.s).findIndex((x) => x.key === key);
export function jump(key) {
  const t = there();
  if (!t) return here().jump(key);
  const index = find(t, key);
  if (index < 0) return;
  if (t.d.party) return devices.send({ action: 'party_jump', id: t.s.queue[index].id }, t.d);
  give(t, 'take', { index, playing: true, position: 0 });
}
export function removeFromQueue(key) {
  const t = there();
  if (!t) return here().removeFromQueue(key);
  const i = find(t, key);
  if (i <= t.s.index) return;
  if (t.d.party) return devices.send({ action: 'party_remove', id: t.s.queue[i].id }, t.d);
  give(t, 'queue', { queue: t.s.queue.toSpliced(i, 1) });
}
/** Déplace un titre à venir de `by` places. */
export function moveInQueue(key, by) {
  const t = there();
  if (!t) return here().moveInQueue(key, by);
  const i = find(t, key), j = i + by, { queue, index } = t.s;
  if (i <= index || j <= index || j >= queue.length) return;
  const rest = queue.toSpliced(i, 1);
  if (t.d.party) return devices.send({ action: 'party_move', id: queue[i].id, before: rest[j]?.id ?? null }, t.d);
  give(t, 'queue', { queue: rest.toSpliced(j, 0, queue[i]) });
}
