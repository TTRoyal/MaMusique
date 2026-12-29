// Cadre de l'app : navigation, page affichée, mini-lecteur, panneau « En cours », lecteur plein écran.
import { accountMenu, meButton } from './account.js';
import * as api from './api.js';
import * as auth from './auth.js';
import * as bilan from './bilan.js';
import * as cuts from './cuts.js';
import * as decks from './decks.js';
import * as devices from './devices.js';
import { PODCASTS } from './homerows.js';
import * as homerows from './homerows-ui.js';
import * as likes from './likes.js';
import * as log from './log.js';
import * as lyrics from './lyricsview.js';
import * as mix from './mix.js';
import * as onair from './onair.js';
import { outage } from './outage.js';
import { cover, outagePage, tick } from './outage-ui.js';
import * as pages from './pages.js';
import * as party from './party-ui.js';
import * as player from './deck.js';
import * as looks from './playlists.js';
import { markSleep, sleepButton, sleepMenu } from './sleep-ui.js';
import { face, faceStyle } from './profile.js';
import { knownText, outText, releasedOn, want } from './released.js';
import * as quotaUi from './quota-ui.js';
import * as shared from './shared.js';
import { settings } from './store.js';
import {
  $, HEADER, art, artColor, artistLinks, artistRoute, avatar, empty, fail, fitText, html, icon, linkRow, menu, menuItem, onWide, pcTint, seedOf,
  sheet, skeleton, styled, time, titles, toast, wide,
} from './ui.js';
import { tabIcon } from './tab-icons.js';
import { waveBar } from './wave.js';

const TABS = [['', 'home', 'Accueil'], ['search', 'search', 'Recherche'], ['radios', 'radio', 'Radios'], ['podcasts', 'podcast', 'Podcasts'], ['library', 'library', 'Bibliothèque']];
const FRESH = 60_000;
const cache = new Map();
const scrolls = new Map();
let ctx = null;
let page = null;

const nav = (cls, tabs = TABS, draw = icon) => html`<nav class="${cls}" aria-label="Navigation">${tabs.map(([r, i, l]) => html`<a href="#/${r}" data-tab="${r}">${draw(i)}<span>${l}</span></a>`)}</nav>`;
const controls = html`
  <button class="ib" data-p="shuffle" aria-label="Lecture aléatoire">${icon('shuffle')}</button>
  <button class="ib big" data-p="previous" aria-label="Précédent">${icon('prev')}</button>
  <button class="go" data-p="toggle" aria-label="Lecture">${icon('play', 'p')}${icon('pause', 'q')}<i class="spin"></i></button>
  <button class="ib big" data-p="next" aria-label="Suivant">${icon('next')}</button>
  <button class="ib" data-p="repeat" aria-label="Répéter">${icon('repeat', 'r')}${icon('repeatOne', 'r1')}</button>`;
// Comme l'app PC : « Je n'aime pas », le cœur, puis l'ajout à une playlist, à côté du titre.
const likesButtons = html`<span class="likes"><button class="ib" data-p="dislike" title="Je n’aime pas" aria-label="Je n’aime pas">${icon('downO', 'off')}${icon('down', 'onn')}</button><button class="ib" data-p="like" aria-label="Aimer">${icon('heartO', 'off')}${icon('heart', 'onn')}</button><button class="ib" data-p="add" title="Ajouter à une playlist" aria-label="Ajouter à une playlist">${icon('playlistAdd')}</button></span>`;
const volumeIcons = html`${icon('volume', 'loud')}${icon('volumeLow', 'low')}${icon('mute', 'none')}`;
const thumbs = html`
  <button class="ib" data-p="add" title="Ajouter à une playlist" aria-label="Ajouter à une playlist">${icon('playlistAdd')}</button>
  <button class="ib" data-p="dislike" aria-label="Je n’aime pas">${icon('downO', 'off')}${icon('down', 'onn')}</button>
  <button class="ib" data-p="like" aria-label="Aimer">${icon('heartO', 'off')}${icon('heart', 'onn')}</button>`;

