// Mode DJ : analyse d'un titre, choix du geste et fabrication du son du mix. Même algorithme que
// pc/src/player/beats.rs + dj.rs et que DjAnalysis.kt + DjMix.kt : les modifier ensemble.
// Aucun accès au navigateur ici : le fichier tourne dans dj-worker.js et dans les tests.
// PCM : Int16Array 48 kHz stéréo, voies entrelacées.

export const SR = 48_000;
const HOP = 240, HOP_S = 0.005, ZONE_S = 64, MIN_CONF = 1.8;
const { PI, abs, cos, exp, floor, log10, max, min, sin, sqrt } = Math;
const ln = Math.log;
const clamp = (x, lo, hi) => min(hi, max(lo, x));
const sum = (a) => { let s = 0; for (const v of a) s += v; return s; };
const mod = (x, n) => ((x % n) + n) % n;
/** Arrondi qui éloigne de zéro, comme en Rust et en Kotlin. */
const round = (x) => (x < 0 ? -floor(-x + 0.5) : floor(x + 0.5));

/* ---------- Analyse ---------- */

const beatOf = (z) => 60 / z.bpm;
const barOf = (z) => 240 / z.bpm;
const steady = (z) => z.bpm > 0 && z.conf >= MIN_CONF;

/** PCM entier → { duration, start, end, loud, level, head, tail }, ou null si le titre est trop court. */
export function analyze(pcm) {
  const l = levels(pcm);
  if (!l) return null;
  const frames = pcm.length / 2;
  const part = (from, to) => {
    const i = min(floor(max(from, 0) * SR), frames), j = min(floor(max(to, 0) * SR), frames);
    return zone(pcm.subarray(i * 2, max(j, i) * 2), i / SR);
  };
  return { duration: frames / SR, ...l, head: part(l.start, min(l.start + ZONE_S, l.end)), tail: part(max(l.end - ZONE_S, l.start), l.end) };
}

/** Début et fin audibles, fin du plein volume (s) et niveau de référence (médiane, dBFS). */
export function levels(pcm) {
  const total = pcm.length / 2 / SR;
  if (total < 10) return null;
  const power = (i, n) => {
    const to = min(i + n, pcm.length);
    let e = 0;
    for (let k = i; k < to; k += 2) { const m = (pcm[k] + pcm[k + 1]) / 65_536; e += m * m; }
    return 10 * log10(max(e / max((to - i) / 2, 1), 1e-12));
  };
  const secs = [];
  for (let i = 0; i < pcm.length; i += 96_000) secs.push(power(i, 96_000));
  const heard = secs.filter((d) => d >= -60).sort((a, b) => a - b);
  if (!heard.length) return null;
  const level = heard[heard.length >> 1];
  const last = secs.findLastIndex((d) => d >= level - 10);
  let end = min(last + 1, total);
  if (end > total - 1 || end < total / 2) end = total;
  let start = 0;
  for (let i = 0, k = 0; i < pcm.length; i += 4800, k++) if (power(i, 4800) >= level - 30) { start = k * 0.05; break; }
  return { start: start > 30 ? 0 : start, end, loud: loudEnd(secs, end, level), level };
}

/**
 * Fin du plein volume. On part de la dernière seconde forte et on remonte le temps tant que c'était
 * plus fort juste avant : on arrive ainsi en haut de la baisse, avant le fondu du titre.
 */
function loudEnd(secs, end, level) {
  const n = min(Math.ceil(end), secs.length);
  // Niveau moyen sur 3 s : un coup de batterie manquant ne compte pas.
  const l = Array.from({ length: n }, (_, k) => {
    const w = secs.slice(max(k - 2, 0), k + 1);
    return 10 * log10(sum(w.map((d) => 10 ** (d / 10))) / w.length);
  });
  // Une fin calme peut durer : on ne coupe pas plus de 25 s de musique, 45 s avec la baisse.
  const strong = l.findLastIndex((d) => d >= level - 4);
  let k = max(strong < 0 ? n - 1 : strong, n - 26);
  const lowest = max(n - 46, 0);
  for (;;) {
    let best = k;
    for (let j = max(k - 4, lowest); j < k; j++) if (l[j] >= l[k] + 0.5 && l[j] > l[best]) best = j;
    if (best === k) return min(k + 1, end);
    k = best;
  }
}

