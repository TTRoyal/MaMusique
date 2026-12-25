// Apparence d'une playlist : cover, couleur, description, teinte du lecteur. Même format et mêmes
// calculs que pc/src/playlists.rs et playlists/PlaylistStyles.kt : les modifier ensemble.
// Les réglages passent par le journal, la photo par /v1/playlists/{id}/cover.
import * as api from './api.js';
import * as log from './log.js';
import { kv, settings } from './store.js';
import { art, html } from './ui.js';

/** Motifs (repère 200 × 200) : nom, formes claire et foncée. */
export const MOTIFS = {
  uni: ['Uni', '', ''],
  vagues: ['Vagues', 'M0 120C40 90 70 90 100 115S165 145 200 110V200H0z', 'M0 160C35 135 70 140 105 160S170 180 200 155V200H0z'],
  disque: ['Disque', 'M100 -10a110 110 0 1 0 0 220 110 110 0 0 0 0-220zM100 20a80 80 0 1 1 0 160 80 80 0 0 1 0-160z', 'M100 42a58 58 0 1 0 0 116 58 58 0 0 0 0-116z'],
  bandes: ['Bandes', 'M-20 110L110 -20H160L-20 160z', 'M40 200L200 40V90L90 200z'],
};
/** Motifs réservés aux covers de l'app (styles de la page Recherche). */
const EXTRA = {
  barres: ['', 'M20 200V120H52V200zM116 200V60H148V200z', 'M68 200V90H100V200zM164 200V100H196V200z'],
  sommets: ['', 'M0 200L70 70L140 200z', 'M80 200L145 100L210 200z'],
  damier: ['', 'M0 0H100V100H0zM100 100H200V200H100z', 'M100 50a50 50 0 1 0 0 100a50 50 0 0 0 0-100z'],
};
/** Icônes au trait (repère 24 × 24) : nom, tracé. */
export const DRAWINGS = {
  note: ['Note', 'M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM21 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z'],
  route: ['Voiture', 'M3 17v-5l2-6h14l2 6v5zM3 12h18M5 17v2M19 17v2M7 14.5h.01M17 14.5h.01'],
  coeur: ['Cœur', 'M12 21s-7-4.5-9.5-9A5.5 5.5 0 0 1 12 6a5.5 5.5 0 0 1 9.5 6C19 16.5 12 21 12 21z'],
  eclair: ['Éclair', 'M13 2L4 14h7l-1 8 9-12h-7z'],
  lune: ['Lune', 'M20 14A8.5 8.5 0 1 1 10 4a7 7 0 0 0 10 10z'],
  soleil: ['Soleil', 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M19 5l-1.5 1.5M6.5 17.5L5 19'],
  sport: ['Haltère', 'M6 7v10M3 9v6M18 7v10M21 9v6M6 12h12'],
  casque: ['Casque', 'M4 15v-3a8 8 0 0 1 16 0v3M4 14h3v6H4zM17 14h3v6h-3z'],
};
export const COLORS = {
  Bleu: '#3D78C2', Turquoise: '#2E7D6B', Vert: '#4E7F37', Ambre: '#A87820',
  Orange: '#B5562B', Rouge: '#983A3A', Ardoise: '#4A5A8A', Graphite: '#56606F',
};
const PALETTE = Object.values(COLORS);

const listeners = new Set();
/** Une apparence a changé, ou une image attendue est arrivée. */
export const onLook = (fn) => listeners.add(fn);
let queued = 0;
export function changed() {
  queued ||= requestAnimationFrame(() => { queued = 0; listeners.forEach((fn) => fn()); });
}

/* ---------- Réglages ---------- */

const among = (v, list, other) => (list.includes(v) ? v : other);
/** Réglages complets à partir de ceux du journal ; les champs inconnus (version plus récente) restent. */
export function normal(s) {
  const c = s?.cover;
  return {
    ...s,
    description: String(s?.description || ''),
    cover: {
      ...c, kind: among(c?.kind, ['drawn', 'photo', 'mosaic', 'first'], 'default'),
      motif: String(c?.motif || 'vagues'), icon: String(c?.icon ?? 'note'), photo: Number.isFinite(c?.photo) ? c.photo : null,
    },
    color: /^#[0-9a-f]{6}$/i.test(s?.color || '') ? s.color.toUpperCase() : null,
    tint_player: s?.tint_player === true,
    transition: among(s?.transition, ['dj', 'fade', 'off'], 'app'),
    transition_secs: Math.min(20, Math.max(2, Number(s?.transition_secs) || 8)),
    shuffle: s?.shuffle === true,
    continue: s?.continue !== false,
  };
}

/** Ce qui se règle dans l'écran « Personnaliser », visible partout avant d'être enregistré. */
let draft = null;
export function setDraft(d) { draft = d; changed(); }
export const styleOf = (id) => {
  if (draft?.id === id) return draft.style;
  const s = log.playlistSettings(id);
  return s && normal(s);
};
export const nameOf = (p) => (draft?.id === p.id && draft.name.trim()) || p.name;

/** « 12 titres · transition DJ 8 s » */
export function transitionText(s) {
  if (!s) return '';
  return { app: ' · transition de l’appli', dj: ` · transition DJ ${s.transition_secs} s`, fade: ` · fondu ${s.transition_secs} s`, off: ' · sans transition' }[s.transition];
}

/** Playlists dont la photo n'est pas encore sur le serveur : leurs réglages partent après elle. */
let waiting = {};
export async function init() {
  waiting = (await kv.get('covers-waiting')) || {};
  log.beforeSync(pushPhotos);
}

/** `photo` : nouvelle image préparée, `{ v, data }`. */
export async function save(id, style, photo) {
  if (photo) {
    photos.set(`${id}:${photo.v}`, photo.url);
    await kv.set(`cover:${id}`, { v: photo.v, data: photo.data });
  }
  const hold = !!photo || id in waiting;
  const e = await log.add('playlist', { playlist: { id }, settings: style }, { hold });
  if (!hold) return;
  waiting[id] = e.uid;
  await kv.set('covers-waiting', waiting);
}

async function pushPhotos() {
  for (const [id, uid] of Object.entries(waiting)) {
    try {
      const c = await kv.get(`cover:${id}`);
      if (c) await log.server(coverPath(id), { method: 'PUT', body: new Blob([c.data], { type: 'image/jpeg' }) });
      // Réglée à nouveau pendant l'envoi : elle partira au prochain passage.
      if (waiting[id] !== uid) continue;
      await log.release(uid);
      delete waiting[id];
      await kv.set('covers-waiting', waiting);
    } catch (e) { console.warn('cover de playlist', e.message); }
  }
}

/** Playlist supprimée : sa photo ne sert plus à aucun appareil. */
export async function forget(id) {
  if (!log.playlistSettings(id)?.cover?.photo) return;
  await kv.set(`cover:${id}`, null);
  await log.server(coverPath(id), { method: 'DELETE' }).catch(() => {});
}

/* ---------- Photo ---------- */

const coverPath = (id) => `/v1/playlists/${encodeURIComponent(id)}/cover`;
const SIDE = 512;
const MAX_BYTES = 100 * 1024;
const photos = new Map();

function photo(id, v) {
  const key = `${id}:${v}`;
  if (!photos.has(key)) {
    photos.set(key, null);
    loadPhoto(id, v).then((url) => { photos.set(key, url); changed(); }, () => setTimeout(() => photos.delete(key), 60_000));
  }
  return photos.get(key);
}
async function loadPhoto(id, v) {
  let c = await kv.get(`cover:${id}`);
  if (c?.v !== v) {
    c = { v, data: await (await log.server(coverPath(id))).arrayBuffer() };
    if (!(id in waiting)) await kv.set(`cover:${id}`, c);
  }
  return URL.createObjectURL(new Blob([c.data], { type: 'image/jpeg' }));
}

/** Recadre l'image en carré et l'allège. Le navigateur applique l'orientation des photos de téléphone. */
export async function preparePhoto(file) {
  const blob = await squareJpeg(file, SIDE, MAX_BYTES);
  return { v: Date.now(), data: await blob.arrayBuffer(), url: URL.createObjectURL(blob) };
}
/** Image recadrée en carré de `size` pixels, en JPEG de `max` octets au plus. */
export async function squareJpeg(file, size, max) {
  const from = URL.createObjectURL(file);
  const img = new Image();
  img.src = from;
  try { await img.decode(); } catch { throw new Error('Cette image ne peut pas être lue.'); } finally { URL.revokeObjectURL(from); }
  const side = Math.min(img.naturalWidth, img.naturalHeight);
  if (!side) throw new Error('Cette image ne peut pas être lue.');
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const g = c.getContext('2d');
  g.fillStyle = '#0B1018'; // sous une image transparente
  g.fillRect(0, 0, size, size);
  g.imageSmoothingQuality = 'high';
  g.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, size, size);
  for (const q of [0.86, 0.78, 0.68, 0.55, 0.4, 0.25, 0.1]) {
    const blob = await new Promise((ok) => c.toBlob(ok, 'image/jpeg', q));
    if (blob?.type === 'image/jpeg' && blob.size <= max) return blob;
  }
  throw new Error('Cette image reste trop lourde.');
}

