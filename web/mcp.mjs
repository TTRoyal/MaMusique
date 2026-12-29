// MaMusique dans Claude : un serveur MCP (https://modelcontextprotocol.io), en HTTP simple, sans session.
// La connexion est dans claude-auth.mjs, les outils dans claude-tools.mjs et la carte dans claude-card.mjs.
import * as auth from './claude-auth.mjs';
import { Failure } from './claude-api.mjs';
import * as store from './claude-store.mjs';
import * as tools from './claude-tools.mjs';
import { CARD_HTML } from './claude-card.mjs';
import * as onair from './onair.mjs';

const VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26'];
const MIME = 'text/html;profile=mcp-app';
const UI = { ui: { csp: { resourceDomains: [auth.SITE], connectDomains: [] }, prefersBorder: false } };
const INSTRUCTIONS = `MaMusique est l’app de musique de la personne, liée à son compte SB’Music. Tu as tous les droits : chercher, lancer et piloter la musique sur ses appareils, gérer la file, les playlists et leur apparence, les titres likés, albums, artistes, radios et podcasts, les soirées avec invités, le bilan et les réglages.
Les identifiants viennent des outils : n’en invente jamais. Pour créer une playlist, cherche d’abord les titres, puis crée-la avec tous les identifiants d’un coup.
Quand la personne demande de la musique, lance-la avec « lire » sans nommer d’appareil : elle part sur celui d’où elle te parle. SB’Music accepte 40 requêtes par 30 secondes : évite les longues séries de recherches.
Chaque action affiche une carte qui montre déjà le résultat : réponds en une phrase, sans les répéter.`;

export const isMcp = (pathname, query) => ['/mcp', '/claude/cover', '/claude/manrope.woff2'].includes(pathname) || auth.isAuth(pathname, query);

const error = (id, code, message) => ({ jsonrpc: '2.0', id: id ?? null, error: { code, message } });

async function answer(g, m) {
  const ok = (result) => ({ jsonrpc: '2.0', id: m.id, result });
  switch (m.method) {
    case 'initialize': return ok({
      protocolVersion: VERSIONS.includes(m.params?.protocolVersion) ? m.params.protocolVersion : VERSIONS[0],
      capabilities: { tools: {}, resources: {} }, instructions: INSTRUCTIONS,
      serverInfo: { name: 'mamusique', title: 'MaMusique', version: '1.0.0', websiteUrl: auth.SITE, icons: [{ src: `${auth.SITE}/icons/192.png`, mimeType: 'image/png', sizes: ['192x192'] }] },
    });
    case 'ping': return ok({});
    case 'tools/list': return ok({ tools: tools.list() });
    case 'resources/list': return ok({ resources: [{ uri: tools.CARD, name: 'Carte MaMusique', mimeType: MIME, _meta: UI }] });
    case 'resources/templates/list': return ok({ resourceTemplates: [] });
    case 'resources/read': return /^ui:\/\/mamusique\/carte(-\d+)?$/.test(m.params?.uri)
      ? ok({ contents: [{ uri: m.params.uri, mimeType: MIME, text: CARD_HTML, _meta: UI }] }) : error(m.id, -32002, 'Ressource inconnue');
    case 'tools/call': {
      const name = m.params?.name;
      if (!tools.has(name)) return error(m.id, -32602, 'Outil inconnu');
      try {
        const r = await tools.call(g, name, m.params.arguments || {});
        return ok({ content: [{ type: 'text', text: r.text }], ...(r.data ? { structuredContent: r.data } : {}) });
      } catch (e) {
        if (e instanceof auth.Rejected) throw e;
        if (!(e instanceof Failure)) console.error('Claude,', name, ':', e.message);
        return ok({ isError: true, content: [{ type: 'text', text: e instanceof Failure ? e.message : 'MaMusique a rencontré un problème, réessaie.' }] });
      }
    }
    default: return error(m.id, -32601, 'Méthode inconnue');
  }
}

async function rpc(req, res, { json, readBody }) {
  // Pas de flux à part ni de session : tout tient dans la réponse.
  if (req.method !== 'POST') return res.writeHead(405, { Allow: 'POST' }).end();
  const g = store.byAccess((req.headers.authorization || '').replace(/^Bearer /i, ''));
  const denied = () => res.writeHead(401, { ...auth.DENIED, 'Content-Type': 'application/json' }).end(JSON.stringify({ error: 'invalid_token' }));
  if (!g) return denied();
  let m;
  try { m = JSON.parse(await readBody(req)); } catch (e) { if (e.code === 413) throw e; return json(res, 400, error(null, -32700, 'JSON illisible')); }
  if (!m || typeof m !== 'object' || Array.isArray(m) || m.jsonrpc !== '2.0') return json(res, 400, error(null, -32600, 'Demande invalide'));
  // Une notification ou une réponse n'attend rien.
  if (m.id === undefined || !m.method) return res.writeHead(202).end();
  try { json(res, 200, await answer(g, m)); } catch (e) {
    // SB'Music a mis fin à l'accès : Claude propose de se reconnecter.
    if (e instanceof auth.Rejected) return denied();
    throw e;
  }
}

/** Pochette pour les cartes : seules les adresses que nous avons signées, et seulement des images. */
async function cover(req, res, query, json) {
  const url = store.coverUrl(new URLSearchParams(query));
  if (!url) return json(res, 403, { error: 'Adresse refusée' });
  const abort = new AbortController();
  res.on('close', () => abort.abort());
  let up;
  try { up = await onair.open(url, { Accept: 'image/*' }, abort.signal); } catch { return json(res, 502, { error: 'Image indisponible' }); }
  const type = (up.headers['content-type'] || '').split(';')[0];
  if (up.statusCode !== 200 || !/^image\/(jpeg|png|webp|gif|avif)$/.test(type)) { up.destroy(); return json(res, 502, { error: 'Image indisponible' }); }
  res.writeHead(200, { 'Content-Type': type, 'Cache-Control': 'public, max-age=604800, immutable', 'Access-Control-Allow-Origin': '*', 'Cross-Origin-Resource-Policy': 'cross-origin', 'X-Content-Type-Options': 'nosniff' });
  up.on('error', () => res.destroy()).pipe(res);
}

export async function handle(req, res, pathname, query, tools) {
  if (pathname === '/mcp') return rpc(req, res, tools);
  if (pathname === '/claude/cover' && req.method === 'GET') return cover(req, res, query, tools.json);
  if (pathname === '/claude/manrope.woff2') {
    return res.writeHead(200, { 'Content-Type': 'font/woff2', 'Cache-Control': 'public, max-age=604800', 'Access-Control-Allow-Origin': '*', 'Cross-Origin-Resource-Policy': 'cross-origin' }).end(tools.font());
  }
  return auth.handle(req, res, pathname, query, tools);
}
