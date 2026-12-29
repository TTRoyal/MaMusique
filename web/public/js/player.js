// Lecteur : file, transitions en fondu, suite automatique, écran verrouillé.
import * as auth from './auth.js';
import * as cuts from './cuts.js';
import * as dj from './dj-mix.js';
import * as log from './log.js';
import * as mix from './mix.js';
import { hiRes, mainArtist } from './normalize.js';
import * as onair from './onair.js';
import { isOutage, outage } from './outage.js';
import * as recoPause from './pause.js';
import { shared as quota } from './quota.js';
import * as ready from './ready-play.js';
import { earlySkip, weight } from './reco.js';
import * as sleep from './sleep.js';
import { settings } from './store.js';
import { watcher } from './stuck.js';
import { shift } from './party-queue.js';

const AUDIO_CACHE = 'audio-v1';
/** Titres gardés sur l'appareil (environ 4 Mo chacun). */
const MAX_CACHED = 80;
const MAX_SAVED = 200;

/** `queue` : dans l'ordre de lecture. `key` distingue deux fois le même titre, `order` rend l'ordre d'origine. */
export const state = {
  queue: [], pos: -1, playing: false, loading: false, error: null,
  shuffle: false, repeat: 'off', source: null, playlist: null, volume: settings.get('volume', 1),
  /** Minuteur de sommeil (sleep.js), ou null. */
  sleep: null,
};
const listeners = new Set();
export const subscribe = (fn) => { listeners.add(fn); return () => listeners.delete(fn); };
const emit = () => { listeners.forEach((fn) => fn(state)); media(); };

let counter = 0;
export const entry = (t, extra = {}) => ({ ...t, key: ++counter, order: counter, ...extra });
export const current = () => state.queue[state.pos] || null;
export const upNext = () => state.queue.slice(state.pos + 1);
/** Pendant une soirée (party.js) : ce qui reçoit les titres lancés. Rien n'est alors noté dans tes goûts. */
let party = null;
export const setParty = (fn) => { party = fn; };
export const inParty = () => !!party;
export const hasNext = () => state.pos + 1 < state.queue.length || (state.repeat === 'all' && state.queue.length > 0);

/* ---------- Platines ---------- */

const make = () => { const a = new Audio(); a.preload = 'auto'; return a; };
const decks = [make(), make()].map((audio) => ({ audio, track: null, url: null, gain: 1, retried: false }));
let deck = decks[0];
let fading = null;

/** Baisse du minuteur de sommeil (0 à 1), à part de ton volume. */
let dim = 1;
const loudness = () => state.volume * dim;
const setVolume = (d) => { d.audio.volume = Math.min(1, Math.max(0, d.gain * loudness())); };
export const position = () => (onair.isRadio(current()) ? 0 : dj.position() ?? (deck.track && deck.track.key === current()?.key ? deck.audio.currentTime || pendingSeek || 0 : pendingSeek || 0));
export function duration() {
  if (onair.isRadio(current())) return 0;
  const d = deck.track?.key === current()?.key ? deck.audio.duration : NaN;
  return Number.isFinite(d) && d > 0 ? d : current()?.duration || 0;
}
let pendingSeek = 0;

function release(d) {
  d.audio.pause();
  d.track = null;
  if (d.url) URL.revokeObjectURL(d.url);
  d.url = null;
  d.audio.removeAttribute('src');
  d.audio.load();
}

async function cached(id) {
  try {
    const res = await (await caches.open(AUDIO_CACHE)).match(`/audio/${encodeURIComponent(id)}`);
    return res ? await res.blob() : null;
  } catch { return null; }
}

/** Charge un titre sur une platine. Rend faux si un autre l'a remplacé entre-temps. */
async function load(d, track) {
  release(d);
  d.track = track;
  d.retried = false;
  if (onair.isOnAir(track)) {
    if (onair.isRadio(track) || !track.url.startsWith('https:')) await auth.token(); // passe par notre serveur
    if (d.track !== track) return false;
    d.audio.src = onair.source(track);
    return true;
  }
  const blob = await cached(track.id);
  if (d.track !== track) return false;
  if (blob) d.url = URL.createObjectURL(blob);
  else await auth.token(); // jeton frais avant de demander le flux
  if (d.track !== track) return false;
  if (!d.url) quota.note();
  d.audio.src = d.url || `/stream/${encodeURIComponent(track.id)}`;
  return true;
}

async function start(track, at = 0, soft = false) {
  clearTimeout(back.timer);
  clearInterval(ramping);
  stopFade();
  leaveRadio();
  if (!at && onair.isPodcast(track)) at = onair.resumeAt(track.id);
  state.error = null;
  state.loading = true;
  state.playing = true;
  pendingSeek = at;
  // Après un titre qu'on vient de passer, le son revient en douceur.
  rising = soft;
  deck.gain = soft ? 0 : 1;
  setVolume(deck);
  emit();
  if (!(await load(deck, track))) return;
  if (state.playing) play(deck);
  else { state.loading = false; emit(); }
}

function play(d) {
  d.audio.play().catch((e) => {
    // Remplacé par un autre titre, ou erreur déjà signalée par la balise.
    if (e.name === 'NotAllowedError' && d === deck) { state.playing = false; state.loading = false; emit(); }
  });
}

