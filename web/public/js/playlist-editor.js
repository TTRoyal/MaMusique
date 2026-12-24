// « Personnaliser » : panneau à droite sur ordinateur, plein écran sur téléphone. Tout ce qu'on
// change se voit tout de suite dans l'app ; Annuler revient en arrière.
import * as api from './api.js';
import * as looks from './playlists.js';
import { $, fail, html, icon, toast, wide } from './ui.js';

const TABS = ['Cover', 'Couleur', 'Lecture'];
const KINDS = [['drawn', 'star', 'Dessinée'], ['photo', 'image', 'Ma photo'], ['mosaic', 'grid', 'Mosaïque'], ['first', 'album', '1er titre']];
const FADES = [
  ['app', 'tune', 'Comme l’appli', 'Suit le réglage général de MaMusique.'],
  ['dj', 'album', 'DJ', wide() ? "Scratch, rembobinage, montée, écho : les titres s'enchaînent comme avec un DJ." : 'Scratch, rembobinage, montée, écho… calés sur la musique.'],
  ['fade', 'wave', 'Fondu', 'Le titre baisse pendant que le suivant monte.'],
  ['off', 'next', 'Aucune', 'Un titre finit, le suivant commence.'],
];
const GLYPHS = {
  image: '<path d="M19 3H5a2 2 0 0 0-2 2v14c0 1.1.9 2 2 2h14a2 2 0 0 0 2-2V5a2 2 0 0 0-2-2zm-.5 15h-13a.5.5 0 0 1-.4-.8l2.7-3.5a.5.5 0 0 1 .8 0l1.9 2.3 2.9-3.7a.5.5 0 0 1 .8 0l3.8 4.9a.5.5 0 0 1-.5.8z"/>',
  grid: '<path d="M4 3h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zm1 2v4h4V5zm9-2h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zm1 2v4h4V5zM4 13h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zm1 2v4h4v-4zm9-2h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zm1 2v4h4v-4z" fill-rule="evenodd"/>',
  tune: '<path d="M4 6h9v2H4zm13 0h3v2h-3v2h-2V4h2zM4 11h3V9h2v6H7v-2H4zm7 0h9v2h-9zm-7 5h9v2H4zm13 0h3v2h-3v2h-2v-6h2z"/>',
  wave: '<path d="M2 12c2.5-7 5-7 7.5-1.5S14.5 19 17 14l3-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
};
const glyph = (name) => wide() ? String(icon(name === 'next' ? 'none' : name)) : (GLYPHS[name] ? `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${GLYPHS[name]}</svg>` : String(icon(name)));

let open = null;
const phone = matchMedia('(max-width: 899px)');

/** `renamed(nom)` est appelé une fois le nouveau nom accepté par SB'Music. */
export function editPlaylist(playlist, tracks, { renamed }) {
  if (open) return;
  const style = looks.styleOf(playlist.id) || looks.normal();
  const draft = { id: playlist.id, name: playlist.name, style: structuredClone(style), photo: null };
  const el = document.createElement('section');
  el.id = 'editor';
  el.setAttribute('aria-label', 'Personnaliser la playlist');
  $('#now').after(el);
  open = { el, draft, playlist, tracks, before: JSON.stringify(style), tab: 0, busy: false, error: '', renamed };
  document.body.classList.add('editing');
  el.innerHTML = html`<header><button class="ib" data-e="cancel" aria-label="Annuler">${icon('close')}</button><h2>Personnaliser</h2><button class="main" data-e="save">Enregistrer</button></header>
    <div class="top"><span id="ed-cover"></span><div><label>Nom<input id="ed-name" value="${draft.name}" maxlength="100" autocomplete="off"></label>
      <label>Description<textarea id="ed-desc" maxlength="200" rows="2">${draft.style.description}</textarea></label></div></div>
    <div class="tabs3" role="tablist">${TABS.map((t, i) => html`<button role="tab" data-e="tab" data-v="${i}">${t}</button>`)}</div>
    <div class="body" role="tabpanel"></div>
    <footer><button data-e="cancel">Annuler</button><button class="main" data-e="save">Enregistrer</button></footer>
    <input type="file" accept="image/*" hidden>`;
  el.addEventListener('click', onClick);
  el.addEventListener('input', onInput);
  el.addEventListener('change', onChange);
  el.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); cancel(); } });
  // Sur téléphone, le bouton Retour ferme l'écran.
  if (phone.matches) history.pushState({ ...history.state, edit: true }, '');
  layout();
  update();
  draw();
  $('[data-e="cancel"]', el).focus({ preventScroll: true });
}