/* ---------- Pochettes des premiers titres ---------- */

const thumbs = settings.get('playlist_thumbs', {});
let reading = null;
/** Retient les quatre premières pochettes différentes d'une playlist qu'on vient de lire. */
export function learn(id, tracks) {
  const list = [...new Set(tracks.map((t) => t.thumbnail).filter(Boolean))].slice(0, 4);
  if (String(thumbs[id]) === String(list)) return;
  thumbs[id] = list;
  settings.set('playlist_thumbs', thumbs);
}
/** Réglée sur un autre appareil et jamais ouverte ici : on lit ses titres, une playlist à la fois. */
function thumbsOf(id) {
  if (thumbs[id]) return thumbs[id];
  if (!reading) {
    reading = api.playlist(id).then((p) => learn(id, p.tracks), () => { thumbs[id] = []; }).finally(() => { reading = null; changed(); });
  }
  return [];
}

/* ---------- Cover affichée ---------- */

/** Cover dessinée ; sans icône si elle est vide. */
export function drawing(motif, icon, color) {
  const [, light, dark] = MOTIFS[motif] || EXTRA[motif] || MOTIFS.uni;
  const line = DRAWINGS[icon]?.[1];
  return html`<svg class="drawn" viewBox="0 0 200 200" aria-hidden="true"><path fill="${color}" d="M0 0H200V200H0z"/><path fill="${hex(mix(rgb(color), DARK, 0.22))}" fill-rule="evenodd" d="${light}"/><path fill="${hex(mix(rgb(color), DARK, 0.42))}" fill-rule="evenodd" d="${dark}"/>${line && html`<g transform="translate(58 58) scale(3.5)">${lines(line)}</g>`}</svg>`;
}
const lines = (d) => html`<path fill="none" stroke="#fff" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" d="${d}"/>`;
export const lineIcon = (name) => html`<svg class="i lined" viewBox="0 0 24 24" aria-hidden="true">${lines(DRAWINGS[name][1])}</svg>`;

