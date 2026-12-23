// Briques d'affichage communes : gabarits HTML échappés, pochettes, menus, messages.
import { ICONS } from './icons.js';
import * as log from './log.js';
import { isPodcast, isRadio, showOf } from './onair.js';
import { SEPARATOR, cleanName, hiRes, splitArtists } from './normalize.js';

class Raw { constructor(s) { this.s = s; } toString() { return this.s; } }
const escape = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const part = (v) => (v === null || v === undefined || v === false || v === true ? '' : Array.isArray(v) ? v.map(part).join('') : v instanceof Raw ? v.s : escape(v));
/** Gabarit HTML : tout ce qui est inséré est échappé, sauf ce qui vient d'un autre `html`. */
export const html = (strings, ...values) => new Raw(strings.reduce((out, s, i) => out + part(values[i - 1]) + s));

export const $ = (sel, root = document) => root.querySelector(sel);
export const icon = (name, cls = '') => new Raw(`<svg class="i ${cls}" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name]}</svg>`);

export function time(secs) {
  if (!Number.isFinite(secs) || secs < 0) return '0:00';
  const s = Math.floor(secs);
  const h = Math.floor(s / 3600);
  return h ? `${h}:${String(Math.floor(s / 60) % 60).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}
export const titles = (n) => `${n} titre${n > 1 ? 's' : ''}`;

/* ---------- Couleurs ---------- */

const TILES = ['#B8862E', '#4A5A8A', '#2E7D6B', '#3D78C2'];
/** Couleur fixe d'un élément sans image (même calcul que l'app PC). */
export function tile(key) {
  let h = 2166136261;
  for (const b of new TextEncoder().encode(key || '')) h = Math.imul(h ^ b, 16777619) >>> 0;
  return TILES[h % TILES.length];
}
export const HEADER = '#14284A';
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const blend = (a, b, t) => a.map((x, i) => x + (b[i] - x) * t);
const css = (c) => `rgb(${c.map(Math.round).join(' ')})`;
function luminance(c) {
  const [r, g, b] = c.map((x) => { const v = x / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
/** Couleur mêlée au bleu nuit, assez sombre pour que le texte clair reste lisible. */
export function headerColor(color, share = 0.45) {
  let c = blend(typeof color === 'string' ? rgb(color) : color, rgb(HEADER), share);
  while (luminance(c) > 0.08) c = blend(c, [0, 0, 0], 0.15);
  return css(c);
}

const colors = new Map();
/** Couleur d'ambiance d'une pochette, ou le bleu nuit si l'image ne se laisse pas lire. */
export function artColor(url) {
  if (!url) return Promise.resolve(HEADER);
  if (!colors.has(url)) colors.set(url, readColor(url).catch(() => HEADER));
  return colors.get(url);
}
async function readColor(url) {
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.src = url;
  await img.decode();
  const c = document.createElement('canvas');
  c.width = c.height = 32;
  const g = c.getContext('2d', { willReadFrequently: true });
  g.drawImage(img, 0, 0, 32, 32);
  const px = g.getImageData(0, 0, 32, 32).data;
  // Moyenne par teinte, pondérée par la vivacité : la teinte la plus présente l'emporte.
  const hues = Array.from({ length: 12 }, () => [0, 0, 0, 0]);
  for (let i = 0; i < px.length; i += 4) {
    const [r, gr, b] = [px[i], px[i + 1], px[i + 2]];
    const max = Math.max(r, gr, b), min = Math.min(r, gr, b), d = max - min;
    const h = d ? (max === r ? ((gr - b) / d + 6) % 6 : max === gr ? (b - r) / d + 2 : (r - gr) / d + 4) : 0;
    const w = 0.02 + (max ? d / max : 0) * (max / 255);
    const bin = hues[Math.floor(h * 2) % 12];
    bin[0] += r * w; bin[1] += gr * w; bin[2] += b * w; bin[3] += w;
  }
  const top = hues.reduce((a, b) => (b[3] > a[3] ? b : a));
  return headerColor(top.slice(0, 3).map((x) => x / top[3]));
}

/* ---------- Pochettes ---------- */

/** `big` : version haute résolution, avec retour à l'image d'origine si elle n'existe pas. */
export function art(url, seed, { cls = '', big = false, glyph = 'note' } = {}) {
  // Une image en http serait bloquée sur le site : souvent, la même existe en https.
  if (url && location.protocol === 'https:') url = url.replace(/^http:/, 'https:');
  const src = url && big ? hiRes(url) : url;
  return html`<span class="art ${cls}" style="background:${tile(seed)}">${icon(glyph)}${url && html`<img src="${src}" ${src !== url ? html`data-alt="${url}"` : ''} alt="" loading="${big ? 'eager' : 'lazy'}" decoding="async" referrerpolicy="no-referrer">`}</span>`;
}
document.addEventListener('error', (e) => {
  const img = e.target;
  if (img.tagName !== 'IMG') return;
  if (img.dataset.alt) { img.src = img.dataset.alt; delete img.dataset.alt; } else img.remove();
}, true);

export function avatar(artist, cls = '') {
  if (artist.image) return art(artist.image, artist.id, { cls: `round ${cls}`, big: cls.includes('xl') });
  const initials = (artist.name || '').split(/\s+/).filter(Boolean).slice(0, 2).map((s) => s[0].toUpperCase()).join('');
  return html`<span class="art round ${cls}" style="background:${tile(artist.id)}"><b>${initials}</b></span>`;
}

/** Apparence choisie pour une playlist dans les apps (couverture, couleur, description). */
export function playlistLook(p, tracks = []) {
  const s = log.playlistSettings(p.id);
  const c = s?.cover;
  const drawn = c?.kind === 'drawn';
  const covers = [...new Set(tracks.map((t) => t.thumbnail).filter(Boolean))];
  let image = p.image || covers[0] || null;
  if (drawn) image = null;
  if (c?.kind === 'photo') image = photos.get(`${p.id}:${c.photo}`) || (loadPhoto(p.id, c.photo), image);
  if (c?.kind === 'first') image = covers[0] || image;
  const color = /^#[0-9a-f]{6}$/i.test(s?.color || '') ? s.color : null;
  return {
    image, color, settings: s,
    art: (cls, big) => (drawn
      ? html`<span class="art ${cls}" style="background:${color || tile(p.id)}">${icon({ coeur: 'heart' }[c.icon] || (ICONS[c.icon] ? c.icon : 'note'))}</span>`
      : c?.kind === 'mosaic' && covers.length >= 4
        ? html`<span class="art mosaic ${cls}">${covers.slice(0, 4).map((u) => html`<img src="${u}" alt="" referrerpolicy="no-referrer">`)}</span>`
        : art(image, p.id, { cls, big })),
  };
}
const photos = new Map();
const photoReady = new Set();
export const onPhoto = (fn) => photoReady.add(fn);
async function loadPhoto(id, version) {
  const key = `${id}:${version}`;
  if (photos.has(key)) return;
  photos.set(key, null);
  try {
    const res = await log.server(`/v1/playlists/${encodeURIComponent(id)}/cover`);
    photos.set(key, URL.createObjectURL(await res.blob()));
    photoReady.forEach((fn) => fn());
  } catch { /* pas de photo : l'image d'origine reste */ }
}

/* ---------- Textes et lignes ---------- */

export const artistRoute = (id, name) => `#/artist/${encodeURIComponent(id || `name:${name}`)}`;

/** Chaque artiste est cliquable séparément (« Tiësto & Tate McRae »). */
export function artistLinks(t) {
  if (isRadio(t)) return t.artist || '';
  if (isPodcast(t)) return html`<a href="#/podcast/${encodeURIComponent(showOf(t).id)}">${t.artist}</a>`;
  const names = splitArtists(t.artist || '');
  if (names.length < 2) return t.artist ? html`<a href="${artistRoute(t.artistId, cleanName(t.artist))}">${t.artist}</a>` : '';
  const out = [];
  let i = 0;
  const add = (piece) => { const name = cleanName(piece); out.push(name ? html`<a href="${artistRoute(null, name)}">${name}</a>` : piece); };
  for (const m of t.artist.matchAll(new RegExp(SEPARATOR.source, 'gi'))) { add(t.artist.slice(i, m.index)); out.push(m[0]); i = m.index + m[0].length; }
  add(t.artist.slice(i));
  return out;
}

export const trackRow = (t, i, { active, numbered, prefix, sub } = {}) => html`
<li class="row track ${active ? 'on' : ''}" data-track="${t.id}">
  <button class="hit" data-act="play" data-i="${i}" aria-label="Lire ${t.title}"></button>
  ${numbered ? html`<span class="num">${i + 1}</span>` : ''}
  ${numbered === 'only' ? '' : art(t.thumbnail, t.id, { cls: 's48' })}
  <span class="txt"><b>${t.title}</b><small>${prefix ? `${prefix} · ` : ''}${sub ?? artistLinks(t)}</small></span>
  <span class="dur">${t.duration ? time(t.duration) : ''}</span>
  <button class="ib" data-act="menu" data-i="${i}" aria-label="Options pour ${t.title}">${icon('more')}</button>
</li>`;

export const linkRow = (href, picture, title, sub) => html`
<li class="row"><a class="hit" href="${href}" aria-label="${title}"></a>${picture}<span class="txt"><b>${title}</b><small>${sub}</small></span></li>`;

export const card = (href, picture, title, sub, attrs = '') => html`
<li class="card">${href ? html`<a class="hit" href="${href}" aria-label="${title}"></a>` : html`<button class="hit" ${attrs} aria-label="${title}"></button>`}${picture}<b>${title}</b>${sub && html`<small>${sub}</small>`}</li>`;

export const section = (title, content, action = '') => html`<section><header class="sec"><h2>${title}</h2>${action}</header>${content}</section>`;
export const shelf = (items) => html`<ul class="shelf">${items}</ul>`;
export const empty = (text) => html`<p class="empty">${text}</p>`;
export const skeleton = (n = 8) => html`<ul class="rows" aria-hidden="true">${Array.from({ length: n }, () => html`<li class="row sk"><i class="art s48"></i><span class="txt"><i></i><i></i></span></li>`)}</ul>`;
export const chips = (labels, selected) => html`<div class="chips">${labels.map((l, i) => html`<button data-act="filter" data-i="${i}" aria-pressed="${String(selected === i)}">${l}</button>`)}</div>`;

/* ---------- Messages, menus, boîtes ---------- */

let toastTimer;
export function toast(text) {
  let el = $('#toast');
  if (!el) document.body.append(el = Object.assign(document.createElement('div'), { id: 'toast', role: 'status' }));
  // Une boîte ouverte passe devant tout le reste : le message s'affiche dedans.
  ($('dialog[open]') || document.body).append(el);
  el.textContent = text;
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), 3500);
}
export const fail = (e, fallback) => { console.warn(e); toast(e?.message || fallback); };