for (const d of decks) {
  const on = (name, fn) => d.audio.addEventListener(name, () => { if (d === deck && d.track) fn(); });
  on('playing', () => { back.tries = 0; if (rising) { rising = false; ramp(1, RISE); } state.loading = false; state.playing = true; pendingSeek = 0; Object.assign(radio, { since: performance.now(), pausedAt: 0 }); emit(); prefetch(); });
  on('waiting', () => { state.loading = true; emit(); });
  on('canplay', () => { if (state.loading && !d.audio.paused) { state.loading = false; emit(); } });
  on('loadedmetadata', () => { if (pendingSeek && Math.abs(d.audio.currentTime - pendingSeek) > 1) d.audio.currentTime = pendingSeek; emit(); });
  // Coupé par le téléphone (appel, casque débranché) : l'affichage doit suivre.
  on('pause', () => {
    noteEpisode({ settled: true });
    if (onair.isRadio(d.track) && !d.audio.ended) radio.pausedAt = performance.now();
    if (dj.on()) return; // le mix dit lui-même quand il s'arrête
    if (!d.audio.ended && state.playing && !state.loading) { state.playing = false; emit(); }
  });
  on('timeupdate', tick);
  on('ended', () => (onair.isRadio(d.track) ? reconnect() : ended()));
  on('error', () => failed(d));
}

async function failed(d) {
  if (!d.audio.src || !d.audio.error) return;
  const track = d.track;
  if (onair.isRadio(track)) return d === deck && reconnect();
  if (!d.retried) {
    d.retried = true;
    const at = d.audio.currentTime || pendingSeek;
    if (onair.isPodcast(track)) {
      // L'hébergeur refuse la lecture directe : on passe par notre serveur.
      await auth.token();
      if (d.track !== track || d !== deck) return;
      pendingSeek = at;
      d.audio.src = onair.source(track, true);
      if (state.playing) play(d);
      return;
    }
    // Fichier gardé illisible, ou jeton refusé : on reprend depuis SB'Music.
    if (d.url) await caches.open(AUDIO_CACHE).then((c) => c.delete(`/audio/${encodeURIComponent(track.id)}`)).catch(() => {});
    else await auth.token().then((t) => t && navigator.onLine && auth.refresh(t));
    if (d.track !== track || d !== deck) return;
    pendingSeek = at;
    quota.note();
    d.audio.src = `/stream/${encodeURIComponent(track.id)}`;
    if (state.playing) play(d);
    return;
  }
  if (d !== deck) return;
  if (!onair.isOnAir(track)) return comeBack(track, d.audio.currentTime || pendingSeek);
  state.playing = false;
  state.loading = false;
  state.error = navigator.onLine ? 'Impossible de lire cet épisode.' : 'Tu es hors ligne.';
  emit();
}

/** Le titre ne vient toujours pas : on dit pourquoi et, si c'est passager, on réessaie environ 4 minutes. */
const back = { tries: 0, timer: 0 };
async function comeBack(track, at) {
  const wanted = state.playing;
  Object.assign(state, { playing: false, loading: false });
  pendingSeek = at;
  // La balise audio ne dit pas pourquoi elle échoue : on redemande juste le début du titre.
  let code = 0;
  if (navigator.onLine) {
    try {
      quota.note();
      const res = await fetch(`/stream/${encodeURIComponent(track.id)}?once`, { headers: { Range: 'bytes=0-1' }, signal: AbortSignal.timeout(8000) });
      code = res.status;
      if (isOutage(code)) outage.report();
      await res.body?.cancel();
    } catch { outage.report(); }
  }
  if (current() !== track || state.playing) return;
  // Le titre répond de nouveau : deux essais, au cas où ce serait le fichier qui ne se lit pas.
  const passing = !code || code === 408 || code === 429 || code >= 500 || (code < 300 && back.tries < 2);
  const again = passing && wanted && back.tries < 10;
  const why = !navigator.onLine ? 'Tu es hors ligne et ce titre n’est pas sur cet appareil'
    : !code ? 'La connexion est coupée'
      : code === 429 ? 'SB’Music demande de patienter'
        : code === 401 ? 'SB’Music refuse la connexion'
          : code === 404 ? 'Ce titre n’est plus chez SB’Music'
            : code >= 500 ? 'SB’Music est en panne' : 'Impossible de lire ce titre';
  state.error = `${why}.${again ? ' La musique reprend toute seule.' : ''}${code >= 400 ? ` (${code})` : ''}`;
  emit();
  if (!again) { back.tries = 0; return; }
  clearTimeout(back.timer);
  back.timer = setTimeout(() => { if (current() === track && !state.playing && state.error) start(track, pendingSeek); }, Math.min(30_000, 2000 * 2 ** back.tries++));
}

/** Son figé ou chargement sans fin, souvent en sortie de veille : on relance au même endroit. */
const stuck = watcher();
setInterval(() => {
  const t = current(), a = deck.audio, radioOn = onair.isRadio(t);
  const heard = radioOn ? a.currentTime : position();
  const loaded = a.buffered.length ? a.buffered.end(a.buffered.length - 1) : 0;
  const what = stuck({ playing: state.playing && !!t && held !== t.key, loading: state.loading, radio: radioOn, heard, sign: [t?.key, heard, loaded, a.readyState, state.loading].join() });
  if (!what) return;
  console.warn('lecture figée', what);
  if (what === 'again') return radioOn ? reconnect() : void start(t, heard);
  stopFade();
  deck.audio.pause();
  pendingSeek = heard;
  Object.assign(state, { playing: false, loading: false, error: navigator.onLine ? 'La lecture ne démarre pas. Appuie sur lecture pour réessayer.' : 'Tu es hors ligne.' });
  emit();
}, 1000);

/* ---------- Radios et podcasts ---------- */