/** Cover et couleur d'une playlist. Sans réglage : son image habituelle et pas de couleur. */
export function playlistLook(p, tracks = []) {
  const s = styleOf(p.id);
  const plain = (url) => ({ settings: s, image: url, pics: url ? [url] : [], art: (cls, big) => art(url, p.id, { cls, big }) });
  if (!s) return { ...plain(p.image || tracks.find((t) => t.thumbnail)?.thumbnail || null), color: null, tone: async () => null };
  const { kind, motif, icon, photo: v } = s.cover;
  const covers = kind === 'first' || kind === 'mosaic' || (kind !== 'drawn' && !p.image) ? thumbsOf(p.id) : [];
  const usual = p.image || covers[0] || null;
  let look;
  if (kind === 'drawn') {
    const color = s.color || PALETTE[0];
    look = { settings: s, image: null, pics: [], art: (cls) => html`<span class="art ${cls}">${drawing(motif, icon, color)}</span>`, own: color };
  } else if (kind === 'mosaic' && covers.length >= 4) {
    look = { settings: s, image: covers[0], pics: covers, art: (cls) => html`<span class="art mosaic ${cls}">${covers.map((u) => html`<img src="${u}" alt="" referrerpolicy="no-referrer">`)}</span>` };
  } else look = plain((kind === 'photo' && v && (draft?.id === p.id && draft.photo?.v === v ? draft.photo.url : photo(p.id, v))) || (kind === 'first' && covers[0]) || usual);
  const own = s.color || look.own || null;
  return { ...look, color: own || knownTone(look.pics), tone: async () => own || tone(look.pics) };
}

/** Couleur du lecteur pendant une playlist réglée sur « Teinter aussi le lecteur ». */
export async function playerColor(playlist, track, mine) {
  if (!playlist || !track || track.auto || !styleOf(playlist)?.tint_player) return null;
  const p = (await mine().catch(() => [])).find((x) => x.id === playlist);
  return playlistLook(p || { id: playlist }).tone();
}

/* ---------- Couleurs ---------- */

