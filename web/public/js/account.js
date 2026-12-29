// Menu de la pastille et réglages. Mêmes rubriques et mêmes textes que pc/src/ui/account.rs et AccountMenu.kt.
import * as claude from './claude.js';
import * as cuts from './cuts.js';
import * as player from './deck.js';
import { PODCASTS } from './homerows.js';
import { discoveryPercent } from './mix.js';
import * as log from './log.js';
import { loadNotes } from './notes.js';
import * as pause from './pause.js';
import { COLORS, changed, squareJpeg } from './playlists.js';
import { NAME_MAX, PHOTO, color, face, faceStyle, nameOf, photo } from './profile.js';
import * as quotaUi from './quota-ui.js';
import * as shared from './shared.js';
import { settings } from './store.js';
import { $, fail, html, icon, menu, sheet, wide } from './ui.js';

let install = null;
addEventListener('beforeinstallprompt', (e) => { e.preventDefault(); install = e; });

const FADES = {
  dj: ['DJ', 'Scratch, montée, écho… calés sur la musique.'],
  fade: ['Fondu', 'Le titre baisse pendant que le suivant monte.'],
  off: ['Aucune', 'Un titre finit, le suivant commence.'],
};
const CHANNELS = { prod: ['Prod', 'Stable, déjà testée'], dev: ['Bêta', 'Nouveautés en avance'] };
const SECTIONS = [['me', 'person', 'Profil'], ['view', 'eye', 'Affichage'], ['play', 'note', 'Lecture'], ['claude', 'star', 'Claude'], ['update', 'sync', 'Mises à jour']];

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
/** À portée de main dans le menu et dans les réglages. */
const pausing = () => html`<label class="switch"><span>Pause des recommandations<small>Rien n’est noté jusqu’à 5 h</small></span><input class="sw" type="checkbox" role="switch" data-pause ${pause.on() ? html`checked` : ''}></label>`;
/** Tous les styles, ou seulement les plus écoutés. */
let every = false;
/** Couper des styles : l'interrupteur, puis le choix des styles quand il est mis. */
function cutting() {
  const on = cuts.on(), picked = cuts.chosen(), all = log.allStyles(), list = cuts.offer(all, every, picked);
  const note = picked.length ? `${picked.join(', ')} · jusqu’à 5 h` : 'Leurs titres sont sautés jusqu’à 5 h';
  return html`<label class="switch"><span>Couper des styles<small>${note}</small></span><input class="sw" type="checkbox" role="switch" data-cuts ${on ? html`checked` : ''}></label>
    ${on && html`<div class="cuts" role="group" aria-label="Styles à couper">${list.map((s) => html`<button data-do="cut" data-id="${s}" ${pressed(picked.includes(s))}>${s}</button>`)}
      ${list.length < all.length && html`<button class="more" data-do="allcuts">Tous les styles</button>`}${!list.length && html`<p class="hint">La liste des styles arrive dès que tu es en ligne.</p>`}</div>`}`;
}
const recos = () => html`${discovery()}${pausing()}<p class="hint">Rien n’entre dans « Récemment écoutés » ni dans ton bilan. Tout reprend seul à 5 h du matin.</p>`;
const CUT_HINT = html`<p class="hint">Un titre que tu lances toi-même passe quand même. Tout revient seul à 5 h du matin.</p>`;
const toggle = (key, name, note, on = true) => html`<label class="switch"><span>${name}<small>${note}</small></span><input class="sw" type="checkbox" role="switch" data-set="${key}" ${settings.get(key, on) ? html`checked` : ''}></label>`;
const display = () => html`${toggle('show_audio_quality', 'Qualité audio', 'Opus · 48 kHz · 140 kb/s')}
  ${toggle(cuts.SHOW, 'Style des titres', 'Sur les pochettes et dans les listes')}
  ${toggle(PODCASTS, 'Podcasts sur l’accueil', 'Les tiens, puis les plus écoutés en France', false)}
  ${quotaUi.available() && toggle('show_quota', 'Compteur de requêtes', wide() ? 'En Bêta, à côté de l’avatar' : html`<span data-quota>${quotaUi.summary()}</span> en 30 s`)}`;
const disc = (me) => html`<span class="face" style="${faceStyle()}" aria-hidden="true">${face(me)}</span>`;
/** La pastille du téléphone, en haut de l'accueil et de la page de panne. */
export const meButton = (me) => html`<span class="who-me"><button class="me" data-act="account" style="${faceStyle()}" aria-label="Ton compte et réglages">${face(me)}</button>${quotaUi.badge('on-me')}</span>`;
const who = (me) => html`<button class="who2" data-do="profile" title="Modifier mon profil">${disc(me)}<span><b>${nameOf(me) || 'Ton compte'}</b><small>Modifier mon profil</small></span></button>`;

