// Claude connecté à MaMusique, de bout en bout : la connexion, les outils et la musique lancée sur le bon
// appareil, avec un faux SB'Music et un faux serveur MaMusique.
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { after, before, test } from 'node:test';

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-claude-'));
const TRACKS = Array.from({ length: 30 }, (_, i) => ({ id: `t${i}`, title: `Titre ${i}`, artist: i % 2 ? 'Tiësto' : 'Avicii', artistId: `a${i % 2}`, album: { id: 'al1', title: 'Album' }, duration: 200 + i, thumbnail: `${''}https://img.exemple/${i}.jpg` }));
const world = { lists: new Map(), liked: new Set(['t3']), events: [], cmds: [], devices: [], rev: 1, sbValid: new Set(), refresh: 'sbr0', refreshed: 0, dead: false };
let sb, SB, site, child;

const device = (id, kind, name, used) => ({ id, kind, name, online: true, age_ms: 0, state: { playing: false, position: 0, volume: 0.8, shuffle: false, repeat: 'off', used, track: null, queue: [], index: 0 } });
/** Une app ouverte : elle obéit et redonne son état, comme devices.js. */
function obey(d, c) {
  const s = d.state;
  if (c.action === 'take') { for (const x of world.devices) x.state.playing = false; d.state = { ...c.state, used: Date.now() }; }
  else if (c.action === 'queue') { s.queue = c.state.queue; s.index = c.state.index; }
  else if (c.action === 'pause') s.playing = false;
  else if (c.action === 'play') s.playing = true;
  else if (c.action === 'next') { s.index++; s.track = s.queue[s.index]; }
  else if (c.action === 'volume') s.volume = c.value;
  else if (c.action === 'sleep') s.sleep = c.value;
  // Comme party.js : la soirée se reprend de l'appareil qui a envoyé la commande, l'ancien la lâche.
  else if (c.action === 'party_take') {
    const from = world.claude;
    if (from?.party?.code === c.code) {
      d.state = { ...s, queue: from.queue, index: from.index, track: from.track, position: from.position, playing: from.playing, party: { ...from.party, hop: from.party.hop + 1 } };
      for (const x of world.devices) if (x !== d && x.state.party) x.state = { ...x.state, party: null, playing: false, track: null, queue: [] };
    }
  } else if (c.action.startsWith('party_') && c.code === s.party?.code) {
    const p = s.party, at = s.queue.findIndex((t, i) => i > s.index && t.id === c.id);
    if (c.action === 'party_end') s.party = null;
    else if (c.action === 'party_fill') s.queue = [...s.queue, { id: 't20', title: 'Titre 20', artist: 'Avicii', auto: true }];
    else if (c.action === 'party_control') p.control = c.value;
    else if (c.action === 'party_guest') p.people = p.people.map((x) => (x.id === c.guest ? { ...x, control: c.control ?? x.control, blocked: c.blocked ?? x.blocked } : x));
    else if (c.action === 'party_add') s.queue = [...s.queue, ...c.tracks];
    else if (c.action === 'party_remove') s.queue = s.queue.filter((_, i) => i !== at);
  }
  world.rev++;
}

