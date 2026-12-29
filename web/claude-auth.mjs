// Connexion de Claude à un compte SB'Music : OAuth 2.1 (PKCE), comme le demande la norme MCP. La page
// « Autoriser » mène à l'autorisation de SB'Music, donc Claude agit toujours sur le compte de la personne
// qui a accepté, et sur aucun autre.
import crypto from 'node:crypto';
import * as store from './claude-store.mjs';

const SB = process.env.SB_BASE || 'https://sb-music.com';
const MA = process.env.MA_BASE || 'https://mamusique.dev.tweastly.com';
const CLIENT_ID = process.env.SB_CLIENT_ID || '';
export const SITE = process.env.PUBLIC_URL || 'https://mamusique-web.dev.tweastly.com';
export const RESOURCE = `${SITE}/mcp`;
/** Mêmes droits que les apps (public/js/auth.js). */
const SCOPES = 'user-read-profile user-library-read user-library-modify playlist-read-private playlist-read-collaborative playlist-modify playlist-modify-public user-read-recently-played user-top-read user-follow-read user-follow-modify streaming';
const WAIT = 15 * 60_000, CODE = 60_000, MAX = 200;
const COOKIE = 'mm_claude';

/**
 * Seul Claude peut recevoir l'accès : ses apps (adresse fixe) et Claude Code (la machine de la personne).
 * Un autre site ne peut donc pas se faire passer pour lui, quel que soit le nom qu'il annonce.
 */
export function allowed(uri) {
  if (['https://claude.ai/api/mcp/auth_callback', 'https://claude.com/api/mcp/auth_callback'].includes(uri)) return true;
  const u = URL.parse(uri || '');
  return !!u && u.protocol === 'http:' && ['localhost', '127.0.0.1'].includes(u.hostname) && u.pathname === '/callback' && !u.username && !u.password && !u.hash && !u.search;
}

const waiting = new Map(), codes = new Map();
function keep(map, id, value, ms) {
  for (const [k, v] of map) if (v.until < Date.now()) map.delete(k);
  while (map.size >= MAX) map.delete(map.keys().next().value);
  map.set(id, { ...value, until: Date.now() + ms });
}
function takeFrom(map, id) {
  const v = map.get(id);
  map.delete(id);
  return v && v.until > Date.now() ? v : null;
}
const challenge = (v) => crypto.createHash('sha256').update(v).digest('base64url');
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/* ---------- Découverte ---------- */

const RESOURCE_INFO = { resource: RESOURCE, authorization_servers: [SITE], scopes_supported: ['mamusique'], bearer_methods_supported: ['header'], resource_name: 'MaMusique' };
const SERVER_INFO = {
  issuer: SITE, authorization_endpoint: `${SITE}/p/claude`, token_endpoint: `${SITE}/claude/token`, registration_endpoint: `${SITE}/claude/register`,
  response_types_supported: ['code'], grant_types_supported: ['authorization_code', 'refresh_token'], code_challenge_methods_supported: ['S256'],
  token_endpoint_auth_methods_supported: ['none'], scopes_supported: ['mamusique'], authorization_response_iss_parameter_supported: true,
  // Claude s'annonce aussi par une adresse à lui : rien à y lire, seules ses adresses de retour comptent (`allowed`).
  client_id_metadata_document_supported: true,
};
export const DENIED = { 'WWW-Authenticate': `Bearer resource_metadata="${SITE}/.well-known/oauth-protected-resource/mcp"` };

/* ---------- Page « Autoriser » ---------- */

