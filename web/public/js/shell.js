// Cadre de l'app : navigation, page affichée, mini-lecteur, panneau « En cours », lecteur plein écran.
import * as api from './api.js';
import * as auth from './auth.js';
import * as decks from './decks.js';
import * as devices from './devices.js';
import { devicesButton, devicesSheet, markDevices, nothing } from './devices-ui.js';
import * as log from './log.js';
import * as lyrics from './lyricsview.js';
import * as mix from './mix.js';
import * as onair from './onair.js';
import * as pages from './pages.js';
import * as party from './party-ui.js';
import * as player from './deck.js';
import * as looks from './playlists.js';
import * as shared from './shared.js';
import { settings } from './store.js';
import { $, HEADER, art, artColor, artistLinks, empty, fail, html, icon, linkRow, sheet, sheetItem, skeleton, time, titles, toast } from './ui.js';
import { waveBar } from './wave.js';

const TABS = [['', 'home', 'Accueil'], ['search', 'search', 'Recherche'], ['radios', 'radio', 'Radios'], ['podcasts', 'podcast', 'Podcasts'], ['library', 'library', 'Bibliothèque']];
const FRESH = 60_000;
const cache = new Map();
const scrolls = new Map();
let ctx = null;
let page = null;

const nav = (cls, tabs = TABS) => html`<nav class="${cls}" aria-label="Navigation">${tabs.map(([r, i, l]) => html`<a href="#/${r}" data-tab="${r}">${icon(i)}<span>${l}</span></a>`)}</nav>`;
const controls = html`
  <button class="ib" data-p="shuffle" aria-label="Lecture aléatoire">${icon('shuffle')}</button>
  <button class="ib big" data-p="previous" aria-label="Précédent">${icon('prev')}</button>
  <button class="go" data-p="toggle" aria-label="Lecture">${icon('play', 'p')}${icon('pause', 'q')}<i class="spin"></i></button>
  <button class="ib big" data-p="next" aria-label="Suivant">${icon('next')}</button>
  <button class="ib" data-p="repeat" aria-label="Répéter">${icon('repeat', 'r')}${icon('repeatOne', 'r1')}</button>`;
const thumbs = html`
  <button class="ib" data-p="add" aria-label="Ajouter à une playlist">${icon('playlistAdd')}</button>
  <button class="ib" data-p="dislike" aria-label="Je n’aime pas">${icon('downO', 'off')}${icon('down', 'onn')}</button>
  <button class="ib" data-p="like" aria-label="Aimer">${icon('heartO', 'off')}${icon('heart', 'onn')}</button>`;