const fake = http.createServer(async (req, res) => {
  let body = '';
  for await (const c of req) body += c;
  const u = new URL(req.url, 'http://x'), p = decodeURIComponent(u.pathname), J = (v, s = 200) => res.writeHead(s, { 'Content-Type': 'application/json' }).end(v === undefined ? '' : JSON.stringify(v));
  const bearer = (req.headers.authorization || '').replace('Bearer ', '');
  if (p === '/oauth/token') {
    const f = new URLSearchParams(body);
    if (world.dead || (f.get('grant_type') === 'refresh_token' && f.get('refresh_token') !== world.refresh)) return J({ error: 'invalid_grant' }, 400);
    if (f.get('grant_type') === 'authorization_code') assert.equal(crypto.createHash('sha256').update(f.get('code_verifier')).digest('base64url'), world.challenge);
    else world.refreshed++;
    const access = `sba${crypto.randomUUID()}`;
    world.refresh = `sbr${crypto.randomUUID()}`;
    world.sbValid.add(access);
    return J({ access_token: access, refresh_token: world.refresh, expires_in: 3600 });
  }
  if (p === '/oauth/revoke') return J({});
  if (p === '/v1/session') return req.method === 'DELETE' ? J(undefined, 204) : J({ token: 'ma', user_id: 'u1' });
  if (p === '/v1/sync') {
    const v = JSON.parse(body);
    world.events.push(...v.events);
    return J({ cursor: world.events.length, events: world.events.slice(v.cursor), more: false });
  }
  if (p === '/v1/player' && req.method === 'GET') {
    for (let i = 0; i < 40 && Number(u.searchParams.get('rev')) === world.rev; i++) await new Promise((r) => setTimeout(r, 25));
    return J({ rev: world.rev, commands: [], devices: world.devices });
  }
  if (p === '/v1/player') { world.published = JSON.parse(body); if (!world.published.gone) world.claude = world.published; return J(undefined, 204); }
  if (p === '/party') return world.taken ? J({}, 409) : J({ code: 'abc', token: 'secret-soiree', path: '/p/abc' });
  if (p === '/party/abc' && req.method === 'DELETE') { world.closed = bearer; return J(undefined, 204); }
  if (p.startsWith('/v1/mix/')) return J({ tracks: [TRACKS[1], TRACKS[8]] });
  if (p.startsWith('/v1/week/')) return J({ playlists: [{ id: 'decouvertes', name: 'Découvertes', about: 'Du neuf', tracks: [TRACKS[2]] }] });
  if (p === '/v1/styles') return J({ tracks: { t1: ['Trance'] } });
  if (p === '/v1/bilan') return J({ title: 'Novembre', stats: [['1 h', 'd’écoute']], titles: [{ track: TRACKS[1], time: '1 h' }] });
  if (p === '/search/track') return J({ data: [{ id: 5, title: 'Titre 1', artist: { name: 'Tiësto' }, album: { id: 1 } }] });
  if (p === '/track/5') return J({ release_date: '2011-10-28' });
  if (p === '/v1/player/cmd') {
    const c = JSON.parse(body), d = world.devices.find((x) => x.id === c.to);
    if (!d?.online) return J({}, 404);
    world.cmds.push(c);
    if (!world.deaf) setTimeout(() => obey(d, c.cmd), 30);
    return J(undefined, 204);
  }
  if (p.startsWith('/search/artist')) return J({ data: [] });
  if (!p.startsWith('/api/v1')) return J({}, 404);
  if (!world.sbValid.has(bearer)) return J({ error: 'jeton' }, 401);
  const a = p.slice(7), page = (list, k) => J({ [k]: list, total: list.length });
  let m;
  if (a === '/me') return J({ id: 'u1', name: 'Test' });
  if (a === '/search') return J({ tracks: TRACKS.filter((t) => `${t.title} ${t.artist}`.toLowerCase().includes(u.searchParams.get('q').toLowerCase())) });
  if (a === '/tracks') return J({ tracks: TRACKS.filter((t) => u.searchParams.get('ids').split(',').includes(t.id)) });
  if (a === '/me/tracks/contains') return J(u.searchParams.get('ids').split(',').map((i) => world.liked.has(i)));
  if (a === '/me/tracks') {
    if (req.method === 'GET') return page(TRACKS.filter((t) => world.liked.has(t.id)), 'tracks');
    for (const id of JSON.parse(body).ids) world.liked[req.method === 'PUT' ? 'add' : 'delete'](id);
    return J({});
  }
  if (a === '/me/playlists') {
    if (req.method === 'GET') return page([...world.lists].map(([id, l]) => ({ id, name: l.name, trackCount: l.ids.length })), 'playlists');
    const id = `p${world.lists.size + 1}`;
    world.lists.set(id, { name: JSON.parse(body).name, ids: [] });
    return J({ id, name: JSON.parse(body).name });
  }
  if ((m = a.match(/^\/playlists\/(\w+)(\/tracks)?(?:\/(\w+))?$/)) && world.lists.has(m[1])) {
    const l = world.lists.get(m[1]);
    if (req.method === 'PUT') { l.name = JSON.parse(body).name; return J({}); }
    if (req.method === 'POST') { l.ids.push(...JSON.parse(body).ids); return J({}); }
    if (req.method === 'DELETE') { if (m[3]) l.ids = l.ids.filter((x) => x !== m[3]); else world.lists.delete(m[1]); return J({}); }
    return J({ id: m[1], name: l.name, tracks: l.ids.map((i) => TRACKS.find((t) => t.id === i)) });
  }
  J({ error: 'inconnu' }, 404);
});