export function mount(root) {
  root.innerHTML = html`
    <div class="shell">
      <aside class="side"><div class="panel"><a class="logo" href="#/"><img src="/icons/logo.svg" alt=""><span>MaMusique</span></a>${nav('menu', [...TABS.slice(0, -1), party.TAB, bilan.TAB, TABS.at(-1)])}</div><div class="panel lib" id="lib">${skeleton(4)}</div></aside>
      <div class="mainbox panel">
        <header class="topbar"><button class="disc" data-act="goback" aria-label="Page précédente">${icon('back')}</button><button class="disc" data-act="goforward" aria-label="Page suivante">${icon('forward')}</button>
          <label class="find">${icon('search')}<input type="search" id="topq" placeholder="Artistes, titres, albums…" aria-label="Rechercher" autocomplete="off" autocapitalize="off" spellcheck="false"><button class="wipe" type="button" data-act="wipesearch" aria-label="Effacer">${icon('close')}</button></label>
          ${quotaUi.badge()}<button class="me" data-act="account" aria-label="Ton compte et réglages"></button></header>
        <main id="page" tabindex="-1"></main>
      </div>
      <aside class="now panel" id="now" aria-label="En cours"></aside>
      <div class="dock" id="dock">
      ${party.banner}
      <footer class="bar" id="bar" hidden>
        <div class="cur"><button class="hit" data-p="open" aria-label="Ouvrir le lecteur"></button><span data-f="art"></span><span class="txt"><b data-f="title" data-p="open" title="Ouvrir le lecteur"></b><small data-f="artist"></small></span>${likesButtons}</div>
        <button class="go mini" data-p="toggle" aria-label="Lecture">${icon('play', 'p')}${icon('pause', 'q')}<i class="spin"></i></button>
        <div class="mid"><div class="ctl">${controls}</div><div class="line"><span data-f="pos"></span><input type="range" min="0" max="1000" value="0" data-f="range" aria-label="Position dans le titre"><span data-f="dur"></span></div></div>
        <div class="end"><button class="ib gone" data-p="openlyrics" aria-label="Paroles" title="Paroles">${icon('lyrics')}</button>${sleepButton}<button class="ib" data-p="panel" title="File d’attente" aria-label="File d’attente">${icon('queue')}</button><button class="ib" data-p="expand" title="Lecteur plein écran" aria-label="Lecteur plein écran">${icon('expand')}</button>
          <button class="ib" data-p="mute" title="Couper le son" aria-label="Couper le son">${volumeIcons}</button><input type="range" min="0" max="100" data-f="volume" aria-label="Volume"></div>
        <span class="thin"><i data-f="thin"></i></span>
      </footer>
      ${nav('tabs', TABS, tabIcon)}
      </div>
    </div>
    <div class="full" id="full" role="dialog" aria-modal="true" aria-label="Lecteur" hidden></div>`;
  $('#full').innerHTML = html`
    <header><button class="ib" data-p="close" aria-label="Réduire">${icon('collapse')}</button><p><small data-f="from"></small><b data-f="source"></b></p>${sleepButton}<button class="ib" data-p="queue" aria-label="File d’attente">${icon('queue')}</button>
      <div class="sound"><span class="slide"><input type="range" min="0" max="100" data-f="volume" aria-label="Volume"><output data-f="loudness"></output></span><button class="ib" data-p="mute" aria-label="Couper le son">${volumeIcons}</button></div></header>
    <div class="cover"><div class="pic" data-f="cover"></div><div class="stag"><span data-f="style"></span></div><div class="lyrics" id="lyrics" role="region" aria-label="Paroles" tabindex="0"></div></div>
    <div class="side2">
      <div class="name"><span class="txt"><b data-f="title"></b><span class="by"><small data-f="artist"></small><small class="out" data-f="released"></small></span><small class="quality" data-f="quality" title="Qualité du flux"></small></span>${thumbs}</div>
      <div class="wave" role="slider" tabindex="0" aria-label="Position dans le titre" aria-valuemin="0"><canvas></canvas></div>
      <div class="times"><span data-f="pos"></span><span data-f="dur"></span></div>
      <div class="ctl">${controls}</div>
      <p class="err" data-f="error" role="alert"></p>
      <div class="foot"><button class="nextup" data-p="queue" data-f="nextup"></button><button class="words-on gone" data-p="lyrics">${icon('lyrics')}Paroles</button></div>
      <section class="queue panel" data-f="queue"></section>
    </div>`;

  addEventListener('hashchange', show);
  addEventListener('popstate', () => { fullscreen(!!history.state?.full); if (location.hash !== shownHash) show(); });
  root.addEventListener('click', onClick);
  root.addEventListener('contextmenu', onRightClick);
  root.addEventListener('wheel', onWheel, { passive: true });
  root.addEventListener('pointerdown', dragQueue);
  root.addEventListener('input', onInput);
  $('#topq').addEventListener('focus', () => { if (page?.key !== 'search') location.hash = '#/search'; });
  addEventListener('resize', fit);
  // Sur téléphone, la page passe derrière le mini-lecteur et les onglets : on lui dit leur hauteur.
  new ResizeObserver(([e]) => document.body.style.setProperty('--dock', `${Math.round(e.borderBoxSize[0].blockSize)}px`)).observe($('#dock'));
  document.addEventListener('fullscreenchange', () => { if (!document.fullscreenElement && filled) { filled = false; if (!$('#full').hidden) playerAction('close'); } });
  document.addEventListener('keydown', onKey);
  $('#page').addEventListener('scroll', (e) => { if (shownHash !== null) scrolls.set(shownHash, e.target.scrollTop); }, { passive: true });
  swipeDown($('#full'));
  player.subscribe(render);
  party.mount();
  lyrics.mount();
  decks.mount();
  setInterval(clock, 500);
  log.onChange((type) => {
    if (type === 'hide' || type === 'follow') { stale('library', 'home'); sideLibrary(true); }
    if (type === 'station' || type === 'show' || (type === 'listen' && ['home', 'recent'].includes(page?.key))) redraw();
    if (type === 'episode' && location.hash.startsWith('#/podcast')) redraw();
    if (type === 'search' && page?.key === 'search') redraw();
    if (type === 'playlist') looks.changed();
    render();
  });
  shared.onReceive((key) => {
    if (key === 'show_quota') quotaUi.refresh();
    if (key === 'show_audio_quality') quality(player.current());
    if (key === PODCASTS) looks.changed();
    if (key.startsWith('profile_')) profileChanged();
  });
  looks.onLook(() => { redraw(); sideLibrary(); tint(player.current()); });
  likes.onLikes(() => { marks(); sideLibrary(); });
  onWide(() => { drawnTrack = drawnQueue = undefined; cache.clear(); $('#page').innerHTML = ''; show(); sideLibrary(); render(); });
  outage.onChange((back) => {
    cover(player.state.playing);
    if (back.length) refreshAll(); else if (!outage.trying) redraw();
    tick();
  });
  setInterval(() => { if (outage.any()) { cover(player.state.playing); tick(); } }, 1000);
  document.fonts?.ready.then(fit);
  topFace();
  show();
  sideLibrary(true);
  render();
}

/* ---------- Pages ---------- */

let shownHash = null;
const stale = (...keys) => {
  for (const k of keys) { const c = cache.get(k); if (c) c.at = 0; }
  if (keys.includes('library')) sideLibrary(true);
};

/** Pastille du haut (grand écran). */
let shownFace = '';
function topFace() {
  const inner = String(face(me)), style = faceStyle();
  if (shownFace === style + inner) return;
  shownFace = style + inner;
  $('.topbar .me').innerHTML = inner;
  $('.topbar .me').setAttribute('style', style);
}
/** Pseudo, photo ou couleur changés, ici ou sur un autre appareil. */
function profileChanged() {
  topFace();
  // Le bilan porte le pseudo : il sera relu.
  stale(...[...cache.keys()].filter((k) => k.startsWith('bilan')));
  if (page?.key === 'home' || blocked()) redraw();
}

/** Pages faites avec SB'Music. Radios, podcasts, soirée, bilan et réglages vivent sans lui. */
const NEEDS_SB = /^(home|search|library|liked|recent|mix|(pourtoi|style|album|playlist|artist|prete):.*|pretes)$/;
const blocked = () => outage.isDown('sb') && NEEDS_SB.test(page?.key);
function drawOutage() {
  // Sans le compteur de requêtes, qui se met à jour seul.
  const el = $('#page'), same = `${wide()}${faceStyle()}${face(me)}${outagePage('sb')}`;
  // Déjà à l'écran : on garde le bouton sélectionné au clavier.
  if (el.firstElementChild?.old !== same) { el.innerHTML = outagePage('sb', !wide() && meButton(me)); el.firstElementChild.old = same; }
  tick();
}
/** Un service remarche : tout ce qui a été lu pendant la panne est à relire. */
function refreshAll() {
  for (const c of cache.values()) c.at = 0;
  sideLibrary(true);
  show();
}

