// Paroles du titre en cours, à la place de la pochette dans le lecteur plein écran.
import { fetchLyrics, lineAt } from './lyrics.js';
import * as player from './player.js';
import { settings } from './store.js';
import { $, html, icon } from './ui.js';

/** Temps laissé à la lecture après un défilement à la main (ms). */
const HANDS_OFF = 4000;
/** La ligne s'allume un peu avant d'être chantée (s). */
const LEAD = 0.2;
const MAX_KEPT = 50;

/** Par titre : `null` pendant la recherche, puis le résultat, ou `{ kind: 'error' }`. */
const known = new Map();
let on = settings.get('show_lyrics', false);
let view, timer = 0;
let drawn = null; // résultat affiché
let shown = -2; // ligne centrée ; -2 : tout reste à placer
let handsUntil = 0;

/** Radios et podcasts n'ont pas de paroles. */
const onAir = (t) => /^(radio|podcast):/.test(t.id);
const result = () => { const t = player.current(); return (t && known.get(t.id)) || null; };
/** Faux tant qu'on ne sait pas ; vrai si la recherche a échoué, pour pouvoir réessayer. */
const has = (r) => !!r && ['synced', 'plain', 'error'].includes(r.kind);

export function mount() {
  view = $('#lyrics');
  const hand = () => { handsUntil = performance.now() + HANDS_OFF; };
  for (const type of ['wheel', 'touchmove', 'keydown']) view.addEventListener(type, hand, { passive: true });
  // Ascenseur à la souris : le clic tombe sur la zone elle-même, pas sur une ligne.
  view.addEventListener('pointerdown', (e) => { if (e.target === view) hand(); });
  // L'élan après avoir lâché l'écran compte encore comme un défilement à la main.
  view.addEventListener('scroll', () => { if (performance.now() < handsUntil) hand(); }, { passive: true });
  view.addEventListener('click', (e) => {
    const line = e.target.closest('[data-line]');
    if (line) { handsUntil = 0; player.seek(drawn.lines[line.dataset.line].at); follow(); }
    else if (e.target.closest('[data-again]')) { known.delete(player.current()?.id); render(); }
  });
  addEventListener('resize', () => { shown = -2; });
  player.subscribe(render);
  render();
}

export const isOn = () => on;
export function show(value) {
  on = value;
  settings.set('show_lyrics', on);
  render();
}

/** Le lecteur plein écran s'ouvre ou se ferme : les lignes ne suivent que s'il est visible. */
export function opened(open) {
  clearInterval(timer);
  timer = open ? setInterval(follow, 100) : 0;
  shown = -2;
  handsUntil = 0;
  follow();
}

async function find(t) {
  known.set(t.id, null);
  if (known.size > MAX_KEPT) known.delete(known.keys().next().value);
  let r;
  try { r = await fetchLyrics(t); } catch (e) { console.warn('paroles', e); r = { kind: 'error' }; }
  known.set(t.id, r);
  render();
}

function render() {
  const t = player.current();
  if (t && !onAir(t) && !known.has(t.id)) find(t);
  const r = result(), there = has(r);
  document.querySelectorAll('[data-p="lyrics"], [data-p="openlyrics"]').forEach((b) => b.classList.toggle('gone', !there));
  const button = $('[data-p="lyrics"]');
  button.setAttribute('aria-pressed', String(on));
  button.title = on ? 'Revenir à la pochette' : 'Afficher les paroles';
  view.parentNode.classList.toggle('words', on && there);
  if (there && r !== drawn) draw(r);
}

function draw(r) {
  drawn = r;
  shown = -2;
  handsUntil = 0;
  view.className = `lyrics ${r.kind}`;
  view.innerHTML = r.kind === 'synced'
    ? html`${r.lines.map((l, i) => html`<button data-line="${i}">${l.text || html`${icon('note')}<span class="sr">Passage sans paroles</span>`}</button>`)}`
    : r.kind === 'plain'
      ? html`${r.lines.map((l) => html`<p>${l}</p>`)}`
      : html`<p role="alert">Impossible de charger les paroles.</p><button class="line" data-again>Réessayer</button>`;
  view.scrollTop = 0;
  follow();
}

/** Allume la ligne chantée et la garde au centre, sauf si on fait défiler à la main. */
function follow() {
  if (!timer || !on || drawn?.kind !== 'synced' || drawn !== result()) return;
  const i = lineAt(drawn.lines, player.position() + LEAD);
  const lit = $('[aria-current]', view);
  const line = view.children[i];
  if (lit !== (line || null)) {
    lit?.removeAttribute('aria-current');
    line?.setAttribute('aria-current', 'true');
  }
  // Au retour, on recentre même si la ligne n'a pas changé.
  if (performance.now() < handsUntil) { shown = -1.5; return; }
  if (i === shown) return;
  const target = line || view.firstElementChild;
  view.scrollTo({ top: target.offsetTop + target.offsetHeight / 2 - view.clientHeight / 2, behavior: shown === -2 ? 'instant' : 'smooth' });
  shown = i;
}
