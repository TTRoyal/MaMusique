// Le lecteur que montre l'interface : ta musique, la même sur tous tes appareils. Le son sort d'ici
// (player.js) ou d'un autre appareil. Ce qui lance la lecture amène le son ici ; le reste agit à distance
// (`comesHere` dans playback.js). Comme pc/src/deck.rs. Toute action nouvelle du lecteur doit passer par
// ici, sinon elle n'agit que sur cet appareil.
import * as cuts from './cuts.js';
import * as devices from './devices.js';
import * as log from './log.js';
import * as onair from './onair.js';
import * as player from './player.js';
import { EMPTY, comesHere, expect, pack, positionOf } from './playback.js';
import * as sleep from './sleep.js';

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

/** L'autre appareil qui tient la musique et son lecteur, ou null. */
function there() {
  const d = devices.shown();
  return d && { d, s: d.state || EMPTY };
}
/** L'action s'envoie-t-elle à cet appareil ? Sinon elle se fait ici. Une soirée reste chez son hôte, un appareil éteint ne reçoit rien. */
const remote = ({ d, s }, kind) => d.online && (!!d.party || !comesHere(kind, s.playing));

export const state = {
  get queue() { const t = there(); return t ? view(t.s) : player.state.queue; },
  get pos() { const t = there(); return t ? (t.s.track ? t.s.index : -1) : player.state.pos; },
  get loading() { return !there() && player.state.loading; },
  get error() { return there() ? null : player.state.error; },
  /** Celui d'ici : le volume des autres appareils se règle sur eux. */
  get volume() { return player.state.volume; },
};
for (const k of ['playing', 'shuffle', 'repeat', 'source', 'playlist', 'sleep']) {
  Object.defineProperty(state, k, { get: () => (there()?.s || player.state)[k], enumerable: true });
}

export function subscribe(fn) {
  const stops = [player, devices, cuts].map((x) => x.subscribe(() => fn(state)));
  return () => stops.forEach((stop) => stop());
}
export const current = () => state.queue[state.pos] || null;
export const upNext = () => state.queue.slice(state.pos + 1);
/** Le style coupé qui fera sauter ce titre à venir, ou null. Une soirée joue tout. */
export const cutBy = (t) => ((there()?.d.party || player.inParty()) ? null : cuts.why(t));
export const hasNext = () => { const { queue, pos, repeat } = state; return pos + 1 < queue.length || (repeat === 'all' && queue.length > 0); };
export const position = () => { const t = there(); return t ? positionOf(t.s) : player.position(); };
export const duration = () => { const t = there(); return t ? t.s.track?.duration || 0 : player.duration(); };
/** Le mix DJ à l'écran : seulement celui qu'on entend ici. */
export const mixView = () => (there() ? null : player.mixView());
export const playing = (source) => state.source === source && state.playing;
export const playOrToggle = (source, fn) => (state.source === source && current() ? toggle() : fn());

/** Commande du lecteur, `kind` au sens de `comesHere` : à distance, sinon `local` ici. */
function act(kind, cmd, local) {
  const t = there();
  if (!t) return local();
  return remote(t, kind) ? devices.send(cmd, t.d) : devices.load(expect(t.s, cmd));
}
/** Fait jouer ou change la file de l'appareil qui tient la musique, ou la reprend ici avec ce changement. */
const give = ({ s }, kind, action, change) =>
  act(kind, { action, state: pack({ playing: s.playing, position: positionOf(s), volume: s.volume, shuffle: s.shuffle, repeat: s.repeat, source: s.source || '', playlist: s.playlist, sleep: s.sleep, used: s.used, queue: s.queue, index: s.index, ...change }, log.trackJson) });