function redraw() {
  if (blocked()) return drawOutage();
  if (!ctx || ctx.data === undefined) return;
  const el = $('#page');
  const top = el.scrollTop;
  if (page.live) $('#results').innerHTML = page.results(ctx); // garde le clavier ouvert
  else el.innerHTML = page.view(ctx.data, ctx);
  el.scrollTop = top;
  marks();
  fit();
}

/** Titres dont la taille dépend de la place, comme dans l'app PC : `data-fit="grande,petite"`. */
function fit() {
  if (!wide()) return;
  document.querySelectorAll('[data-fit]').forEach((el) => {
    const [max, min] = el.dataset.fit.split(',').map(Number);
    el.style.fontSize = `${fitText(el.textContent, el.clientWidth, max, min)}px`;
  });
  const side = $('#full .side2'), name = $('#full [data-f="title"]');
  if (!side.clientWidth) return;
  const size = fitText(name.textContent, (side.clientWidth - 68) * 1.6, 56, 28);
  name.style.fontSize = `${size}px`;
  // Assez de place sous les commandes pour « À suivre » : le titre se cale sur le haut de la pochette.
  const pad = size * 0.2, cover = $('#full .cover').clientHeight;
  const fixed = $('#full .side2 > .ctl').offsetTop + 84 + 28 - side.firstElementChild.offsetTop;
  const room = cover + pad - fixed;
  const roomy = room >= 114;
  side.classList.toggle('roomy', roomy);
  side.style.setProperty('--lift', `${-pad}px`);
  side.style.setProperty('--room', `${room}px`);
}

/** Place dans l'historique : les flèches de la barre du haut s'éteignent au bout. */
let at = 0, last = 0;
function place() {
  if (history.state?.n === undefined) { last = ++at; history.replaceState({ ...history.state, n: at }, ''); } else { at = history.state.n; last = Math.max(last, at); }
  $('[data-act="goback"]').disabled = at <= 1;
  $('[data-act="goforward"]').disabled = at >= last;
}