export function mount(root) {
  root.innerHTML = html`
    <div class="shell">
      <aside class="side"><div class="panel"><a class="logo" href="#/"><img src="/icons/192.png" alt="">MaMusique</a>${nav('menu', [...TABS, party.TAB])}</div><div class="panel lib" id="lib">${skeleton(4)}</div></aside>
      <main id="page" tabindex="-1"></main>
      <aside class="now panel" id="now" aria-label="En cours"></aside>
      ${party.banner}
      <footer class="bar" id="bar" hidden>
        <div class="cur"><button class="hit" data-p="open" aria-label="Ouvrir le lecteur"></button><span data-f="art"></span><span class="txt"><b data-f="title"></b><small data-f="artist"></small></span></div>
        ${devicesButton}
        <button class="go mini" data-p="toggle" aria-label="Lecture">${icon('play', 'p')}${icon('pause', 'q')}<i class="spin"></i></button>
        <div class="mid"><div class="ctl">${controls}</div><div class="line"><span data-f="pos"></span><input type="range" min="0" max="1000" value="0" data-f="range" aria-label="Position dans le titre"><span data-f="dur"></span></div></div>
        <div class="end"><button class="ib gone" data-p="openlyrics" aria-label="Paroles" title="Paroles">${icon('lyrics')}</button>${thumbs}${devicesButton}<button class="ib" data-p="mute" aria-label="Couper le son">${icon('volume', 'off')}${icon('mute', 'onn')}</button><input type="range" min="0" max="100" data-f="volume" aria-label="Volume"></div>
        <i class="thin" data-f="thin"></i>
      </footer>
      ${nav('tabs')}
    </div>
    <div class="full" id="full" role="dialog" aria-modal="true" aria-label="Lecteur" hidden></div>`;
  $('#full').innerHTML = html`
    <header><button class="ib" data-p="close" aria-label="Réduire">${icon('collapse')}</button><p><small data-f="from"></small><b data-f="source"></b></p>${devicesButton}<button class="ib" data-p="queue" aria-label="File d’attente">${icon('queue')}</button></header>
    <div class="cover"><div class="pic" data-f="cover"></div><div class="lyrics" id="lyrics" role="region" aria-label="Paroles" tabindex="0"></div></div>
    <div class="side2">
      <div class="name"><span class="txt"><b data-f="title"></b><small data-f="artist"></small></span>${thumbs}</div>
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
  root.addEventListener('input', onInput);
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
    if (type === 'station' || type === 'show') redraw();
    if (type === 'episode' && location.hash.startsWith('#/podcast')) redraw();
    if (type === 'playlist') looks.changed();
    render();
  });
  looks.onLook(() => { redraw(); sideLibrary(); tint(player.current()); });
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

function redraw() {
  if (!ctx || ctx.data === undefined) return;
  const el = $('#page');
  const top = el.scrollTop;
  if (page.live) $('#results').innerHTML = page.results(ctx); // garde le clavier ouvert
  else el.innerHTML = page.view(ctx.data, ctx);
  el.scrollTop = top;
  marks();
}

async function show() {
  shownHash = location.hash;
  const next = pages.route(shownHash);
  document.querySelectorAll('[data-tab]').forEach((a) => {
    if (a.dataset.tab === (shownHash.replace(/^#?\/?/, '') || '')) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current');
  });
  if (!history.state?.full) fullscreen(false);
  page = next;
  const known = cache.get(page.key);
  ctx = known?.ctx || { stale, redraw, reload: () => load(true) };
  const el = $('#page');
  if (ctx.data !== undefined) el.innerHTML = page.view(ctx.data, ctx);
  else el.innerHTML = page.skeleton?.() || skeleton();
  el.scrollTop = scrolls.get(shownHash) || 0;
  marks();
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
    if (mine.live && first) { $('#page').innerHTML = mine.view(data, c); if (matchMedia('(hover: hover)').matches) $('#q').focus(); } else if (!mine.live) redraw();
    if (first) $('#page').scrollTop = scrolls.get(shownHash) || 0;
    const wanted = await mine.color?.(data);
    const color = typeof wanted === 'object' && wanted ? wanted.fixed : await artColor(wanted);
    if (color !== c.color) { c.color = color; if (page.key === key) $('.head')?.style.setProperty('--head', color); }
  } catch (e) {
    console.warn(e);
    if (page.key !== key) return;
    if (first) $('#page').innerHTML = html`<div class="broken"><button class="ib back" data-act="back" aria-label="Retour">${icon('back')}</button><p>${e.message || 'Erreur'}</p><button class="line" data-act="retry">Réessayer</button></div>`;
  }
}

/** Bibliothèque de la colonne de gauche (PC). */
async function sideLibrary(fresh) {
  if (!matchMedia('(min-width: 900px)').matches) return;
  const el = $('#lib');
  try {
    const list = await pages.playlists(fresh);
    const tileOf = (name, color) => html`<span class="art s48" style="background:${color}">${icon(name)}</span>`;
    el.innerHTML = html`<header><a href="#/library">${icon('library')}Bibliothèque</a><button class="ib" data-act="newplaylist" aria-label="Nouvelle playlist">${icon('add')}</button></header>
      <ul class="rows">${linkRow('#/liked', tileOf('heart', '#3D78C2'), 'Titres likés', 'Playlist')}${linkRow('#/recent', tileOf('history', '#22304A'), 'Récemment écoutés', 'Historique')}
      ${list.map((p) => linkRow(`#/playlist/${encodeURIComponent(p.id)}`, looks.playlistLook(p).art('s48'), looks.nameOf(p), p.count ? titles(p.count) : 'Playlist'))}</ul>`;
  } catch (e) { el.innerHTML = empty(e.message); }
}
matchMedia('(min-width: 900px)').addEventListener('change', () => sideLibrary());

/* ---------- Clics ---------- */

async function onClick(e) {
  const p = e.target.closest('[data-p]');
  if (p) return playerAction(p.dataset.p, p);
  const b = e.target.closest('[data-act]');
  if (!b) return;
  const list = ctx.lists?.[b.dataset.l || 'main'];
  const i = Number(b.dataset.i);
  const options = list && { source: list.source, playlist: list.playlist };
  switch (b.dataset.act) {
    case 'play': return player.playQueue(list.tracks, i, options);
    case 'playall': return player.playOrToggle(list.source, () => player.playQueue(list.tracks, 0, { ...options, shuffle: list.playlist ? looks.styleOf(list.playlist)?.shuffle : undefined }));
    case 'shuffle': return player.playQueue(list.tracks, 0, { ...options, shuffle: true });
    case 'menu': return pages.trackMenu(list.tracks[i], ctx, list.playlist);
    case 'filter':
      ctx.filter = ctx.filter === i && page.key !== 'home' ? null : i;
      if (page.live) b.parentNode.querySelectorAll('button').forEach((x, n) => x.setAttribute('aria-pressed', String(n === ctx.filter)));
      return redraw();
    case 'back': return history.length > 1 ? history.back() : (location.hash = '#/');
    case 'retry': $('#page').innerHTML = skeleton(); return load(true);
    case 'account': return account();
    case 'newplaylist':
      try {
        const n = await pages.newPlaylist();
        if (n) { stale('library', 'home'); if (n.id) location.hash = `#/playlist/${encodeURIComponent(n.id)}`; }
      } catch (x) { fail(x, 'Impossible de créer la playlist'); }
      return;
    default: return page.acts?.[b.dataset.act]?.(ctx, b);
  }
}

