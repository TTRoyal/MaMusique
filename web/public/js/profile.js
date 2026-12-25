// Profil propre à MaMusique : pseudo, photo et couleur, à la place de ceux de SB'Music. Rien ne change
// sur le compte SB'Music. Partagé entre les appareils (shared.js), comme pc/src/profile.rs et Profile.kt.
import { settings } from './store.js';
import { html } from './ui.js';

export const NAME_MAX = 30;
/** Côté et poids de la photo : elle voyage en base64 dans un événement du journal (8 Ko au plus). */
export const PHOTO = [160, 5400];

/** Le pseudo choisi, sinon celui de SB'Music. */
export const nameOf = (me) => settings.get('profile_name') || (me?.name || '').trim();
export const photo = () => settings.get('profile_photo') || '';
export const color = () => settings.get('profile_color') || '';

/** Contenu de la pastille : l'initiale, et par-dessus la photo quand il y en a une. */
export function face(me) {
  const src = photo() ? `data:image/jpeg;base64,${photo()}` : !color() && me?.image;
  return html`${([...nameOf(me)][0] || 'M').toUpperCase()}${src && html`<img src="${src}" alt="" referrerpolicy="no-referrer">`}`;
}
export const faceStyle = () => (color() ? `background:${color()};color:var(--text)` : '');