export function playQueue(tracks, index = 0, options = {}) {
  const t = there();
  if (!tracks.length) return;
  if (!t || !remote(t, 'start')) {
    // Aléatoire, répétition et minuteur suivent la musique.
    if (t) {
      Object.assign(player.state, { shuffle: t.s.shuffle, repeat: t.s.repeat });
      // Le même épisode, lancé d'ici : il continue où il en est là-bas.
      onair.live(t.s.track, positionOf(t.s), t.s.track?.duration);
    }
    devices.soundHere();
    const started = player.playQueue(tracks, index, options);
    if (t) player.setSleep(t.s.sleep);
    return started;
  }
  const shuffle = options.shuffle ?? t.s.shuffle;
  const [queue, at] = player.arrange(tracks, index, shuffle, options.shuffle === true);
  // En soirée, les titres des invités gardent leur place : c'est l'hôte qui range.
  if (t.d.party) return devices.send({ action: 'party_play', tracks: queue.slice(0, 100).map(log.trackJson), index: at }, t.d);
  const chosen = options.chosen ?? tracks.length === 1;
  give(t, 'start', 'take', { queue: queue.with(at, { ...queue[at], chosen }), index: at, playing: true, position: 0, shuffle, source: options.source || '', playlist: options.playlist || null });
}
export function playNext(track) {
  const t = there();
  if (!t) return player.playNext(track);
  if (t.d.party) return devices.send({ action: 'party_next', tracks: [log.trackJson(track)] }, t.d);
  give(t, 'adjust', 'queue', { queue: t.s.queue.toSpliced(t.s.index + 1, 0, { ...track, chosen: true }) });
}
/** Après les titres choisis, avant les suggestions. */
export function enqueue(track) {
  const t = there();
  if (!t) return player.enqueue(track);
  if (t.d.party) return devices.send({ action: 'party_add', tracks: [log.trackJson(track)] }, t.d);
  const auto = t.s.queue.findIndex((x, i) => i > t.s.index && x.auto);
  give(t, 'adjust', 'queue', { queue: t.s.queue.toSpliced(auto < 0 ? t.s.queue.length : auto, 0, { ...track, chosen: true }) });
}

export const toggle = () => { if (current()) act(state.playing ? 'adjust' : 'start', { action: state.playing ? 'pause' : 'play' }, player.toggle); };
export const next = () => { if (hasNext()) act('skip', { action: 'next' }, player.next); };
export const previous = () => act('skip', { action: 'previous' }, player.previous);
export const seek = (secs) => act('adjust', { action: 'seek', position: Math.max(0, secs) }, () => player.seek(secs));
export function setShuffle(on) {
  const t = there();
  if (t && remote(t, 'adjust')) return devices.send({ action: 'shuffle', value: on }, t.d);
  if (t) devices.load(t.s);
  player.setShuffle(on);
}
export const cycleRepeat = () => act('adjust', { action: 'repeat', value: player.REPEATS[state.repeat] }, player.cycleRepeat);
/** Minuteur de sommeil (sleep.js), ou null pour l'enlever. */
export const setSleep = (s) => { if (current()) act('adjust', { action: 'sleep', value: sleep.write(s) }, () => player.setSleep(s)); };

const find = (t, key) => view(t.s).findIndex((x) => x.key === key);
export function jump(key) {
  const t = there();
  if (!t) return player.jump(key);
  const index = find(t, key);
  if (index < 0) return;
  if (t.d.party) return devices.send({ action: 'party_jump', id: t.s.queue[index].id }, t.d);
  give(t, 'start', 'take', { queue: t.s.queue.with(index, { ...t.s.queue[index], chosen: true }), index, playing: true, position: 0 });
}
export function removeFromQueue(key) {
  const t = there();
  if (!t) return player.removeFromQueue(key);
  const i = find(t, key);
  if (i <= t.s.index) return;
  if (t.d.party) return devices.send({ action: 'party_remove', id: t.s.queue[i].id }, t.d);
  give(t, 'adjust', 'queue', { queue: t.s.queue.toSpliced(i, 1) });
}
/** Déplace un titre à venir de `by` places. */
export function moveInQueue(key, by) {
  const t = there();
  if (!t) return player.moveInQueue(key, by);
  const i = find(t, key), j = i + by, { queue, index } = t.s;
  if (i <= index || j <= index || j >= queue.length) return;
  const rest = queue.toSpliced(i, 1);
  if (t.d.party) return devices.send({ action: 'party_move', id: queue[i].id, before: rest[j]?.id ?? null }, t.d);
  give(t, 'adjust', 'queue', { queue: rest.toSpliced(j, 0, queue[i]) });
}

// Écran verrouillé, casque, touches du clavier : comme les boutons du lecteur.
if (navigator.mediaSession) {
  const on = (action, fn) => { try { navigator.mediaSession.setActionHandler(action, fn); } catch { /* action inconnue du navigateur */ } };
  on('play', () => { if (!state.playing) toggle(); });
  on('pause', () => { if (state.playing) toggle(); });
  on('nexttrack', next);
  on('previoustrack', previous);
  on('seekto', (e) => seek(e.seekTime));
  on('seekforward', (e) => seek(position() + (e.seekOffset || 10)));
  on('seekbackward', (e) => seek(position() - (e.seekOffset || 10)));
}
