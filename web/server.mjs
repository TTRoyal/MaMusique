// Serveur de la version web : les fichiers de public/, et un relais vers SB'Music et le serveur
// MaMusique. L'API SB'Music n'est pas prévue pour être appelée depuis une page d'un autre site :
// tout passe donc par ici. Rien n'est enregistré, les jetons ne font que traverser.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import crypto from 'node:crypto';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import * as deploy from './deploy.mjs';
import * as kit from './kit.mjs';
import * as mcp from './mcp.mjs';
import * as onair from './onair.mjs';

const WEB = path.dirname(fileURLToPath(import.meta.url));
const PUBLIC = path.join(WEB, 'public');
const PROD_DIR = process.env.PROD_DIR || path.join(WEB, '../prod');
const PORT = Number(process.env.PORT || 3000);
const SB = process.env.SB_BASE || 'https://sb-music.com';
const MA = process.env.MA_BASE || 'https://mamusique.dev.tweastly.com';
const LRCLIB = process.env.LRCLIB_BASE || 'https://lrclib.net';
const DEEZER = process.env.DEEZER_BASE || 'https://api.deezer.com';
/** Facultatif : sinon l'app le demande une fois à la première connexion. Il n'est pas secret (PKCE). */
const CLIENT_ID = process.env.SB_CLIENT_ID || '';
const MAX_BODY = 512 * 1024;

const TYPES = {
  '.txt': 'text/plain; charset=utf-8',
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.png': 'image/png', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.webmanifest': 'application/manifest+json',
};
const SECURITY = {
  'Content-Security-Policy': "default-src 'self'; img-src 'self' https: data: blob:; media-src 'self' blob: https:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
  'Referrer-Policy': 'no-referrer',
  'X-Content-Type-Options': 'nosniff',
};

const digest = (v) => crypto.createHash('sha256').update(v).digest('hex').slice(0, 20);

/** Fichiers servis, lus une fois. `no-cache` + ETag : une mise à jour est vue au lancement suivant. */
function load(dir) {
  const files = new Map();
  for (const entry of fs.readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile()) continue;
    const full = path.join(entry.parentPath, entry.name);
    const body = fs.readFileSync(full);
    const type = TYPES[path.extname(full)] || 'application/octet-stream';
    files.set('/' + path.relative(dir, full).split(path.sep).join('/'), {
      body, type,
      gzip: /text|manifest/.test(type) ? zlib.gzipSync(body) : null,
      etag: `"${digest(body)}"`,
    });
  }
  // Le service worker change dès qu'un fichier change (pas le seul numéro) : il garde ainsi chaque version en entier.
  const sw = files.get('/sw.js');
  if (sw) {
    const version = digest([...files].filter(([name]) => !['/version.txt', '/notes.txt'].includes(name)).map(([name, f]) => name + f.etag).sort().join());
    sw.body = Buffer.from(String(sw.body).replace('__VERSION__', version));
    sw.gzip = zlib.gzipSync(sw.body);
    sw.etag = `"${version}"`;
  }
  return files;
}
/**
 * Prod et Bêta à la même adresse, choisies par le cookie `mm_channel` : la connexion, les réglages et
 * l'adresse de retour chez SB'Music restent les mêmes. Prod n'existe qu'une fois publiée dans PROD_DIR.
 */
const channels = { dev: load(PUBLIC) };
if (fs.existsSync(path.join(PROD_DIR, 'index.html'))) channels.prod = load(PROD_DIR);
const channelOf = (req) => {
  const wanted = cookie(req, 'mm_channel');
  return Object.hasOwn(channels, wanted) ? wanted : channels.prod ? 'prod' : 'dev';
};

function sendFile(req, res, file) {
  const headers = { ...SECURITY, 'Content-Type': file.type, 'Cache-Control': 'no-cache', ETag: file.etag, Vary: 'Accept-Encoding, Cookie' };
  if (req.headers['if-none-match'] === file.etag) return res.writeHead(304, headers).end();
  const zip = file.gzip && /\bgzip\b/.test(req.headers['accept-encoding'] || '');
  const body = zip ? file.gzip : file.body;
  if (zip) headers['Content-Encoding'] = 'gzip';
  res.writeHead(200, { ...headers, 'Content-Length': body.length });
  res.end(req.method === 'HEAD' ? undefined : body);
}