function zone(pcm, at) {
  const none = { bpm: 0, phrase0: at, conf: 0, key: -1, bars0: at, full: [], low: [] };
  const n = floor(pcm.length / 2 / HOP);
  if (n * HOP_S < 12) return none;
  // Énergie par pas de 5 ms : basses (< 150 Hz), aigus (> 2 kHz), tout.
  const al = 1 - exp((-2 * PI * 150) / SR), ah = 1 - exp((-2 * PI * 2000) / SR);
  let l1 = 0, l2 = 0, h1 = 0;
  const low = new Float64Array(n), high = new Float64Array(n), full = new Float64Array(n);
  for (let k = 0; k < n; k++) {
    let el = 0, eh = 0, ef = 0;
    for (let i = k * HOP * 2, to = i + HOP * 2; i < to; i += 2) {
      const m = (pcm[i] + pcm[i + 1]) * 0.5;
      l1 += al * (m - l1);
      l2 += al * (l1 - l2);
      h1 += ah * (m - h1);
      el += l2 * l2;
      eh += (m - h1) * (m - h1);
      ef += m * m;
    }
    low[k] = el / HOP; high[k] = eh / HOP; full[k] = ef / HOP;
  }
  // Lissage sur 20 ms : une note grave tenue ne doit pas ressembler à des attaques.
  const flat = (e) => Float64Array.from({ length: n }, (_, k) => ln(1 + sum(e.subarray(max(k - 2, 0), min(k + 2, n))) / 4));
  const lows = flat(low), highs = flat(high);
  // Attaques, grosse caisse d'abord.
  const on = Float64Array.from({ length: n }, (_, k) => rise(lows, k) + 0.5 * rise(highs, k));
  let mean = sum(on) / n;
  // Presque aucune attaque : une nappe, pas un rythme.
  if (mean < 0.02) return none;
  for (let k = 0; k < n; k++) on[k] = min(on[k] / mean, 12);
  mean = sum(on) / n;
  const found = tempo(on, mean);
  if (!found) return none;
  let { period, phase, conf } = found;
  // Premier temps de la mesure : là où l'accord change et où la grosse caisse appuie.
  let bars = downbeat(pcm, lows, phase, period);
  // Tempo lu à la moitié du vrai : les temps d'à côté sont aussi forts, on garde les plus logiques.
  const weight = (from) => { let s = 0; for (let k = 0, i; (i = round(from + k * period)) < n; k++) s += on[i]; return s; };
  const other = (phase + period / 2) % period;
  if (weight(other) > 0.5 * weight(phase)) {
    const alt = downbeat(pcm, lows, other, period);
    if (sharpness(pcm, other, alt.down, period) > sharpness(pcm, phase, bars.down, period)) { phase = other; bars = alt; }
  }
  const { down, changes, chroma } = bars;
  if (changes.length < 16) return none;

  // Énergie par mesure, puis début des phrases de 4 mesures : là où l'énergie ou l'accord bouge.
  const bar = period * 4, bars0 = phase + down * period;
  const nb = max(floor((n - bars0) / bar), 0);
  const db = (e, k) => {
    const i = floor(bars0 + k * bar), j = min(floor(bars0 + (k + 1) * bar), n);
    return Math.fround(10 * log10(max(sum(e.subarray(i, j)) / max(j - i, 1) / (32_768 * 32_768), 1e-12)));
  };
  const fulls = Array.from({ length: nb }, (_, k) => db(full, k)), bass = Array.from({ length: nb }, (_, k) => db(low, k));
  const moves = fulls.map((v, k) => {
    const jump = k ? max(min(abs(v - fulls[k - 1]), 12) + min(abs(bass[k] - bass[k - 1]), 12) - 1.5, 0) / 6 : 0;
    return jump + 0.1 * (changes[down + k * 4] ?? 0);
  });
  const phrase = nb >= 8 ? bestOf(4, (p) => share(moves, 4, p)) : 0;
  return { bpm: 60 / (period * HOP_S), phrase0: at + (bars0 + phrase * bar) * HOP_S, conf, key: keyOf(chroma), bars0: at + bars0 * HOP_S, full: fulls, low: bass };
}

/** Attaque : hausse du log de l'énergie sur 15 ms. */
const rise = (e, k) => (k < 4 ? 0 : max(e[k] - e[k - 3], 0));

/** Part de `v` qui tombe tous les `step` à partir de `p` (1 = ni plus ni moins qu'ailleurs). */
function share(v, step, p) {
  let s = 0;
  for (let i = p; i < v.length; i += step) s += v[i];
  return (s / max(sum(v), 1e-9)) * step;
}