/** `pausedAt` : radio en pause depuis ce moment. `since` : le son est revenu à ce moment. */
const radio = { tries: 0, pausedAt: 0, since: 0, timer: 0, asked: 0 };

/** Une radio qui coupe ne passe pas à la suivante : on s'y reconnecte, de moins en moins souvent, environ 3 minutes. */
function reconnect() {
  clearTimeout(radio.timer);
  if (!state.playing) { radio.pausedAt ||= 1; return; }
  if (radio.since && performance.now() - radio.since > 20_000) radio.tries = 0;
  radio.since = 0;
  if (radio.tries >= 10) {
    Object.assign(state, { playing: false, loading: false, error: navigator.onLine ? 'Cette radio ne répond pas.' : 'Tu es hors ligne.' });
    return emit();
  }
  state.loading = true;
  emit();
  const track = current();
  const wait = radio.tries++ ? Math.min(30_000, 1000 * 2 ** (radio.tries - 1)) : 0;
  radio.timer = setTimeout(async () => {
    if (state.playing && current() === track && (await load(deck, track)) && state.playing) play(deck);
  }, wait);
}

/** On quitte la radio en cours, ou on y revient : son titre à l'antenne n'est plus le bon. */
function leaveRadio() {
  clearTimeout(radio.timer);
  Object.assign(radio, { tries: 0, pausedAt: 0, since: 0, asked: 0 });
  for (const t of state.queue) if (onair.isRadio(t)) t.artist = t.album || '';
}

async function askTitle(t) {
  if (performance.now() - radio.asked < 8000) return;
  radio.asked = performance.now();
  const title = await onair.titleOf(t).catch(() => null);
  if (title === null || current() !== t) return;
  const shown = title && title.toLowerCase() !== t.title.toLowerCase() ? title : t.album || '';
  if (shown !== t.artist) { t.artist = shown; emit(); }
}

/** Note où tu en es dans l'épisode en cours. */
let notedAt = 0;
function noteEpisode(when) {
  notedAt = performance.now();
  const t = deck.track;
  if (onair.isPodcast(t) && !pendingSeek) onair.note(t, deck.audio.currentTime, Number.isFinite(deck.audio.duration) ? deck.audio.duration : t.duration || 0, when);
}
/** On quitte l'épisode. Déjà en pause, sa place est notée, et un autre appareil a pu avancer depuis. */
const leaveEpisode = () => { if (!deck.audio.paused) noteEpisode({ settled: true }); };
// Un autre appareil a avancé dans l'épisode en pause ici : on se place au même endroit.
onair.whenMoved((id) => { if (current()?.id === id && !state.playing) seek(onair.resumeAt(id)); });

/* ---------- Écoute notée, suite automatique ---------- */

let listening = null;
/** Radio ou épisode en cours, et le temps écouté pas encore noté. */
let air = null;
let lastTick = 0;
let skipped = [];
let filling = false;
let tried = { key: 0, at: 0 };

const tenth = (x) => Math.round(x * 10) / 10;
/** Les circonstances d'une écoute qui commence : gardées pour plus tard, voir server/README.md. */
const begin = (t) => ({
  start: Date.now(), from: tenth(position()), volume: Math.round(state.volume * 100) / 100,
  ...(state.source ? { source: state.source } : {}), ...(t.auto ? { auto: true } : {}),
  ...(state.shuffle ? { shuffle: true } : {}), ...(state.repeat !== 'off' ? { repeat: state.repeat } : {}),
});

function tick() {
  const now = performance.now();
  const step = Math.min(1, (now - lastTick) / 1000);
  lastTick = now;
  const t = current();
  // En pause : le temps de radio ou de podcast déjà écouté est noté tout de suite.
  if (air && (!t || deck.audio.paused)) endAir();
  if (!t || deck.track?.key !== t.key || (deck.audio.paused && !dj.on())) return;
  if (onair.isOnAir(t)) {
    if (listening) endListen('stop');
    // Le temps de radio ou de podcast compte dans le bilan : noté à part, par tranches de dix minutes au plus.
    if (air && (air.key !== t.key || air.played >= 600)) endAir();
    air ||= { key: t.key, track: t, played: 0 };
    air.played += step;
    if (onair.isRadio(t)) return void askTitle(t);
    if (now - notedAt > 10_000) noteEpisode();
    if (now - savedAt > 5000) save();
    return;
  }
  if (listening?.key !== t.key) { endListen('stop'); listening = { key: t.key, track: t, played: 0, duration: 0, playlist: t.auto ? null : state.playlist, how: begin(t) }; if (!recoPause.on()) log.started(t); }
  // Recommandations en pause, même un moment : ce titre ne sera pas noté.
  listening.unnoted ||= recoPause.on();
  listening.played += step;
  listening.duration = duration();
  listening.to = position();
  if (now - savedAt > 5000) save();
  if (sift()) return;
  maybeFade();
  continueQueue();
}

/* ---------- Styles coupés (cuts.js) ---------- */

/** Titres à venir dont on demande les styles d'avance. */
const AHEAD = 60;
/** Dernier titre qui a cherché une suite sans en trouver. */
let alone = 0;
/** Titre coupé qui se tait en attendant la suite automatique. */
let held = 0;

/** Retire de la file les titres coupés à partir de `pos`, jusqu'au premier qui passe. */
function clearCuts(pos) {
  let n = 0;
  while (cuts.why(state.queue[pos + n])) n++;
  if (n) state.queue.splice(pos, n);
  return n > 0;
}

