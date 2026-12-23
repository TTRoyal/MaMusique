// Le bouton « Appareils » du lecteur : écouter ici, ou contrôler un autre appareil.
import * as devices from './devices.js';
import * as player from './player.js';
import { $, html, icon, sheet, toast } from './ui.js';

const PHONE = /Android|iPhone|iPad/.test(navigator.userAgent);
const HERE = PHONE ? ['phone', 'Ce téléphone'] : ['computer', 'Cet ordinateur'];
const ICON = { android: 'phone', web: 'web' };

export const devicesButton = html`<button class="ib" data-p="devices" aria-label="Appareils">${icon('devices')}</button>`;

const what = (t, playing) => (t ? `${playing ? '' : 'En pause · '}${t.title} · ${t.artist}` : 'Rien en lecture');
const row = (id, glyph, name, sub, playing, active, locked) => html`
  <button class="dev" role="radio" data-do="device" data-id="${id}" aria-checked="${String(active)}" ${locked ? html`disabled` : ''}>
    <span class="tile">${icon(glyph)}</span><span class="txt"><b>${name}</b><small>${sub}</small></span>
    ${playing && html`<i class="bars" aria-label="En lecture"><i></i><i></i><i></i></i>`}${active && icon('check')}</button>`;

function draw() {
  const list = devices.others(), shown = devices.shown(), t = player.current(), on = player.state.playing;
  const locked = devices.hosting();
  return html`<h2>Appareils</h2><div role="radiogroup" aria-label="Appareils">
    <p>Écouter ici, les autres continuent</p>${row('here', ...HERE, what(t, on), on, !shown, false)}
    ${list.length ? html`<p>Contrôler un autre appareil</p>` : ''}
    ${list.map((d) => row(d.id, ICON[d.kind] || 'computer', d.name, what(d.state?.track, devices.isPlaying(d)), devices.isPlaying(d), d.id === shown?.id, locked))}</div>
    ${devices.error() ? html`<p class="err">${devices.error()}</p>`
      : !list.length ? html`<p>Ouvre MaMusique sur ${PHONE ? 'ton PC' : 'ton téléphone'}, avec le même compte SB'Music : il apparaîtra ici.</p>`
        : locked ? html`<p>Termine ta soirée pour contrôler un autre appareil.</p>` : ''}`;
}

export function devicesSheet() {
  let html = String(draw());
  const d = sheet('', {
    cls: 'devices',
    onClick(_, b) {
      const other = devices.others().find((x) => x.id === b.dataset.id);
      if (b.dataset.id === 'here') devices.listenHere(); else if (other) devices.control(other);
      d.close();
    },
  });
  $('.in', d).innerHTML = html;
  const update = () => {
    const now = String(draw());
    if (now === html) return;
    const focus = d.contains(document.activeElement) && document.activeElement.dataset.id;
    $('.in', d).innerHTML = html = now;
    if (focus) d.querySelector(`[data-id="${CSS.escape(focus)}"]`)?.focus();
  };
  const stops = [devices.subscribe(update), player.subscribe(update)];
  d.addEventListener('close', () => stops.forEach((stop) => stop()));
}

/** Ce qu'affiche le lecteur quand il est vide : quoi, et où partira le prochain titre. */
export function nothing() {
  const d = devices.shown();
  if (d) return [`Rien sur ${d.name}`, 'Choisis un titre, il se lancera là-bas.'];
  return devices.others().some(devices.isPlaying) ? ['Rien en lecture ici', 'Choisis un titre, les autres continuent.'] : ['Rien en lecture', 'Choisis un titre.'];
}

/** Met à jour le bouton : bleu quand on contrôle un autre appareil. */
export function markDevices() {
  const d = devices.shown();
  document.body.classList.toggle('away', !!d);
  document.querySelectorAll('[data-p="devices"]').forEach((b) => {
    b.classList.toggle('on', !!d);
    b.setAttribute('aria-label', d ? `Appareils : tu contrôles ${d.name}` : 'Appareils');
  });
}
devices.onFail(toast);