/** Pseudo, photo et couleur propres à MaMusique ; enregistrés dès qu'on les change. */
const profile = (me) => html`<div class="mine">${disc(me)}<label>Pseudo<input data-name value="${settings.get('profile_name') || ''}" placeholder="${me?.name || 'Ton pseudo'}" maxlength="${NAME_MAX}" autocomplete="off" spellcheck="false"></label></div>
  <div class="photo2"><button class="soft" data-do="photo">${icon('edit')}${photo() ? 'Changer la photo' : 'Choisir une photo'}</button>${photo() && html`<button class="soft" data-do="nophoto">${icon('trash')}Retirer</button>`}</div>
  ${!photo() && html`<div class="tints" role="group" aria-label="Couleur de la pastille">${[['Bleu clair', ''], ...Object.entries(COLORS)].map(([name, c]) => html`<button data-do="tint" data-id="${c || 'none'}" style="${c && `background:${c}`}" ${pressed(color() === c)} aria-label="${name}" title="${name}">${icon('check')}</button>`)}</div>`}
  <p class="hint">Visible dans MaMusique, sur tous tes appareils. Ton compte SB’Music ne change pas.</p><input type="file" accept="image/*" hidden>`;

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
  const old = document.activeElement, { do: act, id } = old?.dataset || {};
  const typing = box.contains(old) && old.matches('[data-name]') && [old.value, old.selectionStart, old.selectionEnd];
  box.innerHTML = html`${content}`;
  const field = typing && $('[data-name]', box);
  // Un réglage arrivé d'un autre appareil n'efface pas ce qu'on est en train d'écrire.
  if (field) { field.value = typing[0]; field.focus(); field.setSelectionRange(typing[1], typing[2]); }
  if (act) box.querySelector(`[data-do="${act}"]${id ? `[data-id="${id}"]` : ''}`)?.focus();
}

/** Les gestes communs au menu et aux réglages. */
function follow(d, draw, ctx) {
  let typed = null;
  const saveName = () => {
    if (typed === null) return;
    const name = shared.valid('profile_name', typed);
    typed = null;
    if (name === (settings.get('profile_name') || '')) return;
    shared.set('profile_name', name);
    ctx.onProfile();
    // Sans redessiner : le clic qui a quitté le champ doit encore trouver son bouton.
    d.querySelectorAll('.face').forEach((el) => { el.innerHTML = face(ctx.me); });
  };
  d.addEventListener('input', ({ target: t }) => {
    if ('name' in t.dataset) typed = t.value;
    if (t.type !== 'range') return;
    settings.set(t.dataset.set, Number(t.value));
    t.setAttribute('style', filled(t.value, t.min, t.max));
    $('output', t.parentNode).textContent = `${t.value} ${t.dataset.unit}`;
  });
  d.addEventListener('change', async ({ target: t }) => {
    if ('name' in t.dataset) return saveName();
    if (t.type === 'file') {
      const file = t.files[0];
      t.value = '';
      if (!file) return;
      try {
        const bytes = new Uint8Array(await (await squareJpeg(file, ...PHOTO)).arrayBuffer());
        shared.set('profile_photo', btoa(String.fromCharCode(...bytes)));
        ctx.onProfile();
        if (d.isConnected) draw();
      } catch (e) { fail(e, 'Cette image ne peut pas être lue.'); }
      return;
    }
    if ('pause' in t.dataset) return pause.set(t.checked);
    if ('cuts' in t.dataset) { cuts.set(t.checked); return draw(); }
    // Curseur lâché : la valeur part vers les autres appareils.
    if (t.type === 'range') return shared.set(t.dataset.set, Number(t.value));
    if (!t.dataset.set) return;
    if (t.dataset.set === cuts.SHOW) return cuts.show(t.checked);
    shared.set(t.dataset.set, t.checked);
    if (t.dataset.set === PODCASTS) changed();
    else if (t.dataset.set === 'show_quota') quotaUi.refresh(); else ctx.onQuality();
  });
  const off = shared.onReceive(draw);
  every = false;
  const before = log.allStyles().length;
  log.askStyles().then(() => { if (d.isConnected && log.allStyles().length !== before) draw(); });
  d.addEventListener('close', () => { off(); saveName(); });
}

async function act(what, b, d, draw, ctx) {
  if (what === 'fade') { shared.set('transition', b.dataset.id); draw(); }
  if (what === 'cut') { cuts.toggle(b.dataset.id); draw(); }
  if (what === 'allcuts') { every = true; draw(); }
  if (what === 'install') { d.close(); install.prompt(); install = null; }
  if (what === 'settings') { d.close(); openSettings(ctx); }
  if (what === 'profile') { d.close(); openSettings(ctx, 'me'); }
  if (what === 'photo') $('[type="file"]', d).click();
  if (what === 'nophoto') { shared.set('profile_photo', ''); ctx.onProfile(); draw(); }
  if (what === 'tint') { shared.set('profile_color', b.dataset.id === 'none' ? '' : b.dataset.id); ctx.onProfile(); draw(); }
  if (what === 'close') d.close();
  if (what === 'logout') { d.close(); await ctx.leave(); }
}