let typing;
function onInput(e) {
  const t = e.target;
  if (t.dataset.f === 'range') { scrub = (t.value / 1000) * player.duration(); return clock(); }
  if (t.dataset.f === 'volume') return player.volume(t.value / 100);
  if (t.id !== 'q') return;
  const c = ctx, from = page, q = t.value.trim();
  Object.assign(c, { query: t.value, found: null, error: null });
  redraw();
  clearTimeout(typing);
  if (q.length < 2) return;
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
    case 'open': if (!t || !$('#full').hidden) return; history.pushState({ full: true }, ''); return fullscreen(true);
    case 'close': return history.state?.full ? history.back() : fullscreen(false);
    case 'lyrics': return lyrics.show(!lyrics.isOn());
    case 'openlyrics': lyrics.show(true); return playerAction('open');
    case 'queue': return queueSheet();
    case 'devices': return devicesSheet();
    case 'add': if (onair.isOnAir(t)) return; return pages.pickPlaylist(t, ctx).catch((e) => fail(e, 'Impossible de charger tes playlists'));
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
  try { await api.setLiked([t.id], on); stale('liked'); } catch (e) {
    if (liked.id === t.id) liked.on = !on;
    render();
    fail(e, 'Impossible d’aimer ce titre');
  }
}

const queueRows = () => player.upNext().map((t, i, all) => html`<li class="row"><button class="hit" data-p="jump" data-do="jump" data-key="${t.key}" aria-label="Lire ${t.title}"></button>${art(t.thumbnail, t.id, { cls: 's40' })}<span class="txt"><b>${t.title}</b><small>${t.artist}${t.auto ? ' · ajouté pour toi' : ''}</small></span>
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
  const s = player.state, t = player.current(), away = devices.shown()?.name;
  const live = onair.isRadio(t), air = onair.isOnAir(t);
  // Rien ne joue sur le lecteur montré : le bouton « Appareils » reste là tant qu'il y en a d'autres.
  const bar = !!t || devices.others().length > 0;
  const [none, hint] = t ? [] : nothing();
  $('#bar').hidden = !bar;
  $('#bar').classList.toggle('none', !t);
  document.body.classList.toggle('has-track', bar);
  document.body.classList.toggle('live', live);
  document.body.classList.toggle('air', air);
  if (live) liked = { id: t.id, on: log.isKept(onair.stationOf(t).id) };
  else if (air) liked = { id: t.id, on: log.isSubscribed(onair.showOf(t).id) };
  markDevices();
  if (!t && !$('#full').hidden) playerAction('close');
  // Le titre qui passe à l'antenne change sans que la radio change.
  const what = t ? `${t.key}|${live ? t.artist : ''}` : none + hint;
  if (what !== drawnTrack) {
    drawnTrack = what;
    fill('title', t?.title || none);
    fill('artist', t ? html`${artistLinks(t)}` : hint);
    fill('art', art(t?.thumbnail, t?.id || '', { cls: 's56', glyph: onair.glyph(t) }));
    fill('cover', t ? art(t.thumbnail, t.id, { big: true, glyph: onair.glyph(t) }) : '');
    document.title = t ? `${t.title} · ${t.artist}` : 'MaMusique';
    tint(t);
    if (t && liked.id !== t.id) {
      liked = { id: t.id, on: false };
      api.areLiked([t.id]).then(([on]) => { if (liked.id === t.id) { liked.on = on; render(); } }).catch(() => {});
    }
  }
  fill('from', away ? `Sur ${away}` : s.source ? 'LECTURE DEPUIS' : 'EN LECTURE');
  fill('source', s.source || '');
  fill('error', s.error || '');
  const next = player.upNext()[0];
  fill('nextup', next ? `À suivre : ${next.title}` : 'Fin de la file');
  const sig = `${what}|${away}|${player.upNext().map((x) => x.key).join()}`;
  if (sig !== drawnQueue) {
    drawnQueue = sig;
    fill('queue', html`<h2>À suivre</h2>${queueList(50)}`);
    $('#now').innerHTML = t
      ? html`<h2>En cours${away && ` sur ${away}`}</h2>${art(t.thumbnail, t.id, { cls: 'fill', big: true, glyph: onair.glyph(t) })}<div class="txt"><b>${t.title}</b><small>${artistLinks(t)}</small></div><h3>À suivre</h3>${queueList(30)}`
      : html`<h2>En cours</h2>${empty(away ? `${none}. ${hint}` : 'Lance un titre, il s’affichera ici.')}`;
  }
  const flag = (name, on, pressed = true) => document.querySelectorAll(`[data-p="${name}"]`).forEach((b) => { b.classList.toggle('on', on); if (pressed) b.setAttribute('aria-pressed', String(on)); });
  flag('shuffle', s.shuffle);
  flag('repeat', s.repeat !== 'off');
  flag('like', liked.on);
  flag('dislike', !!t && log.isDisliked(t.id));
  flag('mute', !s.volume);
  document.body.classList.toggle('one', s.repeat === 'one');
  document.querySelectorAll('[data-p="toggle"]').forEach((b) => { b.classList.toggle('on', s.playing); b.classList.toggle('busy', s.loading && s.playing); b.setAttribute('aria-label', s.playing ? 'Pause' : 'Lecture'); });
  document.querySelectorAll('[data-p="next"]').forEach((b) => { b.disabled = !player.hasNext(); });
  fields('volume').forEach((el) => { el.value = s.volume * 100; el.style.setProperty('--v', `${s.volume * 100}%`); });
  if (s.error && $('#full').hidden && s.error !== lastError) toast(s.error);
  lastError = s.error;
  marks();
  clock();
}
let lastError = null;

/** Titre en cours et bouton « Pause » dans la page affichée. */
function marks() {
  const s = player.state, id = player.current()?.id;
  document.querySelectorAll('#page [data-track]').forEach((el) => el.classList.toggle('on', el.dataset.track === id));
  document.querySelectorAll('#page .on-air').forEach((el) => el.classList.toggle('playing', s.playing && el.dataset.track === id));
  document.querySelectorAll('#page [data-source]').forEach((b) => b.classList.toggle('on', s.playing && s.source === b.dataset.source));
}

function clock() {
  const d = player.duration(), p = scrub ?? player.position();
  const text = (name, v) => fields(name).forEach((el) => { if (el.textContent !== v) el.textContent = v; });
  text('pos', time(p));
  text('dur', onair.isRadio(player.current()) ? 'En direct' : time(d));
  const share = d ? Math.min(1, p / d) : 0;
  fields('thin').forEach((el) => { el.style.transform = `scaleX(${share})`; });
  fields('range').forEach((el) => { if (scrub === null) el.value = share * 1000; el.style.setProperty('--v', `${share * 100}%`); el.setAttribute('aria-valuetext', `${time(p)} sur ${time(d)}`); });
}

/** Couleur du lecteur : celle de la playlist si elle est réglée ainsi, sinon celle de la pochette. */
async function tint(t) {
  const mine = ++tinting;
  const own = await looks.playerColor(player.state.playlist, t, pages.playlists);
  const color = own ? looks.header(own) : await artColor(t?.thumbnail);
  if (mine !== tinting) return;
  looks.paint($('#bar'), own);
  looks.paint($('#full'), own);
  waveColors = own ? [looks.vivid(own), looks.lighter(looks.vivid(own)), 'rgb(255 255 255 / .22)'] : undefined;
  fullColor = color;
  $('#full').style.setProperty('--head', color);
}

function fullscreen(on) {
  const el = $('#full');
  if (on === !el.hidden) return;
  if (on && !player.current()) return;
  el.hidden = !on;
  el.style.transform = '';
  $('.shell').inert = on;
  lyrics.opened(on);
  if (on) {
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

/* ---------- Compte et réglages ---------- */

let install = null;
addEventListener('beforeinstallprompt', (e) => { e.preventDefault(); install = e; });

const FADES = {
  dj: ['DJ', 'Scratch, rembobinage, montée, écho… calés sur la musique.'],
  fade: ['Fondu', 'Le titre baisse pendant que le suivant monte.'],
  off: ['Aucune', 'Un titre finit, le suivant commence.'],
};
const CHANNELS = { prod: 'Prod', dev: 'Bêta' };

/** Passe à l'autre version de l'app, servie à la même adresse : ni reconnexion, ni réglage perdu. */
async function switchChannel(to) {
  document.cookie = `mm_channel=${to}; Path=/; SameSite=Strict; Max-Age=34560000${location.protocol === 'https:' ? '; Secure' : ''}`;
  // Les fichiers gardés pour le hors ligne sont ceux de l'autre version.
  for (const k of await caches.keys()) if (k.startsWith('app-')) await caches.delete(k);
  location.reload();
}

function account() {
  let version = null;
  const draw = () => {
    const { mode, secs } = player.transition();
    return html`<h2>Réglages</h2>
      <a class="item" href="#/party">${icon('party')}<span>Soirée</span></a>
      ${install && sheetItem('install', 'add', 'Installer l’app sur cet appareil')}
      <div class="opt"><span>Transitions<small>${FADES[mode][1]}</small></span><div class="seg">${Object.entries(FADES).map(([id, [name]]) => html`<button data-do="fade" data-id="${id}" aria-pressed="${String(mode === id)}">${name}</button>`)}</div></div>
      ${mode !== 'off' && html`<label class="opt"><span>${mode === 'dj' ? 'Durée des mix superposés' : 'Durée du fondu'} <b id="secs">${secs} s</b></span><input type="range" min="2" max="20" value="${secs}" id="fadesecs" style="--v:${((secs - 2) / 18) * 100}%" aria-label="Durée en secondes"></label>`}
      ${version && html`<div class="opt"><span>Version ${version.version}<small>${version.channels.includes('prod') ? 'Prod : version stable. Bêta : dernières nouveautés, parfois instables.' : 'Il n’y a pas encore de version Prod.'}</small></span>
        <div class="seg">${Object.entries(CHANNELS).map(([id, name]) => html`<button data-do="channel" data-id="${id}" aria-pressed="${String(version.channel === id)}" ${version.channels.includes(id) ? '' : html`disabled`}>${name}</button>`)}</div></div>`}
      ${sheetItem('logout', 'person', 'Se déconnecter', 'danger')}`;
  };
  const d = sheet(draw(), {
    async onClick(what, b) {
      if (what === 'channel' && b.dataset.id !== version.channel) { b.disabled = true; await switchChannel(b.dataset.id); }
      if (what === 'fade') { shared.set('transition', b.dataset.id); $('.in', d).innerHTML = draw(); }
      if (what === 'install') { d.close(); install.prompt(); install = null; }
      if (what === 'logout') { d.close(); await leave(); }
    },
  });
  // Hors ligne, le choix n'est pas proposé : l'autre version ne pourrait pas se charger.
  fetch('/config.json').then((r) => r.json()).then((c) => { if (c.channels) { version = c; $('.in', d).innerHTML = draw(); } }).catch(() => {});
  d.addEventListener('input', (e) => {
    if (e.target.id !== 'fadesecs') return;
    settings.set('transition_secs', Number(e.target.value));
    $('#secs', d).textContent = `${e.target.value} s`;
    e.target.style.setProperty('--v', `${((e.target.value - 2) / 18) * 100}%`);
  });
  // Curseur lâché : la durée part vers les autres appareils.
  d.addEventListener('change', (e) => { if (e.target.id === 'fadesecs') shared.set('transition_secs', Number(e.target.value)); });
  const off = shared.onReceive(() => { $('.in', d).innerHTML = draw(); });
  d.addEventListener('close', off);
}

export async function leave() {
  await party.leave();
  devices.stop();
  player.clear();
  onair.forget();
  await log.forget().catch(() => {});
  mix.forget();
  await auth.logout();
  location.replace('/');
}