const DARK = [0x0B, 0x10, 0x18];
const WHITE = [255, 255, 255];
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const hex = (c) => `#${c.map((x) => Math.round(x).toString(16).padStart(2, '0')).join('').toUpperCase()}`;
const mix = (a, b, t) => a.map((x, i) => x + (b[i] - x) * t);

function toHsl([r, g, b]) {
  [r, g, b] = [r / 255, g / 255, b / 255];
  const hi = Math.max(r, g, b), lo = Math.min(r, g, b), d = hi - lo, l = (hi + lo) / 2;
  if (d <= 0) return [0, 0, l];
  const h = hi === r ? ((g - b) / d + 6) % 6 : hi === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h, d / (1 - Math.abs(2 * l - 1)), l];
}
function fromHsl(h, s, l) {
  const a = s * Math.min(l, 1 - l);
  const f = (n) => { const k = (n + h * 2) % 12; return (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))) * 255; };
  return [f(0), f(8), f(4)];
}
/** Version claire, pour les boutons et le titre en cours. */
export const vivid = (color) => { const [h, s] = toHsl(rgb(color)); return hex(fromHsl(h, Math.min(0.9, s * 1.35), 0.68)); };
export const lighter = (color) => hex(mix(rgb(color), WHITE, 0.45));
export const header = (color, dark = 0.48) => hex(mix(rgb(color), DARK, dark));
export const playerBar = (color) => hex(mix(rgb(color), DARK, 0.40));

/** Couleur dominante : la teinte la plus présente et la plus vive, assez sombre pour du texte blanc. */
export function dominant(px) {
  const bins = Array.from({ length: 13 }, () => [0, 0, 0, 0]);
  for (let i = 0; i < px.length; i += 4) {
    const [h, s, l] = toHsl([px[i], px[i + 1], px[i + 2]]);
    const v = s * (1 - Math.abs(2 * l - 1));
    // Dernière case : les gris, qui ne gagnent que si l'image n'a pas de couleur.
    const [bin, w] = v < 0.12 ? [bins[12], 0.02] : [bins[Math.min(11, Math.floor(h * 2))], v * v];
    for (let j = 0; j < 3; j++) bin[j] += px[i + j] * w;
    bin[3] += w;
  }
  const top = bins.reduce((a, b) => (b[3] > a[3] ? b : a));
  if (!top[3]) return PALETTE[7];
  const [h, s, l] = toHsl(top.slice(0, 3).map((x) => x / top[3]));
  return hex(fromHsl(h, Math.min(0.6, s), Math.min(0.46, Math.max(0.32, l))));
}

const tones = new Map();
/** Couleur d'une cover (une image, ou les quatre d'une mosaïque) ; rien si elle ne se laisse pas lire. */
function tone(pics) {
  const key = pics.join('\n');
  if (!key) return Promise.resolve(null);
  if (!tones.has(key)) {
    const t = { color: null };
    t.ready = read(pics).then((c) => { t.color = c; changed(); return c; }, () => null);
    tones.set(key, t);
  }
  return tones.get(key).ready;
}
function knownTone(pics) {
  if (!pics.length) return null;
  tone(pics);
  return tones.get(pics.join('\n')).color;
}
async function read(pics) {
  const n = pics.length > 1 ? 2 : 1, side = 64 / n;
  const c = document.createElement('canvas');
  c.width = c.height = 64;
  const g = c.getContext('2d', { willReadFrequently: true });
  const list = await Promise.all(pics.map(async (src) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.src = src;
    await img.decode();
    return img;
  }));
  list.forEach((img, i) => g.drawImage(img, (i % n) * side, Math.floor(i / n) * side, side, side));
  return dominant(g.getImageData(0, 0, 64, 64).data);
}

/** Pose la couleur d'une playlist sur un morceau d'écran ; `null` rend celles de l'app. */
export function paint(el, color) {
  const vars = color ? {
    '--accent': vivid(color), '--accent-text': vivid(color), '--mini': playerBar(color), '--track': 'rgb(255 255 255 / .22)',
    '--mini-muted': 'rgb(255 255 255 / .76)', '--on-header': 'rgb(255 255 255 / .76)', '--header': header(color),
  } : {};
  for (const k of ['--accent', '--accent-text', '--mini', '--track', '--mini-muted', '--on-header', '--header']) {
    if (vars[k]) el.style.setProperty(k, vars[k]); else el.style.removeProperty(k);
  }
}