/** Écarte le titre suivant s'il est coupé, et quitte le titre en cours s'il l'est. Vrai s'il a été quitté. */
function sift() {
  if (party || !current()) return false;
  if (!cuts.on() && !held) return false;
  cuts.learn(state.queue.slice(state.pos, state.pos + AHEAD));
  // Une transition déjà commencée va au bout : son titre sera quitté ensuite.
  if (!fading && !dj.on() && clearCuts(state.pos + 1)) { save(); emit(); prefetch(); }
  const t = current();
  if (!cuts.why(t)) {
    // Le style n'est plus coupé pendant qu'on cherchait une suite : le titre reprend.
    if (held === t.key && state.playing) play(deck);
    held = 0;
    return false;
  }
  if (!state.playing) return false;
  // Au bout de la file, les titres du début peuvent être coupés aussi.
  if (state.repeat === 'all' && state.pos + 1 >= state.queue.length) {
    state.queue = state.queue.filter((x) => x === t || !cuts.why(x));
    state.pos = state.queue.indexOf(t);
  }
  const more = state.pos + 1 < state.queue.length;
  if (more || (state.repeat === 'all' && state.pos > 0)) {
    endListen('stop');
    go(more ? state.pos + 1 : 0);
    return true;
  }
  if (follows(t) && alone !== t.key) {
    // On se tait le temps de trouver une suite.
    if (held !== t.key || !deck.audio.paused) {
      held = t.key;
      tried = { key: 0, at: 0 };
      state.loading = true;
      stopFade();
      deck.audio.pause();
      emit();
    }
    continueQueue();
    return true;
  }
  endListen('stop');
  stopFade();
  deck.audio.pause();
  Object.assign(state, { playing: false, loading: false, error: ALL_CUT });
  emit();
  return true;
}
const ALL_CUT = 'La suite est d’un style que tu as coupé. Appuie sur lecture pour l’écouter quand même.';
cuts.subscribe((rules) => {
  // Un titre lancé avant de couper son style ne passe plus.
  if (rules) { for (const t of state.queue) t.chosen = false; alone = 0; tried = { key: 0, at: 0 }; }
  sift();
});

/** Note le temps passé sur la radio ou l'épisode : pour le bilan seulement (`onair`), jamais une écoute pour les recommandations. */
function endAir() {
  const a = air;
  air = null;
  if (!a || a.played < 1 || party || recoPause.on()) return;
  log.add('onair', { track: log.trackJson(a.track), played: tenth(a.played), tz: log.zone() }).catch((x) => console.warn('temps d’antenne non noté', x));
}

/** L'écoute en cours est terminée : à appeler avant de changer de titre. */
function endListen(end) {
  endAir();
  const l = listening;
  listening = null;
  if (!l || l.played < 0.5 || party) return;
  // « Suivant » tout à la fin, ou un fondu : c'est une écoute complète.
  if (end === 'skip' && l.duration > 0 && l.played >= l.duration * 0.8) end = 'done';
  const e = { track: log.trackJson(l.track), played: tenth(l.played), duration: tenth(l.duration), end, ...l.how, to: tenth(l.to), tz: log.zone(), ...(l.playlist ? { playlist: { id: l.playlist } } : {}) };
  if (earlySkip(e) && l.track.auto) skipped.push(mainArtist(l.track));
  else if (weight(e) > 0) skipped = [];
  if (l.unnoted || recoPause.on()) return log.unstart(l.track.id);
  log.add('listen', e).catch((x) => console.warn('écoute non notée', x));
}

/** Dernier titre de la file : on ajoute des titres proches. Deux ajouts passés d'affilée : autre direction. */
const follows = (t) => !party && navigator.onLine && state.repeat === 'off' && (t.auto || !state.playlist || log.playlistSettings(state.playlist)?.continue !== false);
async function continueQueue() {
  const t = current();
  if (filling || !follows(t)) return;
  const last = state.pos + 1 >= state.queue.length;
  // Une playlist toute prête continue avec ses propres titres, même si tu en passes.
  const fed = ready.has(state.source), turn = !fed && !!t.auto && skipped.length >= 2;
  if (!last && !turn) return;
  if (tried.key === t.key && performance.now() - tried.at < 60_000 && !turn) return;
  filling = true;
  tried = { key: t.key, at: performance.now() };
  const avoid = new Set(turn ? skipped.splice(0) : []);
  try {
    const inQueue = new Set(state.queue.map((x) => x.id));
    let tracks = fed ? await ready.more(state.source, inQueue).catch(() => []) : [];
    if (!tracks.length) tracks = await mix.next(state.queue.slice(0, state.pos + 1).filter((x) => !onair.isOnAir(x)), inQueue, avoid);
    // Entre-temps tu as pu lancer autre chose.
    if (!tracks.length) alone = t.key;
    if (!tracks.length || (turn ? !current()?.auto : current()?.key !== t.key || state.pos + 1 < state.queue.length)) return;
    if (turn) state.queue = state.queue.filter((x, i) => i <= state.pos || !x.auto);
    state.queue.push(...tracks.map((x) => entry(x, { auto: true })));
    save();
    emit();
    prefetch();
  } catch (e) { alone = t.key; console.warn('suite automatique', e); } finally { filling = false; }
  sift();
}

/** Télécharge le titre suivant : il démarre sans attente, même écran éteint. */
let prefetching = null;
async function prefetch() {
  const t = upNext()[0];
  if (!t || onair.isOnAir(t) || prefetching === t.id || !('caches' in window)) return;
  prefetching = t.id;
  try { await keep(t); } catch (e) { console.warn('préchargement', e.message); } finally { if (prefetching === t.id) prefetching = null; }
}