/** Sur téléphone, l'écran couvre tout : le reste ne doit plus recevoir le focus. */
function layout() {
  for (const x of document.querySelectorAll('.shell > :not(#editor)')) x.inert = !!open && phone.matches;
}
phone.addEventListener('change', layout);
addEventListener('popstate', () => { if (open && !history.state?.edit) cancel(); });
looks.onLook(() => { if (open) preview(); });

function close() {
  open.el.remove();
  open = null;
  document.body.classList.remove('editing');
  layout();
  looks.setDraft(null);
  if (history.state?.edit) history.back();
  $('[data-act="customize"]')?.focus({ preventScroll: true });
}
function cancel() { if (open) close(); }

async function save() {
  const { draft, playlist, before, renamed, busy } = open;
  const name = draft.name.trim();
  if (busy || !name) return;
  const style = { ...draft.style, description: draft.style.description.trim() };
  const photo = style.cover.photo && draft.photo?.v === style.cover.photo ? draft.photo : null;
  open.busy = true;
  update();
  try {
    if (JSON.stringify(style) !== before) await looks.save(draft.id, style, photo);
    if (name !== playlist.name) { await api.renamePlaylist(draft.id, name); renamed(name); }
    toast('Playlist enregistrée');
    if (open?.draft === draft) close();
  } catch (e) {
    fail(e, 'Impossible d’enregistrer');
    if (open?.draft === draft) { open.busy = false; open.before = JSON.stringify(style); update(); }
  }
}

/* ---------- Affichage ---------- */

/** Les réglages ont changé : les montrer dans toute l'app. */
function update() {
  looks.setDraft(open.draft);
  for (const b of open.el.querySelectorAll('[data-e="save"]')) b.disabled = open.busy || !open.draft.name.trim();
}
const look = () => looks.playlistLook(open.playlist, open.tracks);
function preview() {
  const l = look();
  $('#ed-cover', open.el).innerHTML = l.art('fill', true);
  open.el.style.setProperty('--head', l.color ? looks.header(l.color) : 'var(--header)');
}

const pick = (list, name, value) => html`<div class="picks" role="group">${list.map(([v, g, label]) => html`<button data-e="${name}" data-v="${v}" aria-pressed="${String(v === value)}"><span class="g" data-g="${g}"></span>${label}</button>`)}</div>`;
const swap = (id, title, sub, on) => html`<label class="opt"><span>${title}<small>${sub}</small></span><input type="checkbox" class="sw" data-s="${id}" ${on ? html`checked` : ''}></label>`;

function draw() {
  const { el, tab } = open;
  el.querySelectorAll('[data-e="tab"]').forEach((b, i) => b.setAttribute('aria-selected', String(i === tab)));
  $('.body', el).innerHTML = [cover, color, play][tab]();
  el.querySelectorAll('[data-g]').forEach((s) => { s.innerHTML = glyph(s.dataset.g); });
  preview();
}
const note = (text) => html`<p class="note">${text}</p>`;

function cover() {
  const { draft: { style: s }, playlist, tracks, busy, error } = open;
  const c = s.cover, first = c.kind === 'first' || (c.kind === 'default' && !playlist.image);
  const different = new Set(tracks.map((t) => t.thumbnail).filter(Boolean)).size;
  let more = note(first ? 'La pochette du premier titre.' : 'La cover de SB’Music.');
  if (c.kind === 'drawn') {
    more = html`<h3>Motif</h3><div class="motifs">${Object.entries(looks.MOTIFS).map(([k, [name]]) => html`<button data-e="motif" data-v="${k}" aria-pressed="${String(c.motif === k)}"><span class="art">${looks.drawing(k, '', s.color)}</span>${name}</button>`)}</div>
      <h3>Icône</h3><div class="icons">${Object.entries(looks.DRAWINGS).map(([k, [name]]) => html`<button data-e="icon" data-v="${k}" aria-pressed="${String(c.icon === k)}" aria-label="${name}" title="${name}">${looks.lineIcon(k)}</button>`)}</div>`;
  } else if (c.kind === 'photo') more = html`<button class="wide" data-e="file" ${busy ? html`disabled` : ''}>Changer d’image</button>${note('L’image est recadrée en carré et allégée avant d’être envoyée sur ton serveur.')}`;
  else if (c.kind === 'mosaic') more = note(different < 4 ? 'Il faut quatre pochettes différentes. En attendant, c’est la cover habituelle.' : 'Les pochettes des quatre premiers titres. Elle suit la playlist quand tu la changes.');
  return html`${pick(KINDS, 'kind', first ? 'first' : c.kind)}${more}${busy && note('Préparation de l’image…')}${error && html`<p class="note err" role="alert">${error}</p>`}`;
}

