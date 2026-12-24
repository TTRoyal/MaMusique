// Les pages sur grand écran : la copie de l'app PC (pc/src/ui/pages.rs). Toute retouche faite là-bas
// se refait ici, avec les mêmes mesures dans pc.css. Le téléphone garde ses propres gabarits (pages.js).
import * as bilan from './bilan.js';
import * as find from './find.js';
import * as likes from './likes.js';
import * as looks from './playlists.js';
import * as log from './log.js';
import { forYouRow, greeting, know, playButton } from './pages.js';
import { artistLinks, artistRoute, art, avatar, card, chips, empty, html, icon, pcTint, section, seedOf, shelf, time, titles } from './ui.js';

const enc = encodeURIComponent;
const LIKED = '#3D78C2', SURFACE2 = '#22304A';
const { playlistLook } = looks;

/* ---------- Cartes ---------- */

const square = (url, seed, glyph) => art(url, seed, { cls: 'fill', big: true, glyph });
export const albumCard = (a, sub = a.artist, glyph) => { know('album', a); return card(`#/album/${enc(a.id)}`, square(a.image, a.id, glyph), a.title, sub || ' '); };
export const artistCard = (a) => { know('artist', a); return card(artistRoute(a.id), avatar(a, 'fill'), a.name, 'Artiste'); };
const playlistCard = (sub) => (p) => { know('playlist', p); return card(`#/playlist/${enc(p.id)}`, playlistLook(p).art('fill', true), looks.nameOf(p), sub || (p.count ? titles(p.count) : 'Playlist')); };
const trackCard = (list) => (t, i) => card(null, square(t.thumbnail, seedOf(t)), t.title, t.artist || ' ', html`data-act="play" data-l="${list}" data-i="${i}"`);
const row = (width, items) => html`<div style="--card:${width}px">${shelf(items)}</div>`;

/* ---------- Listes de titres ---------- */

/** `album` : colonne de l'album quand il y a la place. */
export const rows = (tracks, { list = 'main', numbered = true, album = true } = {}) => html`<ul class="rows tracks ${album ? 'albums' : ''}">${tracks.map((t, i) => html`
<li class="row track" data-track="${t.id}">
  <button class="hit" data-act="play" data-l="${list}" data-i="${i}" aria-label="Lire ${t.title}"></button>
  ${numbered && html`<span class="num"><i>${i + 1}</i>${icon('play', 'go-on')}${icon('volume', 'here')}</span>`}
  ${art(t.thumbnail, seedOf(t), { cls: 's44' })}
  <span class="txt"><b>${t.title}</b><small>${artistLinks(t)}</small></span>
  ${album && html`<span class="alb">${t.album && (t.albumId ? html`<a href="#/album/${enc(t.albumId)}">${t.album}</a>` : t.album)}</span>`}
  <button class="ib love ${likes.has(t.id) ? 'on' : ''}" data-act="love" data-l="${list}" data-i="${i}" aria-label="Aimer ${t.title}" aria-pressed="${String(likes.has(t.id))}">${icon('heartO', 'off')}${icon('heart', 'onn')}</button>
  <span class="dur">${t.duration ? time(t.duration) : ''}</span>
  <button class="ib dots" data-act="menu" data-l="${list}" data-i="${i}" aria-label="Options pour ${t.title}">${icon('more')}</button>
</li>`)}</ul>`;

/* ---------- En-têtes ---------- */

const big = (s) => (new TextEncoder().encode(s).length > 28 ? 32 : 44);
export const head = ({ pic, kind = 'Playlist', title, sub, description, buttons, tint, cls = '' }) => html`
<header class="head ${cls}" style="--head:${tint}">${pic}<div class="who ${description ? 'more' : ''}"><small>${kind}</small><h1 style="font-size:${big(title)}px">${title}</h1>${description && html`<p class="desc">${description}</p>`}<p>${sub || ' '}</p></div></header>
<div class="acts">${buttons}</div>`;
export const round = (act, glyph, label, attrs = '') => html`<button class="disc" data-act="${act}" title="${label}" aria-label="${label}" ${attrs}>${icon(glyph)}</button>`;

/** Page d'une liste : `source` relie le bouton lecture à ce qui joue. */
export function trackPage(ctx, { tracks, source, playlist = null, after, none, album = true, ...h }) {
  ctx.lists = { main: { tracks, source, playlist } };
  return html`${head({ ...h, buttons: html`${playButton(source)}${round('shuffle', 'shuffle', 'Lecture aléatoire')}${after}` })}${tracks.length ? rows(tracks, { album }) : empty(none || 'Rien ici pour l’instant.')}`;
}

