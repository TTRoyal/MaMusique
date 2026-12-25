// Menu de la pastille et réglages. Mêmes rubriques et mêmes textes que pc/src/ui/account.rs et AccountMenu.kt.
import * as player from './deck.js';
import { discoveryPercent } from './mix.js';
import { loadNotes } from './notes.js';
import * as quotaUi from './quota-ui.js';
import * as shared from './shared.js';
import { settings } from './store.js';
import { $, html, icon, menu, sheet, wide } from './ui.js';

let install = null;
addEventListener('beforeinstallprompt', (e) => { e.preventDefault(); install = e; });

const FADES = {
  dj: ['DJ', 'Scratch, montée, écho… calés sur la musique.'],
  fade: ['Fondu', 'Le titre baisse pendant que le suivant monte.'],
  off: ['Aucune', 'Un titre finit, le suivant commence.'],
};
const CHANNELS = { prod: ['Prod', 'Stable, déjà testée'], dev: ['Bêta', 'Nouveautés en avance'] };
const SECTIONS = [['play', 'note', 'Lecture'], ['view', 'eye', 'Affichage'], ['update', 'sync', 'Mises à jour'], ['me', 'person', 'Compte']];

const filled = (v, min, max) => `--v:${((v - min) / (max - min)) * 100}%`;
/** Curseur d'un réglage partagé, avec sa valeur en face du nom. */
const slider = (key, name, about, v, [min, max, step], unit) => html`<label class="dur"><span>${name}<output>${v} ${unit}</output></span><input type="range" data-set="${key}" data-unit="${unit}" min="${min}" max="${max}" step="${step}" value="${v}" style="${filled(v, min, max)}" aria-label="${about}"></label>`;
const pressed = (on) => html`aria-pressed="${String(on)}"`;

/** Le choix DJ, Fondu ou Aucune, puis la durée quand il y en a une. */
function transitions(explain) {
  const { mode, secs } = player.transition();
  return html`<div class="seg" role="group" aria-label="Transitions">${Object.entries(FADES).map(([id, [name]]) => html`<button data-do="fade" data-id="${id}" ${pressed(mode === id)}>${name}</button>`)}</div>
    ${explain && html`<p class="hint">${FADES[mode][1]}</p>`}
    ${mode !== 'off' && slider('transition_secs', 'Durée', 'Durée des transitions en secondes', secs, [2, 20, 1], 's')}`;
}
const discovery = () => html`${slider('discovery_share', 'Découvertes', 'Part de découvertes en pour cent', discoveryPercent(), [0, 100, 5], '%')}
  <p class="hint">Part de titres jamais écoutés. Les mix déjà prêts ne changent pas.</p>`;
const toggle = (key, name, note) => html`<label class="switch"><span>${name}<small>${note}</small></span><input class="sw" type="checkbox" role="switch" data-set="${key}" ${settings.get(key, true) ? html`checked` : ''}></label>`;
const display = () => html`${toggle('show_audio_quality', 'Qualité audio', 'Opus · 48 kHz · 140 kb/s')}
  ${quotaUi.available() && toggle('show_quota', 'Compteur de requêtes', wide() ? 'En Bêta, à côté de l’avatar' : html`<span data-quota>${quotaUi.summary()}</span> en 30 s`)}`;
const who = (name) => html`<div class="who2"><span class="face" aria-hidden="true">${(name || 'M')[0].toUpperCase()}</span><span><b>${name || 'Ton compte'}</b><small>Compte SB’Music</small></span></div>`;

function updates({ version, notes, failed }) {
  if (!version) return html`<p class="hint">${failed ? 'Indisponible hors ligne.' : 'Recherche de la version…'}</p>`;
  const prod = version.channels.includes('prod');
  return html`<div class="uptodate"><i>${icon('check')}</i><span>À jour<small>Version ${version.version}, vérifiée à chaque ouverture</small></span></div>
    <div class="canals" role="group" aria-label="Version">${Object.entries(CHANNELS).map(([id, [name, note]]) => html`<button data-do="channel" data-id="${id}" ${pressed(version.channel === id)} ${version.channels.includes(id) ? '' : html`disabled`}><b>${name}${version.channel === id && icon('check')}</b><small>${id === 'prod' && !prod ? 'Pas encore de version' : note}</small></button>`)}</div>
    ${notes.length > 0 && html`<details class="news" ${wide() ? html`open` : ''}><summary>Nouveautés de la version ${version.version}</summary><div>${notes.map((v) => html`${v.title && v.title !== `Version ${version.version}` && html`<h4>${v.title}</h4>`}<ul>${v.lines.map((l) => html`<li>${l}</li>`)}</ul>`)}</div></details>`}`;
}

/** Passe à l'autre version de l'app, servie à la même adresse : ni reconnexion, ni réglage perdu. */
async function switchChannel(to) {
  document.cookie = `mm_channel=${to}; Path=/; SameSite=Strict; Max-Age=34560000${location.protocol === 'https:' ? '; Secure' : ''}`;
  // Les fichiers gardés pour le hors ligne sont ceux de l'autre version.
  for (const k of await caches.keys()) if (k.startsWith('app-')) await caches.delete(k);
  await (await navigator.serviceWorker?.getRegistration())?.unregister();
  location.reload();
}

