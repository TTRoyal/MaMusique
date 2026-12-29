// Réglages communs à tous les appareils, partagés par le journal (événement `setting`, le plus récent
// gagne). Mêmes noms et mêmes règles que pc/src/shared.rs et SharedSettings.kt.
import * as log from './log.js';
import { settings } from './store.js';

const flag = (v) => (typeof v === 'boolean' ? v : null);
const VALID = {
  transition: (v) => (['dj', 'fade', 'off'].includes(v) ? v : null),
  transition_secs: (v) => (Number.isFinite(v) ? Math.round(Math.min(20, Math.max(2, v))) : null),
  party_control: flag,
  show_audio_quality: flag,
  show_quota: flag,
  show_style: flag,
  home_podcasts: flag,
  party_tv_qr: flag,
  discord_status: flag,
  discovery_share: (v) => (Number.isFinite(v) ? Math.round(Math.min(100, Math.max(0, v))) : null),
  // Fin de la pause des recommandations (pause.js).
  reco_pause_until: (v) => (Number.isInteger(v) && v >= 0 ? v : null),
  // Styles coupés et fin de la coupure (cuts.js).
  muted_styles: (v) => (typeof v === 'string' && v.length <= 2000 ? v : null),
  styles_pause_until: (v) => (Number.isInteger(v) && v >= 0 ? v : null),
  // Profil (profile.js) : vide, c'est celui de SB'Music.
  profile_name: (v) => (typeof v === 'string' ? [...v.replace(/[\p{Cc}\s]+/gu, ' ').trim()].slice(0, 30).join('').trim() : null),
  profile_photo: (v) => (typeof v === 'string' && /^(\/9j\/[A-Za-z0-9+/]+={0,2})?$/.test(v) && v.length <= 7200 ? v : null),
  profile_color: (v) => (typeof v === 'string' && /^(#[0-9A-F]{6})?$/.test(v) ? v : null),
};
export const valid = (key, value) => VALID[key]?.(value) ?? null;

const listeners = new Set();
/** `fn(key, value)` : un réglage a changé sur un autre appareil. Rend de quoi se désabonner. */
export const onReceive = (fn) => { listeners.add(fn); return () => listeners.delete(fn); };

/** Réglage changé ici : gardé, puis envoyé aux autres appareils. */
export function set(key, value) {
  settings.set(key, value);
  return log.add('setting', { setting: { id: key }, value });
}

function receive() {
  for (const [key, raw] of log.sharedSettings()) {
    const value = valid(key, raw);
    if (value === null || settings.get(key) === value) continue;
    settings.set(key, value);
    listeners.forEach((fn) => fn(key, value));
  }
}

export async function init() {
  receive();
  log.onChange((type) => { if (type === 'setting') receive(); });
  if (settings.get('settings_shared_8')) return;
  // Une seule fois : les réglages d'avant leur partage, sans date (`at` à 1), donc un choix daté gagne.
  // `settings_shared_8` : à renommer quand VALID grandit, pour réunir aussi les nouveaux.
  const known = new Map(log.sharedSettings());
  for (const key of Object.keys(VALID)) {
    const value = valid(key, settings.get(key));
    if (value !== null && !known.has(key)) await log.add('setting', { setting: { id: key }, value, at: 1 });
  }
  settings.set('settings_shared_8', true);
}
