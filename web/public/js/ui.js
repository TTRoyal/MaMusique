// Briques d'affichage communes : gabarits HTML échappés, pochettes, menus, messages.
import * as cuts from './cuts.js';
import { ICONS } from './icons.js';
import { PC_ICONS } from './icons-pc.js';
import { isPodcast, isRadio, showOf } from './onair.js';
import { knownText } from './released.js';
import { SEPARATOR, cleanName, hiRes, splitArtists } from './normalize.js';

class Raw { constructor(s) { this.s = s; } toString() { return this.s; } }
const escape = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const part = (v) => (v === null || v === undefined || v === false || v === true ? '' : Array.isArray(v) ? v.map(part).join('') : v instanceof Raw ? v.s : escape(v));
/** Gabarit HTML : tout ce qui est inséré est échappé, sauf ce qui vient d'un autre `html`. */
export const html = (strings, ...values) => new Raw(strings.reduce((out, s, i) => out + part(values[i - 1]) + s));

export const $ = (sel, root = document) => root.querySelector(sel);

/* ---------- Ordinateur ou téléphone ---------- */

// Sur grand écran, le site est la copie de l'app PC (pc/src/ui) ; en dessous, celle de l'app Android.
const PC = globalThis.matchMedia?.('(min-width: 900px)');
export const wide = () => !!PC?.matches;
export const onWide = (fn) => PC?.addEventListener('change', fn);

/** Dessin d'une icône : jeu Phosphor de l'app PC, ou jeu Material de l'app Android. */
function drawing(name) {
  const pc = wide() ? name in PC_ICONS : !(name in ICONS);
  return pc ? ['0 0 256 256', PC_ICONS[name]] : ['0 0 24 24', ICONS[name]];
}
export const icon = (name, cls = '') => {
  const [box, paths] = drawing(name);
  return new Raw(`<svg class="i ${cls}" data-n="${name}" viewBox="${box}" aria-hidden="true">${paths}</svg>`);
};
onWide(() => document.querySelectorAll('svg.i[data-n]').forEach((el) => {
  const [box, paths] = drawing(el.dataset.n);
  el.setAttribute('viewBox', box);
  el.innerHTML = paths;
}));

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
/** Teinte des en-têtes et du lecteur dans l'app PC : la couleur fixe de l'élément mêlée au bleu nuit. */
export const pcTint = (key, share = 0.35, color = tile(key)) => css(blend(rgb(HEADER), rgb(color), share));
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

/** Ce qui donne sa couleur à un titre sans image : l'album dans l'app PC, le titre sur Android. */
export const seedOf = (t) => (wide() && t?.albumId) || t?.id || '';

/** `big` : version haute résolution, avec retour à l'image d'origine si elle n'existe pas. */
export function art(url, seed, { cls = '', big = false, glyph = 'note' } = {}) {
  // Une image en http serait bloquée sur le site : souvent, la même existe en https.
  if (url && location.protocol === 'https:') url = url.replace(/^http:/, 'https:');
  const src = url && big ? hiRes(url) : url;
  if (isRadio({ id: seed })) { glyph = 'radio'; if (url) cls += ' station'; }
  return html`<span class="art ${cls}" style="background:${tile(seed)}">${icon(glyph)}${url && html`<img src="${src}" ${src !== url ? html`data-alt="${url}"` : ''} alt="" loading="${big ? 'eager' : 'lazy'}" decoding="async" referrerpolicy="no-referrer">`}</span>`;
}
document.addEventListener('error', (e) => {
  const img = e.target;
  if (img.tagName !== 'IMG') return;
  if (img.dataset.alt) { img.src = img.dataset.alt; delete img.dataset.alt; } else img.remove();
}, true);

/** Logo d'une radio : assez grand et carré, il remplit la case ; sinon il reste net, au centre. Trop petit : l'icône. */
document.addEventListener('load', (e) => {
  const img = e.target, box = img.parentNode;
  if (img.tagName !== 'IMG' || !box?.classList.contains('station')) return;
  const w = img.naturalWidth, h = img.naturalHeight, n = Math.max(w, h);
  // Pas encore affiché : la taille habituelle.
  const side = (box.clientWidth || (img.loading === 'eager' ? 340 : 56)) * devicePixelRatio;
  const full = Math.max(w / h, h / w) < 1.25 && Math.min(w, h) * 2 >= side;
  const part = full ? 1 : Math.min(0.68, (n * 2.5) / side);
  if (!full && (n < 32 || part < 0.25)) return img.remove();
  box.classList.add(full ? 'filled' : 'shown');
  box.style.setProperty('--logo', `${part * 100}%`);
}, true);