function downbeat(pcm, lows, phase, period) {
  const n = lows.length, beats = max(floor((n - 1 - phase) / period), 0);
  const chroma = [], kick = [], total = new Float64Array(12);
  for (let b = 0; b < beats; b++) {
    const t = phase + b * period, c = chromaAt(pcm, floor(t * HOP) + 960);
    for (let i = 0; i < 12; i++) total[i] += c[i];
    chroma.push(c);
    const i = round(t);
    let k = 0;
    for (let j = max(i - 2, 0); j < min(i + 4, n); j++) k = max(k, rise(lows, j));
    kick.push(k);
  }
  const both = (x, y) => chroma[x].map((v, i) => v + chroma[y][i]);
  const changes = chroma.map((_, b) => (b < 2 || b + 2 > beats ? 0 : 1 - cosine(both(b - 2, b - 1), b + 1 < beats ? both(b, b + 1) : chroma[b])));
  return { down: bestOf(4, (p) => share(changes, 4, p) + 0.7 * share(kick, 4, p)), changes, chroma: total };
}

/** Les accords changent-ils pile au début des mesures ? (juste avant comparé à juste après) */
function sharpness(pcm, phase, down, period) {
  const n = floor(pcm.length / 2 / HOP);
  let s = 0;
  for (let t = phase + down * period; t < n; t += period * 4) {
    s += 1 - cosine(chromaAt(pcm, floor(max((t - period / 2) * HOP, 0)) + 960), chromaAt(pcm, floor(t * HOP) + 960));
  }
  return s;
}

function bestOf(n, score) {
  let best = 0, top = -Infinity;
  for (let p = 0; p < n; p++) { const s = score(p); if (s > top + 1e-9) { top = s; best = p; } }
  return best;
}

/** Tempo (60 à 187 BPM, préférence autour de 120), phase et netteté. Unités : pas de 5 ms. */
function tempo(on, mean) {
  const n = on.length, minLag = 64, maxLag = 200;
  // Attaques un peu élargies : l'autocorrélation tolère le jeu humain.
  const soft = Float64Array.from({ length: n }, (_, i) => (on[max(i - 1, 0)] + 2 * on[i] + on[min(i + 1, n - 1)]) / 4 - mean);
  let best = 0, top = 0;
  for (let lag = minLag; lag <= maxLag; lag++) {
    let v = 0;
    for (let i = 0; i < n - lag; i++) v += soft[i] * soft[i + lag];
    const z = Math.log2(12_000 / lag / 120) / 0.9;
    const s = (v / (n - lag)) * exp(-0.5 * z * z);
    if (s > top) { top = s; best = lag; }
  }
  if (!best) return null;
  // Période affinée sur toute la zone : on garde le peigne qui ramasse le plus d'attaques.
  const comb = (period, phase) => {
    let s = 0, k = 0;
    for (let t = phase; t < n - 1; t += period, k++) { const i = floor(t), f = t - i; s += soft[i] * (1 - f) + soft[i + 1] * f; }
    return s / max(k, 1);
  };
  const search = (lo, hi, dp, phases) => {
    let r = [-Infinity, 0, 0];
    for (let p = lo; p <= hi; p += dp) {
      const [a, b, st] = phases(p);
      for (let ph = a; ph < b; ph += st) { const s = comb(p, ph); if (s > r[0]) r = [s, p, ph]; }
    }
    return r;
  };
  const c = search(best - 1, best + 1, 0.02, (p) => [0, p, 1]);
  const [score, period, phase] = search(c[1] - 0.02, c[1] + 0.02, 0.004, (p) => [max(c[2] - 2, 0), min(c[2] + 2, p), 0.25]);
  return { period, phase, conf: (score + mean) / mean };
}

function cosine(a, b) {
  let dot = 0, na = 0, nb = 0;
  for (let i = 0; i < 12; i++) { dot += a[i] * b[i]; na += a[i] * a[i]; nb += b[i] * b[i]; }
  return na * nb <= 1e-12 ? 1 : dot / sqrt(na * nb);
}

/** Notes présentes autour d'un instant (170 ms) : FFT de 2048 points à 12 kHz. */
const N = 2048;
const hann = Float64Array.from({ length: N }, (_, i) => 0.5 - 0.5 * cos((2 * PI * i) / N));
const notes = Int8Array.from({ length: 340 }, (_, k) => (k ? mod(round(69 + 12 * Math.log2((k * 12_000) / N / 440)), 12) : 0));
function chromaAt(pcm, from) {
  const re = new Float64Array(N), im = new Float64Array(N), out = new Float64Array(12);
  if ((from + N * 4) * 2 > pcm.length) return out;
  for (let i = 0; i < N; i++) {
    let s = 0;
    for (let j = (from + i * 4) * 2, to = j + 8; j < to; j++) s += pcm[j];
    re[i] = (s / 262_144) * hann[i];
  }
  fft(re, im);
  for (let k = 22; k < 340; k++) out[notes[k]] += sqrt(re[k] * re[k] + im[k] * im[k]);
  const total = sum(out);
  return total > 1e-9 ? out.map((v) => v / total) : out;
}