/** Le son complet d'un titre, gardé sur l'appareil ; null s'il n'est pas disponible. */
async function keep(t) {
  const key = `/audio/${encodeURIComponent(t.id)}`;
  const cache = await caches.open(AUDIO_CACHE);
  const known = await cache.match(key);
  if (known) return known.blob();
  await auth.token();
  await quota.wait(true);
  const res = await fetch(`/stream/${encodeURIComponent(t.id)}`);
  if (!res.ok) return null;
  const body = await res.blob();
  if (body.size < 1024) return null;
  await cache.put(key, new Response(body, { headers: { 'Content-Type': res.headers.get('Content-Type') || 'audio/ogg' } }));
  const keys = await cache.keys(); // du plus ancien au plus récent
  for (const k of keys.slice(0, Math.max(0, keys.length - MAX_CACHED))) await cache.delete(k);
  return body;
}

/** « Opus · 48 kHz · 140 kb/s », comme l'app PC ; null si on ne sait pas le lire. */
export async function quality(t) {
  const blob = await cached(t.id);
  let head, size;
  if (blob) [head, size] = [await blob.slice(0, 64).arrayBuffer(), blob.size];
  else {
    await auth.token();
    const res = await fetch(`/stream/${encodeURIComponent(t.id)}`, { headers: { Range: 'bytes=0-63' } });
    size = Number(res.headers.get('content-range')?.split('/')[1]);
    if (res.status !== 206) { await res.body?.cancel(); return null; }
    head = await res.arrayBuffer();
  }
  const kbps = Math.round((size * 8) / (t.duration || duration()) / 1000);
  const base = format(new Uint8Array(head));
  return base && Number.isFinite(kbps) ? `${base} · ${kbps} kb/s` : base;
}
function format(b) {
  const text = String.fromCharCode(...b), hz = (at) => `${(b[at] | (b[at + 1] << 8) | (b[at + 2] << 16)) / 1000} kHz`;
  if (text.includes('OpusHead')) return 'Opus · 48 kHz';
  const v = text.indexOf('\x01vorbis');
  if (v >= 0) return `Vorbis · ${hz(v + 12)}`;
  if (text.startsWith('fLaC')) return `FLAC · ${((b[18] << 12) | (b[19] << 4) | (b[20] >> 4)) / 1000} kHz`;
  if (text.startsWith('ID3') || (b[0] === 0xFF && (b[1] & 0xE0) === 0xE0)) return 'MP3';
  return text.slice(4, 8) === 'ftyp' ? 'AAC' : null;
}

/* ---------- Transitions ---------- */

/** « dj », « fade » ou « off ». Durée par défaut : 16 s en DJ, 8 s en fondu, comme sur PC et Android. */
export function transition() {
  const mode = settings.get('transition', 'dj');
  return { mode, secs: settings.get('transition_secs', mode === 'dj' ? 16 : 8) };
}
function transitionFor(track) {
  const s = state.playlist && !track.auto ? log.playlistSettings(state.playlist) : null;
  if (s?.transition && s.transition !== 'app') return { mode: s.transition, secs: s.transition_secs || 8 };
  return transition();
}

function stopFade() {
  dj.cancel();
  if (!fading) return;
  clearInterval(fading.timer);
  release(fading.out);
  fading = null;
}

function maybeFade() {
  const t = current();
  const next = upNext()[0];
  if (dj.on() || state.sleep?.end) return; // rien ne suit : le titre va jusqu'à sa vraie fin
  if (fading || !next || onair.isOnAir(next) || state.repeat === 'one') return;
  const { mode, secs } = transitionFor(t);
  if (mode === 'dj') {
    if (!onair.isOnAir(t) && 'caches' in window && dj.step({ out: deck, into: decks.find((d) => d !== deck), from: t, to: next, secs })) return;
    // Titre trop long ou indéchiffrable par ce navigateur : un fondu à la place.
  } else dj.cancel();
  const total = deck.audio.duration;
  if (mode === 'off' || !Number.isFinite(total) || total < secs * 3) return;
  const left = total - deck.audio.currentTime;
  if (left > secs || left < 0.5) return;
  dj.cancel();
  crossfade(next, left);
}

async function crossfade(next, secs) {
  const out = deck;
  const into = decks.find((d) => d !== deck);
  fading = { out, timer: 0 };
  const mine = fading;
  into.gain = 0;
  setVolume(into);
  if (!(await load(into, next)) || fading !== mine) return;
  try { await into.audio.play(); } catch { if (fading === mine) { fading = null; release(into); } return; }
  if (fading !== mine) return;
  // La file a changé pendant le chargement : ce n'est plus lui le suivant.
  if (upNext()[0]?.key !== next.key || state.sleep?.end) { fading = null; return release(into); }
  endListen('done');
  deck = into;
  state.pos++;
  state.loading = false;
  pendingSeek = 0;
  save();
  emit();
  prefetch();
  const from = performance.now();
  mine.timer = setInterval(() => {
    const x = Math.min(1, (performance.now() - from) / (secs * 1000));
    into.gain = Math.sin(x * Math.PI / 2); // puissance constante
    out.gain = Math.cos(x * Math.PI / 2);
    setVolume(into);
    setVolume(out);
    if (x >= 1) stopFade();
  }, 50);
}