function json(res, code, value) {
  res.writeHead(code, { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' }).end(JSON.stringify(value));
}

async function readBody(req, max = MAX_BODY) {
  const parts = [];
  let size = 0;
  for await (const chunk of req) {
    size += chunk.length;
    if (size > max) throw Object.assign(new Error('Envoi trop gros'), { code: 413 });
    parts.push(chunk);
  }
  return Buffer.concat(parts);
}

function cookie(req, name) {
  for (const part of (req.headers.cookie || '').split(';')) {
    const i = part.indexOf('=');
    if (part.slice(0, i).trim() === name) return decodeURIComponent(part.slice(i + 1).trim());
  }
  return '';
}

/** Transmet la requête et rend la réponse telle quelle, sans la garder en mémoire. */
async function relay(req, res, url, { auth = req.headers.authorization, stream = false, patient = false, page = false } = {}) {
  const headers = { 'Accept-Encoding': 'identity' };
  for (const h of ['accept', 'content-type', 'range']) if (req.headers[h]) headers[h] = req.headers[h];
  if (auth) headers.authorization = auth;
  const abort = new AbortController();
  res.on('close', () => abort.abort());
  // Le délai ne vaut que pour le début de la réponse : un titre met longtemps à passer.
  const timer = setTimeout(() => abort.abort(), 40_000);
  let up;
  try {
    const body = ['GET', 'HEAD'].includes(req.method) ? undefined : await readBody(req);
    // fetch retire Authorization si une redirection mène à un autre site.
    const ask = () => fetch(url, { method: req.method, headers, body, signal: abort.signal });
    up = await ask();
    // Limite de SB'Music ou panne passagère : une balise audio abandonnerait, on patiente pour elle.
    for (let n = 0; patient && n < 3 && [429, 500, 502, 503, 504].includes(up.status); n++) {
      const secs = up.status === 429 ? Math.min(30, Math.max(1, Number(up.headers.get('retry-after')) || 5)) : 2 ** n;
      await up.body?.cancel();
      timer.refresh();
      await sleep(secs * 1000, undefined, { signal: abort.signal });
      timer.refresh();
      up = await ask();
    }
  } finally {
    clearTimeout(timer);
  }
  const out = { 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' };
  for (const h of ['content-type', 'content-range', 'accept-ranges', 'retry-after']) {
    if (up.headers.get(h)) out[h] = up.headers.get(h);
  }
  // Une page web renvoyée par erreur ne doit jamais s'ouvrir sous notre adresse.
  // Seule exception, `page` : celle des invités, avec les restrictions que son serveur lui donne.
  if (page && up.headers.get('content-security-policy')) out['content-security-policy'] = up.headers.get('content-security-policy');
  else if (/html|svg|xml/i.test(out['content-type'] || '')) out['content-type'] = 'text/plain; charset=utf-8';
  if (stream && up.ok && !/^(audio|video|application\/(ogg|octet-stream))/i.test(out['content-type'] || '')) {
    await up.body?.cancel();
    return json(res, 502, { error: `Le flux n'est pas de l'audio (${out['content-type'] || 'type inconnu'})` });
  }
  if (up.headers.get('content-length') && !up.headers.get('content-encoding')) out['content-length'] = up.headers.get('content-length');
  res.writeHead(up.status, out);
  if (!up.body) return res.end();
  await pipeline(Readable.fromWeb(up.body), res);
}

/** Nouvelle version envoyée par GitHub (voir deploy.mjs). */
async function update(req, res) {
  try {
    const channel = await deploy.authorize(req.headers.authorization);
    const restart = await deploy.install(channel, JSON.parse(await readBody(req, 8 * 1024 * 1024)), { web: WEB, prod: PROD_DIR });
    channels[channel] = load(channel === 'prod' ? PROD_DIR : PUBLIC);
    console.log('Mise à jour', channel, restart ? 'avec redémarrage' : '');
    // start.sh relance aussitôt le serveur, avec le nouveau code.
    if (restart) res.on('finish', () => setTimeout(() => process.exit(0), 200));
    json(res, 200, { channel, restart });
  } catch (e) {
    console.error('Mise à jour refusée :', e.message);
    json(res, deploy.isRefusal(e) ? 403 : 500, { error: e.message });
  }
}

async function handle(req, res) {
  // Pas de `new URL` : il réécrirait « .. » et permettrait de sortir du préfixe autorisé.
  const [pathname, query = ''] = req.url.split(/\?(.*)/s);
  const search = query ? '?' + query : '';
  const api = /^\/(sb|v1|party|stream|artist-photo|artist-top|artist-albums|style-lists|style-songs|song-search|song|lyrics|onair)(\/|$)/.test(pathname);
  if (api) {
    if (/(^|\/|%2f)(\.|%2e){1,2}(\/|%2f|$)|\\|%5c/i.test(pathname)) return json(res, 400, { error: 'Adresse invalide' });
    const site = req.headers['sec-fetch-site'];
    if (site && site !== 'same-origin' && site !== 'none') return json(res, 403, { error: 'Réservé à MaMusique' });
    if (onair.isOnAir(pathname)) {
      const check = async (token) => {
        const me = await fetch(`${SB}/api/v1/me`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(8000) });
        await me.body?.cancel();
        return me.status;
      };
      return onair.handle(req, res, pathname, query, { json, token: cookie(req, 'sb_stream'), check });
    }
    if (pathname === '/sb/token' && req.method === 'POST') return relay(req, res, `${SB}/oauth/token`, { auth: null });
    if (pathname === '/sb/revoke' && req.method === 'POST') return relay(req, res, `${SB}/oauth/revoke`, { auth: null });
    if (pathname.startsWith('/sb/api/')) return relay(req, res, `${SB}/api/v1/${pathname.slice(8)}${search}`);
    if (/^\/(v1|party)(\/|$)/.test(pathname)) return relay(req, res, MA + pathname + search);
    // Une balise audio ne peut pas envoyer d'en-tête : le jeton vient d'un cookie limité à /stream.
    if (/^\/stream\/[^/]+$/.test(pathname) && req.method === 'GET') {
      return relay(req, res, `${SB}/api/v1/streams/${pathname.slice(8)}`, { auth: `Bearer ${cookie(req, 'sb_stream')}`, stream: true, patient: query !== 'once' });
    }
    if (pathname === '/artist-photo' && req.method === 'GET') {
      const q = new URLSearchParams(query).get('q') || '';
      return relay(req, res, `${DEEZER}/search/artist?q=${encodeURIComponent(q)}&limit=10`, { auth: null });
    }
    if ((pathname === '/artist-top' || pathname === '/artist-albums') && req.method === 'GET') {
      const id = new URLSearchParams(query).get('id') || '';
      if (!/^\d+$/.test(id)) return json(res, 400, { error: 'Artiste invalide' });
      return relay(req, res, `${DEEZER}/artist/${id}/${pathname.slice(8)}?limit=100`, { auth: null });
    }
    // Playlists publiques d'un style, et leurs titres.
    if (pathname === '/style-lists' && req.method === 'GET') {
      const q = new URLSearchParams(query).get('q') || '';
      return relay(req, res, `${DEEZER}/search/playlist?q=${encodeURIComponent(q)}&limit=25`, { auth: null });
    }
    if (pathname === '/style-songs' && req.method === 'GET') {
      const id = new URLSearchParams(query).get('id') || '';
      if (!/^\d+$/.test(id)) return json(res, 400, { error: 'Playlist invalide' });
      return relay(req, res, `${DEEZER}/playlist/${id}/tracks?limit=100`, { auth: null });
    }
    // Date de sortie d'un titre : ses versions, puis la date de chacune.
    if (pathname === '/song-search' && req.method === 'GET') {
      const q = new URLSearchParams(query).get('q') || '';
      return relay(req, res, `${DEEZER}/search/track?q=${encodeURIComponent(q)}&limit=25`, { auth: null });
    }
    if (pathname === '/song' && req.method === 'GET') {
      const id = new URLSearchParams(query).get('id') || '';
      if (!/^\d+$/.test(id)) return json(res, 400, { error: 'Titre invalide' });
      return relay(req, res, `${DEEZER}/track/${id}`, { auth: null });
    }
    if (pathname === '/lyrics' && req.method === 'GET') {
      const asked = [...new URLSearchParams(query)].filter(([k]) => ['track_name', 'artist_name', 'q'].includes(k));
      return relay(req, res, `${LRCLIB}/api/search?${new URLSearchParams(asked)}`, { auth: null });
    }
    return json(res, 404, { error: 'Introuvable' });
  }
  if (pathname === '/deploy' && req.method === 'POST') return update(req, res);
  if (mcp.isMcp(pathname, query)) return mcp.handle(req, res, pathname, query, { json, readBody, cookie, font: () => channels.dev.get('/manrope.woff2').body });
  if (kit.isKit(pathname)) return kit.handle(req, res, pathname, { json });
  if (!['GET', 'HEAD'].includes(req.method)) return json(res, 405, { error: 'Méthode refusée' });
  // La page des invités d'une soirée, à la même adresse que le site (server/src/party.html).
  if (/^\/p\/[a-z0-9]+$/i.test(pathname)) return relay(req, res, MA + pathname, { auth: null, page: true });
  // `party` : pour les pages gardées d'avant le 24/12, qui faisaient le lien des invités avec.
  if (pathname === '/config.json') return json(res, 200, { clientId: CLIENT_ID, party: MA, channel: channelOf(req), channels: Object.keys(channels), version: String(channels[channelOf(req)].get('/version.txt')?.body || '') });
  if (pathname === '/health') return res.end('ok');
  const files = channels[channelOf(req)];
  const file = files.get(pathname);
  if (file) return sendFile(req, res, file);
  if (path.extname(pathname)) return json(res, 404, { error: 'Introuvable' });
  return sendFile(req, res, files.get('/index.html'));
}

http.createServer((req, res) => {
  handle(req, res).catch((e) => {
    if (res.destroyed) return;
    if (e.name !== 'AbortError') console.error(req.method, req.url.split('?')[0], e.cause?.code || e.message);
    if (res.headersSent) return res.destroy();
    json(res, e.code === 413 ? 413 : 502, { error: e.code === 413 ? e.message : 'Service injoignable, réessaie plus tard' });
  });
}).listen(PORT, () => console.log(`MaMusique Web sur le port ${PORT}`));
