// Lecture partagée : une seule musique pour tous tes appareils (même titre, même file, même endroit), et le
// son sort d'un seul, le dernier où tu as lancé la lecture. Publie ce qui joue ici, suit ce qui joue
// ailleurs et exécute les commandes reçues ; playback.js dit ce qui amène le son ici. Routes : « Lecture
// partagée » dans server/README.md. Même fonctionnement que pc/src/devices.rs. Sans serveur, la lecture
// d'ici ne change pas. L'interface passe par deck.js.
import * as auth from './auth.js';
import * as log from './log.js';
import * as player from './player.js';
import { EMPTY, expect, expectParty, isPlaying, isSounding, outranks, pack, parse, pick, positionOf } from './playback.js';
import * as sleep from './sleep.js';
import { settings } from './store.js';

/** Une commande met un moment à se voir : d'ici là, l'effet attendu reste affiché. */
const HOLD = 4000;
const POLL_TIMEOUT = 35_000;

let list = [];
const hold = new Map();
const listeners = new Set();
const failed = new Set();
export const subscribe = (fn) => { listeners.add(fn); return () => listeners.delete(fn); };
/** Prévenu quand un appareil n'a pas reçu une commande. */
export const onFail = (fn) => failed.add(fn);
const notify = () => listeners.forEach((fn) => fn());

/** Mode party (party.js) : { share, command, adopt, release, isOn }. */
let host = null;
export function hostParty(h) { host = h; changed(); }
export const hosting = () => !!host?.isOn();

export { positionOf };
/** L'autre appareil qui tient la musique ; null : c'est celui-ci. Une soirée d'ici se gère d'ici. */
export const shown = () => (hosting() ? null : pick(list, { playing: player.state.playing, used, empty: !player.current() }));
/** L'autre appareil d'où sort le son, à nommer dans le lecteur. */
export const sounding = () => { const d = shown(); return d && isSounding(d) ? d : null; };
/** L'autre appareil qui tient une soirée. Le même code sur deux : l'un vient de la reprendre à l'autre. */
export const party = () => (hosting() ? null : list.filter((d) => d.online && d.party).sort((a, b) => (b.party.hop || 0) - (a.party.hop || 0))[0] || null);

/** La lecture est lancée ici : le son sort de cet appareil, et les autres se taisent. */
export function soundHere() {
  // L'horloge d'un autre appareil peut avancer sur la nôtre.
  used = Math.max(Date.now(), 1 + Math.max(0, ...list.map((d) => d.state?.used || 0)));
  settings.set('player_used', used);
  if (hosting() || !party()) hush();
}
/** `before` : relancé entre-temps, l'autre appareil garde le son. */
const hush = () => list.filter(isPlaying).forEach((d) => send({ action: 'pause', before: used }, d));

/** Un seul appareil à la fois : si un autre joue aussi, le dernier lancé garde le son. */
function onlyOne() {
  if (!player.state.playing) return;
  const mine = { party: hosting(), used };
  if (list.some((d) => isPlaying(d) && outranks({ party: d.party, used: d.state.used }, mine))) player.toggle(); else hush();
}

/** La musique passe sur cet appareil, à l'endroit où elle en est. */
export function load(s) {
  if (!s?.queue.length) return;
  player.unlock();
  player.take({ ...s, position: positionOf(s) });
  player.setSleep(s.sleep);
  soundHere();
}

/* ---------- Piloter les autres ---------- */