dj.connect({
  blobOf: keep,
  turn: () => settings.get('dj_turn', 0),
  nextTurn: () => settings.set('dj_turn', settings.get('dj_turn', 0) + 1),
  volume: loudness,
  level(d, x) { d.gain = x; dj.loudness(d.audio, x, loudness()); },
  load,
  release(d) { d.audio.muted = deck.audio.muted = false; release(d); },
  play,
  tick,
  isNext: (track) => upNext()[0]?.key === track.key && state.repeat !== 'one',
  changed: () => emit(),
  /** Le titre suivant a pris le dessus : le mix continue, mais c'est lui qu'on affiche. */
  handover() {
    endListen('done');
    deck = decks.find((d) => d !== deck);
    state.pos++;
    state.loading = false;
    pendingSeek = 0;
    save();
    emit();
    prefetch();
  },
  lost() { state.playing = false; deck.audio.pause(); emit(); },
});
export const mixView = dj.view;
export const mixing = dj.showing;

/* ---------- Fondu léger quand on passe un titre ---------- */

/** Durées (ms). Plus court, on n'entend qu'une coupure. Pareil dans DjMixer.kt. */
const LEAVE = 450, RISE = 600;
let ramping = 0;
/** Le prochain titre arrive en douceur. */
let rising = false;
/** Amène le son à `to` en `ms`. */
function ramp(to, ms) {
  clearInterval(ramping);
  const mixed = dj.on(), from = mixed ? dj.level() : deck.gain, t0 = performance.now(), d = deck;
  return new Promise((done) => {
    ramping = setInterval(() => {
      const x = Math.min(1, (performance.now() - t0) / ms), v = from + (to - from) * x * x * (3 - 2 * x);
      if (mixed) dj.level(v);
      if (!mixed) { d.gain = v; setVolume(d); }
      if (x === 1) { clearInterval(ramping); done(); }
    }, 12);
  });
}

function ended() {
  if (fading || dj.on() || deck.track?.key !== current()?.key) return;
  noteEpisode({ settled: true });
  endListen('done');
  if (state.sleep?.end) return stopHere();
  if (state.repeat === 'one') return start(current());
  if (!hasNext()) { state.playing = false; pendingSeek = 0; return emit(); }
  go(state.pos + 1 < state.queue.length ? state.pos + 1 : 0);
}

/* ---------- Minuteur de sommeil ---------- */

function setDim(x) {
  if (x === dim) return;
  dim = x;
  decks.forEach(setVolume);
  dj.sound();
}

export function setSleep(s) {
  // Une radio n'a pas de fin.
  if (s?.end && (!current() || onair.isRadio(current()))) s = null;
  if (!s && !state.sleep) return;
  state.sleep = s;
  // Le mix vers le titre suivant n'aura pas lieu ; si ce titre a déjà pris le dessus, c'est lui le dernier.
  if (s?.end && !dj.dropped()) dj.cancel();
  if (!s) setDim(1);
  emit();
}

let heardBefore = false;
setInterval(() => {
  const before = heardBefore, s = state.sleep;
  heardBefore = state.playing;
  if (!s) return;
  if (s.end) {
    if (!current() || onair.isRadio(current())) return setSleep(null);
  } else if (Date.now() >= s.until) {
    // L'heure est passée pendant une pause : relancer la musique ne doit pas la couper aussitôt.
    if (state.playing && before) toggle();
    clearTimeout(back.timer);
    return setSleep(null);
  }
  const total = duration();
  setDim(sleep.level(s, total > 0 ? total - position() : null));
}, 100);

/** Fin du titre atteinte : le suivant attend, en pause. */
function stopHere() {
  const next = state.repeat === 'one' ? state.pos : state.pos + 1 < state.queue.length ? state.pos + 1 : state.repeat === 'all' ? 0 : -1;
  if (next >= 0) open(next, 0, false);
  else { state.playing = false; pendingSeek = 0; }
  setSleep(null);
}

/* ---------- Commandes ---------- */

/** Un titre s'entend-il en ce moment ? Radios et podcasts : rien à adoucir. */
const heard = () => state.playing && !!deck.track && !onair.isOnAir(deck.track) && !fading
  && (dj.on() || (!deck.audio.paused && !deck.audio.ended && deck.gain > 0.05));
/** Efface ce qu'on entend ; déjà en train de baisser, il ne reste que la fin. */
function fadeAway() {
  dj.leave();
  return ramp(0, LEAVE * (dj.on() ? dj.level() : deck.gain));
}

function go(pos, at = 0) {
  leaveEpisode();
  // Le dernier titre reste même coupé : `sift` décide de la suite.
  if (!party) while (pos + 1 < state.queue.length && cuts.why(state.queue[pos])) state.queue.splice(pos, 1);
  const soft = heard();
  state.pos = pos;
  pendingSeek = at;
  save();
  if (!soft || onair.isOnAir(current())) return start(current(), at);
  // Le titre qu'on quitte s'efface d'abord ; un autre appui entre-temps prend la suite.
  emit();
  const track = current();
  return fadeAway().then(() => { if (current() === track && state.playing) return start(track, pendingSeek, true); });
}

export const shuffled = (list) => {
  const a = [...list];
  for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; }
  return a;
};

/** Ordre de lecture d'une liste et place du premier titre. `any` : l'aléatoire choisit aussi le premier. */
export function arrange(list, index, shuffle, any) {
  if (!shuffle) return [list, index];
  const rest = [...list];
  const [head] = rest.splice(any ? Math.floor(Math.random() * rest.length) : index, 1);
  return [[head, ...shuffled(rest)], 0];
}

/** La playlist en cours a changé de nom. */
export function renamePlaylist(id, source) {
  if (state.playlist === id) state.source = source;
}

