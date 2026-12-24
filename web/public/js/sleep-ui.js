// La lune du lecteur : choisir quand la musique s'arrête, et voir le temps qui reste.
import * as player from './deck.js';
import { isPodcast, isRadio } from './onair.js';
import { CHOICES, after, short } from './sleep.js';
import { html, icon, menu, menuItem, sheet, sheetItem, toast, wide } from './ui.js';

export const sleepButton = html`<button class="ib zzz" data-p="sleep" title="Minuteur de sommeil" aria-label="Minuteur de sommeil">${icon('moon')}<small></small></button>`;

const name = (m) => (m === 60 ? '1 heure' : `${m} minutes`);
const what = () => (isPodcast(player.current()) ? 'de l’épisode' : 'du titre');
const status = (s) => (s.end ? `La musique s’arrête à la fin ${what()}.` : `La musique s’arrête dans ${short(s)}.`);

export function sleepMenu(button) {
  const draw = (item) => {
    const s = player.state.sleep;
    return html`${CHOICES.map((m) => item(String(m), 'moon', name(m)))}
      ${!isRadio(player.current()) && item('end', s?.end ? 'check' : 'note', `Fin ${what()}`)}
      ${s && item('off', 'close', 'Enlever le minuteur')}`;
  };
  const onClick = (act, _, d) => {
    d.close();
    player.setSleep(act === 'off' ? null : act === 'end' ? { end: true } : after(Number(act)));
    toast(act === 'off' ? 'Minuteur enlevé' : status(act === 'end' ? { end: true } : after(Number(act))));
  };
  const s = player.state.sleep;
  if (wide()) return menu(button, html`<b>${s ? status(s) : 'Arrêter la musique dans'}</b><hr>${draw(menuItem)}`, { onClick });
  return sheet(html`<h2>Minuteur de sommeil</h2><p>${s ? status(s) : 'Le son baisse doucement, puis la musique s’arrête.'}</p>${draw(sheetItem)}`, { onClick });
}

/** À appeler souvent : le temps qui reste s'affiche à côté de la lune. */
export function markSleep() {
  const s = player.state.sleep, text = short(s);
  document.querySelectorAll('[data-p="sleep"]').forEach((b) => {
    const small = b.querySelector('small');
    if (small.textContent === text) return;
    small.textContent = text;
    b.classList.toggle('on', !!s);
    b.setAttribute('aria-label', s ? `Minuteur de sommeil. ${status(s)}` : 'Minuteur de sommeil');
  });
}
