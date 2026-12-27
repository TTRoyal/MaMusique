// Le lecteur d'un appareil tel qu'il circule entre les apps, quel appareil tient la musique, et ce qui la
// déplace. Mêmes règles que pc/src/devices.rs, pc/src/deck.rs et devices/Devices.kt : les modifier ensemble.

import * as sleep from './sleep.js';

/** Titres publiés autour du titre en cours, et taille maximale de l'état (le serveur refuse 64 Ko). */
const AROUND = 200;
const MAX_BYTES = 60_000;

const encoder = new TextEncoder();
const size = (v) => encoder.encode(JSON.stringify(v)).length + 1;
const repeats = new Set(['all', 'one']);

export const EMPTY = Object.freeze({ playing: false, position: 0, at: 0, volume: 1, shuffle: false, repeat: 'off', source: null, playlist: null, track: null, queue: [], index: 0, used: 0, sleep: null });

/** État à envoyer. `line` : un titre au format commun (log.trackJson). */
export function pack({ queue, index, party = null, sleep: timer = null, ...rest }, line) {
  const from = Math.max(0, index - 50);
  const lines = queue.slice(from, from + AROUND).map((t) => ({ ...line(t), ...(t.auto ? { auto: true } : {}), ...(t.chosen ? { chosen: true } : {}) }));
  let at = index - from;
  const max = MAX_BYTES - (party ? Math.min(size(party), MAX_BYTES / 2) : 0);
  let total = lines.reduce((n, l) => n + size(l), 0);
  // Trop long : on retire d'abord la fin, puis les titres déjà passés.
  while (total > max && lines.length > 1) {
    if (lines.length > at + 1) total -= size(lines.pop());
    else { total -= size(lines.shift()); at--; }
  }
  const track = queue[index];
  // `multi` : une app d'avant ne le dit pas, le serveur la laisse alors seule à jouer.
  return { ...rest, multi: true, track: track ? line(track) : null, queue: lines, index: Math.max(0, at), party, sleep: sleep.write(timer) };
}

const titled = (t) => ({ ...t, title: t.title || '', artist: t.artist || '' });

/** État reçu, vieux de `age` ms ; null s'il n'y en a pas. */
export function parse(v, age = 0, now = Date.now()) {
  if (!v || typeof v !== 'object') return null;
  const track = v.track?.id ? titled(v.track) : null;
  let queue = (Array.isArray(v.queue) ? v.queue : []).filter((t) => t?.id).map(titled);
  let index = Number.isInteger(v.index) && v.index > 0 ? v.index : 0;
  // File absente ou décalée : au moins le titre en cours.
  if (track && queue[index]?.id !== track.id) {
    index = queue.findIndex((t) => t.id === track.id);
    if (index < 0) { queue = [track]; index = 0; }
  }
  return {
    playing: v.playing === true, position: Math.max(0, Number(v.position) || 0), at: now - age,
    volume: Math.min(1, Math.max(0, Number(v.volume ?? 1) || 0)), shuffle: v.shuffle === true, repeat: repeats.has(v.repeat) ? v.repeat : 'off',
    source: v.source || null, playlist: v.playlist || null, track, queue, index, used: Number(v.used) || 0, sleep: sleep.read(v.sleep, age, now),
  };
}

export function positionOf(s, now = Date.now()) {
  const p = s.position + (s.playing ? (now - s.at) / 1000 : 0);
  return s.track?.duration > 0 ? Math.min(p, s.track.duration) : p;
}

const at = (s, position, now) => ({ ...s, position, at: now });
const go = (s, index, now) => (s.queue[index] ? { ...at(s, 0, now), track: s.queue[index], index, playing: true } : s);
const coming = (queue, index, id) => queue.findIndex((t, i) => i > index && t.id === id);

