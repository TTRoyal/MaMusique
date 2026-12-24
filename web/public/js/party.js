// Soirée, côté hôte : publie l'état du lecteur sur le serveur MaMusique et exécute les commandes des
// invités. Même fonctionnement que pc/src/party.rs et PartyHost.kt ; protocole dans server/README.md.
import * as api from './api.js';
import * as devices from './devices.js';
import * as log from './log.js';
import * as mix from './mix.js';
import { insertGuest, playOver, resumeAfterCurrent, shift } from './party-queue.js';
import { isOnAir } from './onair.js';
import * as player from './player.js';
import * as shared from './shared.js';
import { settings } from './store.js';

/** Titres en attente par invité, pour que chacun ait sa place. */
const PER_GUEST = 10;
/** Titres ajoutés par « Remplir ». */
const FILL = 20;
const MAX_MS = 12 * 3600_000;
/** Le serveur termine une soirée restée ce temps sans hôte. */
const QUIET_MS = 10 * 60_000;

let config = null;
/** Adresse du serveur MaMusique, celle que les invités ouvrent. */
const base = async () => (config ??= (await (await fetch('/config.json')).json()).party);

const blank = () => ({ phase: 'off', url: '', host: '', guests: 0, people: [], filling: false, since: 0, offline: false, error: null, added: {} });
const s = { ...blank(), control: settings.get('party_control', true) };
/** Soirée ouverte sur le serveur : {code, token, path, hop, after}. */
let session = null;
/** Titres trouvés par les invités : ils n'envoient que l'id. */
const found = new Map();

const listeners = new Set();
export const subscribe = (fn) => { listeners.add(fn); return () => listeners.delete(fn); };
let wakePublish = () => {};
function changed() {
  if (session) remember();
  listeners.forEach((fn) => fn());
  devices.changed();
}

export const isOn = () => !!session;
const sleep = (ms) => new Promise((r) => { setTimeout(r, ms); });

/* ---------- Ce que l'interface affiche ---------- */

const person = (p) => ({ id: p.id || '', name: p.name || 'Invité', control: p.control !== false, blocked: p.blocked === true });
const withWaiting = (people, added, current) => people.map((p) => ({ ...p, waiting: Object.entries(added).filter(([id, [guest]]) => guest === p.id && id !== current).length }));

/** La soirée d'ici, sinon celle d'un autre de tes appareils (`device`). */
export function view() {
  if (s.phase === 'off') {
    const device = devices.party();
    const v = device?.party;
    if (v) {
      if (!config) base().then(() => listeners.forEach((fn) => fn())).catch(() => {});
      const added = v.by || {};
      return {
        device, phase: 'on', url: config && v.path ? config + v.path : '', host: v.host || '', guests: v.guests || 0, since: v.since || Date.now(),
        people: withWaiting((v.people || []).map(person), added, device.state?.track?.id), added,
        control: v.control !== false, filling: !!v.filling, offline: !!v.offline, error: v.error || null,
      };
    }
  }
  return { ...s, device: null, people: withWaiting(s.people, s.added, player.current()?.id) };
}

/* ---------- Un seul onglet tient la soirée ---------- */

let unlock = null;
function takeLock() {
  if (!navigator.locks) return Promise.resolve(true);
  return new Promise((resolve) => {
    navigator.locks.request('mm-party', { signal: AbortSignal.timeout(2000) }, () => {
      resolve(true);
      return new Promise((r) => { unlock = r; });
    }).catch(() => resolve(false));
  });
}
const freeLock = () => { unlock?.(); unlock = null; };

/* ---------- Début et fin ---------- */