function fft(re, im) {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) { [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]]; }
  }
  for (let len = 2; len <= n; len <<= 1) {
    for (let k = 0; k < len / 2; k++) {
      const s = sin((-2 * PI / len) * k), c = cos((-2 * PI / len) * k);
      for (let i = k; i < n; i += len) {
        const m = i + len / 2, x = re[m] * c - im[m] * s, y = re[m] * s + im[m] * c;
        re[m] = re[i] - x; im[m] = im[i] - y;
        re[i] += x; im[i] += y;
      }
    }
  }
}

/** Tonalité la plus proche des profils de Krumhansl : 0-11 majeur, 12-23 mineur, -1 si rien ne ressort. */
const PROFILES = [
  [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88],
  [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17],
];
function keyOf(chroma) {
  const mc = sum(chroma) / 12;
  let top = 0.5, best = -1;
  for (let root = 0; root < 12; root++) PROFILES.forEach((p, minor) => {
    const mp = sum(p) / 12;
    let a = 0, b = 0, c = 0;
    for (let i = 0; i < 12; i++) { const x = p[i] - mp, y = chroma[(i + root) % 12] - mc; a += x * y; b += x * x; c += y * y; }
    const s = b * c <= 1e-15 ? 0 : a / sqrt(b * c);
    if (s > top) { top = s; best = root + 12 * minor; }
  });
  return best;
}

/** Deux tonalités qui se superposent bien : la même, la relative, ou une quinte d'écart. Inconnue : oui. */
export function keysMatch(a, b) {
  if (a < 0 || b < 0) return true;
  const wheel = (k) => ((k >= 12 ? (k - 12 + 3) % 12 : k) * 7) % 12;
  const d = mod(wheel(a) - wheel(b), 12);
  return min(d, 12 - d) <= 1;
}

/* ---------- Choix du geste ---------- */

export const LABELS = { blend: 'Échange des basses', scratch: 'Scratch', rise: 'Montée', spin: 'Rembobinage', echo: 'Écho', fade: 'Fondu' };
/** Écart de tempo rattrapable sans que ça s'entende. */
const MAX_STRETCH = 0.08;
/** Après la transition : retour au tempo et au niveau d'origine, puis un peu de marge. */
const GLIDE_S = 8, REST_S = 2.5;
/** Le titre suivant s'ouvre un souffle avant le temps : l'attaque de la grosse caisse passe entière. */
const AHEAD_S = 0.012;

export const totalOf = (p) => p.over + GLIDE_S + REST_S;

/**
 * Prévoit la transition, commencée après `after` (s) ; null si un titre est trop court ou s'il est trop tard.
 * Temps en secondes ; sauf `start` et `bIn`, ils partent du début du mix. `drop` : le suivant prend le
 * dessus. `over` : le titre sortant est fini. `bAt`, `bIn` : entrée du suivant, et sa position à ce moment.
 */
export function plan(a, b, dj, secs, turn, after) {
  const fits = (p) => (p && p.start > max(a.start + 5, after) && p.bIn + totalOf(p) - p.bAt < b.duration - 3 ? p : null);
  // Jamais de simple fondu en mode DJ : au pire, le titre part en écho.
  if (dj) return fits(planDj(a, b, secs, turn, after)) || fits(echoOut(a, b, after));
  const s = min(secs, a.end / 3);
  return fits({ gesture: 'fade', start: a.end - s - 0.1, beat: 0.5, drop: s / 2, over: s, bAt: 0, bIn: b.start, rate: 1, gain: 1 });
}

/** Volume du titre suivant ramené vers celui du titre en cours. */
const matchGain = (a, b) => 10 ** (clamp(a.level - b.level, -4, 4) / 20);

/** Sans rythme à suivre : le titre part en écho et le suivant tombe dessus. */
function echoOut(a, b, after) {
  const drop = 4, start = max(a.loud - drop - 0.2, after + 0.05);
  return start + drop > a.end ? null : { gesture: 'echo', start, beat: 0.5, drop, over: drop, bAt: drop - AHEAD_S, bIn: slamEntry(b), rate: 1, gain: matchGain(a, b) };
}