const RETURN = 'https://claude.ai/api/mcp/auth_callback';
const form = (url, v, headers = {}) => fetch(url, { method: 'POST', body: new URLSearchParams(v), redirect: 'manual', headers });
const cookieOf = (r) => r.headers.get('set-cookie').split(';')[0];

/** Toute la connexion, comme Claude et le navigateur la font. */
async function connect() {
  const client = await (await fetch(`${site}/claude/register`, { method: 'POST', body: JSON.stringify({ redirect_uris: [RETURN], client_name: 'Claude' }) })).json();
  const verifier = crypto.randomBytes(32).toString('base64url');
  const q = { response_type: 'code', client_id: client.client_id, redirect_uri: RETURN, state: 's1', code_challenge: crypto.createHash('sha256').update(verifier).digest('base64url'), code_challenge_method: 'S256', resource: `${site}/mcp` };
  const page = await fetch(`${site}/p/claude?${new URLSearchParams(q)}`), text = await page.text();
  assert.equal(page.status, 200);
  assert.match(text, /claude\.ai/);
  const yes = await form(`${site}/p/claude`, { id: /name="id" value="([^"]+)"/.exec(text)[1], ok: '1' }, { Cookie: cookieOf(page) });
  const to = new URL(yes.headers.get('location'));
  assert.equal(to.origin + to.pathname, `${SB}/oauth/authorize`);
  assert.equal(to.searchParams.get('redirect_uri'), `${site}/callback`);
  world.challenge = to.searchParams.get('code_challenge');
  const url = `${site}/callback?code=c&state=${to.searchParams.get('state')}`;
  // Un autre navigateur ne peut pas finir la connexion à la place de la personne.
  assert.equal((await fetch(url, { redirect: 'manual' })).status, 400);
  const back = await fetch(url, { redirect: 'manual', headers: { Cookie: cookieOf(yes) } });
  // Une page, pas une redirection : celle de SB'Music interdit aux siennes d'aller plus loin que notre site.
  assert.equal(back.status, 200);
  const end = new URL(/http-equiv="refresh" content="0;url=([^"]+)"/.exec(await back.text())[1].replace(/&#(\d+);/g, (_, c) => String.fromCharCode(c)));
  assert.equal(end.origin + end.pathname, RETURN);
  assert.equal(end.searchParams.get('state'), 's1');
  const ask = { grant_type: 'authorization_code', code: end.searchParams.get('code'), redirect_uri: RETURN, client_id: client.client_id, code_verifier: verifier };
  const r = await form(`${site}/claude/token`, ask);
  assert.equal(r.status, 200);
  assert.equal((await form(`${site}/claude/token`, ask)).status, 400, 'un code ne sert qu’une fois');
  return r.json();
}

let access, tokens;
const raw = (body, token = access) => fetch(`${site}/mcp`, { method: 'POST', body: JSON.stringify(body), headers: token ? { Authorization: `Bearer ${token}` } : {} });
const rpc = async (method, params) => (await (await raw({ jsonrpc: '2.0', id: 1, method, params })).json()).result;
async function tool(name, args = {}) {
  const r = await rpc('tools/call', { name, arguments: args });
  return { text: r.content[0].text, data: r.structuredContent, bad: r.isError === true };
}
const both = () => { world.deaf = false; world.cmds = []; world.devices = [device('ph', 'android', 'Galaxy S24', 1000), device('pc', 'pc', 'PC du salon', 2000), device('w', 'web', 'Chrome sur Android', 3000)]; };
const playing = () => world.devices.filter((d) => d.state.playing).map((d) => d.id);