/** Ce que sera le lecteur `s` une fois la commande exécutée : montré, ou joué ici, sans attendre. */
export function expect(s, cmd, now = Date.now()) {
  switch (cmd.action) {
    case 'play': case 'pause': return { ...at(s, positionOf(s, now), now), playing: cmd.action === 'play' };
    case 'seek': return at(s, cmd.position || 0, now);
    case 'next': return s.index + 1 < s.queue.length ? go(s, s.index + 1, now) : s.repeat === 'all' ? go(s, 0, now) : s;
    case 'previous': return (positionOf(s, now) > 3 && !String(s.track?.id).startsWith('radio:')) || !s.index ? at(s, 0, now) : go(s, s.index - 1, now);
    case 'take': case 'queue': return { ...(parse(cmd.state, 0, now) || s), used: s.used };
    case 'shuffle': return { ...s, shuffle: cmd.value === true };
    case 'repeat': return { ...s, repeat: cmd.value };
    case 'sleep': return { ...s, sleep: sleep.read(cmd.value, 0, now) };
    case 'party_remove': { const i = coming(s.queue, s.index, cmd.id); return i < 0 ? s : { ...s, queue: s.queue.toSpliced(i, 1) }; }
    case 'party_move': {
      const i = coming(s.queue, s.index, cmd.id);
      if (i < 0) return s;
      const queue = s.queue.toSpliced(i, 1);
      const before = coming(queue, s.index, cmd.before);
      const to = before < 0 ? queue.length : before;
      // Une suggestion remontée parmi les titres choisis en devient un.
      const chosen = to === s.index + 1 || !queue[to - 1]?.auto;
      return { ...s, queue: queue.toSpliced(to, 0, chosen ? { ...s.queue[i], auto: undefined } : s.queue[i]) };
    }
    default: return s;
  }
}

/** Effet attendu d'une commande sur la soirée de l'appareil. */
export function expectParty(p, cmd) {
  switch (cmd.action) {
    case 'party_control': return { ...p, control: cmd.value };
    case 'party_fill': return { ...p, filling: true };
    case 'party_guest': {
      const change = Object.fromEntries(['control', 'blocked'].filter((k) => cmd[k] !== undefined && cmd[k] !== null).map((k) => [k, cmd[k]]));
      return { ...p, people: (p.people || []).map((g) => (g.id === cmd.guest ? { ...g, ...change } : g)) };
    }
    default: return p;
  }
}

export const isPlaying = (d) => d.online && !!d.state?.playing;
/** Le son sort de cet appareil, ou il tient la soirée. */
export const isSounding = (d) => d.online && !!(d.state?.playing || d.party);
/** Entre deux appareils qui jouent, le plus grand garde le son. Une soirée passe avant tout. */
export const outranks = (a, b) => (!!a.party !== !!b.party ? !!a.party : a.used > b.used);

/**
 * LE choix de ce qui amène le son sur cet appareil quand la musique est sur un autre ; `playing` : elle y
 * joue. `start` : lancer un titre ou appuyer sur lecture ; `skip` : titre suivant ou précédent ; `adjust` :
 * pause, déplacement dans le titre, file, aléatoire, répétition.
 */
export const comesHere = (act, playing) => ({
  start: true,
  skip: !playing, // en pause, changer de titre relance la lecture
  adjust: false,
})[act];

/**
 * L'autre appareil qui tient la musique, ou null pour celui-ci. Même éteint, le dernier à avoir joué la
 * garde : on la reprend de là. `playing`, `used` et `empty` (rien dans la file) : le lecteur d'ici.
 */
export function pick(list, { playing, used, empty }) {
  if (playing) return null;
  const last = (d) => d.state?.used || 0;
  // La file d'une soirée dont l'hôte est éteint n'est pas ta musique : elle se reprend depuis sa page.
  const [d] = list.filter((x) => (x.party ? x.online : x.state?.track))
    .sort((a, b) => !!b.party - !!a.party || isPlaying(b) - isPlaying(a) || last(b) - last(a));
  return d && (empty || isSounding(d) || last(d) > used) ? d : null;
}