const SLAMS = ['scratch', 'rise', 'spin', 'echo'];
function planDj(a, b, secs, turn, after) {
  const ta = a.tail, hb = b.head, gain = matchGain(a, b);
  if (!steady(ta)) return null;
  const beat = beatOf(ta), bar = barOf(ta), exit = outPoint(a);
  // Même tempo, au double ou à la moitié près.
  const rate = [1, 2, 0.5].map((o) => ta.bpm / (max(hb.bpm, 1) * o)).find((r) => abs(r - 1) <= MAX_STRETCH);
  const together = steady(hb) && rate !== undefined && keysMatch(ta.key, hb.key);
  if (together && turn % 2 === 0) {
    const want = secs / beat, far = (x) => abs(ln(x / want));
    const n = [16, 32, 64].reduce((x, y) => (far(y) < far(x) ? y : x));
    const half = (n / 2) * beat;
    // L'échange tombe sur une phrase, avec assez de titre après pour finir.
    let swap = exit;
    while (swap + half > a.duration) swap -= 4 * bar;
    // Tu as avancé dans le titre : on recule d'autant de mesures qu'il faut, s'il en reste.
    while (swap - half <= after) swap += bar;
    if (swap + half <= a.duration) return { gesture: 'blend', start: swap - half, beat, drop: half, over: 2 * half, bAt: 0, bIn: blendEntry(b, half * rate), rate, gain };
  }
  let gesture = SLAMS[(together ? floor(turn / 2) : turn) % 4];
  if (gesture === 'scratch' && !steady(hb)) gesture = 'rise';
  const drop = beat * (gesture === 'rise' ? 16 : 8);
  let out = exit;
  while (out - drop <= after) out += bar;
  return out > a.end + 0.1 ? null : { gesture, start: out - drop, beat, drop, over: drop, bAt: drop - AHEAD_S, bIn: slamEntry(b), rate: 1, gain };
}

/** Où quitter le titre : à la fin d'une phrase, avant que le volume commence à baisser. */
function outPoint(a) {
  const z = a.tail, phrase = 4 * barOf(z);
  // La fin du plein volume est connue à une seconde près.
  const t = min(a.loud + 1.2, a.end + 0.3 * beatOf(z));
  return z.phrase0 + floor((t - z.phrase0) / phrase) * phrase;
}

/** Premier début de phrase où les basses sont là (le « drop », le couplet…). */
function firstDrop(b) {
  const z = b.head;
  const low = [...z.low].sort((x, y) => x - y)[floor((z.low.length * 7) / 10)] ?? -99;
  for (let k = max(round((z.phrase0 - z.bars0) / barOf(z)), 0); k < z.full.length; k += 4) if (z.low[k] >= low - 4 && z.full[k] >= b.level - 5) return z.bars0 + k * barOf(z);
  return z.phrase0;
}

/** Entrée d'un titre qui tombe d'un coup : son drop, sans sauter plus de 16 s d'intro. */
function slamEntry(b) {
  if (!steady(b.head)) return b.start;
  const d = firstDrop(b);
  return max((d - b.start <= 16 ? d : b.head.bars0) - AHEAD_S, 0);
}

/** Entrée d'un titre mixé : son drop doit tomber sur l'échange des basses, `lead` secondes plus loin. */
function blendEntry(b, lead) {
  const z = b.head;
  let t = firstDrop(b) - lead;
  while (t > b.start + 16) t -= 4 * barOf(z);
  while (t < z.bars0 - 0.01) t += barOf(z);
  return t;
}

/* ---------- Fabrication du son ---------- */

/** Filtre à variable d'état (12 dB/octave), stable même quand la fréquence bouge vite. */
class Svf {
  s1 = 0; s2 = 0; band = 0;
  /** Passe-haut ; le passe-bande est dans `band`. */
  run(x, t) {
    const v3 = x - this.s2, v1 = t.a1 * this.s1 + t.a2 * v3, v2 = this.s2 + t.a2 * this.s1 + t.a3 * v3;
    this.s1 = 2 * v1 - this.s1;
    this.s2 = 2 * v2 - this.s2;
    this.band = v1;
    return x - t.k * v1 - v2;
  }
}
function tune(hz, k) {
  const g = Math.tan((PI * clamp(hz, 10, 18_000)) / SR), a1 = 1 / (1 + g * (g + k));
  return { a1, a2: g * a1, a3: g * g * a1, k };
}

