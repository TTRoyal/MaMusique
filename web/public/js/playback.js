// Le lecteur d'un appareil tel qu'il circule entre les apps, et le choix de celui qu'on montre. Mêmes
// règles que `Playback` et `Choice` de pc/src/devices.rs et que devices/Devices.kt : les modifier ensemble.

/** Titres publiés autour du titre en cours, et taille maximale de l'état (le serveur refuse 64 Ko). */
const AROUND = 200;
const MAX_BYTES = 60_000;
/** Tant qu'on n'a rien choisi, un appareil en pause depuis plus longtemps n'est plus contrôlé. */
const RECENT = 10 * 60_000;

const encoder = new TextEncoder();
const size = (v) => encoder.encode(JSON.stringify(v)).length + 1;
const repeats = new Set(['all', 'one']);

export const EMPTY = Object.freeze({ playing: false, position: 0, at: 0, volume: 1, shuffle: false, repeat: 'off', source: null, playlist: null, track: null, queue: [], index: 0, used: 0 });

/** État à envoyer. `line` : un titre au format commun (log.trackJson). */
export function pack({ queue, index, party = null, ...rest }, line) {
  const from = Math.max(0, index - 50);
  const lines = queue.slice(from, from + AROUND).map((t) => ({ ...line(t), ...(t.auto ? { auto: true } : {}) }));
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
  return { ...rest, multi: true, track: track ? line(track) : null, queue: lines, index: Math.max(0, at), party };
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
    source: v.source || null, playlist: v.playlist || null, track, queue, index, used: Number(v.used) || 0,
  };
}

export function positionOf(s, now = Date.now()) {
  const p = s.position + (s.playing ? (now - s.at) / 1000 : 0);
  return s.track?.duration > 0 ? Math.min(p, s.track.duration) : p;
}

const at = (s, position, now) => ({ ...s, position, at: now });
const go = (s, index, now) => (s.queue[index] ? { ...at(s, 0, now), track: s.queue[index], index, playing: true } : s);
const coming = (queue, index, id) => queue.findIndex((t, i) => i > index && t.id === id);

/** Ce que sera le lecteur `s` une fois la commande exécutée : montré sans attendre la réponse. */
export function expect(s, cmd, now = Date.now()) {
  const next = (() => {
    switch (cmd.action) {
      case 'play': case 'pause': return { ...at(s, positionOf(s, now), now), playing: cmd.action === 'play' };
      case 'seek': return at(s, cmd.position || 0, now);
      case 'next': return s.index + 1 < s.queue.length ? go(s, s.index + 1, now) : s.repeat === 'all' ? go(s, 0, now) : s;
      case 'previous': return (positionOf(s, now) > 3 && !String(s.track?.id).startsWith('radio:')) || !s.index ? at(s, 0, now) : go(s, s.index - 1, now);
      case 'take': case 'queue': return parse(cmd.state, 0, now) || s;
      case 'shuffle': return { ...s, shuffle: cmd.value === true };
      case 'repeat': return { ...s, repeat: cmd.value };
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
  })();
  return { ...next, used: now };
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

/**
 * L'autre appareil à contrôler, ou null pour celui-ci. `choice` : null (rien de choisi encore), « here »
 * ou l'id d'un appareil. `playing` et `used` : le lecteur d'ici.
 */
export function pick(choice, list, playing, used, now = Date.now()) {
  if (choice === 'here') return null;
  const online = list.filter((d) => d.online);
  // Éteint : on revient sur celui-ci, le temps qu'il réapparaisse.
  if (choice) return online.find((d) => d.id === choice) || null;
  if (playing) return null;
  const last = (d) => d.state?.used || 0;
  const [d] = online.filter((x) => x.state?.track && (x.state.playing || x.party || now - last(x) < RECENT))
    .sort((a, b) => !!b.party - !!a.party || isPlaying(b) - isPlaying(a) || last(b) - last(a));
  return d && (d.party || isPlaying(d) || last(d) > used) ? d : null;
}