const RIGHTS = [
  ['M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4', 'Chercher', 'Titres, artistes, albums, radios et podcasts'],
  ['M7 4l14 8-14 8z', 'Lancer la musique partout', 'Sur ton téléphone, ton PC et le site'],
  ['M4 6h16M4 12h10M4 18h10M18 12v6l3-2', 'Gérer tes playlists', 'Créer, modifier, renommer, supprimer'],
  ['M12 20s-8-5-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 9c0 6-8 11-8 11z', 'Gérer ta bibliothèque', 'Titres likés, albums, artistes suivis'],
  ['M12 3a9 9 0 1 0 9 9M12 3v9h9M12 3a9 9 0 0 1 9 9', 'Voir tes écoutes', 'Historique, styles et bilan'],
  ['M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM9 14.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z', 'Changer tes réglages', 'Transitions, minuteur, styles coupés'],
];
const svg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
const NOTE = 'M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM21 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z';
const page = (title, body) => `<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${title}</title><link rel="icon" href="/icons/logo.svg"><script src="/p/claude.js" defer></script><style>
@font-face{font-family:Manrope;src:url(/manrope.woff2);font-weight:200 800}
*{box-sizing:border-box}body{margin:0;min-height:100vh;padding:24px;display:flex;align-items:center;justify-content:center;background:#0B1018;color:#F2F6FF;font:15px/1.5 Manrope,sans-serif}
main{width:100%;max-width:460px;padding:32px;border-radius:28px;background:#151C28}h1{margin:20px 0 6px;font-size:24px;line-height:1.3;text-align:center}p{color:#A7B4CC;font-size:14px;margin:0 0 24px}.c{text-align:center}b{color:#F2F6FF}
.two{display:flex;justify-content:center;align-items:center;gap:14px;color:#A7B4CC}.two i{width:56px;height:56px;border-radius:16px;display:grid;place-items:center;background:#5AB8FF;color:#07111D}.two i+svg{width:22px}.two i:last-child{background:#30302E;color:#FAF9F5}
svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}.two i svg{width:32px;height:32px}
ul{list-style:none;margin:0 0 22px;padding:0;display:flex;flex-direction:column;gap:12px}li{display:flex;align-items:center;gap:14px;font-weight:700;line-height:1.35}li i{flex:none;width:40px;height:40px;border-radius:12px;background:#22304A;color:#5AB8FF;display:grid;place-items:center}small{display:block;margin-top:3px;font-size:13px;font-weight:400;color:#A7B4CC}
form{display:flex;gap:10px}button,a.b{flex:1;height:48px;border:0;border-radius:14px;background:#22304A;color:#F2F6FF;font:700 15px Manrope,sans-serif;cursor:pointer;display:grid;place-items:center;text-decoration:none}.go{background:#5AB8FF;color:#07111D;font-weight:800}button:focus-visible{outline:2px solid #F2F6FF;outline-offset:2px}
@media(max-width:500px){main{padding:0;background:none}}</style></head><body><main>${body}</main></body></html>`;
const consent = (id, uri) => page('Connecter Claude à MaMusique', `<div class="two"><i>${svg(NOTE)}</i>${svg('M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1')}<i>${svg('M12 3v18M3 12h18M5.6 5.6l12.8 12.8M18.4 5.6L5.6 18.4')}</i></div>
<h1>Connecter Claude à MaMusique ?</h1><p class="c">SB’Music te demandera ton compte, puis tu reviendras sur <b>${esc(new URL(uri).host)}</b>.</p>
<ul>${RIGHTS.map(([d, a, b]) => `<li><i>${svg(d)}</i><span>${a}<small>${b}</small></span></li>`).join('')}</ul>
${new URL(uri).protocol === 'http:' ? '<p>L’accès sera donné à un programme de cet ordinateur. Continue seulement si tu viens de lancer la connexion depuis Claude Code.</p>' : ''}<p>Tu peux couper l’accès quand tu veux dans Réglages, Claude.</p>
<form method="post" action="/p/claude"><input type="hidden" name="id" value="${esc(id)}"><button name="ok" value="0">Refuser</button><button class="go" name="ok" value="1">Autoriser</button></form>`);
const failure = (text) => page('Connexion impossible', `<h1>Connexion impossible</h1><p class="c">${esc(text)}</p><p class="c">Recommence depuis Claude, dans Connecteurs.</p>`);

/** L'app installée dans ce navigateur (sw.js) garderait pour elle l'adresse de retour : elle se réinstalle seule ensuite. */
const SCRIPT = "navigator.serviceWorker?.getRegistrations().then((l) => l.forEach((r) => r.unregister()));";

