// Mode DJ : prépare le mix entre deux titres (dj-worker.js), puis le joue à leur place sur une troisième
// platine. Le mix commence par quelques secondes du titre en cours et finit par quelques secondes du
// suivant : on passe de l'un à l'autre pendant que les deux jouent la même chose, calés à quelques ms.

const LEAD = 4, REST = 5;
/** Temps gardé pour fabriquer le mix (s), et avance avec laquelle on s'y met. */
const NEEDED = 8, AHEAD = 40;
/** Au-delà, décoder le titre entier demanderait trop de mémoire. */
const MAX_LENGTH = 12 * 60;

let worker = null, count = 0;
const waiting = new Map();
function ask(what, args = {}, move = []) {
  if (!worker) {
    worker = new Worker(new URL('./dj-worker.js', import.meta.url), { type: 'module' });
    worker.onmessage = ({ data }) => { const w = waiting.get(data.n); waiting.delete(data.n); if (data.error) w.no(new Error(data.error)); else w.yes(data.r); };
    worker.onerror = (e) => { e.preventDefault(); waiting.forEach((w) => w.no(new Error(e.message || 'worker'))); waiting.clear(); };
  }
  return new Promise((yes, no) => { waiting.set(++count, { yes, no }); worker.postMessage({ n: count, what, ...args }, move); });
}

/** Titres dont le son est dans le worker, dans l'ordre d'arrivée ; et ceux qui n'ont pas pu y aller. */
let ready = [];
const failed = new Map();
let working = null;

async function study(track, blobOf) {
  if (working || ready.includes(track.id)) return;
  working = track.id;
  try {
    const blob = await blobOf(track);
    if (!blob) throw new Error('son indisponible');
    const sound = await new OfflineAudioContext(2, 1, 48_000).decodeAudioData(await blob.arrayBuffer());
    const left = sound.getChannelData(0).slice(), right = (sound.numberOfChannels > 1 ? sound.getChannelData(1) : left).slice();
    const { ok } = await ask('analyze', { id: track.id, left, right }, [left.buffer, right.buffer]);
    ready = [...ready.filter((id) => id !== track.id), track.id].slice(-2);
    if (!ok) throw new Error('titre trop court');
  } catch (e) {
    console.warn('mode DJ', track.title, e.message);
    failed.set(track.id, performance.now());
  } finally { working = null; }
}
const lost = (t) => performance.now() - (failed.get(t.id) ?? -1e9) < 60_000;

/** Le mix prévu ou en cours. `phase` : armed, lead (calage), mix, tail (le suivant est lancé, calage). */
let job = null;
let making = 0;
let generation = 0;
const over = new Audio();
over.preload = 'auto';
let host = null;

/**
 * `h` : ce que le lecteur prête. blobOf(track), turn(), nextTurn(), volume(), level(platine, 0-1),
 * load(platine, track), isNext(track), handover(), tick(), changed(), play(platine), lost() (la lecture
 * est coupée).
 */
export function connect(h) {
  host = h;
  over.addEventListener('pause', () => { if (on() && !over.ended && !job.paused) { job.paused = true; host.lost(); } });
}

/** Le mix s'entend ou se cale. */
export const on = () => !!job && job.phase !== 'armed';
/** Le titre suivant a pris le dessus. */
export const dropped = () => on() && job.dropped;
const at = () => over.currentTime - LEAD;

/** Position dans le titre suivant tant que sa platine attend ; null sinon. */
export function position() {
  if (!dropped() || job.phase === 'tail') return null;
  const { plan: p, bDrop, bEnd, length } = job;
  return bDrop + (bEnd - bDrop) * Math.min(1, Math.max(0, (at() - p.drop) / (length - p.drop)));
}

/** Fin de l'animation, quand le titre suivant joue déjà tout seul. */
let last = null;
export const showing = () => on() || !!last;
/** Le geste qu'on entend, pour l'animation : { plan, from, to, at, end }. */
export function view() {
  if (last) {
    const t = (performance.now() - last.t0) / 1000;
    if (t < last.end) return { ...last, at: t };
    last = null;
  }
  if (!job || job.phase === 'armed' || job.phase === 'lead' || job.plan.gesture === 'fade') return null;
  const end = Math.max(job.plan.over, job.plan.drop + 4 * job.plan.beat), t = at();
  return t >= 0 && t < end ? { plan: job.plan, from: job.from, to: job.to, at: t, end } : null;
}

