// Styles coupés : leurs titres sont sautés jusqu'au prochain 5 h du matin, comme la pause des
// recommandations. Mêmes règles que pc/src/reco/cuts.rs et reco/StyleCuts.kt.
import * as log from './log.js';
import { isOnAir } from './onair.js';
import { resumeAt } from './pause.js';
import * as shared from './shared.js';
import { settings } from './store.js';

/** Réglages partagés : les styles choisis, séparés par « | » et gardés pour la prochaine fois, et la fin
 *  de la coupure (ms), 0 quand il n'y en a pas. */
export const STYLES = 'muted_styles', UNTIL = 'styles_pause_until';
/** Réglage partagé : montrer le style des titres, sur les pochettes et dans les listes. */
export const SHOW = 'show_style';
/** Le serveur cherche un style inconnu en quelques secondes : on redemande ensuite. */
const AGAIN_MS = 45_000;

export const on = () => settings.get(UNTIL, 0) > Date.now();
export const chosen = () => (settings.get(STYLES) || '').split('|').filter(Boolean);
export const set = (cut) => { shared.set(UNTIL, cut ? resumeAt() : 0); changed(true); };
export function toggle(style) {
  const list = chosen();
  shared.set(STYLES, (list.includes(style) ? list.filter((s) => s !== style) : [...list, style]).join('|'));
  changed(true);
}

const listeners = new Set();
/** `fn(rules)` : le choix a changé (`rules`), ou des styles viennent d'arriver. */
export const subscribe = (fn) => { listeners.add(fn); return () => listeners.delete(fn); };
const changed = (rules) => listeners.forEach((fn) => fn(rules));
shared.onReceive((key) => { if (key === STYLES || key === UNTIL) changed(true); else if (key === SHOW) changed(false); });

const known = new Map();
const asked = new Map();
export function remember(styles) { for (const [id, names] of Object.entries(styles)) known.set(id, names); }

/** Le style coupé de ce titre, ou null s'il passe : lancé exprès (`chosen`), ou style pas trouvé. */
export function why(t) {
  if (!t || t.chosen || !on() || isOnAir(t)) return null;
  const cut = chosen();
  return known.get(t.id)?.find((s) => cut.includes(s)) || null;
}

export const shown = () => settings.get(SHOW, true);
export const show = (on) => { shared.set(SHOW, on); changed(false); };
/** Le style de ce titre, à montrer : le plus précis d'abord. Rien s'il n'est pas trouvé, ou si le réglage est coupé. */
export const styleOf = (t) => (t && shown() && !isOnAir(t) && known.get(t.id)?.[0]) || '';
/** Le serveur a-t-il déjà répondu pour ce titre ? */
export const isKnown = (t) => isOnAir(t) || known.has(t.id);

/** Demande au serveur les styles pas encore connus de ces titres. Sans réponse, ils passent. `show` : pour les montrer, même si rien n'est coupé. */
export async function learn(tracks, show = false) {
  if (!(show && shown()) && !(on() && chosen().length)) return;
  if (!navigator.onLine) return;
  const now = Date.now();
  const ask = [...new Map(tracks.filter((t) => !isOnAir(t) && !known.has(t.id) && !(asked.get(t.id) > now - AGAIN_MS)).map((t) => [t.id, t])).values()].slice(0, 1500);
  if (!ask.length) return;
  for (const t of ask) asked.set(t.id, now);
  try {
    const body = JSON.stringify({ tracks: ask.map((t) => ({ id: t.id, title: t.title || '', artist: t.artist || '' })) });
    const res = await log.server('/v1/styles', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body, signal: AbortSignal.timeout(15_000) });
    remember((await res.json()).tracks || {});
    changed(false);
  } catch (e) { console.warn('styles des titres', e); }
}

/** Les styles à proposer : les plus écoutés et ceux déjà choisis, ou tous. */
export function offer(all, every, picked, few = 8) {
  const list = [...all, ...picked.filter((s) => !all.includes(s))];
  return every ? list : list.filter((s, i) => i < few || picked.includes(s));
}
