// Compteur discret des requêtes SB'Music, version Bêta seulement. Même règle que quota_badge (PC) et QuotaBadge.kt.
import { KEPT, LIMIT, shared as quota } from './quota.js';
import { settings } from './store.js';
import { html, menu } from './ui.js';

let beta = false;
export const available = () => beta;
export const shown = () => settings.get('show_quota', true);

/** Ce que le compteur affiche : `full` = les pages attendent, `pause` = SB'Music a refusé une requête. */
export function look({ count, pause }) {
  if (pause > 0) return { level: 'pause', text: `Pause ${Math.ceil(pause / 1000)} s`, part: LIMIT, title: 'SB’Music demande une pause' };
  return { level: count >= LIMIT - KEPT ? 'full' : '', text: `${count}/${LIMIT}`, part: Math.min(count, LIMIT), title: sentence(count) };
}
const sentence = (n) => `${n} requête${n > 1 ? 's' : ''} sur ${LIMIT}`;
export const summary = () => look(quota.used()).title;

export function badge(cls = '') {
  const l = look(quota.used());
  return html`<button class="quota ${cls}" data-act="quota" title="Requêtes SB’Music sur 30 secondes" aria-label="Requêtes SB’Music : ${l.title}" data-level="${l.level}" ${beta && shown() ? '' : html`hidden`}><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9.5"/><circle cx="12" cy="12" r="9.5" pathLength="${LIMIT}" stroke-dasharray="${l.part} ${LIMIT}"/></svg><span>${l.text}</span></button>`;
}

export function refresh() {
  const on = beta && shown(), l = look(quota.used());
  for (const b of document.querySelectorAll('.quota')) {
    b.hidden = !on;
    const text = b.querySelector('span');
    if (!on || text.textContent === l.text) continue;
    text.textContent = l.text;
    b.dataset.level = l.level;
    b.setAttribute('aria-label', `Requêtes SB’Music : ${l.title}`);
    b.querySelector('circle + circle').setAttribute('stroke-dasharray', `${l.part} ${LIMIT}`);
  }
  const d = document.querySelector('.quota-more');
  if (d) {
    d.dataset.level = l.level;
    d.querySelector('b').textContent = l.title;
    d.querySelector('i').style.width = `${(l.part / LIMIT) * 100}%`;
  }
  for (const s of document.querySelectorAll('[data-quota]')) s.textContent = l.title;
}

/** Le détail, au clic sur le compteur de l'affichage ordinateur. */
export function detail(button) {
  menu(button, html`<div class="quota-more"><b></b><div class="gauge"><i></i><u style="left:${((LIMIT - KEPT) / LIMIT) * 100}%"></u></div>
    <p>Les pages s’arrêtent au repère, à ${LIMIT - KEPT}. Les ${KEPT} dernières requêtes sont gardées pour la musique.</p><p>Compté sur cet appareil, sur les 30 dernières secondes.</p></div>`);
  refresh();
}

export async function start() {
  try { beta = (await (await fetch('/config.json')).json()).channel === 'dev'; } catch { /* hors ligne : pas de compteur */ }
  if (!beta) return;
  refresh();
  setInterval(() => { if (!document.hidden) refresh(); }, 500);
}