/** À appeler dans un clic, pour que l'iPhone laisse les titres suivants démarrer seuls. */
export async function start() {
  if (s.phase !== 'off') return;
  player.unlock();
  Object.assign(s, blank(), { phase: 'starting' });
  changed();
  try {
    if (!(await takeLock())) throw new Error('La soirée est déjà ouverte dans un autre onglet.');
    const [me, , made] = await Promise.all([
      api.me().catch(() => null), base(),
      log.server('/party', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' }).then((r) => r.json()),
    ]);
    setAside();
    Object.assign(s, { host: me?.name || '', since: Date.now() });
    open({ code: made.code, token: made.token, path: made.path, hop: 1, after: 0 });
  } catch (e) {
    console.warn('soirée', e);
    freeLock();
    Object.assign(s, { phase: 'off', error: e.status === 409 ? 'Une soirée est déjà en cours sur un autre de tes appareils.' : e.status || e.name === 'TypeError' ? 'Le serveur MaMusique ne répond pas, réessaie dans un moment.' : e.message });
    changed();
  }
}

/** La soirée joue maintenant ici : la publie et écoute les invités. */
function open(next) {
  session = next;
  Object.assign(s, { phase: 'on', url: config + next.path });
  found.clear();
  player.setParty(play);
  devices.lead();
  changed();
  publish(next);
  listen(next);
}

/** Met ta file de côté et la vide ; le titre en cours finit s'il joue. */
function setAside() {
  if (player.current()) settings.set('party_aside', player.saved(2000));
  if (player.state.playing) player.change((p) => Object.assign(p, { queue: [{ ...player.current(), auto: false }], pos: 0, shuffle: false, repeat: 'off', source: null, playlist: null }));
  else { player.silence(); Object.assign(player.state, { shuffle: false, repeat: 'off' }); }
}

/** Rend ta file d'avant, après le titre en cours s'il joue, sinon en pause. */
function giveBack() {
  const old = settings.get('party_aside');
  settings.set('party_aside', null);
  if (!old?.queue?.length) return;
  if (!player.state.playing) { player.silence(); return player.apply(old); }
  player.change((p) => {
    resumeAfterCurrent(p, { ...old, queue: old.queue.map((t) => player.entry({ title: '', artist: '', ...t }, { order: t.order })) });
    const { shuffle, repeat, source, playlist } = old;
    Object.assign(p, { shuffle, repeat, source, playlist });
  });
}

/** Ferme ici, sans prévenir le serveur. Rend la soirée fermée. */
function close(error, restore) {
  const old = session;
  if (!old) return null;
  session = null;
  wakePublish();
  Object.assign(s, blank(), { error });
  player.setParty(null);
  settings.set('party', null);
  if (restore) giveBack();
  freeLock();
  changed();
  return old;
}

/** Termine la soirée : le lien des invités cesse de marcher. */
export async function stop() {
  const old = close(null, true);
  if (!old) return;
  for (let i = 0; i < 3; i++) {
    try { return await call(old, 'DELETE', ''); } catch (e) { if (e.status) return; await sleep(2000); }
  }
}

/** Garde de quoi reprendre après un rechargement de la page. */
const remember = () => settings.set('party', { ...share(), after: session.after, seen: Date.now() });

/** Au lancement : reprend la soirée que cette page tenait, ou rend la file mise de côté. */
export async function resume() {
  const old = settings.get('party');
  if (!old && !settings.get('party_aside')) return;
  if (!(await takeLock())) return; // un autre onglet la tient
  const alive = old && Date.now() - old.seen < QUIET_MS && (await base().catch(() => null));
  if (!alive) { settings.set('party', null); giveBack(); freeLock(); return; }
  fromShare(old);
  open({ code: old.code, token: old.token, path: old.path, hop: old.hop, after: old.after || 0 });
}

/* ---------- La même soirée sur tes autres appareils ---------- */

/** Ce que tes autres appareils doivent savoir de la soirée qui joue ici. */
export function share() {
  if (!session) return null;
  const { code, token, path, hop } = session;
  const { host, since, control, guests, people, added, filling, offline, error } = s;
  return { code, token, hop, path, host, since, control, guests, people, by: added, filling, offline, error };
}
const fromShare = (v) => Object.assign(s, blank(), {
  host: v.host || '', since: v.since || Date.now(), control: v.control !== false, guests: v.guests || 0, people: (v.people || []).map(person), added: v.by || {},
});

/** Reprend ici la soirée d'un autre appareil, avec sa file. Il la lâche en voyant un `hop` plus grand. */
export async function adopt(info, state) {
  if (s.phase !== 'off' || !info?.code || !info.token || !info.path) return;
  s.phase = 'starting';
  if (!(await takeLock()) || !(await base().catch(() => null))) { freeLock(); s.phase = 'off'; return changed(); }
  // La préparation a pris un moment, la musique a avancé là-bas.
  const at = state ? devices.positionOf(state) : 0;
  setAside();
  fromShare(info);
  const pos = state?.index ?? 0;
  const queue = (state?.queue || []).map((t, i) => player.entry({ title: '', artist: '', ...t }, { auto: !!t.auto, placed: i > pos && !t.auto }));
  if (queue[pos]) {
    Object.assign(player.state, { queue, shuffle: false, repeat: 'off', source: null, playlist: null });
    player.open(pos, at, !!state.playing);
  } else player.silence();
  open({ code: info.code, token: info.token, path: info.path, hop: (info.hop || 1) + 1, after: 0 });
}

/** Un autre de tes appareils a repris la soirée : ici, elle s'arrête sans la terminer. */
export function release(code, hop) {
  if (!session || session.code !== code || !(hop > session.hop)) return;
  close(null, false);
  player.silence();
  giveBack();
}

const upNext = (id) => player.upNext().find((t) => t.id === id);

/** Commande `party_*` d'un autre de tes appareils. Les titres sont désignés par leur id : la file a pu avancer. */
export function command(c) {
  if (!session || c.code !== session.code) return;
  const t = upNext(c.id);
  const tracks = (c.tracks || []).filter((x) => x?.id).map((x) => ({ title: '', artist: '', ...x }));
  switch (c.action) {
    case 'party_jump': return t && player.jump(t.key);
    case 'party_remove': return t && player.removeFromQueue(t.key);
    case 'party_move': return t && move(t.key, upNext(c.before)?.key);
    case 'party_guest': return setGuest(c.guest, { ...(typeof c.control === 'boolean' && { control: c.control }), ...(typeof c.blocked === 'boolean' && { blocked: c.blocked }) });
    case 'party_control': return setControl(c.value !== false);
    case 'party_fill': return fill();
    case 'party_end': return stop();
    case 'party_play': return play(tracks, c.index || 0);
    case 'party_next': return tracks.forEach(player.playNext);
    case 'party_add': return tracks.forEach(player.enqueue);
  }
}
devices.hostParty({ share, command, adopt, release, isOn });

/* ---------- L'hôte gère la file et ses invités ---------- */

/** Titre lancé depuis une page : tout de suite, sans perdre les titres des invités. */
function play(tracks, index) {
  if (!tracks[index]) return;
  player.change((p) => playOver(p, tracks.map((t) => player.entry(t)), index));
  player.open(player.state.pos);
}

/** Place le titre `key` juste avant `before`, ou à la fin. */
export function move(key, before) {
  player.change((p) => {
    const from = p.queue.findIndex((t) => t.key === key);
    const to = before ? p.queue.findIndex((t) => t.key === before) : p.queue.length;
    if (from >= 0 && to >= 0) shift(p, key, to > from ? to - 1 : to);
  });
}

/** Droit de piloter des prochains invités : le même réglage sur tous tes appareils. */
export function setControl(on) {
  shared.set('party_control', on).catch((e) => console.warn('réglage', e));
  applyControl(on);
}
function applyControl(on) {
  s.control = on;
  changed();
  wakePublish();
}
shared.onReceive((key, value) => { if (key === 'party_control') applyControl(value); });

/** Change les droits d'un invité, le retire (avec ses titres en attente) ou le reprend. */
export async function setGuest(id, rights) {
  const mine = session;
  if (!mine) return;
  s.people = s.people.map((p) => (p.id === id ? { ...p, ...rights } : p));
  if (rights.blocked) player.change((p) => { p.queue = p.queue.filter((t, i) => i <= p.pos || s.added[t.id]?.[0] !== id); });
  changed();
  try { await call(mine, 'POST', '/guest', { guest: id, ...rights }); } catch (e) {
    if (session !== mine) return;
    s.error = `Le changement n’est pas passé : ${e.message}`;
    changed();
  }
}

/** « Remplir » : ajoute des suggestions de ton compte en fin de file. */
export async function fill() {
  const mine = session;
  if (!mine || s.filling) return;
  Object.assign(s, { filling: true, error: null });
  changed();
  const tracks = await suggestions().catch((e) => { console.warn('remplir', e); return []; });
  if (session !== mine) return;
  s.filling = false;
  if (tracks.length) {
    const ended = player.finished(), empty = !player.current();
    player.change((p) => p.queue.push(...tracks.map((t) => player.entry(t, { auto: true }))));
    if (empty || ended) player.open(player.state.pos + 1);
  } else s.error = 'Pas de suggestions pour l’instant, réessaie dans un moment.';
  changed();
}

/** Les titres du mix du jour pas encore passés dans la soirée, puis d'autres dans le même esprit. */
async function suggestions() {
  const seen = new Set(player.state.queue.map((t) => t.id));
  const fresh = (t) => !seen.has(t.id) && seen.add(t.id);
  const out = (await mix.mix()).tracks.filter(fresh);
  if (out.length < FILL) out.push(...(await mix.next([...player.state.queue, ...out].filter((t) => !isOnAir(t)), new Set(seen), new Set())).filter(fresh));
  // Un invité a pu ajouter un de ces titres entre-temps.
  const now = new Set(player.state.queue.map((t) => t.id));
  return out.filter((t) => !now.has(t.id)).slice(0, FILL);
}

/* ---------- Échanges avec le serveur ---------- */

async function call(to, method, path, body, secs = 15) {
  const res = await fetch(`/party/${to.code}${path}`, {
    method, signal: AbortSignal.timeout(secs * 1000), keepalive: method === 'DELETE',
    headers: { Authorization: `Bearer ${to.token}`, ...(body && { 'Content-Type': 'application/json' }) }, body: body && JSON.stringify(body),
  });
  const text = await res.text();
  let v = null;
  try { v = text ? JSON.parse(text) : null; } catch { /* réponse qui n'est pas du serveur MaMusique */ }
  if (!res.ok) throw Object.assign(new Error(v?.error || `Serveur MaMusique : ${res.status}`), { status: res.status });
  return v;
}

/** Note l'état du réseau ; ferme si la soirée n'existe plus. Rend `undefined` en cas d'échec. */
async function check(mine, request) {
  try {
    const v = await request;
    if (session === mine && s.offline) { s.offline = false; changed(); }
    return v;
  } catch (e) {
    if (session !== mine) return;
    if (e.status === 401 || e.status === 410) close('La soirée s’est terminée côté serveur. Tu peux en relancer une.', true);
    else if (!s.offline) { s.offline = true; changed(); }
  }
}

/** État du lecteur sans la position, qui avance toute seule chez les invités. */
function snapshot() {
  const cur = player.current(), next = player.upNext();
  // Les titres d'invités déjà passés libèrent leur place.
  const alive = new Set([cur, ...next].map((t) => t?.id));
  for (const id of Object.keys(s.added)) if (!alive.has(id)) delete s.added[id];
  const line = (t) => { const [guest, by] = s.added[t.id] || []; return { ...forGuests(t), ...(guest && { by, guest }) }; };
  return { host: s.host, control: true, join_control: s.control, playing: player.state.playing, track: cur && line(cur), queue: next.slice(0, 30).map(line) };
}
const forGuests = (t) => ({ id: t.id, title: t.title, artist: t.artist, duration: t.duration ?? null, cover: t.thumbnail ?? null });

async function publish(mine) {
  let sent = null;
  const wake = () => wakePublish();
  const off = player.subscribe(wake);
  while (session === mine) {
    if (Date.now() - s.since > MAX_MS) { stop(); break; }
    const moved = new Promise((r) => { wakePublish = r; });
    const state = snapshot(), text = JSON.stringify(state), position = player.position();
    const age = sent ? (performance.now() - sent.at) / 1000 : 0;
    const same = sent && sent.text === text && age < 20 && Math.abs(position - sent.position - (state.playing ? age : 0)) < 1.5;
    if (!same) {
      const ok = (await check(mine, call(mine, 'POST', '/state', { ...state, position }))) !== undefined;
      if (ok) { sent = { text, position, at: performance.now() }; remember(); } else await sleep(3000);
      await sleep(200);
      continue;
    }
    await Promise.race([moved, sleep(5000)]);
  }
  off();
}

async function listen(mine) {
  let people = 0;
  while (session === mine) {
    const r = await check(mine, call(mine, 'GET', `/commands?after=${mine.after}&people=${people}`, null, 40));
    if (session !== mine) return;
    if (!r) { await sleep(3000); continue; }
    people = r.people_rev || 0;
    Object.assign(s, { guests: r.guests || 0, people: (r.people || []).map(person) });
    changed();
    for (const c of r.commands || []) {
      if (session !== mine) return;
      if (!(c.seq > mine.after)) continue;
      mine.after = c.seq;
      // Une recherche peut être lente : elle ne doit pas retarder un « pause ».
      run(c).catch((e) => ({ error: e.message })).then((result) => call(mine, 'POST', '/reply', { seq: c.seq, result }, 10)).catch(() => {});
    }
  }
}

/* ---------- Commandes des invités ---------- */

async function run(c) {
  switch (c.action) {
    case 'search': return search(c.q || '');
    case 'add': return add(c.id, c.guest, c.name || 'un invité');
    case 'play': if (!player.state.playing) player.toggle(); break;
    case 'pause': if (player.state.playing) player.toggle(); break;
    case 'next':
      if (!player.hasNext()) throw new Error('Il n’y a pas de titre après celui-ci.');
      player.next();
      break;
    case 'previous': player.previous(); break;
    default: throw new Error('Commande inconnue.');
  }
  return { ok: true };
}

async function search(q) {
  const r = await api.search(q, 20).catch(() => { throw new Error('SB’Music ne répond pas, réessaie dans un instant.'); });
  const tracks = r.tracks.slice(0, 20);
  if (found.size > 2000) found.clear();
  tracks.forEach((t) => found.set(t.id, t));
  return { tracks: tracks.map(forGuests) };
}

function add(id, guest, name) {
  const track = found.get(id);
  if (!track) throw new Error('Titre introuvable, refais ta recherche.');
  if (s.people.some((p) => p.id === guest && p.blocked)) throw new Error('L’hôte t’a retiré de la soirée.');
  if (s.added[id]) throw new Error('Ce titre est déjà dans la file.');
  if (Object.values(s.added).filter(([g]) => g === guest).length >= PER_GUEST) throw new Error(`Tu as déjà ${PER_GUEST} titres en attente. Laisse passer les premiers !`);
  // Le titre en cours ne compte pas comme « à venir ».
  const guests = new Set(Object.keys(s.added).filter((x) => x !== player.current()?.id));
  s.added[id] = [guest, name];
  const ended = !player.current() || player.finished();
  const ahead = player.change((p) => insertGuest(p, player.entry(track), guests));
  if (ended && ahead === 1) player.open(player.state.pos + 1);
  changed();
  return { message: ended && ahead === 1 ? 'C’est parti !' : ahead === 1 ? 'Ajouté, c’est le prochain titre' : `Ajouté, passe dans ${ahead} titres` };
}