const HEADERS = { 'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer', 'X-Content-Type-Options': 'nosniff', 'X-Frame-Options': 'DENY' };
const CSP = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; img-src 'self'; font-src 'self'; base-uri 'none'; frame-ancestors 'none'";
const html = (res, code, body, extra = {}) => res.writeHead(code, { ...HEADERS, 'Content-Type': 'text/html; charset=utf-8', 'Content-Security-Policy': CSP, ...extra }).end(body);
const go = (res, url, extra = {}) => res.writeHead(303, { ...HEADERS, Location: url, ...extra }).end();
/**
 * Dernier pas, vers Claude, depuis la page d'autorisation de SB'Music. Pas une redirection : la politique de
 * leur page (`form-action`) n'admet que notre site, et le navigateur bloquerait sans rien dire l'étape d'après.
 */
const leave = (res, url) => html(res, 200, page('Retour à Claude', `<h1>Retour à Claude…</h1><p class="c">Si rien ne se passe, appuie sur Continuer.</p><form><a class="b go" href="${esc(url)}">Continuer</a></form>`)
  .replace('</title>', `</title><meta http-equiv="refresh" content="0;url=${esc(url)}">`), setCookie('', 0));
const back = (ask, values) => {
  const u = new URL(ask.redirect);
  for (const [k, v] of Object.entries({ ...values, ...(ask.state ? { state: ask.state } : {}), iss: SITE })) u.searchParams.set(k, v);
  return u.href;
};
const setCookie = (v, age) => ({ 'Set-Cookie': `${COOKIE}=${v}; Path=/; HttpOnly; SameSite=Lax; Max-Age=${age}${SITE.startsWith('https:') ? '; Secure' : ''}` });

function ask(res, q) {
  const redirect = q.get('redirect_uri');
  // Adresse de retour inconnue : on n'y renvoie jamais personne, même avec une erreur.
  if (!allowed(redirect)) return html(res, 400, failure('Cette demande ne vient pas de Claude.'));
  const request = { redirect, state: q.get('state') || '', client: q.get('client_id') || '', challenge: q.get('code_challenge') || '' };
  if (q.get('response_type') !== 'code') return go(res, back(request, { error: 'unsupported_response_type' }));
  if (q.get('code_challenge_method') !== 'S256' || !/^[\w-]{43}$/.test(request.challenge) || !request.client) return go(res, back(request, { error: 'invalid_request' }));
  if (q.get('resource') && q.get('resource').replace(/\/$/, '') !== RESOURCE) return go(res, back(request, { error: 'invalid_target' }));
  const id = store.random();
  keep(waiting, id, { request }, WAIT);
  html(res, 200, consent(id, redirect), setCookie(id, WAIT / 1000));
}

function decide(req, res, form, cookie) {
  const id = form.get('id') || '';
  // Même navigateur que la page affichée, et clic fait sur notre page.
  if (!id || cookie !== id || !['same-origin', undefined].includes(req.headers['sec-fetch-site'])) return html(res, 400, failure('La demande a expiré.'));
  const w = takeFrom(waiting, id);
  if (!w) return html(res, 400, failure('La demande a expiré.'));
  if (form.get('ok') !== '1') return go(res, back(w.request, { error: 'access_denied' }), setCookie('', 0));
  if (!CLIENT_ID) return html(res, 503, failure('Le site n’a pas encore son identifiant SB’Music.'));
  const next = store.random(), verifier = store.random();
  keep(waiting, next, { request: w.request, verifier }, WAIT);
  go(res, `${SB}/oauth/authorize?${new URLSearchParams({
    response_type: 'code', client_id: CLIENT_ID, redirect_uri: `${SITE}/callback`, scope: SCOPES, state: `claude.${next}`,
    code_challenge: challenge(verifier), code_challenge_method: 'S256',
  })}`, setCookie(next, WAIT / 1000));
}

/** Retour de SB'Music, sur la même adresse que la connexion du site (déjà déclarée chez eux). */
export const isReturn = (pathname, query) => pathname === '/callback' && (new URLSearchParams(query).get('state') || '').startsWith('claude.');
async function returned(res, q, cookie) {
  const id = q.get('state').slice(7);
  const w = cookie === id && takeFrom(waiting, id);
  if (!w?.verifier) return html(res, 400, failure('La demande a expiré.'));
  if (!q.get('code')) return leave(res, back(w.request, { error: 'access_denied' }));
  let g;
  try {
    const sb = await sbToken({ grant_type: 'authorization_code', code: q.get('code'), redirect_uri: `${SITE}/callback`, client_id: CLIENT_ID, code_verifier: w.verifier });
    const me = await account(sb.access);
    g = store.create({ sbId: me.id, name: me.name, sb, ma: await maLogin(sb.access) });
  } catch (e) {
    console.error('Connexion de Claude :', e.message);
    return html(res, 502, failure(e.shown ? e.message : 'SB’Music ou MaMusique ne répond pas.'));
  }
  const code = store.random();
  keep(codes, code, { grant: g, request: w.request }, CODE);
  leave(res, back(w.request, { code }));
}