/** Feuille qui monte du bas (téléphone) ou boîte centrée (PC). Rend la <dialog>. */
export function sheet(content, { cls = '', onClick } = {}) {
  const d = document.createElement('dialog');
  d.className = `sheet ${cls}`;
  d.innerHTML = html`<div class="in">${content}</div>`;
  d.addEventListener('click', (e) => {
    if (e.target === d) return d.close();
    const b = e.target.closest('[data-do]');
    if (b) onClick?.(b.dataset.do, b, d);
    else if (e.target.closest('a')) d.close();
  });
  d.addEventListener('close', () => d.remove());
  document.body.append(d);
  d.showModal();
  return d;
}
export const sheetItem = (action, glyph, label, cls = '') => html`<button class="item ${cls}" data-do="${action}">${icon(glyph)}<span>${label}</span></button>`;

/** Demande un texte ; rend null si annulé. */
export const prompt = (title, confirm, value = '', { placeholder = '', max = 100, note = '' } = {}) => new Promise((resolve) => {
  let answer = null;
  const d = sheet(html`<form method="dialog"><h2>${title}</h2>${note && html`<p>${note}</p>`}
    <input name="v" value="${value}" placeholder="${placeholder}" maxlength="${max}" aria-label="${title}" autocomplete="off" autofocus required>
    <div class="ok"><button type="button" data-do="no">Annuler</button><button class="main">${confirm}</button></div></form>`,
  { cls: 'ask', onClick: (_, __, x) => x.close() });
  $('form', d).addEventListener('submit', () => { answer = d.querySelector('input').value.trim() || null; });
  d.addEventListener('close', () => resolve(answer));
});

export const confirm = (title, text, yes) => new Promise((resolve) => {
  let answer = false;
  const d = sheet(html`<h2>${title}</h2><p>${text}</p><div class="ok"><button data-do="no" autofocus>Annuler</button><button class="danger" data-do="yes">${yes}</button></div>`,
    { cls: 'ask', onClick: (a, _, x) => { answer = a === 'yes'; x.close(); } });
  d.addEventListener('close', () => resolve(answer));
});