const json = (body) => ({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
let sending = Promise.resolve();

/** Envoie une commande et montre tout de suite son effet attendu. */
export function send(cmd, to = shown()) {
  if (!to) return;
  const d = list.find((x) => x.id === to.id) || to;
  if (cmd.action.startsWith('party_')) cmd = { ...cmd, code: d.party?.code ?? null };
  const next = { ...d, state: expect(d.state || EMPTY, cmd), party: d.party && expectParty(d.party, cmd) };
  list = list.map((x) => (x.id === d.id ? next : x));
  const at = Date.now();
  hold.set(d.id, at);
  sending = sending.then(() => log.server('/v1/player/cmd', json({ to: d.id, cmd }))).catch((e) => {
    console.warn('commande', e.message);
    // L'effet montré n'a pas eu lieu : on relit le vrai état.
    if (hold.get(d.id) === at) hold.delete(d.id);
    rev = 0;
    poke();
    failed.forEach((fn) => fn(`${d.name} n’a pas répondu. Réessaie dans un instant.`));
  });
  notify();
}

/* ---------- Publier ce qui joue ici ---------- */

/** Dernière fois où la lecture a été lancée ici (ms) : le son sort du plus récent de tes appareils. */
let used = settings.get('player_used', 0);
/**
 * Plusieurs onglets ouverts font un seul appareil : un seul publie et reçoit les commandes, le premier
 * ouvert ou celui où on lance la musique.
 */
let main = !navigator.locks;
let started = false;
let sent = null;
let sentAt = { position: 0, at: 0 };
let publishing = null;
/** La page se ferme : plus rien ne doit partir après l'adieu de `leave`. */
let closing = false;
let timer = 0;

function snapshot() {
  const { queue, pos, playing, volume, shuffle, repeat, source, playlist, sleep: timer } = player.state;
  return pack({ queue, index: Math.max(0, pos), playing, position: player.position(), volume, shuffle, repeat, source: source || '', playlist, sleep: timer, used, journal: log.journal(), party: host?.share() || null }, log.trackJson);
}

/** Ce dont un changement se publie, sauf la position, qui avance toute seule. */
function signature() {
  const { queue, pos, playing, volume, shuffle, repeat, sleep: timer } = player.state;
  // Ce qui passe à la radio change sans changer de titre.
  return JSON.stringify([playing, Math.round(volume * 100), shuffle, repeat, pos, queue.map((t) => t.id), queue[pos]?.artist, log.journal(), host?.share() || null, used, timer]);
}

/** À publier même sans changement : le serveur a pu perdre notre état, ou une commande vient de s'exécuter. */
export function changed() { sent = null; soon(); }
const soon = (ms = 250) => { clearTimeout(timer); timer = setTimeout(publish, ms); };

async function publish() {
  // Pendant un chargement, la lecture n'a pas vraiment commencé : on attend la suite.
  if (!started || closing || !main || publishing || !auth.loggedIn() || (player.state.loading && player.state.playing)) return;
  const sig = signature();
  const now = player.position();
  const expected = sentAt.position + (player.state.playing ? (Date.now() - sentAt.at) / 1000 : 0);
  if (sig === sent && Math.abs(now - expected) < 1.5) return;
  publishing = new AbortController();
  const limit = setTimeout(() => publishing?.abort(), 15_000);
  let retry = 0;
  sent = sig;
  sentAt = { position: now, at: Date.now() };
  try { await log.server('/v1/player', { ...json(snapshot()), signal: publishing.signal }); } catch (e) {
    sent = null;
    retry = e.status === 403 ? 600_000 : 5000;
  } finally { clearTimeout(limit); publishing = null; }
  if (retry) soon(retry); else if (signature() !== sent) soon();
}

let wasPlaying = false;
player.subscribe(() => {
  if (!started) return;
  const { playing } = player.state;
  // Lancée d'ici, de l'écran verrouillé ou d'un casque : le son sort d'ici.
  const now = playing && !wasPlaying;
  wasPlaying = playing;
  if (now) soundHere();
  if (playing) lead();
  soon();
});

let steals = 0;
/** Cet onglet devient l'appareil : la musique y démarre, ou la soirée s'y tient. */
export function lead(steal = !main) {
  if (!navigator.locks || (steal && main)) return;
  if (steal) { main = true; steals++; }
  const mine = steals;
  navigator.locks.request('mamusique-player', steal ? { steal } : {}, () => {
    main = true;
    changed();
    return new Promise(() => {}); // gardé jusqu'à la fermeture de l'onglet
  }).catch(() => {
    if (mine !== steals) return; // repris par une demande plus récente de ce même onglet
    // La musique vient d'être lancée dans un autre onglet : celui-ci se tait.
    main = false;
    if (player.state.playing) player.toggle();
    lead(false);
  });
}

/** Page fermée : elle disparaît tout de suite des autres appareils. */
function leave() {
  closing = true;
  publishing?.abort();
  if (started && main) log.farewell('/v1/player', { ...snapshot(), playing: false, gone: true });
}

/* ---------- Écouter les autres ---------- */

let rev = 0;
let seen = 0;
let abort = null;
let wake = null;
/** Relance l'écoute tout de suite, sans attendre la fin de la requête ou de la pause en cours. */
function poke() { abort?.abort(); wake?.(); }
const pause = (ms) => new Promise((resolve) => { const t = setTimeout(resolve, ms); wake = () => { clearTimeout(t); resolve(); }; });

async function listen() {
  let wait = 3000;
  let offline = false;
  while (started) {
    abort = new AbortController();
    const limit = setTimeout(poke, POLL_TIMEOUT);
    try {
      const r = await (await log.server(`/v1/player?rev=${rev}`, { signal: abort.signal })).json();
      if (!started) return;
      wait = 3000;
      rev = r.rev || 0;
      receive(r);
      if (offline) changed();
      offline = false;
      for (const { seq, cmd } of r.commands || []) {
        if (!(seq > seen)) continue;
        seen = seq;
        if (main && cmd) run(cmd);
      }
    } catch (e) {
      if (!started) return;
      if (e.name === 'AbortError') continue;
      offline = true;
      list = list.map((d) => ({ ...d, online: false }));
      notify();
      await pause(e.status === 403 ? 600_000 : wait);
      wait = Math.min(wait * 2, 60_000);
    } finally { clearTimeout(limit); }
  }
}

function receive(r) {
  log.catchUp(Math.max(0, ...(r.devices || []).map((d) => Number(d.state?.journal) || 0)));
  const now = Date.now();
  list = (r.devices || []).map((d) => {
    const online = d.online === true && d.state?.gone !== true;
    const since = now - (hold.get(d.id) || 0);
    // L'état d'avant la dernière commande ne doit pas revenir à l'écran.
    const old = since < HOLD && d.age_ms > since && list.find((x) => x.id === d.id);
    if (old) return { ...old, online };
    hold.delete(d.id);
    const state = parse(d.state, online ? d.age_ms : 0, now);
    return { id: d.id, name: d.name || 'Appareil', kind: d.kind, online, state: state && { ...state, playing: state.playing && online, sleep: online ? state.sleep : null }, // Soirée d'un appareil éteint : sa file ne se reprend pas comme ta musique.
      party: d.state?.party || null };
  });
  for (const d of list) if (d.online && d.party) host?.release(d.party.code || '', d.party.hop || 0);
  onlyOne();
  // La musique est partie sur un autre appareil : son minuteur aussi.
  if (shown()) player.setSleep(null);
  notify();
}

/** Commande d'un autre appareil. Elle n'amène le son ici que si elle y lance la lecture. */
function run(c) {
  const s = player.state;
  switch (c.action) {
    case 'play': if (!s.playing) player.toggle(); break;
    case 'pause': if (s.playing && !(c.before <= used)) player.toggle(); break;
    case 'next': player.next(); break;
    case 'previous': player.previous(); break;
    case 'seek': if (Number.isFinite(c.position)) player.seek(Math.max(0, c.position)); break;
    case 'volume': if (Number.isFinite(c.value)) player.volume(Math.min(1, Math.max(0, c.value))); break;
    case 'shuffle': if (typeof c.value === 'boolean' && c.value !== s.shuffle) player.setShuffle(c.value); break;
    case 'repeat': player.setRepeat(c.value); break;
    case 'sleep': player.setSleep(sleep.read(c.value)); break;
    case 'party_take': {
      const d = list.find((x) => x.id === c.from);
      if (host && d?.party && d.state) { host.adopt(d.party, d.state); soundHere(); }
      break;
    }
    // La file d'une soirée ne se remplace pas par une autre.
    case 'take': case 'queue': {
      const got = !hosting() && parse(c.state);
      if (!got || !got.queue.length) break;
      if (c.action === 'take') load(got); else player.replaceQueue(got);
      break;
    }
    default: if (c.action?.startsWith('party_')) host?.command(c);
  }
  changed();
}

export function start() {
  if (started) return;
  started = true;
  lead(false);
  // La session d'avant ne disait pas que cet appareil est un site web.
  log.introduce().catch(() => {}).finally(listen);
  log.whenSent(() => soon());
  soon();
  setInterval(publish, 5000);
  addEventListener('pagehide', leave);
  addEventListener('pageshow', (e) => { closing = false; if (e.persisted) { changed(); poke(); } });
  addEventListener('online', poke);
  // Un téléphone coupe les pages cachées : au retour, l'attente en cours est morte.
  let hidden = 0;
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) hidden = Date.now();
    else if (Date.now() - hidden > 20_000) { changed(); poke(); }
  });
}

/** Déconnexion : la musique d'ici n'est pas celle du compte suivant. */
export function stop() {
  if (!started) return;
  leave();
  started = false;
  poke();
  list = [];
  used = 0;
  settings.set('player_used', null);
}
