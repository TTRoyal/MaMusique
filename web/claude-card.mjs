// La carte affichée dans la conversation avec Claude (norme MCP Apps) : lecteur, playlist, recherche ou liste de ce qui a été fait.
// Une page seule, dans un cadre isolé : elle ne parle qu'à Claude, qui appelle nos outils pour elle.
import { SITE } from './claude-auth.mjs';
import { ICONS } from './public/js/icons.js';

const used = Object.fromEntries(['play', 'pause', 'next', 'prev', 'heart', 'heartO', 'add', 'check', 'share', 'note', 'star', 'queue', 'album', 'remove', 'trash', 'tune', 'person'].map((k) => [k, ICONS[k]]));
used.android = '<path d="M16 1H8C6.34 1 5 2.34 5 4v16c0 1.66 1.34 3 3 3h8c1.66 0 3-1.34 3-3V4c0-1.66-1.34-3-3-3zm-2.5 20h-3c-.28 0-.5-.22-.5-.5s.22-.5.5-.5h3c.28 0 .5.22.5.5s-.22.5-.5.5zM17 18H7V4h10v14z"/>';
used.pc = '<path d="M20 3H4c-1.1 0-2 .9-2 2v11c0 1.1.9 2 2 2h5v1c0 .55-.45 1-1 1s-1 .45-1 1h10c0-.55-.45-1-1-1s-1-.45-1-1v-1h5c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2zm0 13H4V5h16v11z"/>';
used.web = '<path d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm6.9 6h-2.95a15.65 15.65 0 0 0-1.38-3.56A8.03 8.03 0 0 1 18.9 8zM12 4.04c.83 1.2 1.48 2.53 1.91 3.96h-3.82c.43-1.43 1.08-2.76 1.91-3.96zM4.26 14a8.2 8.2 0 0 1 0-4h3.38a16.5 16.5 0 0 0 0 4H4.26zm.82 2h2.95c.32 1.25.78 2.45 1.38 3.56A7.99 7.99 0 0 1 5.08 16zm2.95-8H5.08a7.99 7.99 0 0 1 4.33-3.56A15.65 15.65 0 0 0 8.03 8zM12 19.96A14.1 14.1 0 0 1 10.09 16h3.82A14.1 14.1 0 0 1 12 19.96zM14.34 14H9.66a14.7 14.7 0 0 1 0-4h4.68a14.7 14.7 0 0 1 0 4zm.25 5.56c.6-1.11 1.06-2.31 1.38-3.56h2.95a8.03 8.03 0 0 1-4.33 3.56zM16.36 14a16.5 16.5 0 0 0 0-4h3.38a8.2 8.2 0 0 1 0 4h-3.38z"/>';

