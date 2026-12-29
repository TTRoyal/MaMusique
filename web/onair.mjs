// Radios et podcasts, comme pc/src/onair.rs et onair/OnAir.kt : annuaires publics (Radio Browser et
// Apple) et relais du son. Le jeton SB'Music sert ici à vérifier qui écoute, il ne part jamais ailleurs.
import http from 'node:http';
import https from 'node:https';
import dns from 'node:dns';
import net from 'node:net';
import crypto from 'node:crypto';
import { Transform } from 'node:stream';

const COUNTRY = 'FR';
const RADIO = process.env.RADIO_BASE ? [process.env.RADIO_BASE] : ['all', 'de1', 'de2', 'fi1'].map((h) => `https://${h}.api.radio-browser.info`);
const APPLE = process.env.APPLE_BASE || 'https://itunes.apple.com';
/** Seulement pour essayer avec de faux serveurs sur cette machine. */
const ALLOW_LOCAL = process.env.ONAIR_ALLOW_LOCAL === '1';
const AGENT = 'RadioPodcastPlayer/1.0';

/* ---------- Lecture des annuaires ---------- */

const text = (v) => (typeof v === 'string' || typeof v === 'number' ? String(v).trim() : '');
const list = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : []);
const web = (v) => (/^https?:\/\//.test(text(v)) ? text(v) : null);
const uniq = (l, key) => { const seen = new Set(); return l.filter((x) => !seen.has(key(x)) && seen.add(key(x))); };
const capital = (s) => s[0].toUpperCase() + s.slice(1);

/** Stations lisibles par toutes les apps, une seule par nom. */
export function stationsFrom(all) {
  const out = new Map();
  for (const s of list(all)) {
    const url = web(s.url_resolved) || web(s.url);
    const id = text(s.stationuuid), name = text(s.name), codec = text(s.codec).toUpperCase();
    // HLS : une liste de fichiers, pas un flux.
    if (!id || !name || !url || Number(s.hls) === 1 || !['MP3', 'AAC', 'AAC+'].includes(codec)) continue;
    const good = codec !== 'AAC+'; // l'app PC n'en décode que la moitié grave
    const tags = text(s.tags).split(',').map((t) => t.trim()).filter((t) => t && t.length < 20).slice(0, 2);
    const about = tags.map(capital).join(', ') || text(s.country) || 'Radio';
    const key = name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
    const known = out.get(key);
    if (!known || (good && !known.good)) out.set(key, { good, station: { id, name, url, image: web(s.favicon), about } });
  }
  return [...out.values()].map((x) => x.station);
}

function showFrom(o) {
  const id = text(o.collectionId), name = text(o.collectionName);
  return id && name ? { id, name, author: text(o.artistName), image: web(o.artworkUrl600) || web(o.artworkUrl100) } : null;
}
export const showsFrom = (o) => uniq(list(o?.results).map(showFrom).filter(Boolean), (s) => s.id);

/** Apple met la taille dans le nom de l'image : « …/170x170bb.png » devient 600. */
const large = (url) => url && url.replace(/\/[^/]*bb\.([^./]+)$/, '/600x600bb.$1');

export function topFrom(o) {
  // Un seul résultat : pas de liste.
  const entry = o?.feed?.entry;
  return uniq(list(Array.isArray(entry) ? entry : [entry]).map((e) => ({
    id: text(e.id?.attributes?.['im:id']), name: text(e['im:name']?.label), author: text(e['im:artist']?.label),
    image: large(web(list(e['im:image']).at(-1)?.label)),
  })).filter((s) => s.id && s.name), (s) => s.id);
}

export function pageFrom(o) {
  const results = list(o?.results);
  const first = results.find((r) => r.kind === 'podcast') || results[0];
  const show = first && showFrom(first);
  if (!show) return null;
  const episodes = results
    .filter((r) => r.kind === 'podcast-episode' && ['', 'audio'].includes(text(r.episodeContentType)) && text(r.trackId) && web(r.episodeUrl))
    .map((r) => ({
      track: {
        id: `podcast:${r.trackId}`, title: text(r.trackName), artist: show.name, album: show.name, albumId: `show:${show.id}`,
        duration: r.trackTimeMillis > 0 ? r.trackTimeMillis / 1000 : null, thumbnail: web(r.artworkUrl600) || show.image, url: web(r.episodeUrl),
      },
      date: text(r.releaseDate).slice(0, 10),
      about: (text(r.shortDescription) || text(r.description)).replace(/\s+/g, ' ').slice(0, 300),
    }));
  return { show, episodes: uniq(episodes, (e) => e.track.id).sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0)) };
}