const SIMPLE = { liked: ['heart', LIKED], recent: ['history', SURFACE2], mix: ['star', '#458DC9'] };
const iconTile = (glyph, color, cls) => html`<span class="art ${cls}" style="background:${color}">${icon(glyph)}</span>`;
export function simple(key, title, source, tracks, ctx) {
  const [glyph, color] = SIMPLE[key];
  return trackPage(ctx, { tracks, source, title, tint: pcTint(null, 0.35, color), cls: 'fixed', pic: iconTile(glyph, color, 'xl sign'), sub: titles(tracks.length) });
}
export const simpleHead = (key, title) => { const [glyph, color] = SIMPLE[key]; return { title, tint: pcTint(null, 0.35, color), cls: 'fixed', pic: iconTile(glyph, color, 'xl sign') }; };

/* ---------- Accueil ---------- */

export function home(d, ctx) {
  const f = ctx.filter ?? 0;
  const music = f !== 2, lists = f !== 1;
  const recent = d.recent.slice(0, 20);
  const picks = d.mix.tracks.filter((t) => !log.isDisliked(t.id));
  ctx.lists = { recent: { tracks: recent, source: 'tes écoutes récentes' }, mix: { tracks: picks, source: 'ton mix du jour' } };
  const covers = [...new Map(picks.filter((t) => t.thumbnail).map((t) => [t.thumbnail, t])).values()].slice(0, 3);
  const names = [...new Set(picks.map((t) => t.artist).filter(Boolean))].slice(0, 3);
  const quick = [
    ['#/liked', iconTile('heart', LIKED, 's60'), 'Titres likés'], ['#/recent', iconTile('history', SURFACE2, 's60'), 'Récemment écoutés'],
    ...(picks.length ? [['#/mix', iconTile('star', 'rgb(90 184 255 / .85)', 's60'), 'Ton mix du jour']] : []),
  ];
  quick.push(...d.playlists.slice(0, 8 - quick.length).map((p) => { know('playlist', p); return [`#/playlist/${enc(p.id)}`, playlistLook(p).art('s60'), looks.nameOf(p)]; }));
  return html`
    <header class="hello"><h1>${greeting()}${d.me?.name && ` ${d.me.name}`}</h1>${chips(['Tout', 'Musique', 'Playlists'], f)}</header>
    <ul class="quick">${quick.map(([href, pic, name]) => html`<li><a href="${href}">${pic}<b>${name}</b></a></li>`)}</ul>
    ${music && bilan.homeCard(d.bilan)}
    ${music && picks.length > 0 && html`<div class="mix"><a class="hit" href="#/mix" aria-label="Ouvrir ton mix du jour"></a>
      <span class="fan">${[2, 1, 0].map((i) => art(covers[i]?.thumbnail, covers[i] ? seedOf(covers[i]) : `mix${i}`))}</span>
      <span class="txt"><small>Pour toi</small><b>Ton mix du jour</b><small>${titles(picks.length)} d'après tes écoutes${names.length > 0 && ` · ${names.join(', ')} et plus`}</small></span>${playButton('ton mix du jour', '', 'mix')}</div>`}
    ${forYouRow((cards) => row(170, cards))}
    ${music && recent.length > 0 && section('Récemment écoutés', row(170, recent.map(trackCard('recent'))), html`<a href="#/recent">Tout voir</a>`)}
    ${lists && d.playlists.length > 0 && section('Tes playlists', row(170, d.playlists.map(playlistCard())))}
    ${music && d.artists.length > 0 && section('Tes artistes préférés', row(160, d.artists.map(artistCard)))}
    ${music && d.related.length > 0 && section(`Parce que tu écoutes ${d.seed.name}`, row(160, d.related.map(artistCard)))}
    ${music && d.releases.length > 0 && section('Nouveautés', row(170, d.releases.map((a) => albumCard(a))))}`;
}

/* ---------- Recherche ---------- */

const KINDS = ['Tout', 'Titres', 'Artistes', 'Albums', 'Playlists'];
const NONE = [null, 'Aucun titre trouvé.', 'Aucun artiste trouvé.', 'Aucun album trouvé.', 'Aucune de tes playlists ne porte ce nom.'];

export function results(ctx) {
  const q = (ctx.query || '').trim(), r = ctx.found, f = ctx.kind || 0;
  if (q.length < 2) return html`<div class="ask-first">${empty('Cherche un titre, un artiste, un album ou une de tes playlists.')}</div>`;
  const bar = html`<div class="chips">${KINDS.map((l, i) => html`<button data-act="kind" data-i="${i}" aria-pressed="${String(f === i)}">${l}</button>`)}</div>`;
  if (ctx.error) return html`${bar}${empty(ctx.error)}`;
  if (!r) return html`${bar}<p class="wait"><i class="spin"></i></p>`;
  const lists = [null, r.tracks, r.artists, r.albums, r.playlists];
  if (!lists.some((l) => l?.length)) return html`${bar}${empty(`Aucun résultat pour « ${q} ».`)}`;
  if (f && !lists[f].length) return html`${bar}<div class="less">${empty(NONE[f])}</div>`;
  ctx.lists = { main: { tracks: r.tracks, source: `Recherche « ${q} »` } };
  const shows = (i) => (!f || f === i) && lists[i].length > 0;
  return html`${bar}
    ${!f && (r.tracks.length > 0 || r.artists.length > 0) && html`<div class="first">${section('Meilleur résultat', best(q, r))}${section('Titres', rows(r.tracks.slice(0, 5), { numbered: false, album: false }))}</div>`}
    ${f === 1 && section('Titres', rows(r.tracks))}
    ${shows(2) && section('Artistes', row(150, r.artists.map(artistCard)))}
    ${shows(3) && section('Albums', row(150, r.albums.map((a) => albumCard(a))))}
    ${shows(4) && section('Playlists', row(150, r.playlists.map(playlistCard('Playlist'))))}`;
}

function best(q, r) {
  const a = find.bestArtist(q, r), t = r.tracks[0];
  if (a) {
    know('artist', a);
    return html`<div class="best"><a class="hit" href="${artistRoute(a.id)}" aria-label="${a.name}"></a>${avatar(a, 's110')}<b class="name30">${a.name}</b><i class="tag">Artiste</i>
      <button class="play" data-act="playartist" data-id="${a.id}" data-name="${a.name}" aria-label="Lire ${a.name}">${icon('play')}</button></div>`;
  }
  return t && html`<div class="best"><button class="hit" data-act="play" data-i="0" aria-label="Lire ${t.title}"></button>${art(t.thumbnail, seedOf(t), { cls: 's110', big: true })}<b>${t.title}</b><small>${t.artist}</small><i class="tag">Titre</i><span class="play">${icon('play')}</span></div>`;
}

/* ---------- Artiste ---------- */

const plural = (n, word) => `${n} ${word}${n > 1 ? 's' : ''}`;
const artistHead = (a, sub) => html`<header class="head star" style="--head:${a.image ? pcTint(a.id) : pcTint(a.id, 0.5)}">${avatar(a, 'xl')}
  <div class="who ${sub ? '' : 'bare'}"><small>Artiste</small><h1 data-fit="64,32">${a.name}</h1>${sub && html`<p>${sub}</p>`}</div></header>`;
export const artistWait = (a) => html`${artistHead(a, '')}<p class="wait"><i class="spin"></i></p>`;

export function artist({ artist: a, tracks, albums, related, on }, ctx) {
  const full = ctx.all && ctx.songs;
  const songs = full || tracks;
  ctx.lists = { main: { tracks: songs, source: a.name } };
  return html`${artistHead(a, albums.length ? plural(albums.length, 'album') : tracks.length ? titles(tracks.length) : '')}
    <div class="acts star">${playButton(a.name)}<button class="disc" data-act="shuffle" title="Lecture aléatoire" aria-label="Lecture aléatoire">${icon('shuffle')}</button>
      <button class="follow" data-act="follow" aria-pressed="${String(on)}">${icon(on ? 'check' : 'add')}${on ? 'Abonné' : 'Suivre'}</button>
      <button class="disc" data-act="artistmenu" title="Plus d’options" aria-label="Plus d’options">${icon('more')}</button></div>
    ${!tracks.length && !albums.length && !related.length && empty('Rien à afficher pour cet artiste pour l’instant.')}
    ${tracks.length > 0 && html`${section(full ? `Toutes les chansons (${full.length})` : 'Titres phares', rows(ctx.all ? songs : songs.slice(0, 5)))}
      ${ctx.all && !full ? html`<p class="wait"><i class="spin"></i></p>` : html`<button class="all" data-act="all">${ctx.all ? 'Afficher moins' : 'Voir toutes les chansons'}</button>`}`}
    ${albums.length > 0 && section('Albums', html`<ul class="grid" style="--min:168px">${albums.map((x) => albumCard(x, [x.kind || 'Album', x.year].filter(Boolean).join(' · '), 'album'))}</ul>`)}
    ${related.length > 0 && section('Artistes similaires', html`<ul class="grid people" style="--min:150px">${related.slice(0, 12).map(artistCard)}</ul>`)}`;
}