export function playQueue(tracks, index = 0, { source = null, shuffle, playlist = null, chosen = tracks.length === 1 } = {}) {
  if (!tracks.length) return;
  if (party) return shuffle ? party(shuffled(tracks), 0) : party(tracks, index);
  endListen('stop');
  skipped = [];
  if (shuffle !== undefined) state.shuffle = shuffle;
  [state.queue, index] = arrange(tracks.map((t) => entry(t)), index, state.shuffle, shuffle);
  Object.assign(state, { source, playlist });
  state.queue[index].chosen = chosen;
  return go(index);
}

export function toggle() {
  if (!current()) return;
  if (state.playing) {
    state.playing = false;
    clearTimeout(radio.timer);
    if (dj.on()) dj.pause();
    if (dj.on()) { state.loading = false; save(); return emit(); }
    stopFade();
    deck.gain = 1;
    setVolume(deck);
    deck.audio.pause();
    state.loading = false;
    save();
    return emit();
  }
  if (state.error === ALL_CUT) current().chosen = true;
  if (dj.resume()) { state.playing = true; return emit(); }
  // Après un redémarrage ou une erreur, le titre n'est pas encore chargé.
  if (deck.track?.key !== current().key || state.error || !deck.audio.src || (radio.pausedAt && performance.now() - radio.pausedAt > 3000)) return start(current(), pendingSeek);
  state.playing = true;
  emit();
  play(deck);
}
/** Bouton « Lire » d'une page : lance la liste, ou met en pause si c'est déjà elle qui joue. */
export const playing = (source) => state.source === source && state.playing;
export const playOrToggle = (source, fn) => (state.source === source && current() ? toggle() : fn());

export function next() {
  if (!hasNext()) return;
  endListen('skip');
  return go(state.pos + 1 < state.queue.length ? state.pos + 1 : 0);
}
export function previous() {
  // Deux appuis de suite : le second va au titre d'avant.
  if (state.pos === 0 || (position() > 4 && restarting !== current()?.key)) return restart();
  endListen('stop');
  // Des titres joués avant d'être coupés : on remonte au premier qui passe.
  while (state.pos > 1 && !party && cuts.why(state.queue[state.pos - 1])) state.queue.splice(--state.pos, 1);
  return go(state.pos - 1);
}
/** Reprend le titre au début, avec le même fondu. */
let restarting = null;
async function restart() {
  const track = current();
  if (!heard() || deck.track.key !== track.key) return seek(0);
  restarting = track.key;
  setTimeout(() => { restarting = null; }, LEAVE);
  await fadeAway();
  if (current() !== track || !state.playing) return;
  seek(0);
  deck.gain = 0;
  setVolume(deck);
  ramp(1, RISE);
}
export function jump(key) {
  const i = state.queue.findIndex((t) => t.key === key);
  if (i < 0) return;
  state.queue[i].chosen = true;
  endListen('stop');
  return go(i);
}
export function seek(secs) {
  if (!current() || onair.isRadio(current())) return;
  const at = Math.max(0, Math.min(secs, (duration() || secs) - 0.2));
  stopFade();
  deck.gain = 1;
  setVolume(deck);
  if (deck.track?.key === current().key && deck.audio.readyState > 0) deck.audio.currentTime = at;
  else pendingSeek = at;
  if (deck.audio.paused) noteEpisode({ settled: true });
  // Pendant un mix, le titre suivant attendait encore.
  if (state.playing && deck.track && deck.audio.paused && !state.loading) play(deck);
  save();
  emit();
}
export function setShuffle(on) {
  state.shuffle = on;
  const rest = upNext();
  const manual = rest.filter((t) => !t.auto);
  const order = on ? shuffled(manual) : manual.sort((a, b) => a.order - b.order);
  state.queue = [...state.queue.slice(0, state.pos + 1), ...order, ...rest.filter((t) => t.auto)];
  save();
  emit();
  prefetch();
}
export const REPEATS = { off: 'all', all: 'one', one: 'off' };
export const cycleRepeat = () => setRepeat(REPEATS[state.repeat]);
export function setRepeat(mode) {
  if (!REPEATS[mode]) return;
  state.repeat = mode;
  save();
  emit();
}
/** Joue ici la file envoyée par un autre appareil, déjà dans l'ordre de lecture. */
export function take({ queue, index, position: at, playing: on, shuffle, repeat, source, playlist }) {
  leaveEpisode();
  endListen('stop');
  stopFade();
  skipped = [];
  Object.assign(state, { queue: queue.map((t) => entry(t)), shuffle, repeat, source, playlist });
  if (on) return go(index, at);
  release(deck);
  Object.assign(state, { pos: index, playing: false, loading: false, error: null });
  pendingSeek = at;
  save();
  emit();
}
/** File changée depuis un autre appareil : le titre en cours continue. */
export function replaceQueue(s) {
  const t = current();
  if (t?.id !== s.queue[s.index]?.id) return;
  Object.assign(state, { queue: s.queue.map((x, i) => (i === s.index ? t : entry(x))), pos: s.index, shuffle: s.shuffle, repeat: s.repeat });
  save();
  emit();
  prefetch();
}
export function volume(v) {
  state.volume = v;
  settings.set('volume', v);
  decks.forEach(setVolume);
  dj.sound();
  emit();
}
export function playNext(track) {
  if (!current()) return playQueue([track]);
  change((s) => s.queue.splice(s.pos + 1, 0, entry(track, { placed: true, chosen: true })));
}
/** Ajoute à la fin de la file, avant la suite automatique. */
export function enqueue(track) {
  if (!current()) return playQueue([track]);
  change((s) => {
    const auto = s.queue.findIndex((t, i) => i > s.pos && t.auto);
    s.queue.splice(auto < 0 ? s.queue.length : auto, 0, entry(track, { placed: true, chosen: true }));
  });
}
/** Change la file sans toucher au titre en cours. */
export function change(fn) {
  const result = fn(state);
  save();
  emit();
  prefetch();
  return result;
}
export function removeFromQueue(key) {
  state.queue = state.queue.filter((t, i) => i <= state.pos || t.key !== key);
  save();
  emit();
  prefetch();
}
/** Déplace un titre à venir de `by` places. */
export function moveInQueue(key, by) {
  const i = state.queue.findIndex((t) => t.key === key);
  const j = i + by;
  if (i <= state.pos || j <= state.pos || j >= state.queue.length) return;
  change((s) => shift(s, key, j));
}
/** Arrête le son et vide la file. */
export function silence() {
  clearTimeout(back.timer);
  endListen('stop');
  stopFade();
  leaveRadio();
  decks.forEach(release);
  Object.assign(state, { queue: [], pos: -1, playing: false, loading: false, error: null, source: null, playlist: null, sleep: null });
  setDim(1);
  pendingSeek = 0;
  save();
  emit();
}
/** Lit le titre à cette place, ou l'y attend en pause. */
export function open(pos, at = 0, playing = true) {
  endListen('stop');
  if (playing) return go(pos, at);
  clearTimeout(back.timer);
  stopFade();
  leaveRadio();
  decks.forEach(release);
  Object.assign(state, { pos, playing: false, loading: false, error: null });
  pendingSeek = at;
  save();
  emit();
}
/** La file est arrivée au bout : plus rien ne joue. */
export const finished = () => !state.playing && !!deck.track && deck.audio.ended;
/** Dans un clic : autorise les deux platines à jouer plus tard sans nouveau clic (iPhone). */
export function unlock() {
  const wav = new Uint8Array(46);
  const v = new DataView(wav.buffer);
  [[0, 'RIFF'], [8, 'WAVEfmt '], [36, 'data']].forEach(([at, s]) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0))));
  [[4, 38], [16, 16], [24, 8000], [28, 16000], [40, 2]].forEach(([at, n]) => v.setUint32(at, n, true));
  [[20, 1], [22, 1], [32, 2], [34, 16]].forEach(([at, n]) => v.setUint16(at, n, true));
  for (const d of decks) {
    if (d.track) continue;
    const url = URL.createObjectURL(new Blob([wav], { type: 'audio/wav' }));
    d.audio.src = url;
    d.audio.play().catch(() => {}).finally(() => URL.revokeObjectURL(url));
  }
}
export function clear() {
  silence();
  settings.set('player', null);
  caches?.delete(AUDIO_CACHE);
  emit();
}