/** Le titre suivant ou le réglage a changé, ou tu t'es déplacé : on oublie le mix. */
export function cancel() {
  generation++;
  making = 0;
  last = null;
  if (!job) return;
  const j = job;
  job = null;
  clearInterval(j.timer);
  over.pause();
  over.removeAttribute('src');
  over.load();
  URL.revokeObjectURL(j.url);
  j.out.audio.playbackRate = j.into.audio.playbackRate = over.playbackRate = 1;
  if (j.phase !== 'armed') host.level(j.dropped ? j.into : j.out, 1);
  host.release(j.dropped ? j.out : j.into);
}

/** Volume du mix, quand on passe un titre ; sans valeur : celui du moment. */
export function level(x) { if (x === undefined) return job.gain; if (on()) { job.gain = x; sound(); } return x; }
/** On passe un titre : le mix ne va pas plus loin, il s'entend juste le temps de s'effacer. */
export function leave() {
  if (!on()) return;
  if (job.phase === 'lead') cancel();
  else if (job.phase === 'tail') finish();
  else clearInterval(job.timer);
}
/** Le volume général a changé, ou le calage avance. */
export function sound() {
  if (!on()) return;
  loudness(over, job.heard * job.gain, host.volume());
}

/** Sur iPhone, le volume d'une balise ne change pas : il ne reste que le muet. */
const fixed = (() => { const a = new Audio(); a.volume = 0.5; return a.volume !== 0.5; })();
/**
 * Volume `x` (0-1) d'une balise. Pour la faire taire pendant qu'on la cale, presque rien (-66 dB) plutôt
 * que zéro : muette ou à zéro, le navigateur la joue sur une autre sortie, décalée de dizaines de ms.
 */
export function loudness(audio, x, volume) {
  audio.volume = Math.min(1, Math.max(x > 0 ? 0 : 0.0005, x) * volume);
  audio.muted = volume === 0 || (fixed && x === 0);
}

export function pause() {
  // Pas encore passé sur le mix : le titre en cours joue toujours, on refera le calage.
  if (job.phase === 'lead') return cancel();
  if (job.phase === 'tail') return finish();
  job.paused = true;
  over.pause();
  job.out.audio.pause();
}
/** Reprend le mix là où il était. Faux s'il n'y en a pas. */
export function resume() {
  if (!on() || !job.paused) return false;
  job.paused = false;
  if (job.phase === 'tail') { const { into } = job; finish(); host.play(into); return true; }
  over.play().catch(() => host.lost());
  if (!job.dropped) host.play(job.out);
  return true;
}

/**
 * À appeler souvent pendant la lecture : prépare le mix, puis le lance. `out`, `into` : les platines du
 * titre en cours et du suivant. Faux si le mode DJ est impossible pour ces titres (on fera un fondu).
 */
export function step({ out, into, from, to, secs }) {
  if (on()) return true;
  if (lost(from) || lost(to)) return false;
  const pos = out.audio.currentTime, total = out.audio.duration;
  if (job) {
    if (job.from.key !== from.key || job.to.key !== to.key || job.secs !== secs) { cancel(); return true; }
    if (pos > job.plan.start - 0.5) { cancel(); return true; } // trop tard pour se caler
    if (pos >= job.plan.start - LEAD + 0.05) begin();
    return true;
  }
  if (!Number.isFinite(total)) return true;
  // Trop court, ou on vient de sauter tout près de la fin.
  if (total < 30 || total - pos < NEEDED) return false;
  if (total > MAX_LENGTH || to.duration > MAX_LENGTH) return false;
  // Le suivant d'abord s'il manque, une fois la lecture bien lancée.
  if (pos > 3 || total - pos < 60) {
    if (!ready.includes(from.id)) { study(from, host.blobOf); return true; }
    if (!ready.includes(to.id)) { study(to, host.blobOf); return true; }
  } else return true;
  if (making || total - pos > 120) return true;
  const mine = making = ++generation;
  make({ out, into, from, to, secs, after: pos + NEEDED }).catch((e) => { console.warn('mix', e.message); failed.set(to.id, performance.now()); })
    .finally(() => { if (making === mine) making = 0; });
  return true;
}

