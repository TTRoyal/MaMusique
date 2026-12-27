// Connexion SB'Music : OAuth 2.0 avec PKCE, comme les apps PC et Android.
import { account, isOutage, outage } from './outage.js';
import { kv, settings } from './store.js';

const AUTHORIZE = 'https://sb-music.com/oauth/authorize';
const PROVIDER = 'https://sb-music.com/auth/oidc/login';
/** Ferme la session du compte SB dans ce navigateur (adresse publiée par id.sblow.fr). */
const SIGN_OUT = 'https://id.sblow.fr/logout';
const SCOPES = [
  'user-read-profile', 'user-library-read', 'user-library-modify', 'playlist-read-private', 'playlist-read-collaborative',
  'playlist-modify', 'playlist-modify-public', 'user-read-recently-played', 'user-top-read', 'user-follow-read',
  'user-follow-modify', 'streaming',
].join(' ');

export const REDIRECT_URI = location.origin + '/callback';

let tokens = null;
let builtId = '';
const now = () => Date.now();

export const loggedIn = () => !!tokens;
export const clientId = () => builtId || settings.get('client_id', '');
export const hasBuiltClientId = () => !!builtId;

async function save(t) {
  tokens = t;
  await kv.set('tokens', t);
  streamCookie();
}

/** Le lecteur lit /stream/… avec une balise audio, qui ne peut envoyer le jeton que par cookie. */
function streamCookie() {
  const secure = location.protocol === 'https:' ? '; Secure' : '';
  const value = tokens ? encodeURIComponent(tokens.access) : '';
  document.cookie = `sb_stream=${value}; Path=/stream; SameSite=Strict${secure}; Max-Age=${tokens ? 86400 : 0}`;
}

export async function init() {
  // Le client_id sert aussi à rafraîchir le jeton : on garde le dernier connu.
  builtId = settings.get('built_client_id', '');
  const config = fetch('/config.json').then((r) => (r.ok ? r.json() : {})).catch(() => ({}));
  tokens = (await kv.get('tokens')) || null;
  // Hors ligne, on n'attend pas la configuration : elle ne sert qu'à se connecter.
  const known = config.then((c) => {
    if (c.clientId === undefined) return;
    builtId = c.clientId;
    settings.set('built_client_id', builtId || null);
  });
  if (!tokens) await known;
  if (tokens && tokens.scopes !== SCOPES) await save(null);
  streamCookie();
}

const b64 = (bytes) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const random = () => b64(crypto.getRandomValues(new Uint8Array(32)));

/** Une connexion a déjà abouti dans ce navigateur : SB'Music va droit à l'autorisation. */
export const sessionLikely = () => !!settings.get('sb_session');

export async function login() {
  // Remis si la connexion aboutit. Sinon la session est finie, et l'essai suivant repasse par le fournisseur.
  settings.set('sb_session', null);
  const verifier = random();
  const state = random();
  // localStorage : selon le téléphone, le retour peut arriver dans un autre onglet.
  settings.set('login', { verifier, state, clientId: clientId(), at: now() });
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier));
  location.href = AUTHORIZE + '?' + new URLSearchParams({
    response_type: 'code', client_id: clientId(), redirect_uri: REDIRECT_URI, scope: SCOPES, state,
    code_challenge: b64(new Uint8Array(digest)), code_challenge_method: 'S256',
  });
}

/**
 * Ouvre la session SB'Music dans une autre fenêtre, avec Google, Discord ou sans choix fait d'avance. SB'Music ne sait pas revenir
 * ensuite vers une app : l'autorisation (`login`) se demande après, la session étant ouverte.
 */
export function openProvider(id) {
  return popup(PROVIDER + (id ? `?idp=${id}` : ''));
}

function popup(url) {
  const width = 520;
  const height = 720;
  const place = matchMedia('(pointer: fine)').matches
    ? `popup,width=${width},height=${height},left=${screenX + (outerWidth - width) / 2},top=${screenY + (outerHeight - height) / 2}` : '';
  return window.open(url, 'sb-login', place);
}

class Rejected extends Error {}