async function show() {
  shownHash = location.hash;
  place();
  const next = pages.route(shownHash);
  document.querySelectorAll('[data-tab]').forEach((a) => {
    if (a.dataset.tab === shownHash.replace(/^#?\/?/, '').split('/')[0]) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current');
  });
  const at = TABS.findIndex(([r]) => $(`.tabs [data-tab="${r}"]`).hasAttribute('aria-current'));
  $('.tabs').classList.toggle('off', at < 0); // page de détail : aucun onglet ouvert
  if (at >= 0) $('.tabs').style.setProperty('--at', at);
  if (!history.state?.full) fullscreen(false);
  page = next;
  document.querySelectorAll('#lib a').forEach(here);
  const known = cache.get(page.key);
  ctx = known?.ctx || { stale, redraw, reload: () => load(true) };
  const el = $('#page');
  if (blocked()) drawOutage();
  else if (ctx.data !== undefined) el.innerHTML = page.view(ctx.data, ctx);
  else el.innerHTML = page.skeleton?.() || skeleton();
  el.scrollTop = scrolls.get(shownHash) || 0;
  const top = $('#topq');
  top.value = page.key === 'search' ? ctx.query || '' : '';
  $('.topbar').classList.toggle('searching', page.key === 'search');
  if (page.key === 'search') { if (wide()) top.focus(); } else if (document.activeElement === top) top.blur();
  marks();
  fit();
  if (blocked()) return;
  pages.openEditor(ctx);
  await load(false);
}

async function load(force) {
  const mine = page, c = ctx, key = page.key;
  const known = cache.get(key);
  if (!force && known && Date.now() - known.at < FRESH) return;
  const first = c.data === undefined;
  try {
    const data = await mine.load();
    c.data = data;
    cache.set(key, { ctx: c, at: Date.now() });
    if (page.key !== key) return;
    page = mine;
    if (blocked()) return;
    if (mine.live && first) { $('#page').innerHTML = mine.view(data, c); if (matchMedia('(hover: hover)').matches && !wide()) $('#q')?.focus(); } else if (!mine.live) redraw();
    if (first) $('#page').scrollTop = scrolls.get(shownHash) || 0;
    if (data?.me) { me = data.me; topFace(); }
    pages.openEditor(c);
    if (wide()) return; // les teintes viennent de la palette, comme dans l'app PC
    const wanted = await mine.color?.(data);
    const color = typeof wanted === 'object' && wanted ? wanted.fixed : await artColor(wanted);
    if (color !== c.color) { c.color = color; if (page.key === key) $('.head')?.style.setProperty('--head', color); }
  } catch (e) {
    console.warn(e);
    await outage.settled();
    if (page.key !== key || blocked()) return;
    if (first) $('#page').innerHTML = html`${mine.broken?.()}<div class="broken">${!mine.broken && html`<button class="ib back" data-act="back" aria-label="Retour">${icon('back')}</button>`}<p>${e.message || 'Erreur'}</p><button class="line" data-act="retry">Réessayer</button></div>`;
  }
}

/** Bibliothèque de la colonne de gauche (grand écran). */
const SHELVES = ['Playlists', 'Albums', 'Artistes'];
let shelf = 0;
const lists = {};
const kept = (name, fresh, read) => (lists[name] = (!fresh && lists[name]) || read().catch((e) => { lists[name] = null; throw e; }));
const here = (a) => { if (a.getAttribute('href') === location.hash) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current'); };
async function sideRows(fresh) {
  if (shelf === 1) {
    const albums = await kept('albums', fresh, api.savedAlbums);
    return albums.length ? albums.map((a) => { pages.know('album', a); return linkRow(`#/album/${encodeURIComponent(a.id)}`, html`${art(a.image, a.id, { cls: 's48' })}${pages.pickButton(a.title, a.id, 'album')}`, a.title, a.artist || 'Album'); }) : 'Aucun album enregistré';
  }
  if (shelf === 2) {
    const artists = await kept('artists', fresh, api.followedArtists);
    return artists.length ? artists.map((a) => { pages.know('artist', a); return html`<li class="row who"><a class="hit" href="${artistRoute(a.id)}" aria-label="${a.name}"></a>${avatar(a, 's48')}${pages.pickButton(a.name, a.id, 'artist')}<span class="txt"><b>${a.name}</b><small>Artiste</small></span></li>`; }) : 'Aucun artiste suivi';
  }
  likes.learn();
  const tileOf = (name, color) => html`<span class="art s48 sign" style="background:${color}">${icon(name)}</span>`;
  const n = likes.count();
  return [linkRow('#/liked', html`${tileOf('heart', '#3D78C2')}${pages.pickButton('Titres likés', '', 'liked')}`, 'Titres likés', n === null ? 'Playlist' : titles(n)), linkRow('#/recent', tileOf('history', '#22304A'), 'Récemment écoutés', 'Historique'),
    ...(await pages.playlists(fresh)).map((p) => { pages.know('playlist', p); return linkRow(`#/playlist/${encodeURIComponent(p.id)}`, html`${looks.playlistLook(p).art('s48')}${pages.pickButton(looks.nameOf(p), p.id)}`, looks.nameOf(p), p.count ? `Playlist · ${titles(p.count)}` : 'Playlist'); })];
}
async function sideLibrary(fresh) {
  if (fresh) lists.albums = lists.artists = null;
  if (!wide()) return;
  const el = $('#lib'), mine = shelf;
  if (!$('.chips', el)) {
    el.innerHTML = html`<header>${icon('library')}<span>Bibliothèque</span><button class="disc" data-act="newplaylist" title="Nouvelle playlist" aria-label="Nouvelle playlist">${icon('add')}</button></header>
      <div class="chips">${SHELVES.map((l, i) => html`<button data-act="shelf" data-i="${i}">${l}</button>`)}</div><ul class="rows">${skeleton()}</ul>`;
  }
  el.querySelectorAll('.chips button').forEach((b, i) => b.setAttribute('aria-pressed', String(i === shelf)));
  let rows;
  try { rows = await sideRows(fresh); } catch (e) { rows = e.message; }
  if (mine !== shelf) return;
  $('.rows', el).innerHTML = Array.isArray(rows) ? html`${rows}` : html`<li class="nothing">${rows}</li>`;
  el.querySelectorAll('.rows a').forEach(here);
  markPicks();
}

/* ---------- Lire depuis une pochette ---------- */

/** Le bouton dont on attend les titres. */
let starting = null;
const pickKey = (b) => `${b.dataset.from}:${b.dataset.id}`;
/** Est-ce cette liste qui est dans le lecteur ? */
function isPicked({ from, id, name }) {
  const now = player.current(), { source, playlist } = player.state;
  if (!now) return false;
  if (from === 'track') return now.id === id;
  if (from === 'playlist') return playlist === id;
  return !playlist && source === (from === 'liked' ? pages.LIKED_SOURCE : from === 'album' ? `l’album ${name}` : name);
}

async function pick(b) {
  if (isPicked(b.dataset)) return player.toggle();
  if (b.dataset.from === 'track') {
    const { tracks, source, playlist } = ctx.lists[b.dataset.l];
    return player.playQueue(tracks, Number(b.dataset.i), { source, playlist, chosen: true });
  }
  const mine = pickKey(b), { source, playlist } = player.state;
  if (starting === mine) return;
  starting = mine;
  markPicks();
  try {
    const { tracks, ...options } = await pages.picked(b.dataset);
    // Une autre lecture a été demandée entre-temps.
    if (starting !== mine || player.state.source !== source || player.state.playlist !== playlist) return;
    if (!tracks.length) return toast(options.playlist ? 'Cette playlist est vide' : 'Aucun titre à lire ici');
    await playList(tracks, options);
  } catch (e) { fail(e, 'Impossible de lancer la lecture'); } finally {
    if (starting === mine) starting = null;
    markPicks();
  }
}
/** Une liste depuis le début, ou mélangée si la playlist ou le lecteur est réglé ainsi. */
const playList = (tracks, options) => player.playQueue(tracks, 0, { ...options, shuffle: options.shuffle ?? (options.playlist && looks.styleOf(options.playlist)?.shuffle) ?? (player.state.shuffle || undefined) });

function markPicks() {
  document.querySelectorAll('.pick').forEach((b) => {
    const here = isPicked(b.dataset), on = player.state.playing && here;
    b.classList.toggle('ispicked', here);
    b.classList.toggle('on', on);
    b.classList.toggle('busy', starting === pickKey(b));
    b.setAttribute('aria-label', `${on ? 'Mettre en pause' : 'Lire'} ${b.dataset.name}`);
  });
}

/* ---------- Clics ---------- */

async function onClick(e) {
  const p = e.target.closest('[data-p]');
  if (p) return playerAction(p.dataset.p, p);
  page.picked?.(ctx, e.target);
  const b = e.target.closest('[data-act]');
  if (!b) return;
  const list = ctx.lists?.[b.dataset.l || 'main'];
  const i = Number(b.dataset.i);
  const options = list && { source: list.source, playlist: list.playlist };
  switch (b.dataset.act) {
    case 'play':
      // Ligne numérotée du titre en cours : elle montre pause au survol, le clic fait pareil.
      if (b.closest('.track.on')?.querySelector('.num')) return player.toggle();
      return player.playQueue(list.tracks, i, { ...options, chosen: true });
    // Aléatoire déjà allumé : le premier titre est tiré au sort aussi.
    case 'toggle': return player.toggle();
    case 'playall': return player.playOrToggle(list.source, () => playList(list.tracks, options));
    case 'pick': return pick(b);
    case 'shuffle': return player.playQueue(list.tracks, 0, { ...options, shuffle: true });
    case 'menu': return pages.trackMenu(list.tracks[i], ctx, list.playlist, b);
    case 'love': {
      const t = list.tracks[i], on = !likes.has(t.id);
      if (t.id === player.current()?.id) return like(t, on);
      return likes.set(t.id, on).then(() => stale('liked'), (x) => fail(x, 'Impossible d’aimer ce titre'));
    }
    case 'shelf': shelf = i; $('#lib .rows').innerHTML = html`${skeleton()}`; return sideLibrary();
    case 'goback': return history.back();
    case 'goforward': return history.forward();
    case 'wipesearch': $('#topq').value = ''; Object.assign(ctx, { query: '', found: null, error: null }); redraw(); return $('#topq').focus();
    case 'filter':
      ctx.filter = ctx.filter === i && page.key !== 'home' ? null : i;
      if (page.live) b.parentNode.querySelectorAll('button').forEach((x, n) => x.setAttribute('aria-pressed', String(n === ctx.filter)));
      return redraw();
    case 'back': return history.length > 1 ? history.back() : (location.hash = '#/');
    case 'retry': $('#page').innerHTML = skeleton(); return load(true);
    case 'again': return outage.check();
    case 'hidenote': outage.hidden = true; return redraw();
    case 'quota': return wide() ? quotaUi.detail(b) : account();
    case 'account': return accountMenu(b, { me, leave, onProfile: profileChanged, onQuality: () => quality(player.current()) });
    case 'newplaylist':
      try {
        const n = await pages.newPlaylist();
        if (n) { stale('library', 'home'); if (n.id) location.hash = `#/playlist/${encodeURIComponent(n.id)}`; }
      } catch (x) { fail(x, 'Impossible de créer la playlist'); }
      return;
    default: return page.acts?.[b.dataset.act]?.(ctx, b);
  }
}

/** Clic droit : les mêmes menus que dans l'app PC. Sur téléphone, un appui long ouvre celui d'un titre. */
async function onRightClick(e) {
  const row = e.target.closest('.row, .card, .best');
  if (!row) return;
  const at = { x: e.clientX, y: e.clientY };
  const hit = row.querySelector('.hit[data-act="play"], .hit[data-act="song"]');
  if (hit) {
    e.preventDefault();
    if (hit.dataset.act === 'song') return page.acts.songmenu(ctx, hit, at);
    const l = ctx.lists[hit.dataset.l || 'main'];
    return pages.trackMenu(l.tracks[hit.dataset.i], ctx, l.playlist, at);
  }
  if (!wide()) return;
  const more = row.querySelector('[data-act="menu"], [data-act="episode"]'), jump = row.querySelector('[data-p="jump"]');
  const list = row.closest('#lib') && row.querySelector('a[href^="#/playlist/"]');
  if (!more && !jump && !list) return;
  e.preventDefault();
  if (list) {
    const id = decodeURIComponent(list.getAttribute('href').slice(11));
    return pages.playlistMenu(at, (await pages.playlists()).find((p) => p.id === id), ctx);
  }
  if (more?.dataset.act === 'episode') return page.acts.episode(ctx, more, at);
  if (more) { const l = ctx.lists[more.dataset.l || 'main']; return pages.trackMenu(l.tracks[more.dataset.i], ctx, l.playlist, at); }
  const key = Number(jump.dataset.key), n = player.upNext().findIndex((t) => t.key === key);
  menu(at, html`${menuItem('jump', '', 'Lire maintenant')}${n > 0 && menuItem('first', '', 'Lire juste après')}${menuItem('drop', '', 'Retirer de la file')}`, {
    onClick(what, _, d) { d.close(); if (what === 'first') player.moveInQueue(key, -n); else playerAction(what, jump); },
  });
}

/** Molette au-dessus du volume : 5 % par cran. */
function onWheel(e) {
  if (!e.target.closest('[data-p="mute"], [data-f="volume"], .sound')) return;
  player.volume(Math.min(1, Math.max(0, player.state.volume - Math.sign(e.deltaY) * 0.05)));
}

/** File d'attente du panneau « En cours » : glisser un titre le change de place. */
function dragQueue(e) {
  const row = e.button === 0 && wide() && e.target.closest('#now .rows .row');
  if (!row || e.target.closest('.tools')) return;
  const list = row.parentNode, all = [...list.children], from = all.indexOf(row), key = Number(row.querySelector('[data-key]').dataset.key);
  let gap = null, line = null, y = e.clientY;
  const draw = () => {
    if (gap === null) return;
    const box = list.getBoundingClientRect();
    if (y < box.top + 30) list.scrollTop -= 6; else if (y > box.bottom - 30) list.scrollTop += 6;
    gap = all.filter((r) => { const b = r.getBoundingClientRect(); return b.top + b.height / 2 < y; }).length;
    line.style.top = `${gap ? all[gap - 1].offsetTop + all[gap - 1].offsetHeight : all[0].offsetTop}px`;
    requestAnimationFrame(draw);
  };
  const move = (m) => {
    y = m.clientY;
    if (gap !== null || Math.abs(y - e.clientY) < 6) return;
    row.classList.add('moving');
    list.append(line = Object.assign(document.createElement('li'), { className: 'drop' }));
    gap = from;
    draw();
  };
  const stop = (m) => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', stop);
    removeEventListener('pointercancel', stop);
    if (gap === null) return;
    // Le clic qui suit ne doit pas lancer le titre.
    const mute = (c) => { c.stopPropagation(); c.preventDefault(); };
    addEventListener('click', mute, { capture: true, once: true });
    setTimeout(() => removeEventListener('click', mute, { capture: true }));
    line.remove();
    row.classList.remove('moving');
    const to = gap - (gap > from ? 1 : 0);
    gap = null;
    if (m.type === 'pointerup' && to !== from) player.moveInQueue(key, to - from);
  };
  addEventListener('pointermove', move);
  addEventListener('pointerup', stop);
  addEventListener('pointercancel', stop);
}

let typing;
function onInput(e) {
  const t = e.target;
  if (t.dataset.f === 'range') { scrub = (t.value / 1000) * player.duration(); return clock(); }
  if (t.dataset.f === 'volume') return player.volume(t.value / 100);
  if (t.id !== 'q' && t.id !== 'topq') return;
  if (t.id === 'topq' && page.key !== 'search') return;
  const c = ctx, from = page, q = t.value.trim();
  Object.assign(c, { query: t.value, found: null, error: null });
  redraw();
  clearTimeout(typing);
  if (q.length < 2 || blocked()) return;
  // On attend la fin de la frappe : SB'Music limite à 40 requêtes toutes les 30 s.
  typing = setTimeout(async () => {
    let found = null, error = null;
    try { found = await from.run(q); } catch (x) { error = x.message; }
    if ((c.query || '').trim() !== q) return;
    Object.assign(c, { found, error });
    if (page.live) redraw();
  }, 350);
}
document.addEventListener('change', (e) => { if (e.target.dataset?.f === 'range') { player.seek((e.target.value / 1000) * player.duration()); scrub = null; } });

function onKey(e) {
  if (e.target.matches('input, textarea') || document.querySelector('dialog[open]') || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === 'Escape' && !$('#full').hidden) return playerAction('close');
  if (e.key === ' ' && !e.target.closest('button, a')) { e.preventDefault(); player.toggle(); }
}

/* ---------- Lecteur ---------- */

let liked = { id: null, on: false };
let scrub = null;
let quietVolume = 1;

function playerAction(name, el) {
  const t = player.current();
  switch (name) {
    case 'toggle': return player.toggle();
    case 'next': return player.next();
    case 'previous': return player.previous();
    case 'shuffle': return player.setShuffle(!player.state.shuffle);
    case 'repeat': return player.cycleRepeat();
    case 'jump': return player.jump(Number(el.dataset.key));
    case 'up': return player.moveInQueue(Number(el.dataset.key), -1);
    case 'down': return player.moveInQueue(Number(el.dataset.key), 1);
    case 'drop': return player.removeFromQueue(Number(el.dataset.key));
    case 'mute': if (player.state.volume) { quietVolume = player.state.volume; player.volume(0); } else player.volume(quietVolume); return;
    // Sur grand écran, le lecteur n'est pas une page : les flèches de la barre du haut l'ignorent.
    case 'open': if (!t || !$('#full').hidden) return; if (!wide()) history.pushState({ ...history.state, full: true }, ''); return fullscreen(true);
    case 'expand':
      if (!t) return;
      playerAction('open');
      return document.documentElement.requestFullscreen?.().then(() => { filled = true; }, () => {});
    case 'panel': settings.set('show_queue', !panel()); return render();
    case 'close': return history.state?.full ? history.back() : fullscreen(false);
    case 'lyrics': return lyrics.show(!lyrics.isOn());
    case 'openlyrics': lyrics.show(true); return playerAction('open');
    case 'queue': return queueSheet();
    case 'sleep': if (t) sleepMenu(el); return;
    case 'add': if (onair.isOnAir(t)) return; return pages.pickPlaylist(t, ctx, null, el).catch((e) => fail(e, 'Impossible de charger tes playlists'));
    case 'like': return like(t, !liked.on);
    case 'dislike': {
      if (onair.isOnAir(t)) return;
      const on = !log.isDisliked(t.id);
      log.add('dislike', { track: log.trackJson(t), on });
      if (!on) return;
      toast('Tu ne verras plus ce titre dans ton mix');
      if (liked.id === t.id && liked.on) like(t, false);
      return player.next();
    }
  }
}

async function like(t, on) {
  if (onair.isOnAir(t)) {
    return onair.like(t, on).then(
      () => toast(onair.isRadio(t) ? (on ? 'Ajoutée à tes radios' : 'Retirée de tes radios') : on ? 'Podcast suivi' : 'Podcast retiré'),
      (e) => fail(e, 'Action impossible'),
    );
  }
  liked = { id: t.id, on };
  render();
  try { await likes.set(t.id, on); stale('liked'); } catch (e) {
    if (liked.id === t.id) liked.on = !on;
    render();
    fail(e, 'Impossible d’aimer ce titre');
  }
}

/** Panneau « En cours » affiché ou non, gardé d'une fois sur l'autre. */
const panel = () => settings.get('show_queue', true);
/** Ce que l'app PC écrit pour l'origine de la file. */
const PLAIN = { 'les radios': 'Radios', 'tes radios': 'Tes radios' };
const from = (source) => (!source || !wide() ? source || '' : PLAIN[source] || (source.startsWith('Recherche « ') ? 'ta recherche' : source.replace(/^(la playlist |l’album )/, '')));
const cutNote = (t) => { const style = player.cutBy(t); return style && `Sauté · ${style}`; };
const pcRows = () => player.upNext().slice(0, 200).map((t) => html`<li class="row ${player.cutBy(t) ? 'cut' : ''}"><button class="hit" data-p="jump" data-key="${t.key}" aria-label="Lire ${t.title}"></button>${art(t.thumbnail, seedOf(t), { cls: 's40', glyph: onair.glyph(t) })}<span class="txt"><b>${t.title}</b><small>${cutNote(t) || t.artist}</small></span>
  <span class="dur">${t.duration ? time(t.duration) : ''}</span><span class="tools"><button class="ib" data-p="drop" data-key="${t.key}" title="Retirer de la file" aria-label="Retirer ${t.title} de la file">${icon('close')}</button></span></li>`);
/** Panneau « En cours » de l'app PC. */
function nowPanel(t, away, none, hint) {
  const top = html`<header><h2>En cours${away && ` sur ${away}`}</h2><button class="disc" data-p="panel" aria-label="Fermer">${icon('close')}</button></header>`;
  if (!t) return html`${top}<div class="idle"><b>${none}</b><p>${hint}</p></div>`;
  const n = player.upNext().length, source = from(player.state.source);
  return html`${top}<div class="playing" style="--head:${pcTint(seedOf(t))}"><button class="cov" data-p="open" aria-label="Ouvrir le lecteur">${art(t.thumbnail, seedOf(t), { cls: 'fill', big: true, glyph: onair.glyph(t) })}<span class="stag"><span data-f="style"></span></span></button>
    <span class="txt"><b>${t.title}</b><span class="by"><small>${artistLinks(t)}</small><small class="out" data-f="released"></small></span></span><button class="disc" data-p="like" aria-label="Aimer">${icon('heartO', 'off')}${icon('heart', 'onn')}</button></div>
    <div class="qh"><b>File d'attente</b><small>${titles(n)}</small></div>${source && html`<p class="src">Depuis ${source}</p>`}<ul class="rows">${pcRows()}</ul>`;
}

const queueRows = () => player.upNext().map((t, i, all) => html`<li class="row ${player.cutBy(t) ? 'cut' : ''}"><button class="hit" data-p="jump" data-do="jump" data-key="${t.key}" aria-label="Lire ${t.title}"></button>${art(t.thumbnail, t.id, { cls: 's40' })}<span class="txt"><b>${t.title}</b><small>${cutNote(t) || html`${t.artist}${t.auto ? ' · ajouté pour toi' : ''}`}</small></span>
  <span class="tools"><button class="ib" data-p="up" data-do="up" data-key="${t.key}" aria-label="Monter ${t.title}" ${i ? '' : html`disabled`}>${icon('up')}</button><button class="ib" data-p="down" data-do="down" data-key="${t.key}" aria-label="Descendre ${t.title}" ${i < all.length - 1 ? '' : html`disabled`}>${icon('collapse')}</button><button class="ib" data-p="drop" data-do="drop" data-key="${t.key}" aria-label="Retirer ${t.title} de la file">${icon('close')}</button></span></li>`);
const queueList = (max = 100) => { const rows = queueRows().slice(0, max); return rows.length ? html`<ul class="rows">${rows}</ul>` : empty('Rien d’autre dans la file.'); };

function queueSheet() {
  const draw = () => html`<h2>File d’attente</h2>${queueList()}`;
  const d = sheet(draw(), { cls: 'tall', onClick: (what, b) => playerAction(what, b) });
  const stop = player.subscribe(() => { $('.in', d).innerHTML = draw(); });
  d.addEventListener('close', stop);
}

let drawnTrack, drawnQueue, stopWave = null, fullColor = HEADER, waveColors, tinting = 0;
const fields = (name) => document.querySelectorAll(`[data-f="${name}"]`);
const fill = (name, value) => fields(name).forEach((el) => { el.innerHTML = value === '' ? '' : html`${value}`; });

function render() {
  const s = player.state, t = player.current(), away = devices.sounding()?.name;
  const live = onair.isRadio(t), air = onair.isOnAir(t);
  const bar = wide() || !!t;
  const [none, hint] = t ? [] : ['Rien en lecture', 'Choisis un titre.'];
  $('#bar').hidden = !bar;
  $('#bar').classList.toggle('none', !t);
  document.body.classList.toggle('has-track', bar);
  document.body.classList.toggle('live', live);
  document.body.classList.toggle('air', air);
  document.body.classList.toggle('nopanel', !panel());
  if (live) liked = { id: t.id, on: log.isKept(onair.stationOf(t).id) };
  else if (air) liked = { id: t.id, on: log.isSubscribed(onair.showOf(t).id) };
  // Le volume d'un autre appareil se règle sur lui.
  document.body.classList.toggle('away', !!away);
  if (!t && !$('#full').hidden) playerAction('close');
  // Le titre qui passe à l'antenne change sans que la radio change.
  const what = t ? `${t.key}|${live ? t.artist : ''}` : none + hint;
  if (what !== drawnTrack) {
    drawnTrack = what;
    fill('title', t?.title || none);
    fill('artist', t ? html`${artistLinks(t)}` : hint);
    fill('art', art(t?.thumbnail, seedOf(t), { cls: 's56', glyph: onair.glyph(t) }));
    fill('cover', t ? art(t.thumbnail, seedOf(t), { big: true, glyph: onair.glyph(t) }) : '');
    document.title = t ? `${t.title} · ${t.artist}` : 'MaMusique';
    tint(t);
    released(t);
    quality(t);
    if (t && liked.id !== t.id) {
      liked = { id: t.id, on: false };
      api.areLiked([t.id]).then(([on]) => { if (liked.id === t.id) { Object.assign(liked, { on, known: t.id }); render(); } }).catch(() => {});
    }
  }
  fill('from', wide() ? (s.source && !away ? 'Lecture depuis' : '') : away ? `Sur ${away}` : s.source ? 'LECTURE DEPUIS' : 'EN LECTURE');
  fill('source', wide() && away ? `Sur ${away}` : from(s.source));
  fill('error', s.error || '');
  cuts.learn(player.upNext().slice(0, 60));
  const next = player.upNext().find((x) => !player.cutBy(x));
  fill('nextup', next ? `À suivre : ${next.title}` : 'Fin de la file');
  const sig = `${what}|${away}|${player.upNext().map((x) => x.key + (player.cutBy(x) || '')).join()}`;
  if (sig !== drawnQueue) {
    drawnQueue = sig;
    fill('queue', wide() ? html`<header><h2>À suivre</h2><small>${titles(player.upNext().length)}</small></header><ul class="rows">${pcRows()}</ul>` : html`<h2>À suivre</h2>${queueList(50)}`);
    $('#full .queue').hidden = wide() && !player.upNext().length;
    $('#now').innerHTML = wide() ? nowPanel(t, away, none, hint) : t
      ? html`<h2>En cours${away && ` sur ${away}`}</h2>${art(t.thumbnail, t.id, { cls: 'fill', big: true, glyph: onair.glyph(t) })}<div class="txt"><b>${t.title}</b><small>${artistLinks(t)}</small></div><h3>À suivre</h3>${queueList(30)}`
      : html`<h2>En cours</h2>${empty('Lance un titre, il s’affichera ici.')}`;
    fill('released', outNow);
  }
  const flag = (name, on, pressed = true) => document.querySelectorAll(`[data-p="${name}"]`).forEach((b) => { b.classList.toggle('on', on); if (pressed) b.setAttribute('aria-pressed', String(on)); });
  flag('shuffle', s.shuffle);
  flag('repeat', s.repeat !== 'off');
  flag('like', liked.on);
  flag('dislike', !!t && log.isDisliked(t.id));
  flag('mute', !s.volume);
  flag('panel', panel());
  document.body.dataset.volume = s.volume <= 0.001 ? 'none' : s.volume < 0.5 ? 'low' : 'loud';
  fill('loudness', `${Math.round(s.volume * 100)} %`);
  fields('loudness').forEach((el) => el.style.setProperty('--v', s.volume));
  document.body.classList.toggle('one', s.repeat === 'one');
  document.querySelectorAll('[data-p="toggle"]').forEach((b) => { b.classList.toggle('on', s.playing); b.classList.toggle('busy', s.loading && s.playing); b.setAttribute('aria-label', s.playing ? 'Pause' : 'Lecture'); });
  document.querySelectorAll('[data-p="next"]').forEach((b) => { b.disabled = !player.hasNext(); });
  fields('volume').forEach((el) => { el.value = s.volume * 100; el.style.setProperty('--v', `${s.volume * 100}%`); });
  if (s.error && $('#full').hidden && s.error !== lastError) toast(s.error);
  lastError = s.error;
  if (t && likes.has(t.id) !== liked.on && liked.known === t.id) likes.mark(t.id, liked.on);
  marks();
  clock();
  fit();
}
let lastError = null;
devices.onFail(toast);

/** Titre en cours et bouton « Pause » dans la page affichée. */
function marks() {
  showStyles();
  watchDates();
  markPicks();
  const s = player.state, id = player.current()?.id;
  document.querySelectorAll('#page [data-track]').forEach((el) => {
    const here = el.dataset.track === id, runs = here && s.playing;
    el.classList.toggle('on', here);
    el.classList.toggle('runs', runs);
    if (el.querySelector('.num')) el.querySelector('.hit').setAttribute('aria-label', `${runs ? 'Mettre en pause' : 'Lire'} ${el.querySelector('.txt b').textContent}`);
    const love = el.querySelector('.love'), on = likes.has(el.dataset.track);
    if (love) { love.classList.toggle('on', on); love.setAttribute('aria-pressed', String(on)); }
  });
  document.querySelectorAll('#page .on-air').forEach((el) => el.classList.toggle('playing', s.playing && el.dataset.track === id));
  document.querySelectorAll('#page [data-source]').forEach((b) => b.classList.toggle('on', s.playing && s.source === b.dataset.source));
}

/** Compte connecté, pour la pastille et le menu. */
let me = null;

/** Style des titres, en étiquette sur les pochettes et dans les listes. Le serveur met parfois un moment à en trouver un : on redemande une fois l'attente passée. */
let styleTimer = 0;
function showStyles() {
  const t = player.current(), badges = [...document.querySelectorAll('#page [data-style]')];
  fill('style', cuts.styleOf(t));
  for (const el of badges) { const style = cuts.styleOf(styled.get(el.dataset.style)); if (el.textContent !== style) el.textContent = style; }
  $('#page').classList.toggle('nostyle', !cuts.shown());
  clearTimeout(styleTimer);
  const ask = [t, ...badges.map((el) => styled.get(el.dataset.style))].filter((x) => x && !cuts.isKnown(x));
  if (!ask.length || !cuts.shown()) return;
  cuts.learn(ask, true);
  styleTimer = setTimeout(showStyles, 46_000);
}
cuts.subscribe(showStyles);

/** Date de sortie, à côté de l'artiste. Le panneau « En cours » est redessiné avec la file : `outNow` la garde. */
let outNow = '', outTimer = 0;
function released(t) {
  clearTimeout(outTimer);
  fill('released', outNow = '');
  if (!t || onair.isOnAir(t)) return;
  // Rien à demander pour les titres passés vite.
  outTimer = setTimeout(async () => {
    const text = outText(await releasedOn(t).catch(() => ''));
    if (text && player.current()?.id === t.id) { fill('released', outNow = text); fit(); }
  }, 600);
}

/** Dates de sortie des listes : demandées pour les seules lignes à l'écran, au fil du défilement. */
const onScreen = new Set(), watched = new WeakSet();
const watcher = new IntersectionObserver((rows) => {
  for (const r of rows) onScreen[r.isIntersecting ? 'add' : 'delete'](r.target);
  showDates();
});
function watchDates() {
  for (const el of document.querySelectorAll('#page [data-out]')) if (!watched.has(el)) { watched.add(el); watcher.observe(el.closest('.row')); }
  showDates();
}
function showDates() {
  const badges = [...onScreen].filter((row) => row.isConnected).map((row) => row.querySelector('[data-out]')).filter(Boolean);
  for (const el of badges) { const text = knownText(styled.get(el.dataset.out)); if (el.textContent !== text) el.textContent = text; }
  const tracks = (list) => list.map((el) => styled.get(el.dataset.out));
  want(tracks(badges), tracks([...document.querySelectorAll('#page [data-out]')]), showDates);
}

/** Format et débit du titre, sous l'artiste du lecteur plein écran (réglage « Qualité audio »). */
async function quality(t) {
  fill('quality', '');
  if (!t || devices.shown() || onair.isOnAir(t) || !settings.get('show_audio_quality', true)) return;
  const text = await player.quality(t).catch(() => null);
  if (text && player.current()?.id === t.id && !devices.shown()) { fill('quality', text); fit(); }
}

function clock() {
  markSleep();
  const d = player.duration(), p = scrub ?? player.position();
  const text = (name, v) => fields(name).forEach((el) => { if (el.textContent !== v) el.textContent = v; });
  text('pos', time(p));
  text('dur', onair.isRadio(player.current()) ? 'En direct' : time(d));
  if (wide() && onair.isRadio(player.current())) $('#bar [data-f="dur"]').textContent = 'Direct';
  const share = wide() && onair.isRadio(player.current()) ? 1 : d ? Math.min(1, p / d) : 0;
  fields('thin').forEach((el) => { el.style.transform = `translateX(${(share - 1) * 100}%)`; });
  fields('range').forEach((el) => { if (scrub === null) el.value = share * 1000; el.style.setProperty('--v', `${share * 100}%`); el.setAttribute('aria-valuetext', `${time(p)} sur ${time(d)}`); });
}

/** Couleur du lecteur : celle de la playlist si elle est réglée ainsi, sinon celle de la pochette. */
async function tint(t) {
  const mine = ++tinting;
  const own = await looks.playerColor(player.state.playlist, t, pages.playlists);
  const color = own ? looks.header(own) : wide() ? pcTint(seedOf(t)) : await artColor(t?.thumbnail);
  if (mine !== tinting) return;
  looks.paint($('#bar'), own);
  looks.paint($('.tabs'), own);
  looks.paint($('#full'), own);
  waveColors = own ? [looks.vivid(own), looks.lighter(looks.vivid(own)), 'rgb(255 255 255 / .22)'] : wide() ? ['#5AB8FF', '#9BE7FF', 'rgb(255 255 255 / .22)'] : undefined;
  fullColor = color;
  $('#full').style.setProperty('--head', color);
}

/** Le bouton « plein écran » a agrandi toute la fenêtre. */
let filled = false;
function fullscreen(on) {
  const el = $('#full');
  if (on === !el.hidden) return;
  if (on && !player.current()) return;
  el.hidden = !on;
  el.style.transform = '';
  $('.shell').inert = on;
  lyrics.opened(on);
  if (!on && filled) { filled = false; if (document.fullscreenElement) document.exitFullscreen(); }
  if (on) {
    fit();
    stopWave = waveBar($('.wave'), {
      get: () => ({ position: player.position(), duration: player.duration(), playing: player.state.playing && !player.state.loading, background: fullColor, colors: waveColors }),
      onPreview: (v) => { scrub = v; clock(); },
      onSeek: (v) => player.seek(v),
    });
    $('[data-p="close"]', el).focus({ preventScroll: true });
  } else { stopWave?.(); stopWave = null; $('[data-p="open"]').focus({ preventScroll: true }); }
}

/** Glisser vers le bas ferme le lecteur. */
function swipeDown(el) {
  let from = null, at = 0, moved = 0;
  el.addEventListener('pointerdown', (e) => { if (e.pointerType !== 'mouse' && !e.target.closest('.wave, .queue, .lyrics')) { from = e.clientY; at = e.timeStamp; moved = 0; } });
  el.addEventListener('pointermove', (e) => { if (from === null) return; moved = Math.max(0, e.clientY - from); if (moved > 8) el.style.transform = `translateY(${moved}px)`; });
  const end = (e) => {
    if (from === null) return;
    from = null;
    if (moved > 110 || (moved > 30 && moved / (e.timeStamp - at) > 0.6)) return playerAction('close');
    el.style.transform = '';
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
}

/* ---------- Compte ---------- */

export async function leave() {
  const signedOut = auth.signOut();
  await party.leave();
  devices.stop();
  player.clear();
  onair.forget();
  await log.forget().catch(() => {});
  mix.forget();
  homerows.forget();
  await signedOut();
  location.replace('/');
}