/** Menu de la pastille : sous elle sur ordinateur, en bas de l'écran sur téléphone. */
export function accountMenu(button, ctx) {
  const big = wide();
  const row = (id, glyph, label) => html`<button class="line2" data-do="${id}">${icon(glyph)}<span>${label}</span>${id === 'settings' && icon('chevron')}</button>`;
  const content = () => html`${big ? who(ctx.me) : html`<header>${who(ctx.me)}<button class="ib" data-do="close" aria-label="Fermer">${icon('close')}</button></header>`}
    <section class="fades"><h3>Transitions</h3>${transitions()}</section>
    ${pausing()}${cutting()}
    ${!big && html`<a class="line2" href="#/party">${icon('party')}<span>Soirée</span>${icon('chevron')}</a>`}
    ${!big && install && row('install', 'download', 'Installer l’app')}
    ${row('settings', 'tune', 'Réglages')}${row('logout', 'logout', 'Se déconnecter')}`;
  const onClick = (what, b) => act(what, b, d, draw, ctx);
  const d = big ? menu(button, content(), { cls: 'account', onClick }) : sheet(content(), { cls: 'account', onClick });
  const draw = () => redraw(d.firstElementChild, content());
  follow(d, draw, ctx);
}

/** Réglages : une fenêtre à rubriques sur ordinateur, une page entière sur téléphone. */
function openSettings(ctx, tab = SECTIONS[0][0]) {
  const big = wide(), data = { version: null, notes: [], failed: false, claude: null };
  const parts = {
    play: () => html`<h3>Transitions entre les titres</h3>${transitions(true)}<h3>Styles</h3>${cutting()}${CUT_HINT}<h3>Recommandations</h3>${recos()}`,
    view: display,
    claude: () => claude.view(data.claude),
    update: () => html`${updates(data)}${big && install && html`<button class="soft" data-do="install">${icon('download')}Installer l’app sur cet ordinateur</button>`}`,
    me: () => html`${profile(ctx.me)}<button class="soft" data-do="logout">${icon('logout')}Se déconnecter</button>`,
  };
  const content = () => (big
    ? html`<nav aria-label="Réglages"><h2>Réglages</h2>${SECTIONS.map(([id, glyph, name]) => html`<button data-do="tab" data-id="${id}" ${pressed(tab === id)}>${icon(glyph)}${name}</button>`)}</nav>
      <section><header><h2>${SECTIONS.find(([id]) => id === tab)[2]}</h2><button class="ib" data-do="close" aria-label="Fermer">${icon('close')}</button></header>${parts[tab]()}</section>`
    : html`<header><button class="ib" data-do="close" aria-label="Retour">${icon('back')}</button><h2>Réglages</h2></header>
      <h3>Profil</h3><section>${profile(ctx.me)}</section><h3>Affichage</h3><section>${display()}</section><h3>Transitions</h3><section>${transitions(true)}</section><h3>Styles</h3><section>${cutting()}${CUT_HINT}</section><h3>Recommandations</h3><section>${recos()}</section><h3>Claude</h3><section>${claude.view(data.claude)}</section><h3>Mises à jour</h3><section>${updates(data)}</section>`);
  const d = sheet(content(), {
    cls: `prefs ${big ? 'tabbed' : 'whole'}`,
    async onClick(what, b) {
      if (what === 'tab') { tab = b.dataset.id; draw(); } else if (what?.startsWith('claude-')) {
        const now = await claude.act(what, b);
        if (now) { data.claude = now; if (d.isConnected) draw(); }
      } else if (what === 'channel') {
        if (b.dataset.id !== data.version.channel) { b.disabled = true; await switchChannel(b.dataset.id); }
      } else await act(what, b, d, draw, ctx);
    },
  });
  const draw = () => redraw(d.firstElementChild, content());
  follow(d, draw, ctx);
  const askClaude = () => claude.load().then((s) => { data.claude = s; if (d.isConnected) draw(); });
  askClaude();
  // De retour de Claude, la connexion vient peut-être d'être faite.
  const back = () => { if (!document.hidden) askClaude(); };
  document.addEventListener('visibilitychange', back);
  d.addEventListener('close', () => document.removeEventListener('visibilitychange', back));
  // Hors ligne, le choix de version n'est pas proposé : l'autre ne pourrait pas se charger.
  Promise.all([fetch('/config.json').then((r) => r.json()), loadNotes()])
    .then(([version, notes]) => Object.assign(data, version.channels ? { version: { ...version, version: version.version.trim() }, notes } : { failed: true }), () => { data.failed = true; })
    .then(() => { if (d.isConnected) draw(); });
}