/* ---------- Jetons ---------- */

const shown = (message) => Object.assign(new Error(message), { shown: true });
export class Rejected extends Error {}

/** Jeton de SB'Music. `Rejected` : la personne doit se reconnecter. */
async function sbToken(form, previous) {
  const res = await fetch(`${SB}/oauth/token`, { method: 'POST', body: new URLSearchParams(form), headers: { Accept: 'application/json' }, signal: AbortSignal.timeout(20_000) });
  if (res.status >= 400 && res.status < 500 && res.status !== 429 && res.status !== 408) { await res.body?.cancel(); throw new Rejected('SB’Music a refusé la connexion'); }
  if (!res.ok) { await res.body?.cancel(); throw new Error(`SB'Music : erreur ${res.status}`); }
  const v = await res.json();
  if (!v.access_token) throw new Error("SB'Music n'a pas renvoyé de jeton");
  return { access: v.access_token, refresh: v.refresh_token || previous || null, expires: Date.now() + (Number(v.expires_in) || 3600) * 1000 };
}

/** À qui est ce jeton SB'Music ; `null` s'il est refusé. */
export async function account(token) {
  const res = await fetch(`${SB}/api/v1/me`, { headers: { Authorization: `Bearer ${token}`, Accept: 'application/json' }, signal: AbortSignal.timeout(8000) });
  if (res.status === 401 || res.status === 403) { await res.body?.cancel(); return null; }
  if (!res.ok) { await res.body?.cancel(); throw new Error(`SB'Music : erreur ${res.status}`); }
  const v = await res.json(), u = v.user && typeof v.user === 'object' ? v.user : v;
  const id = u.id ?? u._id;
  if (id === undefined || id === null || id === '') throw new Error("SB'Music ne dit pas à qui est ce compte");
  return { id: String(id), name: String(u.name || u.username || u.display_name || '') };
}

/** Claude devient un appareil du compte chez le serveur MaMusique, qui refuse les comptes qu'il ne connaît pas. */
async function maLogin(access, deviceId = crypto.randomUUID()) {
  const res = await fetch(`${MA}/v1/session`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, signal: AbortSignal.timeout(15_000),
    body: JSON.stringify({ sb_access_token: access, device: { id: deviceId, name: 'Claude', kind: 'web' } }),
  });
  if (res.status === 403) throw shown('Ce compte SB’Music n’a pas de place sur le serveur MaMusique.');
  if (!res.ok) throw new Error(`Serveur MaMusique : erreur ${res.status}`);
  return { token: (await res.json()).token, deviceId };
}
export async function maAgain(g) {
  g.ma = await maLogin(await fresh(g), g.ma.deviceId);
  store.save();
}

const refreshing = new Map();
/** Jeton SB'Music valide de cet accès. `stale` : celui qui vient d'être refusé. Un seul renouvellement à la fois : il ne sert qu'une fois. */
export function fresh(g, stale) {
  if (g.sb.access !== stale && g.sb.expires > Date.now() + 60_000) return Promise.resolve(g.sb.access);
  if (!refreshing.has(g.id)) {
    refreshing.set(g.id, (async () => {
      try {
        if (!g.sb.refresh) throw new Rejected('SB’Music n’a pas donné de quoi renouveler');
        g.sb = await sbToken({ grant_type: 'refresh_token', refresh_token: g.sb.refresh, client_id: CLIENT_ID }, g.sb.refresh);
        if (store.alive(g)) store.save();
        return g.sb.access;
      } catch (e) {
        if (e instanceof Rejected && store.alive(g)) store.remove([g]);
        throw e;
      } finally { refreshing.delete(g.id); }
    })());
  }
  return refreshing.get(g.id);
}