/** Redessine `box` sans perdre l'élément choisi au clavier. */
function redraw(box, content) {
  const { do: act, id } = document.activeElement?.dataset || {};
  box.innerHTML = html`${content}`;
  if (act) box.querySelector(`[data-do="${act}"]${id ? `[data-id="${id}"]` : ''}`)?.focus();
}

/** Les gestes communs au menu et aux réglages. */
function follow(d, draw, onQuality) {
  d.addEventListener('input', ({ target: t }) => {
    if (t.type !== 'range') return;
    settings.set(t.dataset.set, Number(t.value));
    t.setAttribute('style', filled(t.value, t.min, t.max));
    $('output', t.parentNode).textContent = `${t.value} ${t.dataset.unit}`;
  });
  d.addEventListener('change', ({ target: t }) => {
    // Curseur lâché : la valeur part vers les autres appareils.
    if (t.type === 'range') return shared.set(t.dataset.set, Number(t.value));
    if (!t.dataset.set) return;
    shared.set(t.dataset.set, t.checked);
    if (t.dataset.set === 'show_quota') quotaUi.refresh(); else onQuality();
  });
  const off = shared.onReceive(draw);
  d.addEventListener('close', off);
}

async function act(what, b, d, draw, ctx) {
  if (what === 'fade') { shared.set('transition', b.dataset.id); draw(); }
  if (what === 'install') { d.close(); install.prompt(); install = null; }
  if (what === 'settings') { d.close(); openSettings(ctx); }
  if (what === 'close') d.close();
  if (what === 'logout') { d.close(); await ctx.leave(); }
}

/** Menu de la pastille : sous elle sur ordinateur, en bas de l'écran sur téléphone. */
export function accountMenu(button, ctx) {
  const big = wide();
  const row = (id, glyph, label) => html`<button class="line2" data-do="${id}">${icon(glyph)}<span>${label}</span>${id === 'settings' && icon('chevron')}</button>`;
  const content = () => html`${big ? who(ctx.name) : html`<header>${who(ctx.name)}<button class="ib" data-do="close" aria-label="Fermer">${icon('close')}</button></header>`}
    <section class="fades"><h3>Transitions</h3>${transitions()}</section>
    ${!big && html`<a class="line2" href="#/party">${icon('party')}<span>Soirée</span>${icon('chevron')}</a>`}
    ${!big && install && row('install', 'download', 'Installer l’app')}
    ${row('settings', 'tune', 'Réglages')}${row('logout', 'logout', 'Se déconnecter')}`;
  const onClick = (what, b) => act(what, b, d, draw, ctx);
  const d = big ? menu(button, content(), { cls: 'account', onClick }) : sheet(content(), { cls: 'account', onClick });
  const draw = () => redraw(d.firstElementChild, content());
  follow(d, draw, ctx.onQuality);
}

/** Réglages : une fenêtre à rubriques sur ordinateur, une page entière sur téléphone. */
function openSettings(ctx) {
  const big = wide(), data = { version: null, notes: [], failed: false };
  let tab = 'play';
  const parts = {
    play: () => html`<h3>Transitions entre les titres</h3>${transitions(true)}<h3>Recommandations</h3>${discovery()}`,
    view: display,
    update: () => html`${updates(data)}${big && install && html`<button class="soft" data-do="install">${icon('download')}Installer l’app sur cet ordinateur</button>`}`,
    me: () => html`<div class="leave">${who(ctx.name)}<button class="soft" data-do="logout">${icon('logout')}Se déconnecter</button></div>`,
  };
  const content = () => (big
    ? html`<nav aria-label="Réglages"><h2>Réglages</h2>${SECTIONS.map(([id, glyph, name]) => html`<button data-do="tab" data-id="${id}" ${pressed(tab === id)}>${icon(glyph)}${name}</button>`)}</nav>
      <section><header><h2>${SECTIONS.find(([id]) => id === tab)[2]}</h2><button class="ib" data-do="close" aria-label="Fermer">${icon('close')}</button></header>${parts[tab]()}</section>`
    : html`<header><button class="ib" data-do="close" aria-label="Retour">${icon('back')}</button><h2>Réglages</h2></header>
      <h3>Transitions</h3><section>${transitions(true)}</section><h3>Recommandations</h3><section>${discovery()}</section><h3>Affichage</h3><section>${display()}</section><h3>Mises à jour</h3><section>${updates(data)}</section>`);
  const d = sheet(content(), {
    cls: `prefs ${big ? 'tabbed' : 'whole'}`,
    async onClick(what, b) {
      if (what === 'tab') { tab = b.dataset.id; draw(); } else if (what === 'channel') {
        if (b.dataset.id !== data.version.channel) { b.disabled = true; await switchChannel(b.dataset.id); }
      } else await act(what, b, d, draw, ctx);
    },
  });
  const draw = () => redraw(d.firstElementChild, content());
  follow(d, draw, ctx.onQuality);
  // Hors ligne, le choix de version n'est pas proposé : l'autre ne pourrait pas se charger.
  Promise.all([fetch('/config.json').then((r) => r.json()), loadNotes()])
    .then(([version, notes]) => Object.assign(data, version.channels ? { version: { ...version, version: version.version.trim() }, notes } : { failed: true }), () => { data.failed = true; })
    .then(() => { if (d.isConnected) draw(); });
}
