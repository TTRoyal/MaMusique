// Pause des recommandations : ce que tu écoutes n'est pas noté, jusqu'au prochain 5 h du matin.
// Mêmes règles que pc/src/reco/pause.rs et SharedSettings.kt.
import * as shared from './shared.js';
import { settings } from './store.js';

/** Réglage partagé : fin de la pause (ms), 0 quand il n'y en a pas. */
export const KEY = 'reco_pause_until';
/** Comme sur le serveur, une journée finit à 5 h. La pause s'enlève seule : oubliée, elle ferait perdre des semaines d'écoutes. */
const RESUME_HOUR = 5;

export function resumeAt(now = new Date()) {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + (now.getHours() >= RESUME_HOUR ? 1 : 0), RESUME_HOUR).getTime();
}
export const on = () => settings.get(KEY, 0) > Date.now();
export const set = (pause) => shared.set(KEY, pause ? resumeAt() : 0);