/** Une voie stéréo : deux passe-haut pour couper les basses, un pour le filtre. */
class Channel {
  constructor(k) {
    this.now = { ...k };
    this.f = [0, 1].map(() => [new Svf(), new Svf(), new Svf()]);
    this.low = tune(190, 1.3);
    this.swept = tune(k.hp, 1.1);
    this.out = [0, 0];
  }
  retune(k) { this.now.hp = k.hp; this.swept = tune(k.hp, 1.1); }
  run(x0, x1, k) {
    // Boutons rejoints en 1 ms environ : net, mais sans clic.
    const now = this.now;
    now.gain += (k.gain - now.gain) * 0.02;
    now.kill += (k.kill - now.kill) * 0.02;
    now.send += (k.send - now.send) * 0.02;
    const wet = clamp((now.hp - 10) / 30, 0, 1);
    for (let c = 0; c < 2; c++) {
      const f = this.f[c];
      let v = c ? x1 : x0;
      const cut = f[1].run(f[0].run(v, this.low), this.low);
      v += now.kill * (cut - v);
      const hp = f[2].run(v, this.swept);
      v += wet * (hp - v);
      this.out[c] = v * now.gain;
    }
    return this.out;
  }
}

export function smooth(e0, e1, x) {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
}
/** Balayage de fréquence régulier à l'oreille. */
const sweep = (lo, hi, x) => lo * (hi / lo) ** clamp(x, 0, 1);

/** Tête de lecture du titre sortant, en temps depuis le début du mix, et son niveau. */
function head(g, b, drop, frames) {
  // Boucle : `len` temps répétés à partir de `from`, bords adoucis sur 2 ms.
  const turn = (from, len) => { const p = mod(b - from, len); return [from + p, min((min(p, len - p) * frames) / 96, 1)]; };
  if (b < drop) {
    if (g === 'blend' && b >= drop - 2) return turn(drop - 2, 0.5);
    if (g === 'echo' && b >= drop - 1) return turn(drop - 1, 0.5);
    if (g === 'scratch' && b >= drop - 4) return turn(drop - 4, 1);
    if (g === 'rise' && b >= drop - 8) {
      const x = drop - b;
      return x > 0.5 ? turn(drop - 8, x > 4 ? 1 : x > 2 ? 0.5 : x > 1 ? 0.25 : 0.125) : [b, 0];
    }
    if (g === 'spin' && b >= drop - 2) {
      // Le plateau part en arrière d'un coup, puis ralentit jusqu'à l'arrêt.
      const u = (b - drop + 2) / 1.75;
      return u >= 1 ? [b, 0] : [drop - 2 - (4 * 1.75 * (1 - (1 - u) ** 3)) / 3, 1 - 0.4 * u];
    }
  }
  return [b, 1];
}

/** Boutons des deux voies au temps `b`. kill : basses coupées ; hp : passe-haut en Hz ; send : vers l'écho. */
function knobs(p, b) {
  const drop = p.drop / p.beat, over = p.over / p.beat;
  const a = { gain: 1, kill: 0, hp: 0, send: 0 }, n = { ...a };
  switch (p.gesture) {
    case 'fade': {
      const x = (clamp(b / over, 0, 1) * PI) / 2;
      a.gain = cos(x);
      n.gain = sin(x);
      return [a, n];
    }
    case 'blend': {
      // Un peu de marge pendant que les deux titres s'additionnent.
      const room = 1 - 0.08 * smooth(0, drop / 2, b) * (1 - smooth(over - 2, over + 8, b));
      // Le suivant s'ouvre peu à peu, sans basses.
      n.gain = room * smooth(0, drop / 2, b);
      n.kill = b < drop - AHEAD_S / p.beat ? 1 : 0;
      n.hp = b < drop - 1 ? sweep(1200, 40, b / (drop - 2)) : 0;
      // Un temps de vide dans les basses, puis elles changent de titre.
      a.gain = room * (1 - 0.25 * smooth(drop - 0.1, drop, b)) * (1 - smooth(over - drop / 2, over, b));
      a.kill = b >= drop - 1 ? 1 : 0;
      a.hp = b >= drop ? sweep(150, 4000, (b - drop) / (over - drop)) : 0;
      a.send = 0.5 * smooth(over - 6, over - 2, b);
      break;
    }
    case 'echo': {
      const x = (b - drop + 4) / 4;
      a.hp = x > 0 ? sweep(30, 900, x) : 0;
      a.send = 0.75 * smooth(drop - 4, drop - 0.5, b);
      break;
    }
    case 'rise':
      a.hp = sweep(10, 1800, b / drop);
      a.send = 0.4 * smooth(drop - 3, drop - 0.6, b);
      break;
    case 'spin':
      a.kill = 0.6 * smooth(drop - 2, drop - 1.5, b);
      a.send = 0.35 * smooth(drop - 1.5, drop - 0.5, b);
      break;
    case 'scratch': {
      const on = b >= drop - 4;
      a.kill = on ? 1 : 0;
      a.gain = on ? 0.5 : 1;
      a.send = b >= drop - 1 ? 0.3 : 0;
    }
  }
  if (b >= over) a.gain = a.send = 0;
  return [a, n];
}