function color() {
  const { style: s } = open.draft;
  const drawn = s.cover.kind === 'drawn', auto = !drawn && !s.color, shown = look().color || looks.COLORS.Bleu;
  return html`${!drawn && swap('auto', 'Couleur automatique', 'Tirée de la cover choisie', auto)}
    <div class="colors">${Object.entries(looks.COLORS).map(([name, c]) => html`<button data-e="color" data-v="${c}" style="background:${c}" aria-pressed="${String(!auto && s.color === c)}" aria-label="${name}" title="${name}">${icon('check')}</button>`)}</div>
    <label class="opt"><span>Autre couleur</span><input type="color" data-s="color" value="${shown.toLowerCase()}"></label>
    ${swap('tint_player', 'Teinter aussi le lecteur', 'Pendant que cette playlist joue', s.tint_player)}`;
}

function play() {
  const { style: s } = open.draft;
  return html`<h3>Transition entre les titres</h3>${pick(FADES, 'transition', s.transition)}${note(FADES.find(([v]) => v === s.transition)[3])}
    ${['dj', 'fade'].includes(s.transition) && html`<label class="opt"><span>Durée</span><b id="ed-secs">${s.transition_secs} s</b></label><input type="range" min="2" max="20" value="${s.transition_secs}" data-s="secs" style="--v:${share(s.transition_secs)}" aria-label="Durée de la transition en secondes">`}
    ${swap('shuffle', 'Toujours en aléatoire', 'Le bouton Lire mélange la playlist', s.shuffle)}
    ${swap('continue', 'Continuer à la fin', 'Avec des titres du même style', s.continue)}`;
}
const share = (secs) => `${((secs - 2) / 18) * 100}%`;

/* ---------- Actions ---------- */

function onClick(e) {
  const b = e.target.closest('[data-e]');
  if (!b) return;
  const { draft: { id, style: s } } = open, v = b.dataset.v;
  switch (b.dataset.e) {
    case 'cancel': return cancel();
    case 'save': return save();
    case 'file': return $('[type="file"]', open.el).click();
    case 'tab': open.tab = Number(v); return draw();
    case 'kind':
      if (v === 'photo' && !s.cover.photo) return $('[type="file"]', open.el).click();
      s.cover.kind = v;
      // Une cover dessinée a sa propre couleur, au départ choisie d'après la playlist.
      if (v === 'drawn' && !s.color) s.color = Object.values(looks.COLORS)[new TextEncoder().encode(id).reduce((a, x) => a + x, 0) % 8];
      break;
    case 'motif': case 'icon': s.cover[b.dataset.e] = v; break;
    default: s[b.dataset.e] = v;
  }
  update();
  draw();
  $(`[data-e="${b.dataset.e}"][data-v="${v}"]`, open.el)?.focus({ preventScroll: true });
}

function onInput({ target: t }) {
  const { draft } = open, s = draft.style;
  if (t.id === 'ed-name') draft.name = t.value;
  else if (t.id === 'ed-desc') s.description = t.value;
  else if (t.dataset.s === 'secs') {
    s.transition_secs = Number(t.value);
    $('#ed-secs', open.el).textContent = `${t.value} s`;
    t.style.setProperty('--v', share(t.value));
  } else if (t.type === 'color') s.color = t.value.toUpperCase();
  else return;
  update();
}

async function onChange({ target: t }) {
  const o = open, s = o.draft.style;
  if (t.type === 'file') {
    const file = t.files[0];
    t.value = '';
    if (!file || o.busy) return;
    Object.assign(o, { busy: true, error: '' });
    update();
    draw();
    try {
      const p = await looks.preparePhoto(file);
      if (o.draft.photo) URL.revokeObjectURL(o.draft.photo.url);
      o.draft.photo = p;
      Object.assign(s.cover, { kind: 'photo', photo: p.v });
    } catch (x) { o.error = x.message; }
    o.busy = false;
    if (open !== o) return;
  } else if (t.dataset.s === 'auto') s.color = t.checked ? null : look().color || looks.COLORS.Bleu;
  else if (t.type === 'checkbox') { s[t.dataset.s] = t.checked; return update(); } else if (t.type !== 'color') return;
  update();
  draw();
}