export function avatar(artist, cls = '') {
  if (artist.image) return art(artist.image, artist.id, { cls: `round ${cls}`, big: cls.includes('xl') });
  const initials = (artist.name || '').split(/\s+/).filter(Boolean).slice(0, 2).map((s) => s[0].toUpperCase()).join('');
  return html`<span class="art round ${cls}" style="background:${tile(artist.id)}"><b>${initials}</b></span>`;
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

/** Titres affichés, pour demander leur style et leur date de sortie (shell.js les remplit). */
export const styled = new Map();
/** Étiquette du style d'un titre, vide tant qu'il est inconnu. */
export const styleBadge = (t) => { styled.set(t.id, t); return html`<span class="sty" data-style="${t.id}">${cuts.styleOf(t)}</span>`; };

/** L'artiste (ou l'album), puis la date de sortie : vide tant qu'elle est inconnue, shell.js la remplit. */
export const withDate = (t, first) => { styled.set(t.id, t); return html`<span class="by"><small>${first}</small><small class="out" data-out="${t.id}">${knownText(t)}</small></span>`; };

export const trackRow = (t, i, { active, numbered, prefix, sub } = {}) => html`
<li class="row track ${active ? 'on' : ''}" data-track="${t.id}">
  <button class="hit" data-act="play" data-i="${i}" aria-label="Lire ${t.title}"></button>
  ${numbered ? html`<span class="num">${i + 1}</span>` : ''}
  ${numbered === 'only' ? '' : art(t.thumbnail, t.id, { cls: 's48' })}
  <span class="txt"><b>${t.title}</b>${withDate(t, html`${prefix ? `${prefix} · ` : ''}${sub ?? artistLinks(t)}`)}</span>
  <span class="meta">${styleBadge(t)}<span class="dur">${t.duration ? time(t.duration) : ''}</span></span>
  <button class="ib" data-act="menu" data-i="${i}" aria-label="Options pour ${t.title}">${icon('more')}</button>
</li>`;

export const linkRow = (href, picture, title, sub) => html`
<li class="row"><a class="hit" href="${href}" aria-label="${title}"></a>${picture}<span class="txt"><b>${title}</b><small>${sub}</small></span></li>`;

export const card = (href, picture, title, sub, attrs = '') => html`
<li class="card">${href ? html`<a class="hit" href="${href}" aria-label="${title}"></a>` : html`<button class="hit" ${attrs} aria-label="${title}"></button>`}${picture}<b>${title}</b>${sub && html`<small>${sub}</small>`}</li>`;

export const section = (title, content, action = '') => html`<section><header class="sec"><h2>${title}</h2>${action}</header>${content}</section>`;
export const shelf = (items) => html`<ul class="shelf">${items}</ul>`;
export const empty = (text) => html`<p class="empty">${text}</p>`;
export const skeleton = (n = 8) => wide() ? html`<p class="wait"><i class="spin"></i></p>` : html`<ul class="rows" aria-hidden="true">${Array.from({ length: n }, () => html`<li class="row sk"><i class="art s48"></i><span class="txt"><i></i><i></i></span></li>`)}</ul>`;
export const chips = (labels, selected) => html`<div class="chips">${labels.map((l, i) => html`<button data-act="filter" data-i="${i}" aria-pressed="${String(selected === i)}">${l}</button>`)}</div>`;

/* ---------- Mesures (grand écran) ---------- */

let pen;
/** Plus grande taille, de 4 en 4, où le texte tient dans `width` ; jamais sous `min`. */
export function fitText(text, width, max, min) {
  pen ||= document.createElement('canvas').getContext('2d');
  let size = max;
  const long = () => { pen.font = `800 ${size}px Manrope`; return pen.measureText(text).width > width; };
  while (size > min && long()) size -= 4;
  return size;
}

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

/**
 * Menu de l'app PC, sous le bouton cliqué ou à l'endroit du clic droit (`{ x, y }`).
 * `sub` : contenu du sous-menu de la ligne `data-sub`.
 */
export function menu(at, content, { cls = '', sub, onClick } = {}) {
  const d = document.createElement('dialog');
  d.className = `popup ${cls}`;
  d.innerHTML = html`<div class="menu-box">${content}</div>${sub && html`<div class="menu-box sub" hidden>${sub}</div>`}`;
  const [main, side] = d.children;
  const near = (box, x, y) => {
    box.style.left = `${Math.max(8, Math.min(x, innerWidth - box.offsetWidth - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(y, innerHeight - box.offsetHeight - 8))}px`;
  };
  const place = () => {
    if (!(at instanceof Element)) {
      const up = at.y + main.offsetHeight > innerHeight - 8, left = at.x + main.offsetWidth > innerWidth - 8;
      return near(main, left ? at.x - main.offsetWidth : at.x, up ? at.y - main.offsetHeight : at.y);
    }
    const r = at.getBoundingClientRect(), up = r.bottom + main.offsetHeight > innerHeight - 8;
    near(main, r.left + main.offsetWidth > innerWidth - 8 ? r.right - main.offsetWidth : r.left, up ? r.top - main.offsetHeight : r.bottom);
  };
  const open = (row) => {
    if (!side) return;
    side.hidden = !row;
    main.querySelector('[data-sub]').classList.toggle('open', !!row);
    if (!row) return;
    const m = main.getBoundingClientRect(), r = row.getBoundingClientRect();
    near(side, m.right + side.offsetWidth > innerWidth - 8 ? m.left - side.offsetWidth : m.right, r.top - 9);
  };
  d.addEventListener('pointerover', (e) => { const row = e.target.closest('.menu-box:not(.sub) button, .menu-box:not(.sub) a'); if (row) open('sub' in row.dataset ? row : null); });
  d.addEventListener('contextmenu', (e) => e.preventDefault());
  d.addEventListener('click', (e) => {
    if (e.target === d) return d.close();
    const row = e.target.closest('[data-sub]'), b = e.target.closest('[data-do]');
    if (row) open(row);
    else if (b) onClick?.(b.dataset.do, b, d);
    else if (e.target.closest('a')) d.close();
  });
  d.addEventListener('close', () => d.remove());
  document.body.append(d);
  d.showModal();
  place();
  return Object.assign(d, { redraw(next) { main.innerHTML = html`${next}`; place(); } });
}
export const menuItem = (action, glyph, label, attrs = '') => html`<button data-do="${action}" ${attrs}>${glyph && icon(glyph)}<span>${label}</span></button>`;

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
  const d = sheet(html`<h2>${title}</h2><p>${text}</p><div class="ok"><button data-do="no" autofocus>Annuler</button><button class="danger yes" data-do="yes">${yes}</button></div>`,
    { cls: 'ask', onClick: (a, _, x) => { answer = a === 'yes'; x.close(); } });
  d.addEventListener('close', () => resolve(answer));
});