/* ---------- Reprise au lancement, écran verrouillé ---------- */

let savedAt = 0;
/** L'état du lecteur, à rendre à `apply`. */
export function saved(max = MAX_SAVED) {
  const from = Math.max(0, state.pos - 20);
  return {
    queue: state.queue.slice(from, from + max).map((t) => ({ ...log.trackJson(t), ...(onair.isRadio(t) ? { artist: t.album } : {}), auto: t.auto, placed: t.placed, chosen: t.chosen, order: t.order })),
    pos: state.pos - from, at: position(), shuffle: state.shuffle, repeat: state.repeat, source: state.source, playlist: state.playlist,
  };
}
function save() {
  savedAt = performance.now();
  settings.set('player', saved());
}
addEventListener('pagehide', () => { endAir(); if (current()) save(); if (state.playing) noteEpisode({ settled: true, closing: true }); });

export const restore = () => apply(settings.get('player'));
/** Reprend un état rendu par `saved`, en pause. */
export function apply(s) {
  if (!s?.queue?.length) return;
  state.queue = s.queue.map((t) => entry({ title: '', artist: '', ...t }, { auto: t.auto, order: t.order }));
  counter = Math.max(counter, ...state.queue.map((t) => t.order || 0));
  Object.assign(state, { pos: Math.min(s.pos, state.queue.length - 1), shuffle: !!s.shuffle, repeat: s.repeat || 'off', source: s.source, playlist: s.playlist });
  pendingSeek = s.at || 0;
  // L'épisode a pu avancer sur un autre appareil entre-temps.
  const at = onair.isPodcast(current()) ? onair.resumeAt(current().id) : 0;
  if (at && Math.abs(at - pendingSeek) > 15) pendingSeek = at;
  emit();
}

let shown = null;
function media() {
  const ms = navigator.mediaSession;
  if (!ms) return;
  const t = current();
  const now = `${t?.key}|${t?.artist}`;
  if (now !== shown) {
    shown = now;
    ms.metadata = t ? new MediaMetadata({
      title: t.title, artist: t.artist, album: t.album || '',
      artwork: t.thumbnail ? [{ src: t.thumbnail, sizes: '120x120' }, { src: hiRes(t.thumbnail), sizes: '512x512' }] : [{ src: '/icons/512.png', sizes: '512x512' }],
    }) : null;
  }
  ms.playbackState = !t ? 'none' : state.playing ? 'playing' : 'paused';
  const d = duration();
  if (onair.isRadio(t)) try { ms.setPositionState(); } catch { /* pas de durée à montrer */ }
  if (d > 0) try { ms.setPositionState({ duration: d, position: Math.min(d, position()), playbackRate: 1 }); } catch { /* durée pas encore sûre */ }
}