async function make({ out, into, from, to, secs, after }) {
  const mine = generation;
  const plan = await ask('plan', { from: from.id, to: to.id, dj: true, secs, turn: host.turn(), after });
  if (!plan) { await new Promise((ok) => setTimeout(ok, 1000)); return; }
  if (plan.start - after > AHEAD) { await new Promise((ok) => setTimeout(ok, 1000)); return; }
  const m = await ask('mix', { from: from.id, to: to.id, plan, lead: LEAD, rest: REST });
  if (!m || generation !== mine || out.audio.currentTime > plan.start - 0.5) return;
  const url = URL.createObjectURL(new Blob([m.wav], { type: 'audio/wav' }));
  job = { phase: 'armed', plan, out, into, from, to, secs, url, length: m.length, bDrop: m.bDrop, bEnd: m.bEnd, gain: 1, heard: 0, dropped: false, paused: false, timer: 0 };
  over.src = url;
  // Le suivant attend déjà à l'endroit où le mix le laissera.
  if (await host.load(into, to) && job?.url === url) {
    const seek = () => { into.audio.currentTime = m.bEnd; };
    if (into.audio.readyState > 0) seek(); else into.audio.addEventListener('loadedmetadata', seek, { once: true });
  }
}

function begin() {
  job.phase = 'lead';
  over.currentTime = Math.max(0, job.out.audio.currentTime - job.plan.start + LEAD);
  sound();
  const j = job;
  over.play().catch((e) => { if (job === j) { console.warn('mix', e.message); failed.set(j.to.id, performance.now()); cancel(); } });
  j.timer = setInterval(follow, 15);
}

/**
 * Rapproche `audio`, inaudible, de l'instant voulu. Vrai quand il y est. L'horloge d'une balise n'est
 * juste qu'à vitesse normale et stable : on mesure, on corrige d'un petit coup de vitesse, on remesure.
 */
function align(audio, want) {
  const now = performance.now(), s = job.sync ??= { until: now + 150, turning: false, tries: 0 };
  if (now < s.until) return false;
  if (s.turning) {
    audio.playbackRate = 1;
    Object.assign(s, { turning: false, until: now + 180 });
    return false;
  }
  const gap = want - audio.currentTime;
  if (Math.abs(gap) < (s.tries < 6 ? 0.0015 : 0.004)) return true;
  s.tries++;
  if (Math.abs(gap) > 0.4) {
    audio.currentTime = want + 0.05;
    s.until = now + 250;
    return false;
  }
  const speed = Math.min(0.4, Math.max(-0.4, gap * 5));
  audio.preservesPitch = false; // sinon le retour à la vitesse normale annule presque la correction
  audio.playbackRate = 1 + speed;
  Object.assign(s, { turning: true, until: now + (gap / speed) * 1000 - 6 });
  return false;
}

/** Passe d'un son au même son : 45 ms. `x` : où on en est ; vrai à la fin. */
function swap(set) {
  job.since ??= performance.now();
  const x = Math.min(1, (performance.now() - job.since) / 45);
  set(x);
  if (x < 1) return false;
  job.since = undefined;
  job.sync = undefined;
  return true;
}

let ticked = 0;
function follow() {
  const j = job, { plan: p, out, into } = j;
  if (j.paused) return;
  // La file a changé : le titre en cours, muet jusque-là, reprend le dessus.
  if (!j.dropped && !host.isNext(j.to)) { cancel(); host.changed(); return; }
  if (j.phase === 'lead') {
    if (over.paused || over.readyState < 3) return void (out.audio.currentTime > p.start && cancel());
    const want = out.audio.currentTime - p.start + LEAD;
    if (j.since === undefined && !align(over, want) && want < LEAD - 0.1) return;
    over.playbackRate = 1;
    if (!swap((x) => { j.heard = x; sound(); host.level(out, 1 - x); })) return;
    j.phase = 'mix';
    host.changed();
    return;
  }
  const t = at();
  if (performance.now() - ticked > 250) { ticked = performance.now(); host.tick(); }
  if (job !== j) return;
  if (!j.dropped && t >= p.drop) {
    j.dropped = true;
    out.audio.pause();
    host.nextTurn();
    host.handover();
    return;
  }
  if (j.phase === 'mix' && t >= j.length) {
    j.phase = 'tail';
    into.audio.currentTime = j.bEnd + t - j.length;
    host.level(into, 0);
    host.play(into);
  }
  if (j.phase !== 'tail') return;
  const late = t > j.length + REST - 0.4;
  if (j.since === undefined && !late && (into.audio.paused || into.audio.readyState < 3 || !align(into.audio, j.bEnd + t - j.length))) return;
  into.audio.playbackRate = 1;
  if (swap((x) => { j.heard = 1 - x; sound(); host.level(into, x * j.gain); })) finish();
}

/** Le titre suivant continue tout seul. */
function finish() {
  const { plan, from, to } = job, shown = view();
  cancel();
  if (shown) last = { plan, from, to, end: shown.end, t0: performance.now() - shown.at * 1000 };
  host.changed();
}

