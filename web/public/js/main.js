import * as auth from './auth.js';
import * as log from './log.js';
import * as player from './player.js';
import { mount } from './shell.js';
import { settings } from './store.js';
import { $, html } from './ui.js';

const root = $('#app');

function login(error = '') {
  const ask = !auth.hasBuiltClientId();
  root.innerHTML = html`<main class="login"><img src="/icons/512.png" alt=""><h1>MaMusique</h1><p>Connecte ton compte SB'Music pour commencer.</p>
    <form>${ask && html`<label>Client ID SB'Music<input name="client" value="${auth.clientId()}" required autocomplete="off" autocapitalize="off" spellcheck="false"></label>
      <small>Il est sur dev.sb-music.com, dans ton application. Ajoutes-y aussi cette adresse de retour : <code>${auth.REDIRECT_URI}</code></small>`}
    <button class="main">Se connecter avec SB'Music</button></form><p class="err" role="alert">${error}</p></main>`;
  $('form').addEventListener('submit', (e) => {
    e.preventDefault();
    if (ask) settings.set('client_id', e.target.client.value.trim());
    $('button', e.target).disabled = true;
    auth.login().catch((x) => login(x.message));
  });
}

async function start() {
  await auth.init();
  let error = '';
  if (location.pathname === '/callback') {
    const query = location.search;
    history.replaceState(null, '', '/#/');
    root.innerHTML = html`<main class="login"><img src="/icons/512.png" alt=""><p>Connexion…</p></main>`;
    try { await auth.finish(query); } catch (e) { error = e.message; }
  }
  if (!auth.loggedIn()) return login(error);
  await log.init();
  player.restore();
  mount(root);
  auth.onExpired(() => { player.state.playing && player.toggle(); login('Ta session a expiré, reconnecte-toi.'); });
  log.sync();
  setInterval(log.sync, 5 * 60_000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) log.sync(); });
  navigator.storage?.persist?.();
}

start().catch((e) => { console.error(e); login(e.message); });
if ('serviceWorker' in navigator) navigator.serviceWorker.register('/sw.js').catch((e) => console.warn(e));
