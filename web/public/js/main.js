import * as auth from './auth.js';
import * as devices from './devices.js';
import * as log from './log.js';
import * as party from './party.js';
import * as quotaUi from './quota-ui.js';
import * as player from './player.js';
import * as shared from './shared.js';
import * as onair from './onair.js';
import { init as initPlaylists } from './playlists.js';
import { mount } from './shell.js';
import { settings } from './store.js';
import { $, html, wide } from './ui.js';

const root = $('#app');

// Logos officiels, avec les couleurs des boutons de la page de connexion de SB'Music.
const PROVIDERS = {
  google: ['Google', html`<svg viewBox="0 0 48 48" aria-hidden="true"><path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"/><path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"/><path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"/><path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"/></svg>`],
  discord: ['Discord', html`<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M20.32 4.37a19.8 19.8 0 0 0-4.89-1.52.07.07 0 0 0-.08.04c-.21.38-.45.87-.61 1.25a18.27 18.27 0 0 0-5.49 0 12.64 12.64 0 0 0-.62-1.25.08.08 0 0 0-.08-.04 19.74 19.74 0 0 0-4.88 1.52.07.07 0 0 0-.03.03C.53 9.05-.32 13.58.1 18.06a.08.08 0 0 0 .03.06 19.9 19.9 0 0 0 5.99 3.03.08.08 0 0 0 .08-.03c.46-.63.87-1.3 1.23-1.99a.08.08 0 0 0-.04-.11 13.1 13.1 0 0 1-1.87-.89.08.08 0 0 1-.01-.13l.37-.29a.07.07 0 0 1 .08-.01c3.93 1.79 8.18 1.79 12.06 0a.07.07 0 0 1 .08.01l.37.29a.08.08 0 0 1-.01.13c-.6.35-1.22.65-1.87.89a.08.08 0 0 0-.04.11c.36.7.77 1.36 1.22 1.99a.08.08 0 0 0 .08.03 19.84 19.84 0 0 0 6-3.03.08.08 0 0 0 .03-.05c.5-5.18-.84-9.67-3.55-13.66a.06.06 0 0 0-.03-.03zM8.02 15.33c-1.18 0-2.16-1.09-2.16-2.42 0-1.33.96-2.42 2.16-2.42 1.21 0 2.18 1.1 2.16 2.42 0 1.33-.96 2.42-2.16 2.42zm7.97 0c-1.18 0-2.16-1.09-2.16-2.42 0-1.33.96-2.42 2.16-2.42 1.21 0 2.18 1.1 2.16 2.42 0 1.33-.95 2.42-2.16 2.42z"/></svg>`],
};

function login(error = '', change = false) {
  const ask = !auth.hasBuiltClientId() && (change || !auth.clientId());
  root.innerHTML = html`<main class="login"><img src="/icons/logo.svg" alt=""><h1>MaMusique</h1><p>${wide() ? "Connecte ton compte SB'Music pour retrouver ta musique sur ton PC." : "Connecte ton compte SB'Music pour commencer."}</p>
    <form>${ask && html`<label>Client ID SB'Music<input name="client" value="${auth.clientId()}" required autocomplete="off" autocapitalize="off" spellcheck="false"></label>
      <small>Il est sur dev.sb-music.com, dans ton application. Ajoutes-y aussi cette adresse de retour : <code>${auth.REDIRECT_URI}</code></small>`}
    ${Object.entries(PROVIDERS).map(([id, [name, logo]]) => html`<button class="${id}" value="${id}">${logo}Continuer avec ${name}</button>`)}
    <button class="other" value="sb">E-mail ou clé d'accès</button>
    ${!ask && !auth.hasBuiltClientId() && html`<button type="button" class="link">Changer le Client ID</button>`}</form><p class="err" role="alert">${error}</p></main>`;
  $('.link')?.addEventListener('click', () => login('', true));
  $('form').addEventListener('submit', (e) => {
    e.preventDefault();
    if (ask) settings.set('client_id', e.target.client.value.trim());
    const id = e.submitter?.value;
    if (auth.sessionLikely()) return authorize();
    const win = auth.openProvider(PROVIDERS[id] && id);
    if (win) return waitFor(PROVIDERS[id]?.[0] || "SB'Music", win);
    authorize();
  });
}

function authorize() {
  for (const b of root.querySelectorAll('button')) b.disabled = true;
  auth.login().catch((x) => login(x.message));
}

/** Le fournisseur ramène sur le site de SB'Music, pas ici : on reprend la main dès le retour sur cette page. */
function waitFor(name, win) {
  root.innerHTML = html`<main class="login"><img src="/icons/logo.svg" alt=""><h1>Connexion avec ${name}</h1>
    <p>Connecte-toi dans la page qui vient de s'ouvrir. Quand le site de SB'Music s'affiche, reviens ici : la suite est automatique.</p>
    <form><button class="main">Continuer</button><button type="button" class="link">Choisir une autre méthode</button></form></main>`;
  // L'autre page doit d'abord avoir pris la place de celle-ci, sinon on repartirait aussitôt.
  let left = false;
  const timer = setInterval(() => {
    if (document.hidden || !document.hasFocus()) left = true;
    else if (left) next();
  }, 300);
  const next = () => { clearInterval(timer); win.close(); authorize(); };
  $('form').addEventListener('submit', (e) => { e.preventDefault(); next(); });
  $('.link').addEventListener('click', () => { clearInterval(timer); login(); });
}

async function start() {
  await auth.init();
  let error = '';
  if (location.pathname === '/callback') {
    const query = location.search;
    history.replaceState(null, '', '/#/');
    root.innerHTML = html`<main class="login"><img src="/icons/logo.svg" alt=""><p>Connexion…</p></main>`;
    try { await auth.finish(query); } catch (e) { error = e.message; }
  }
  if (!auth.loggedIn()) return login(error);
  await Promise.all([log.init(), onair.loadLogos()]);
  await shared.init();
  onair.init();
  await initPlaylists();
  player.restore();
  mount(root);
  quotaUi.start();
  party.resume().catch((e) => console.warn('soirée', e));
  devices.start();
  auth.onExpired(() => { devices.stop(); player.state.playing && player.toggle(); login('Ta session a expiré, reconnecte-toi.'); });
  log.sync();
  log.askStyles();
  setInterval(log.sync, 5 * 60_000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) log.sync(); });
  navigator.storage?.persist?.();
}

// Une connexion lente ne doit pas empêcher de recevoir une nouvelle version.
const started = start().catch((e) => { console.error(e); login(e.message); });
await Promise.race([started, new Promise((r) => setTimeout(r, 8000))]);
if ('serviceWorker' in navigator) update().catch((e) => console.warn(e));

/** Nouvelle version prête : on recharge si personne n'a encore touché à l'app, sinon elle sert au prochain chargement. */
async function update() {
  const sw = navigator.serviceWorker;
  if (sw.controller) {
    sw.addEventListener('controllerchange', () => {
      if (!navigator.userActivation?.hasBeenActive && !player.state.playing && !player.state.loading) location.reload();
    }, { once: true });
  }
  const reg = await sw.register('/sw.js');
  // Une app laissée ouverte plusieurs jours ne redemande jamais la page : on vérifie à son retour.
  let checked = Date.now();
  document.addEventListener('visibilitychange', () => {
    if (document.hidden || Date.now() - checked < 3_600_000) return;
    checked = Date.now();
    reg.update().catch(() => {});
  });
}