export const CARD_HTML = `<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>MaMusique</title>
<!-- Sans ceci, le navigateur peint les coins en blanc quand Claude est en thème sombre. -->
<meta name="color-scheme" content="light dark">
<style>
@font-face { font-family: Manrope; src: url(${SITE}/claude/manrope.woff2) format('woff2'); font-weight: 200 800; font-display: swap; }
* { box-sizing: border-box; }
html, body { margin: 0; background: transparent; }
body { font: 500 14px/1.35 Manrope, system-ui, sans-serif; color: #F2F6FF; -webkit-text-size-adjust: 100%; }
#card { background: #151C28; border: 1px solid #22304A; border-radius: 20px; padding: 16px; overflow: hidden; }
#card:empty { display: none; }
h1 { margin: 0; font-size: 18px; font-weight: 800; line-height: 1.3; }
button { font: inherit; color: inherit; border: 0; background: transparent; padding: 0; cursor: pointer; display: flex; align-items: center; justify-content: center; }
button:focus-visible { outline: 2px solid #F2F6FF; outline-offset: -2px; }
button:disabled { opacity: .55; cursor: default; }
svg { width: 20px; height: 20px; fill: currentColor; flex: none; }
.muted { color: #A7B4CC; }
.cut { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.head { display: flex; align-items: center; gap: 16px; }
.head > div { flex: 1; min-width: 0; }
.art { flex: none; width: 40px; height: 40px; border-radius: 8px; background: #22304A center / cover; color: #5AB8FF; display: flex; align-items: center; justify-content: center; overflow: hidden; }
.art.big { width: 84px; height: 84px; border-radius: 14px; }
.art.big svg { width: 34px; height: 34px; }
.mosaic { display: grid; grid-template-columns: 1fr 1fr; }
.mosaic span { background: center / cover; height: 42px; }
.rows { margin-top: 12px; }
.row { display: flex; align-items: center; gap: 12px; min-height: 56px; }
.row > div { flex: 1; min-width: 0; }
.row b { display: block; font-weight: 700; }
.row small { display: block; margin-top: 2px; font-size: 13px; }
.time { font-size: 13px; font-variant-numeric: tabular-nums; }
.round { flex: none; width: 44px; height: 44px; border-radius: 22px; }
.more { padding: 6px 0 14px; font-size: 13px; }
.more:last-child { padding-bottom: 0; }
.actions { display: flex; gap: 10px; margin-top: 4px; }
.actions button { flex: 1; height: 44px; border-radius: 14px; background: #22304A; font-weight: 700; gap: 8px; }
.actions .main, .main { background: #5AB8FF; color: #07111D; }
.bar { height: 6px; margin: 16px 0 8px; border-radius: 3px; background: #2B4A7A; overflow: hidden; }
.bar i { display: block; height: 6px; border-radius: 3px; background: #5AB8FF; }
.ctl { display: flex; align-items: center; }
.ctl > span { width: 44px; font-size: 12px; }
.ctl > span:last-child { text-align: right; }
.ctl > div { flex: 1; display: flex; align-items: center; justify-content: center; gap: 12px; }
.ctl .main { width: 52px; height: 52px; border-radius: 18px; }
.ctl .main svg { width: 26px; height: 26px; }
.on { color: #5AB8FF; }
.devices { display: flex; gap: 6px; margin-top: 14px; padding: 4px; border-radius: 16px; background: #0B1018; }
.devices button { flex: 1 1 auto; min-width: 0; height: 44px; padding: 0 6px; border-radius: 12px; font-size: 13px; font-weight: 700; gap: 7px; }
.devices button[aria-pressed=true] { background: #2B4A7A; }
h1 + .muted { overflow-wrap: anywhere; }
.stats { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin-top: 14px; }
.stats b { display: block; font-size: 18px; font-weight: 800; }
.stats small { font-size: 13px; }
.fact { display: flex; justify-content: space-between; gap: 16px; padding: 10px 0; }
.fact b { font-weight: 700; text-align: right; overflow-wrap: anywhere; }
.rows + .actions { margin-top: 12px; }
.qr { flex: none; width: 132px; height: 132px; padding: 0; border-radius: 14px; background: #FFF; }
.party { align-items: flex-start; }
.party h1 { margin-top: 4px; }
.party small { display: block; margin-top: 8px; font-size: 13px; overflow-wrap: anywhere; }
.note { margin: 12px 0 0; font-size: 13px; }
</style>
</head>
<body>
<main id="card"></main>
<script>
'use strict';
const ICONS = ${JSON.stringify(used)};
const card = document.getElementById('card');
let host = {}, view = null, seenAt = 0, note = '', busy = false, liked = null, likedFor = '', watchUntil = 0;

/* Échanges avec Claude */
let last = 0;
const waiting = new Map();
const post = (m) => parent.postMessage({ jsonrpc: '2.0', ...m }, '*');
const ask = (method, params) => new Promise((ok, no) => { const id = ++last; waiting.set(id, [ok, no]); post({ id, method, params }); });
addEventListener('message', (e) => {
  const m = e.data;
  if (e.source !== parent || !m || m.jsonrpc !== '2.0') return;
  if (!m.method) {
    const w = waiting.get(m.id);
    waiting.delete(m.id);
    if (w) m.error ? w[1](new Error(m.error.message)) : w[0](m.result);
  } else if (m.method === 'ui/notifications/tool-result') ready.then(() => receive(m.params));
  else if (m.method === 'ui/notifications/host-context-changed') { Object.assign(host, m.params); theme(); }
  else if (m.id !== undefined) post({ id: m.id, result: {} });
});
async function tool(name, args) {
  const r = await ask('tools/call', { name, arguments: args });
  if (r.isError) throw new Error((r.content && r.content[0] && r.content[0].text) || 'Ça n’a pas marché, réessaie.');
  return r;
}
const mobile = () => host.platform === 'mobile' || /Mobi|Android|iPhone|iPad/.test((host.userAgent || '') + navigator.userAgent);

/* Dessin */
const el = (tag, cls, ...kids) => { const x = document.createElement(tag); if (cls) x.className = cls; x.append(...kids.filter((k) => k !== null && k !== false)); return x; };
const icon = (k) => { const t = document.createElement('template'); t.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true">' + ICONS[k] + '</svg>'; return t.content.firstChild; };
const clock = (s) => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0');
const picture = (x, url) => { if (url) x.style.backgroundImage = 'url("' + new URL(url).href.replace(/["()]/g, escape) + '")'; return x; };
const art = (t, big) => picture(el('span', 'art' + (big ? ' big' : ''), t.image ? null : icon('note')), t.image);
const button = (label, cls, kids, act) => { const b = el('button', cls, ...kids); b.type = 'button'; b.setAttribute('aria-label', label); b.disabled = busy; b.addEventListener('click', act); return b; };
const row = (t, ...right) => el('div', 'row', art(t), el('div', '', el('b', 'cut', t.title), el('small', 'cut muted', t.artist)), ...right);

const position = () => { const p = view.position + (view.playing ? (Date.now() - seenAt) / 1000 : 0); return view.track.duration ? Math.min(p, view.track.duration) : p; };

function playlist() {
  const pics = view.tracks.map((t) => t.image).filter(Boolean);
  const pic = pics.length === 4 ? el('span', 'art big mosaic', ...pics.map((p) => picture(el('span'), p))) : art({ image: pics[0] }, true);
  const rest = view.count - view.tracks.length;
  return [
    el('div', 'head', pic, el('div', '', el('h1', '', view.name), el('div', 'muted', view.about))),
    el('div', 'rows', ...view.tracks.map((t) => row(t, el('span', 'time muted', t.duration ? clock(t.duration) : '')))),
    el('div', 'more muted', rest > 0 ? 'et ' + rest + (rest > 1 ? ' autres titres' : ' autre titre') : ''),
    el('div', 'actions', view.count > 0 && button('Lire ' + view.name, 'main', [icon('play'), 'Lire'], () => start(view.what)),
      open()),
  ];
}
function search() {
  return view.tracks.map((t) => row(t,
    button('Lire ' + t.title, 'round', [icon('play')], () => start({ type: 'titres', titres: [t.id] })),
    button('Demander à Claude d’ajouter ' + t.title + ' à une playlist', 'round', [icon('add')], () => ask('ui/message', { role: 'user', content: [{ type: 'text', text: 'Ajoute « ' + t.title + ' » de ' + t.artist + ' à ma playlist.' }] }).catch(() => say('Demande à Claude de l’ajouter.')))));
}
const open = () => button('Ouvrir dans MaMusique', '', [icon('share'), 'Ouvrir'], () => ask('ui/open-link', { url: view.url }).catch(() => say('Claude n’a pas pu ouvrir le site.')));
function list() {
  return [
    el('div', 'head', el('span', 'art', icon(view.icon)), el('div', '', el('h1', '', view.title), view.about && el('div', 'muted', view.about))),
    view.stats && view.stats.length > 0 && el('div', 'stats', ...view.stats.map(([v, l]) => el('div', '', el('b', '', v), el('small', 'muted', l)))),
    view.facts && el('div', 'rows', ...view.facts.map(([k, v]) => el('div', 'fact', el('span', 'muted', k), el('b', '', String(v))))),
    view.rows.length > 0 && el('div', 'rows', ...view.rows.map((t) => row(t, el('span', 'time muted', t.right || (t.duration ? clock(t.duration) : '')), t.what && button('Lire ' + t.title, 'round', [icon('play')], () => start(t.what))))),
    view.more > 0 && el('div', 'more muted', 'et ' + view.more + (view.more > 1 ? ' autres' : ' autre')),
    view.url && el('div', 'actions', open()),
  ].filter(Boolean);
}
function party() {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), path = document.createElementNS(svg.namespaceURI, 'path'), n = Number(view.qr.size);
  svg.setAttribute('viewBox', '0 0 ' + n + ' ' + n);
  svg.setAttribute('class', 'qr');
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', 'QR code de la soirée');
  svg.setAttribute('shape-rendering', 'crispEdges');
  path.setAttribute('fill', '#07111D');
  path.setAttribute('d', view.qr.path);
  svg.append(path);
  const here = view.guests ? view.guests + (view.guests > 1 ? ' invités' : ' invité') : 'Personne pour l’instant';
  return [
    el('div', 'head party', svg, el('div', '', el('h1', '', 'Soirée en cours'), el('div', 'muted', here + ' · ' + view.device), el('small', 'muted', view.url.replace('https://', '')))),
    view.people.length > 0 && el('div', 'rows', ...view.people.map((p) => el('div', 'fact', el('span', 'cut', p.name), el('b', 'muted', p.blocked ? 'Retiré' : p.control ? 'Peut piloter' : 'Ajoute seulement')))),
    el('div', 'actions', button('Ajouter des suggestions à la file', 'main', [icon('add'), 'Remplir'], () => run(() => tool('soiree', { action: 'remplir' }))), open()),
  ].filter(Boolean);
}
function player() {
  const t = view.track;
  if (!t) return [el('div', 'muted', 'Rien ne joue en ce moment.')];
  const music = !/^(radio|podcast):/.test(t.id), live = /^radio:/.test(t.id), can = !!view.device;
  // Rien n'a démarré (app fermée) : le bouton Lecture réessaie.
  const again = () => start({ type: 'titres', titres: [t.id] });
  const act = (label, k, cls, action) => { const b = button(label, cls, [icon(k)], () => (can ? drive({ action }) : again())); if (!can && action !== 'lecture') b.disabled = true; return b; };
  const bar = el('i');
  bar.id = 'fill';
  const now = el('span', 'time muted');
  now.id = 'now';
  const heart = music && liked !== null && button('J’aime', 'round' + (liked ? ' on' : ''), [icon(liked ? 'heart' : 'heartO')], like);
  if (heart) { heart.style.alignSelf = 'flex-start'; heart.setAttribute('aria-pressed', liked); }
  return [
    el('div', 'head', art(t, true), el('div', '', el('h1', 'cut', t.title), el('div', 'muted cut', t.artist)), heart || null),
    live ? null : el('div', 'bar', bar),
    el('div', 'ctl', now, el('div', '', act('Titre précédent', 'prev', 'round', 'precedent'), act(view.playing ? 'Pause' : 'Lecture', view.playing ? 'pause' : 'play', 'main', view.playing ? 'pause' : 'lecture'), act('Titre suivant', 'next', 'round', 'suivant')), el('span', 'time muted', live ? 'Direct' : t.duration ? clock(t.duration) : '')),
    view.devices.length > 0 && devices(),
  ].filter(Boolean);
}
function devices() {
  const box = el('div', 'devices', ...view.devices.slice(0, 4).map((d) => {
    const b = button('Écouter sur ' + d.full, '', [icon(ICONS[d.kind] ? d.kind : 'web'), el('span', 'cut', d.name)], () => d.id !== view.device && drive({ action: 'transferer', appareil: d.id }));
    b.setAttribute('aria-pressed', d.id === view.device);
    return b;
  }));
  box.setAttribute('role', 'group');
  box.setAttribute('aria-label', 'Appareil qui joue');
  return box;
}
function draw() {
  if (!view) return;
  const line = note && el('p', 'note muted', note);
  if (line) line.setAttribute('role', 'status');
  card.replaceChildren(...{ playlist, search, player, list, party }[view.view](), ...(line ? [line] : []));
  tick();
  size();
}
function tick() {
  const fill = document.getElementById('fill'), now = document.getElementById('now');
  if (!now || !view.track) return;
  const p = position();
  now.textContent = clock(p);
  if (fill) fill.style.width = (view.track.duration ? Math.min(100, p / view.track.duration * 100) : 0) + '%';
}
let tall = 0;
function size() {
  const h = Math.ceil(document.documentElement.getBoundingClientRect().height);
  if (h !== tall) { tall = h; post({ method: 'ui/notifications/size-changed', params: { width: Math.ceil(innerWidth), height: h } }); }
}
const say = (text) => { note = text; draw(); };

/* Actions */
function show(data) {
  if (!data || !data.view) return;
  view = data;
  seenAt = Date.now();
  if (view.view === 'player') {
    const id = view.track ? view.track.id : '';
    if (typeof data.liked === 'boolean') { liked = data.liked; likedFor = id; } else if (id !== likedFor) liked = null;
  }
  draw();
}
async function run(work) {
  if (busy) return;
  busy = true;
  note = '';
  draw();
  try {
    const r = await work();
    busy = false;
    if (r && r.structuredContent) {
      show(r.structuredContent);
      if (r.structuredContent.done) say(r.structuredContent.done);
      if (view.view === 'player' && !view.playing && /confirmé/.test(r.content[0].text)) say(r.content[0].text);
    }
  } catch (e) { busy = false; if (!view.device) view.playing = false; say(e.message); }
  watch();
}
const start = (what) => run(() => tool('carte_lancer', { ...what, mobile: mobile() }));
const drive = (what) => run(() => tool('piloter', view.device && !what.appareil ? { ...what, appareil: view.device } : what));
const like = () => run(async () => { await tool('noter', { type: 'titres', ids: [view.track.id], avis: liked ? 'retire' : 'aime' }); liked = !liked; });

async function refresh() {
  if (busy || document.hidden || !view || view.view !== 'player') return;
  try {
    const r = await tool('carte_etat', liked === null ? { aime: true } : {});
    if (busy) return;
    const d = r.structuredContent;
    if (d && d.track) {
      const other = d.track.id !== likedFor;
      show(d);
      if (other && liked === null) setTimeout(refresh, 300);
    }
  } catch { /* la prochaine fois */ }
}
/** Suit la lecture pendant cinq minutes après la dernière action, puis laisse Claude tranquille. */
function watch() { if (view && view.view === 'player' && (view.device || !view.track)) { watchUntil = Date.now() + 300000; refresh(); } }
setInterval(() => { if (view && view.view === 'player' && view.playing) tick(); }, 1000);
setInterval(() => { if (Date.now() < watchUntil) refresh(); }, 10000);
document.addEventListener('visibilitychange', () => { if (!document.hidden && Date.now() < watchUntil) refresh(); });

function receive(r) {
  const data = r && r.structuredContent;
  if (r && r.isError) show({ view: 'list', icon: 'remove', title: 'Ça n’a pas marché', about: (r.content && r.content[0] && r.content[0].text) || '', rows: [] });
  if (!data || !data.view) { size(); return; }
  note = data.done || '';
  show(data);
  if (data.ticket) run(() => tool('carte_lancer', { ticket: data.ticket, mobile: mobile() }));
  else watch();
}
const theme = () => { if (/^(light|dark)$/.test(host.theme)) document.documentElement.style.colorScheme = host.theme; };
const ready = ask('ui/initialize', { protocolVersion: '2026-01-26', appCapabilities: { availableDisplayModes: ['inline'] }, appInfo: { name: 'MaMusique', version: '1.0.0' }, clientInfo: { name: 'MaMusique', version: '1.0.0' } })
  .then((r) => { host = (r && r.hostContext) || {}; theme(); post({ method: 'ui/notifications/initialized', params: {} }); });
ready.catch(() => {});
new ResizeObserver(size).observe(document.documentElement);
</script>
</body>
</html>`;
