// Icônes de la barre du bas, sur téléphone : un contour, et une partie qui se teinte quand l'onglet est ouvert.
// Mêmes tracés que ui/components/TabIcons.kt sur Android.
import { html } from './ui.js';

const HOME = 'M4 11l8-7 8 7v8a1.5 1.5 0 0 1-1.5 1.5H15V15H9v5.5H5.5A1.5 1.5 0 0 1 4 19z';
const LENS = 'M10.5 4a6.5 6.5 0 1 0 0 13a6.5 6.5 0 0 0 0-13z';
const RADIO = 'M5.5 9h13A1.5 1.5 0 0 1 20 10.5v8a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5v-8A1.5 1.5 0 0 1 5.5 9z';
const MIC = 'M12 3.5a3.5 3.5 0 0 0-3.5 3.5v4a3.5 3.5 0 0 0 7 0V7A3.5 3.5 0 0 0 12 3.5z';
const BOOKS = 'M4 4.5h4v15H4zM8 4.5h4v15H8zM14.2 6l3.7-1l3.3 14l-3.7 1z';
const PATHS = {
  home: [HOME, HOME],
  search: [LENS, `${LENS}M20 20l-4.8-4.8`],
  radio: [RADIO, `${RADIO}M7 9l9.5-5M10.5 14.5a1.75 1.75 0 1 1-3.5 0a1.75 1.75 0 0 1 3.5 0zM14 13h3M14 16h3`],
  podcast: [MIC, `${MIC}M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5v3`],
  library: [BOOKS, BOOKS],
};
export const tabIcon = (name) => { const [fill, line] = PATHS[name]; return html`<svg viewBox="0 0 24 24" aria-hidden="true"><path class="in" d="${fill}"/><path class="line" d="${line}"/></svg>`; };