/* ---------- Annuaires ---------- */

const failure = (code, message) => Object.assign(new Error(message), { status: code });
const enc = encodeURIComponent;

async function read(url) {
  let res;
  try {
    res = await fetch(url, { headers: { 'User-Agent': AGENT, Accept: 'application/json' }, signal: AbortSignal.timeout(12_000) });
    if (res.ok) return await res.json();
  } catch (e) {
    throw failure(502, e instanceof SyntaxError ? "Réponse illisible de l'annuaire." : "L'annuaire ne répond pas, réessaie plus tard.");
  }
  throw failure(502, `L'annuaire a répondu une erreur (${res.status}).`);
}

let host = 0;
/** L'annuaire des radios a plusieurs serveurs : on passe au suivant quand l'un ne répond pas. */
async function directory(query) {
  let error;
  for (let i = 0, from = host; i < RADIO.length; i++) {
    const n = (from + i) % RADIO.length;
    try {
      const all = stationsFrom(await read(`${RADIO[n]}/json/stations/search?${query}&order=clickcount&reverse=true&hidebroken=true`));
      host = n;
      return all;
    } catch (e) { error = e; }
  }
  throw error;
}

/** Les plus écoutées en France, d'un genre ou non ; complétées par celles d'ailleurs. */
async function stations(tag) {
  const tagged = tag ? `&tag=${enc(tag)}` : '';
  const here = await directory(`countrycode=${COUNTRY}${tagged}&limit=150`);
  if (here.length >= 12) return here;
  return uniq([...here, ...(await directory(`limit=60${tagged}`).catch(() => []))], (s) => s.id);
}

async function show(id) {
  const page = pageFrom(await read(`${APPLE}/lookup?id=${enc(id)}&country=${COUNTRY}&media=podcast&entity=podcastEpisode&limit=200`));
  if (!page) throw failure(404, "Ce podcast n'est plus disponible.");
  return page;
}

const number = (v) => { if (!/^\d{1,12}$/.test(v)) throw failure(400, 'Demande invalide'); return v; };
const PAGES = {
  stations: (q) => (q.get('q') ? directory(`name=${enc(q.get('q').slice(0, 100))}&limit=80`) : stations((q.get('tag') || '').slice(0, 40))),
  shows: async (q) => (q.get('q')
    ? showsFrom(await read(`${APPLE}/search?media=podcast&entity=podcast&country=${COUNTRY}&limit=50&term=${enc(q.get('q').slice(0, 100))}`))
    : topFrom(await read(`${APPLE}/${COUNTRY.toLowerCase()}/rss/toppodcasts/limit=60${q.get('genre') ? `/genre=${number(q.get('genre'))}` : ''}/json`))),
  show: (q) => show(number(q.get('id') || '')),
};

const pages = new Map();
/** Les annuaires demandent de ne pas être rappelés sans cesse : chaque réponse sert 10 minutes. */
function page(name, query) {
  const key = `${name}?${query}`;
  const known = pages.get(key);
  if (known && Date.now() - known.at < 600_000) return known.value;
  const value = PAGES[name](query);
  pages.delete(key);
  pages.set(key, { at: Date.now(), value });
  if (pages.size > 60) pages.delete(pages.keys().next().value);
  value.catch(() => { if (pages.get(key)?.value === value) pages.delete(key); });
  return value;
}

/** Annuaires pour Claude (mcp.mjs) : `stations` et `shows` avec `q`, `show` avec `id`. */
export const directoryPage = (name, query) => page(name, new URLSearchParams(query));

/* ---------- Relais du son ---------- */