/** Coupe ces accès, ici, chez SB'Music et sur le serveur MaMusique. */
async function revoke(list) {
  store.remove(list);
  await Promise.allSettled(list.flatMap((g) => [
    ...[g.sb.refresh, g.sb.access].filter(Boolean).map((token) => fetch(`${SB}/oauth/revoke`, { method: 'POST', body: new URLSearchParams({ token, client_id: CLIENT_ID }), signal: AbortSignal.timeout(5000) })),
    fetch(`${MA}/v1/session`, { method: 'DELETE', headers: { Authorization: `Bearer ${g.ma.token}` }, signal: AbortSignal.timeout(5000) }),
  ]));
}

function token(form) {
  const bad = (error) => [400, { error }];
  if (form.get('grant_type') === 'refresh_token') {
    const t = store.renew(form.get('refresh_token') || '');
    return t ? [200, t] : bad('invalid_grant');
  }
  if (form.get('grant_type') !== 'authorization_code') return bad('unsupported_grant_type');
  const c = takeFrom(codes, form.get('code') || '');
  const ok = c && c.request.redirect === form.get('redirect_uri') && c.request.client === form.get('client_id') && challenge(form.get('code_verifier') || '') === c.request.challenge;
  if (!ok || !store.alive(c.grant)) return bad('invalid_grant');
  return [200, store.issue(c.grant)];
}

function register(body) {
  let v;
  try { v = JSON.parse(body); } catch { return [400, { error: 'invalid_client_metadata' }]; }
  const uris = v?.redirect_uris;
  if (!Array.isArray(uris) || !uris.length || !uris.every(allowed)) return [400, { error: 'invalid_redirect_uri' }];
  // Rien à garder : ce qui protège, c'est la liste des adresses de retour et PKCE.
  return [201, { client_id: crypto.randomUUID(), client_id_issued_at: Math.floor(Date.now() / 1000), client_name: 'Claude', redirect_uris: uris, grant_types: ['authorization_code', 'refresh_token'], response_types: ['code'], token_endpoint_auth_method: 'none' }];
}

/** État pour les réglages des apps. Le jeton SB'Music de l'app dit de quel compte il s'agit. */
async function status(req) {
  const me = await account((req.headers.authorization || '').replace(/^Bearer /, ''));
  if (!me) return [401, { error: 'Jeton SB’Music refusé' }];
  const mine = store.ofAccount(me.id);
  if (req.method === 'DELETE') { await revoke(mine); return [200, { connected: false, url: RESOURCE, actions: [] }]; }
  return [200, { connected: mine.some((g) => g.refresh.length), url: RESOURCE, actions: (mine.toSorted((a, b) => b.used - a.used)[0]?.actions || []).slice(0, 5) }];
}

const WELL = /^\/\.well-known\/(oauth-protected-resource|oauth-authorization-server)(\/mcp)?$/;
export const isAuth = (pathname, query) => WELL.test(pathname) || ['/p/claude', '/p/claude.js', '/claude/token', '/claude/register', '/claude/status'].includes(pathname) || isReturn(pathname, query);

export async function handle(req, res, pathname, query, { json, readBody, cookie }) {
  const well = WELL.exec(pathname);
  if (well) return json(res, 200, well[1] === 'oauth-protected-resource' ? RESOURCE_INFO : SERVER_INFO);
  if (pathname === '/p/claude.js') return res.writeHead(200, { ...HEADERS, 'Content-Type': 'text/javascript' }).end(SCRIPT);
  if (pathname === '/claude/status' && ['GET', 'DELETE'].includes(req.method)) return json(res, ...await status(req));
  if (req.method === 'GET' && pathname === '/p/claude') return ask(res, new URLSearchParams(query));
  if (req.method === 'GET' && pathname === '/callback') return returned(res, new URLSearchParams(query), cookie(req, COOKIE));
  if (req.method !== 'POST') return json(res, 405, { error: 'Méthode refusée' });
  const body = String(await readBody(req, 16 * 1024));
  if (pathname === '/p/claude') return decide(req, res, new URLSearchParams(body), cookie(req, COOKIE));
  if (pathname === '/claude/register') return json(res, ...register(body));
  if (pathname === '/claude/token') return json(res, ...token(new URLSearchParams(body)));
  return json(res, 405, { error: 'Méthode refusée' });
}