/** Main du DJ : décalage du disque (s) et niveau du scratch, `s` temps après son début (4 temps). */
function hand(s) {
  if (!(s >= 0 && s < 3.75)) return [0, 0];
  const per = [1, 2, 2, 4][floor(s)], f = (s * per) % 1;
  // Pousse vite, ramène ; le retour est à moitié caché par le fader.
  return [(per > 3 ? 0.10 : 0.17) * 0.5 * (1 - cos(2 * PI * f)), (f < 0.5 ? 1 : 0.55) * min(min(f, 1 - f) * 40, 1)];
}
/** Niveau du scratch à l'instant `at` du mix (s), pour l'animation. */
export const scratchLevel = (p, at) => hand((at - p.drop) / p.beat + 4)[1];

/** Où en sont les deux disques à l'instant `at` du mix (s), pour l'animation. */
export function platters(p, at) {
  const a = p.gesture === 'fade' ? at : head(p.gesture, at / p.beat, p.drop / p.beat, p.beat * SR)[0] * p.beat;
  // Geste agrandi : à l'échelle réelle, on le verrait à peine.
  return [a, p.gesture === 'scratch' && at < p.drop ? hand((at - p.drop) / p.beat + 4)[0] * 2.5 : max(at - p.bAt, 0) * p.rate];
}

/** Échantillon entre deux trames, voie `c`. */
function sample(pcm, pos, c) {
  if (pos < 0) return 0;
  const i = floor(pos), k = i * 2 + c;
  if (i * 2 + 3 >= pcm.length) return 0;
  const t = pos - i;
  return (pcm[k] * (1 - t) + pcm[k + 2] * t) / 32_768;
}

/** Étire un titre sans changer sa hauteur (WSOLA). Tant que la vitesse vaut 1, le son est recopié tel quel. */
const BLOCK = 1024;
function stretch(pcm, from, len, rate) {
  const out = new Float32Array(len * 2), segs = [];
  const window = Float64Array.from({ length: BLOCK * 2 }, (_, j) => 0.5 - 0.5 * cos((PI * j) / BLOCK));
  const last = pcm.length / 2 - 1;
  const mono = (i) => (i < 0 || i > last ? 0 : pcm[i * 2] + pcm[i * 2 + 1]);
  const add = (at, seg) => {
    for (let j = 0; j < BLOCK * 2; j++) {
      const o = at + j, i = seg + j;
      if (o >= 0 && o < len && i >= 0 && i <= last) {
        out[o * 2] += Math.fround((window[j] * pcm[i * 2]) / 32_768);
        out[o * 2 + 1] += Math.fround((window[j] * pcm[i * 2 + 1]) / 32_768);
      }
    }
  };
  let seg = round(from) - BLOCK, want = from;
  add(-BLOCK, seg);
  for (let n = 0; n < Math.ceil(len / BLOCK); n++) {
    const natural = seg + BLOCK, r = rate(n * BLOCK);
    if (r === 1) seg = natural;
    else {
      // Le morceau le plus ressemblant à la suite naturelle, à 8 ms près de la bonne place.
      const center = round(want);
      const pick = (lo, hi, by, step) => {
        let best = lo, top = -Infinity;
        for (let d = lo; d <= hi; d += by) {
          let dot = 0, e = 1;
          for (let j = 0; j < BLOCK; j += step) { const y = mono(center + d + j); dot += mono(natural + j) * y; e += y * y; }
          const s = dot / sqrt(e);
          if (s >= top) { top = s; best = d; }
        }
        return best;
      };
      const d = pick(-384, 384, 8, 4);
      seg = center + pick(d - 7, d + 7, 1, 2);
    }
    add(n * BLOCK, seg);
    segs.push(seg);
    want += r * BLOCK;
  }
  return { out, segs };
}

/**
 * Fabrique le son du mix. `a` commence à la trame `aFrom` du titre en cours ; `b` au début du suivant.
 * Rend { pcm, bDrop, bEnd } : où en est le suivant quand il prend le dessus, et à la fin (s).
 */