function boot() {
  child = spawn(process.execPath, [path.join(import.meta.dirname, '../server.mjs')], {
    stdio: ['ignore', 'ignore', 'inherit'],
    env: { ...process.env, PORT: new URL(site).port, PUBLIC_URL: site, SB_BASE: SB, MA_BASE: SB, DEEZER_BASE: SB, SB_CLIENT_ID: 'mm', CLAUDE_DIR: path.join(dir, 'claude'), CLAUDE_CARD_WAIT: '700', PROD_DIR: '' },
  });
  return (async () => { for (let i = 0; i < 50 && !(await fetch(`${site}/health`).then((r) => r.ok, () => false)); i++) await new Promise((r) => setTimeout(r, 100)); })();
}
before(async () => {
  await new Promise((r) => fake.listen(0, '127.0.0.1', r));
  SB = `http://127.0.0.1:${fake.address().port}`;
  site = `http://127.0.0.1:${20_000 + crypto.randomInt(20_000)}`;
  await boot();
  tokens = await connect();
  access = tokens.access_token;
  both();
});
after(() => { child.kill(); fake.close(); fake.closeAllConnections(); fs.rmSync(dir, { recursive: true, force: true }); });

test('sans accès, Claude apprend où se connecter', async () => {
  const r = await raw({ jsonrpc: '2.0', id: 1, method: 'tools/list' }, null);
  assert.equal(r.status, 401);
  const info = await (await fetch(/resource_metadata="([^"]+)"/.exec(r.headers.get('www-authenticate'))[1])).json();
  assert.equal(info.resource, `${site}/mcp`);
  const server = await (await fetch(`${info.authorization_servers[0]}/.well-known/oauth-authorization-server`)).json();
  assert.deepEqual(server.code_challenge_methods_supported, ['S256']);
});

test('aucun autre site ne peut recevoir l’accès', async () => {
  for (const uri of ['https://pirate.fr/api/mcp/auth_callback', 'https://claude.ai.pirate.fr/api/mcp/auth_callback', 'http://claude.ai/api/mcp/auth_callback', 'http://localhost@pirate.fr/callback', 'https://claude.ai/autre']) {
    assert.equal((await fetch(`${site}/p/claude?${new URLSearchParams({ response_type: 'code', redirect_uri: uri })}`, { redirect: 'manual' })).status, 400, uri);
    assert.equal((await fetch(`${site}/claude/register`, { method: 'POST', body: JSON.stringify({ redirect_uris: [uri] }) })).status, 400, uri);
  }
});