const inside = new net.BlockList();
for (const [ip, bits] of [['0.0.0.0', 8], ['10.0.0.0', 8], ['100.64.0.0', 10], ['127.0.0.0', 8], ['169.254.0.0', 16], ['172.16.0.0', 12],
  ['192.0.0.0', 24], ['192.168.0.0', 16], ['198.18.0.0', 15], ['224.0.0.0', 3]]) inside.addSubnet(ip, bits, 'ipv4');
// IPv6 : seulement les adresses publiques (2000::/3), sans les passerelles vers l'IPv4.
const outside6 = new net.BlockList();
outside6.addSubnet('2000::', 3, 'ipv6');
for (const [ip, bits] of [['2001::', 23], ['2001:db8::', 32], ['2002::', 16]]) inside.addSubnet(ip, bits, 'ipv6');

/** Vrai pour une adresse d'Internet : le relais ne doit jamais ouvrir le réseau de notre serveur. */
export function isPublic(ip) {
  const v = net.isIP(ip);
  return v === 4 ? !inside.check(ip, 'ipv4') : v === 6 && outside6.check(ip, 'ipv6') && !inside.check(ip, 'ipv6');
}

/** Vérifié au moment de se connecter : un nom ne peut pas changer d'adresse entre-temps. */
function lookup(name, options, done) {
  dns.lookup(name, { ...options, all: true }, (e, found = []) => {
    const ok = ALLOW_LOCAL ? found : found.filter((a) => isPublic(a.address));
    if (e || !ok.length) return done(e || failure(403, 'Adresse refusée'));
    if (options.all) done(null, ok); else done(null, ok[0].address, ok[0].family);
  });
}

/** Ouvre une adresse en suivant ses redirections, chacune vérifiée. */
export function open(url, headers, signal, hops = 6) {
  return new Promise((resolve, reject) => {
    const u = URL.parse(url);
    if (!u || !/^https?:$/.test(u.protocol) || u.username || u.password) return reject(failure(400, 'Adresse invalide'));
    const literal = u.hostname.replace(/^\[|\]$/g, '');
    if (net.isIP(literal) && !ALLOW_LOCAL && !isPublic(literal)) return reject(failure(403, 'Adresse refusée'));
    const req = (u.protocol === 'https:' ? https : http).get(u, { headers, lookup, signal, agent: false }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.destroy();
        const next = hops > 0 && URL.parse(res.headers.location, u);
        return next ? open(next.href, headers, signal, hops - 1).then(resolve, reject) : reject(failure(502, 'Trop de redirections'));
      }
      resolve(res);
    });
    // Rien reçu depuis 20 s : la radio a coupé, l'app s'y reconnecte.
    req.setTimeout(20_000, () => req.destroy(failure(504, 'Pas de réponse')));
    req.on('error', reject);
  });
}

/** Titre à l'antenne de chaque radio écoutée en ce moment. */
const titles = new Map();

/** Retire du flux les titres glissés entre les morceaux de son (ICY), tous les `every` octets. */
export function icy(every, onTitle) {
  let sound = every, left = 0, meta = [];
  return new Transform({
    transform(chunk, _, done) {
      let i = 0;
      while (i < chunk.length) {
        if (sound > 0) {
          const n = Math.min(sound, chunk.length - i);
          this.push(chunk.subarray(i, i + n));
          i += n;
          sound -= n;
        } else if (left === 0) {
          left = chunk[i++] * 16;
          meta = [];
          if (!left) sound = every;
        } else {
          const n = Math.min(left, chunk.length - i);
          meta.push(chunk.subarray(i, i + n));
          i += n;
          left -= n;
          if (left) continue;
          sound = every;
          const all = Buffer.concat(meta);
          let s = all.toString('utf8');
          if (s.includes('\uFFFD')) s = all.toString('latin1');
          const m = /StreamTitle='(.*?)';(?:\0|\w+=|$)/s.exec(s);
          if (m) onTitle(m[1].trim().replace(/^[\s-]+|[\s-]+$/g, '').slice(0, 200));
        }
      }
      done();
    },
  });
}