export function render(p, a, aFrom, b) {
  const len = floor(totalOf(p) * SR), beat = p.beat * SR;
  const drop = p.drop / p.beat, over = p.over / p.beat;
  const start = p.start * SR - aFrom, bAt = round(p.bAt * SR);
  const back = (i) => smooth(p.over * SR, p.over * SR + GLIDE_S * SR, i);
  const { out: next, segs } = stretch(b, p.bIn * SR, len - bAt, (i) => { const x = back(i + bAt); return x >= 1 ? 1 : p.rate + (1 - p.rate) * x; });
  const place = (i) => { i = max(i - bAt, 0); const n = min(floor(i / BLOCK), segs.length - 1); return (segs[n] + i - n * BLOCK) / SR; };

  let [ka, kn] = knobs(p, 0);
  const ca = new Channel(ka), cn = new Channel(kn);
  // Écho à trois quarts de temps, qui rebondit d'une oreille à l'autre.
  const delay = max(floor(beat * 0.75), 1), echo = new Float64Array(delay * 2);
  const thin = [new Svf(), new Svf()], thinT = tune(300, 1.4), ring = over + 10;
  // Souffle de la montée.
  let noise = 0x9E3779B9, airT = tune(500, 0.7), boom = 0;
  const air = [new Svf(), new Svf()], grain = new Svf(), grainT = tune(140, 1.2);

  const pcm = new Int16Array(len * 2), x = [0, 0], y = [0, 0];
  for (let i = 0; i < len; i++) {
    const t = i / beat;
    if (i % 16 === 0) {
      [ka, kn] = knobs(p, t);
      ca.retune(ka);
      cn.retune(kn);
      if (p.gesture === 'rise') airT = tune(sweep(400, 7000, t / drop), 0.7);
    }
    x[0] = x[1] = y[0] = y[1] = 0;
    if (t < over + 1) {
      const [pos, level] = head(p.gesture, t, drop, beat), at = start + pos * beat;
      const r = ca.run(sample(a, at, 0) * level, sample(a, at, 1) * level, ka);
      x[0] = r[0]; x[1] = r[1];
    }
    if (i >= bAt) {
      const g = p.gain + (1 - p.gain) * back(i), k = (i - bAt) * 2;
      const r = cn.run(next[k] * g, next[k + 1] * g, kn);
      y[0] = r[0]; y[1] = r[1];
    }
    // Écho
    if (t < ring) {
      const k = (i % delay) * 2, e0 = echo[k], e1 = echo[k + 1], fade = 1 - smooth(ring - 2, ring, t), send = ca.now.send;
      echo[k] = thin[0].run(x[0] * send + e1 * 0.58, thinT);
      echo[k + 1] = thin[1].run(x[1] * send + e0 * 0.58, thinT);
      x[0] += e0 * fade;
      x[1] += e1 * fade;
    }
    // Scratch du titre suivant : la même main sur les deux oreilles, sans les grosses basses.
    if (p.gesture === 'scratch' && t < drop) {
      const [off, level] = hand(t - (drop - 4));
      if (level > 0) {
        const at = (p.bIn + AHEAD_S + off) * SR;
        const m = grain.run((sample(b, at, 0) + sample(b, at, 1)) * 0.5 * p.gain, grainT) * level;
        y[0] += m;
        y[1] += m;
      }
    }
    // Souffle qui monte, puis coup grave quand le titre tombe
    if (p.gesture === 'rise') {
      if (t < drop) {
        const level = 0.16 * smooth(0, drop - 0.5, t) ** 2 * (1 - smooth(drop - 0.5, drop - 0.3, t));
        for (let c = 0; c < 2; c++) {
          noise ^= noise << 13;
          noise ^= noise >>> 17;
          noise ^= noise << 5;
          air[c].run(((noise >>> 0) / 0xFFFFFFFF) * 2 - 1, airT);
          y[c] += air[c].band * level;
        }
      } else if (t < drop + 4) {
        const s = (t - drop) * p.beat;
        boom += (2 * PI * (42 + 60 * exp(-s * 14))) / SR;
        const v = sin(boom) * 0.28 * exp(-s * 5);
        y[0] += v;
        y[1] += v;
      }
    }
    for (let c = 0; c < 2; c++) pcm[i * 2 + c] = clamp(round(softClip(x[c] + y[c]) * 32_768), -32_768, 32_767);
  }
  return { pcm, bDrop: place(floor(p.drop * SR)), bEnd: place(len) };
}

/** Limiteur doux : linéaire jusqu'à 0,9, puis courbe qui tend vers 1 sans jamais le dépasser. */
function softClip(x) {
  const a = abs(x);
  if (a <= 0.9) return x;
  const over = (a - 0.9) / 0.1;
  return Math.sign(x) * (0.9 + (0.1 * over) / (1 + over));
}