test('protocole : version, outils et carte', async () => {
  const hello = await rpc('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 't', version: '1' } });
  assert.equal(hello.protocolVersion, '2025-06-18');
  assert.equal((await raw({ jsonrpc: '2.0', method: 'notifications/initialized' })).status, 202);
  assert.equal((await fetch(`${site}/mcp`, { headers: { Authorization: `Bearer ${access}` } })).status, 405);
  const { tools } = await rpc('tools/list');
  for (const t of tools) { assert.match(t.name, /^[a-z_]{1,64}$/); assert.equal(t.inputSchema.type, 'object'); }
  assert.deepEqual(tools.find((t) => t.name === 'carte_lancer')._meta.ui.visibility, ['app']);
  assert.equal(tools.find((t) => t.name === 'supprimer_playlist').annotations.destructiveHint, true);
  for (const t of tools.filter((x) => !x.name.startsWith('carte_'))) assert.match(t._meta.ui.resourceUri || '', /^ui:/, `${t.name} a une carte`);
  const uri = tools.find((t) => t.name === 'lire')._meta.ui.resourceUri;
  assert.match((await rpc('resources/read', { uri: 'ui://mamusique/carte' })).contents[0].text, /^<!doctype html>/, 'une adresse déjà gardée par Claude marche encore');
  assert.match((await rpc('resources/read', { uri })).contents[0].text, /^<!doctype html>/);
  assert.equal((await tool('chercher', { texte: 'x', autre: 1 })).bad, true);
});

test('chercher, créer, modifier puis supprimer une playlist', async () => {
  assert.match((await tool('chercher', { texte: 'Tiësto' })).text, /Titre 1 · Tiësto.*\[id: t1\]/);
  const made = await tool('creer_playlist', { nom: 'Soirée calme', titres: ['t1', 't2', 't2', 'inconnu'] });
  assert.match(made.text, /2 titres \[id: p1\]\. Certains/);
  assert.equal(made.data.count, 2);
  assert.deepEqual(world.lists.get('p1').ids, ['t1', 't2']);
  await tool('modifier_playlist', { id: 'p1', nom: 'Soirée', ajouter: ['t2', 't5'], retirer: ['t1'] });
  assert.deepEqual(world.lists.get('p1'), { name: 'Soirée', ids: ['t2', 't5'] });
  assert.equal((await tool('supprimer_playlist', { id: 'p1', confirme: false })).bad, true);
  assert.equal(world.lists.size, 1);
  assert.match((await tool('supprimer_playlist', { id: 'p1', confirme: true })).text, /supprimée/);
  assert.equal(world.lists.size, 0);
});

test('la musique part sur le téléphone s’il parle du téléphone, sur le PC s’il parle du PC', async () => {
  for (const [mobile, id] of [[true, 'ph'], [false, 'pc']]) {
    both();
    const r = await tool('lire', { titres: ['t1', 't2'] });
    assert.deepEqual(playing(), [], 'rien ne part avant que la carte ne réponde');
    const started = await tool('carte_lancer', { ticket: r.data.ticket, mobile });
    assert.equal(started.data.device, id);
    assert.deepEqual(playing(), [id]);
    assert.deepEqual(world.devices.find((d) => d.id === id).state.queue.map((t) => t.id), ['t1', 't2']);
    // Conversation rouverte : rien ne repart.
    assert.equal((await tool('carte_lancer', { ticket: r.data.ticket, mobile })).data.old, true);
    await new Promise((ok) => setTimeout(ok, 900));
    assert.equal(world.cmds.length, 1);
  }
});

test('sans carte (Claude Code), la musique part sur le dernier appareil utilisé', async () => {
  both();
  world.devices[1].state.used = 9000;
  await tool('lire', { titres: ['t1'] });
  await new Promise((r) => setTimeout(r, 1200));
  assert.deepEqual(playing(), ['pc']);
});

test('son appareil fermé, la musique ne part pas ailleurs', async () => {
  both();
  world.devices = [world.devices[1]];
  const r = await tool('lire', { titres: ['t1'] }), no = await tool('carte_lancer', { ticket: r.data.ticket, mobile: true });
  assert.equal(no.bad, true);
  assert.match(no.text, /pas ouvert sur ton téléphone/);
  await new Promise((ok) => setTimeout(ok, 900));
  assert.deepEqual(world.cmds, []);
});

test('appareil nommé, pilotage, file et transfert', async () => {
  both();
  assert.match((await tool('lire', { titres: ['t1', 't2', 't3'], appareil: 'pc' })).text, /joue sur PC du salon/);
  assert.match((await tool('piloter', { action: 'suivant' })).text, /Fait.*Titre 2/);
  assert.match((await tool('piloter', { action: 'volume', valeur: 30 })).text, /Fait/);
  assert.equal(world.devices[1].state.volume, 0.3);
  assert.match((await tool('piloter', { action: 'minuteur', valeur: 20 })).text, /Fait/);
  await tool('file_attente', { action: 'ensuite', titres: ['t9'] });
  await new Promise((r) => setTimeout(r, 60));
  assert.deepEqual(world.devices[1].state.queue.map((t) => t.id), ['t1', 't2', 't9', 't3']);
  await tool('piloter', { action: 'transferer', appareil: 'telephone' });
  assert.deepEqual(playing(), ['ph']);
  assert.equal(world.devices[0].state.track.id, 't2');
  assert.match((await tool('lecture_en_cours')).text, /Galaxy S24.*joue « Titre 2 »/);
  assert.equal((await tool('piloter', { action: 'volume' })).bad, true);
  assert.deepEqual(world.published, { gone: true }, 'Claude ne se montre pas comme un appareil');
});

test('dit quand l’appareil n’a pas confirmé', async () => {
  both();
  world.deaf = true;
  assert.match((await tool('lire', { titres: ['t1'], appareil: 'pc' })).text, /pas encore confirmé/);
});

test('aimer, écarter et régler', async () => {
  await tool('noter', { type: 'titres', ids: ['t7'], avis: 'aime' });
  assert.ok(world.liked.has('t7'));
  await tool('noter', { type: 'titres', ids: ['t8'], avis: 'deteste' });
  assert.deepEqual(world.events.at(-1).track.id, 't8');
  assert.match((await tool('reglages', { duree_transition: 8, pause_recommandations: true })).text, /duree_transition : 8 .*pause_recommandations : true/s);
  assert.equal((await tool('reglages', { duree_transition: 99 })).bad, true);
});

test('chaque action donne de quoi dessiner sa carte', async () => {
  both();
  // « p1 », supprimée plus haut, reste masquée : la deuxième sert ici.
  for (const nom of ['Autre', 'À moi']) await tool('creer_playlist', { nom, titres: ['t1', 't2'] });
  await tool('lire', { titres: ['t1', 't2'], appareil: 'pc' });
  const id = [...world.lists.keys()].at(-1);
  for (const [name, args, view, seen] of [
    ['chercher', { texte: 'Avicii' }, 'search', /Titre/], ['ouvrir', { type: 'playlist', id }, 'playlist', /À moi/],
    ...['playlists', 'titres_likes', 'recents', 'radios_podcasts'].map((quoi) => ['bibliotheque', { quoi }, 'list', /./]),
    ['lecture_en_cours', {}, 'player', /Titre 1/], ['piloter', { action: 'volume', valeur: 40 }, 'player', /Volume à 40 %/], ['piloter', { action: 'pause' }, 'player', /Titre 1/],
    ['file_attente', { action: 'ajouter', titres: ['t9'] }, 'player', /« Titre 9 » ajouté à la file/],
    ['noter', { type: 'titres', ids: ['t5'], avis: 'aime' }, 'list', /Ajouté aux titres likés.*Titre 5/], ['noter', { type: 'titres', ids: ['t6'], avis: 'deteste' }, 'list', /plus recommandé.*Titre 6/],
    ['reglages', { duree_transition: 6 }, 'list', /"facts":\[\["Durée des transitions","6 s"\]\]/], ['reglages', {}, 'list', /Pseudo/],
    ['supprimer_playlist', { id, confirme: true }, 'list', /supprimée.*À moi/],
  ]) {
    const r = await tool(name, args), told = JSON.stringify(r.data);
    assert.equal(r.bad, false, `${name} : ${r.text}`);
    assert.equal(r.data?.view, view, name);
    assert.match(told, seen, name);
  }
});

test('une soirée : lancée, gérée, déplacée puis terminée', async () => {
  both();
  assert.match((await tool('soiree', { action: 'etat' })).text, /Aucune soirée/);
  assert.equal((await tool('soiree', { action: 'remplir' })).bad, true);
  const on = await tool('soiree', { action: 'demarrer', appareil: 'pc', titres: ['t1', 't2'] });
  assert.equal(on.bad, false, on.text);
  assert.match(on.text, /lancée sur PC du salon.*\/p\/abc/);
  assert.equal(on.data.url, `${site}/p/abc`);
  assert.ok(on.data.qr.path.startsWith('M'));
  assert.doesNotMatch(JSON.stringify(on), /secret-soiree/, 'le jeton de la soirée reste entre nous et l’appareil');
  assert.deepEqual(playing(), ['pc']);
  assert.deepEqual(world.published, { gone: true });
  assert.equal((await tool('soiree', { action: 'demarrer' })).bad, true);
  const pc = world.devices[1];
  pc.state.party.people = [{ id: 'g1', name: 'Léa', control: true, blocked: false }];
  pc.state.party.guests = 1;
  world.rev++;
  assert.match((await tool('soiree', { action: 'etat' })).text, /Léa · pilote \[id: g1\]/);
  assert.match((await tool('soiree', { action: 'invite', invite: 'g1', pilote: false })).text, /ne peut plus piloter/);
  assert.match((await tool('soiree', { action: 'invites_pilotent', pilote: false })).text, /ne pourront pas/);
  assert.match((await tool('soiree', { action: 'remplir' })).text, /suggestions sont ajoutées/);
  await tool('file_attente', { action: 'retirer', titres: ['t2'] });
  await new Promise((r) => setTimeout(r, 60));
  assert.deepEqual(pc.state.queue.map((t) => t.id), ['t1', 't20']);
  assert.match((await tool('piloter', { action: 'transferer', appareil: 'telephone' })).text, /continue sur Galaxy S24/);
  assert.deepEqual(playing(), ['ph']);
  assert.equal(pc.state.party, null);
  assert.equal(world.devices[0].state.party.code, 'abc');
  assert.match((await tool('soiree', { action: 'terminer' })).text, /terminée/);
  assert.equal(world.devices[0].state.party, null);
});

test('une soirée que l’appareil ne prend pas est refermée', async () => {
  both();
  world.deaf = true;
  const no = await tool('soiree', { action: 'demarrer', appareil: 'pc' });
  assert.equal(no.bad, true);
  assert.equal(world.closed, 'secret-soiree');
  world.deaf = false;
  world.taken = true;
  assert.match((await tool('soiree', { action: 'demarrer', appareil: 'pc' })).text, /déjà en cours/);
  world.taken = false;
});

test('écoutes d’un jour ou d’une soirée, à l’heure de Paris', async () => {
  const listen = (at, i, more) => ({ uid: crypto.randomUUID(), type: 'listen', at: Date.parse(at), device: 'pc', track: { id: `t${i}`, title: `Titre ${i}`, artist: 'Avicii' }, played: 60, duration: 200, end: 'done', ...more });
  world.events.push(listen('2026-12-01T20:31:00Z', 1), listen('2026-12-01T22:59:30Z', 2, { device: 'android', car: true }), listen('2026-12-02T08:01:00Z', 3));
  const day = await tool('bilan', { periode: '2026-12-01' });
  assert.match(day.text, /21 h 30 · Titre 1 .*PC.*23 h 58 · Titre 2 .*voiture/s);
  assert.doesNotMatch(day.text, /Titre 3/);
  const night = await tool('ecoutes', { depuis: '2026-12-01T22:00', jusqua: '2026-12-02T03:00' });
  assert.match(night.text, /: 1, 1 min/);
  assert.equal(night.data.rows[0].title, 'Titre 2');
  assert.equal((await tool('ecoutes', { depuis: '2026-13-45' })).bad, true);
  assert.equal((await tool('ecoutes')).bad, false);
  assert.equal((await tool('bilan', { periode: '2026-11' })).data.title, 'Novembre');
});

test('mix, playlists prêtes, apparence, file, infos et radios', async () => {
  both();
  assert.match((await tool('bibliotheque', { quoi: 'pour_toi' })).text, /mix du jour · 1 titre .*Découvertes/s, 'un titre écarté n’y est pas');
  assert.match((await tool('bibliotheque', { quoi: 'playlists_pretes' })).text, /Mode relax.*id: relax/);
  for (const quoi of ['ecartes', 'a_reprendre', 'nouveautes']) assert.equal((await tool('bibliotheque', { quoi })).bad, false, quoi);
  await tool('noter', { type: 'titres', ids: ['t8'], avis: 'pardonne' });
  assert.match((await tool('ouvrir', { type: 'mix_du_jour' })).text, /2 titres/);
  assert.match((await tool('lire', { type: 'semaine', id: 'decouvertes', appareil: 'pc' })).text, /Titre 2.*joue sur PC/);
  await tool('lire', { titres: ['t1', 't2', 't3', 't4'], appareil: 'pc' });
  const queue = async () => { await new Promise((r) => setTimeout(r, 60)); return world.devices[1].state.queue.map((t) => t.id); };
  await tool('file_attente', { action: 'deplacer', titres: ['t4'], avant: 't2' });
  assert.deepEqual(await queue(), ['t1', 't4', 't2', 't3']);
  assert.match((await tool('file_attente', { action: 'aller', titres: ['t2'] })).text, /Titre 2 » de Avicii joue/);
  await tool('file_attente', { action: 'vider' });
  assert.deepEqual(await queue(), ['t1', 't4', 't2']);
  assert.equal((await tool('file_attente', { action: 'retirer', titres: ['t29'] })).bad, true);
  const id = [...world.lists.keys()].at(-1) || (await tool('creer_playlist', { nom: 'X', titres: ['t1'] })).data.what.id;
  world.lists.set('p9', { name: 'Route', ids: ['t1'] });
  assert.ok(id);
  assert.equal((await tool('personnaliser_playlist', { id: 'p9', couleur: 'rouge', motif: 'disque', transition: 'dj' })).bad, false);
  await tool('personnaliser_playlist', { id: 'p9', description: 'Pour rouler' });
  const look = world.events.findLast((e) => e.type === 'playlist').settings;
  assert.deepEqual([look.color, look.cover.kind, look.cover.motif, look.transition, look.description], ['#983A3A', 'drawn', 'disque', 'dj', 'Pour rouler'], 'le reste de l’apparence ne change pas');
  assert.match((await tool('infos_titre', { id: 't1' })).text, /Style : Trance.*28 octobre 2011/s);
});

test('les pochettes : seulement les adresses signées', async () => {
  const { data } = await tool('chercher', { texte: 'Tiësto' });
  assert.ok(data.tracks[0].image.startsWith(`${site}/claude/cover?`));
  assert.equal((await fetch(data.tracks[0].image.replace('img.exemple', 'pirate'))).status, 403);
});

test('réglages : état, dernières actions, et accès gardé chiffré après un redémarrage', async () => {
  const mine = { headers: { Authorization: `Bearer ${[...world.sbValid].at(-1)}` } };
  assert.equal((await fetch(`${site}/claude/status`, { headers: { Authorization: 'Bearer faux' } })).status, 401);
  const s = await (await fetch(`${site}/claude/status`, mine)).json();
  assert.equal(s.connected, true);
  assert.equal(s.actions.length, 5);
  child.kill();
  await new Promise((r) => child.on('exit', r));
  assert.doesNotMatch(fs.readFileSync(path.join(dir, 'claude/access'), 'latin1'), /sbr|sba|Titre/);
  await boot();
  assert.equal((await tool('lecture_en_cours')).bad, false);
  // Jeton SB'Music périmé : renouvelé une seule fois, même pour plusieurs demandes à la fois.
  world.sbValid.clear();
  world.refreshed = 0;
  const all = await Promise.all([1, 2, 3].map(() => tool('chercher', { texte: 'Avicii' })));
  assert.ok(all.every((r) => !r.bad));
  assert.equal(world.refreshed, 1);
});

test('renouveler puis couper l’accès', async () => {
  const next = await (await form(`${site}/claude/token`, { grant_type: 'refresh_token', refresh_token: tokens.refresh_token })).json();
  access = next.access_token;
  assert.equal((await tool('lecture_en_cours')).bad, false);
  assert.equal((await form(`${site}/claude/token`, { grant_type: 'refresh_token', refresh_token: 'faux' })).status, 400);
  const r = await fetch(`${site}/claude/status`, { method: 'DELETE', headers: { Authorization: `Bearer ${[...world.sbValid].at(-1)}` } });
  assert.equal((await r.json()).connected, false);
  assert.equal((await raw({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 401);
});