const listeners = new Map();
/** Le relais ne sert qu'aux comptes SB'Music, pas à tout Internet. `check(jeton)` rend le code de SB'Music. */
async function allowed(token, check) {
  if (!token) return false;
  const key = crypto.createHash('sha256').update(token).digest('hex');
  if (listeners.get(key) > Date.now()) return true;
  const status = await check(token).catch(() => 0);
  // SB'Music en panne ou saturé n'empêche pas d'écouter la radio.
  if (status === 401 || status === 403) return false;
  if (listeners.size > 1000) listeners.clear();
  listeners.set(key, Date.now() + (status === 200 ? 3600_000 : 60_000));
  return true;
}

async function sound(req, res, url, radio) {
  const abort = new AbortController();
  res.on('close', () => abort.abort());
  const headers = { 'User-Agent': AGENT, Accept: '*/*', 'Accept-Encoding': 'identity', ...(radio ? { 'Icy-MetaData': '1' } : {}) };
  if (!radio && req.headers.range) headers.Range = req.headers.range;
  const up = await open(url, headers, abort.signal);
  const type = (up.headers['content-type'] || '').split(';')[0].trim().toLowerCase();
  const bad = up.statusCode === 416 ? 416 : ![200, 206].includes(up.statusCode) ? 502 : /mpegurl|scpls/.test(type) || (type && !/^(audio|video|application\/(ogg|octet-stream)|binary)/.test(type)) ? 415 : 0;
  if (bad) { up.destroy(); throw failure(bad, 'Ce son est illisible'); }
  const out = {
    // Les navigateurs ne connaissent pas les vieux noms de l'AAC et du MP3.
    'Content-Type': /aac/.test(type) ? 'audio/aac' : /ogg/.test(type) ? 'audio/ogg' : /^(audio|video)\//.test(type) && !/mp3|mpg|x-mpeg/.test(type) ? type : 'audio/mpeg',
    'Cache-Control': 'no-store', 'X-Accel-Buffering': 'no',
  };
  if (!radio) for (const h of ['content-length', 'content-range', 'accept-ranges']) if (up.headers[h]) out[h] = up.headers[h];
  res.writeHead(radio ? 200 : up.statusCode, out);
  const every = radio ? Number(up.headers['icy-metaint']) : 0;
  const from = every > 0 ? up.pipe(icy(every, (title) => { titles.delete(url); titles.set(url, title); if (titles.size > 500) titles.delete(titles.keys().next().value); })) : up;
  up.on('error', () => res.destroy());
  up.on('close', () => { if (!up.complete) res.destroy(); });
  // En pause, le navigateur ne lit plus : la radio n'est pas gardée ouverte pour rien.
  if (radio) res.setTimeout(60_000, () => res.destroy());
  from.pipe(res);
}

export const isOnAir = (pathname) => /^\/(stream\/)?onair\//.test(pathname);

/** `token` : le jeton du cookie de lecture. `check` : le vérifie auprès de SB'Music. */
export async function handle(req, res, pathname, query, { json, token, check }) {
  try {
    if (req.method !== 'GET') throw failure(405, 'Méthode refusée');
    const q = new URLSearchParams(query);
    const name = pathname.slice(7);
    if (pathname.startsWith('/onair/') && Object.hasOwn(PAGES, name)) return json(res, 200, await page(name, q));
    if (pathname === '/onair/title') return json(res, 200, { title: titles.get(q.get('url')) ?? null });
    if (pathname === '/stream/onair/radio' || pathname === '/stream/onair/episode') {
      if (!(await allowed(token, check))) throw failure(401, 'Connecte-toi pour écouter');
      return await sound(req, res, q.get('url') || '', pathname.endsWith('radio'));
    }
    throw failure(404, 'Introuvable');
  } catch (e) {
    if (res.destroyed) return;
    if (!e.status && e.name !== 'AbortError') console.error('onair', pathname, e.code || e.message);
    if (res.headersSent) return res.destroy();
    json(res, e.status || 502, { error: e.status ? e.message : 'Service injoignable, réessaie plus tard' });
  }
}