async function request(form, previousRefresh) {
  let res;
  try { res = await fetch('/sb/token', { method: 'POST', body: new URLSearchParams(form), headers: { Accept: 'application/json' }, signal: AbortSignal.timeout(30_000) }); } catch { outage.report(); throw new Error('Connexion impossible, réessaie.'); }
  if (isOutage(res.status)) outage.report();
  if (res.status >= 400 && res.status < 500 && res.status !== 429) throw new Rejected("SB'Music a refusé la connexion.");
  if (!res.ok) throw new Error(`SB'Music ne répond pas (erreur ${res.status}), réessaie.`);
  const v = await res.json();
  if (!v.access_token) throw new Error("SB'Music n'a pas renvoyé de jeton.");
  await save({
    access: v.access_token, refresh: v.refresh_token || previousRefresh || null,
    expires: now() + (Number(v.expires_in) || 3600) * 1000, scopes: SCOPES,
  });
}

/** Retour de la page SB'Music (/callback?code=…). */
export async function finish(query) {
  const p = new URLSearchParams(query);
  const saved = settings.get('login');
  settings.set('login', null);
  if (p.get('error')) throw new Error(p.get('error_description') || `Connexion refusée (${p.get('error')})`);
  if (!p.get('code') || !saved || p.get('state') !== saved.state) throw new Error('Réponse de connexion invalide, réessaie.');
  await request({
    grant_type: 'authorization_code', code: p.get('code'), redirect_uri: REDIRECT_URI,
    client_id: saved.clientId, code_verifier: saved.verifier,
  });
  settings.set('sb_session', true);
}

const listeners = new Set();
/** Appelé quand SB'Music met fin à la session. */
export const onExpired = (fn) => listeners.add(fn);

let refreshing = null;
async function doRefresh(stale) {
  const run = async () => {
    // Un autre onglet a pu le faire entre-temps, et un jeton de rafraîchissement ne sert qu'une fois.
    tokens = (await kv.get('tokens')) || null;
    if (!tokens) return null;
    if (tokens.access !== stale && tokens.expires > now() + 60_000) { streamCookie(); return tokens.access; }
    if (!tokens.refresh) return null;
    try {
      await request({ grant_type: 'refresh_token', refresh_token: tokens.refresh, client_id: clientId() }, tokens.refresh);
      return tokens.access;
    } catch (e) {
      if (e instanceof Rejected) { await save(null); listeners.forEach((fn) => fn()); }
      return null;
    }
  };
  return navigator.locks ? navigator.locks.request('sb-refresh', run) : run();
}

export function refresh(stale) {
  return refreshing ??= doRefresh(stale).finally(() => { refreshing = null; });
}

/** Jeton valide, rafraîchi s'il expire dans moins d'une minute. */
export async function token() {
  if (!tokens) return null;
  if (tokens.expires > now() + 60_000) return tokens.access;
  return (await refresh(tokens.access)) || tokens?.access || null;
}
account.token = token;

/**
 * Déconnexion demandée. À appeler dans le clic, sinon le navigateur bloque la fenêtre : seule une page
 * ouverte chez SB peut fermer la session du compte SB, notre site n'a pas accès à ses cookies.
 * Rend une fonction à appeler une fois le reste rangé : elle attend la fin et referme la fenêtre.
 */
export function signOut() {
  const win = popup(SIGN_OUT);
  const old = tokens;
  return async () => {
    // Sinon le prochain essai irait droit à l'autorisation, avec le même compte.
    settings.set('sb_session', null);
    await save(null);
    await Promise.all([revoke(old), closed(win)]);
  };
}

/** Annule l'accès de MaMusique au compte. Sans réseau, tant pis : les jetons sont déjà effacés d'ici. */
async function revoke(old) {
  await Promise.all([old?.refresh, old?.access].filter(Boolean).map((token) => fetch('/sb/revoke', {
    method: 'POST', body: new URLSearchParams({ token, client_id: clientId() }), signal: AbortSignal.timeout(5000),
  }).catch(() => {})));
}

/** Referme la fenêtre dès que la page de SB est arrivée (elle devient alors illisible pour nous). */
async function closed(win) {
  const pause = (ms) => new Promise((r) => setTimeout(r, ms));
  for (const end = now() + 8000; win && !win.closed && now() < end; await pause(100)) {
    try { void win.location.href; } catch {
      await pause(600);
      win.close();
      return;
    }
  }
  // Pas arrivée à temps : on la laisse ouverte, elle peut encore finir.
}
