// Les pages. Chacune donne `key`, `load()` et `view(données, contexte)`.
// `ctx.lists` relie les boutons « lire » d'une page aux titres qu'ils lancent.
import * as api from './api.js';
import * as bilan from './bilan.js';
import * as desk from './desk.js';
import * as find from './find.js';
import { ALL, byTaste, genre } from './genres.js';
import * as homerows from './homerows-ui.js';
import * as readyPlay from './ready-play.js';
import { GROUPS, readyList } from './ready.js';
import * as likes from './likes.js';
import * as log from './log.js';
import * as mix from './mix.js';
import { podcast, podcasts, radios } from './onair-pages.js';
import { page as party } from './party-ui.js';
import * as player from './deck.js';
import { notice } from './outage-ui.js';
import { nameOf } from './profile.js';
import { meButton } from './account.js';
import {
  HEADER, artistRoute, art, avatar, card, chips, confirm, empty, fail, headerColor, html, icon, linkRow, menu, menuItem,
  pcTint, prompt, section, seedOf, sheet, sheetItem, shelf, skeleton, styleBadge, tile, titles, toast, trackRow, wide,
} from './ui.js';
import { editPlaylist } from './playlist-editor.js';
import { albumTitle, splitArtists } from './normalize.js';
import * as looks from './playlists.js';

const { playlistLook } = looks;

const none = (p, v = []) => p.catch(() => v);
const enc = encodeURIComponent;
/** Ce qu'on sait déjà d'une page avant de l'avoir chargée. */
export const previews = new Map();
export const know = (kind, x) => { previews.set(`${kind}:${x.id}`, x); return x; };

export const playButton = (source, cls = '', list = 'main') => html`
<button class="play ${cls}" data-act="playall" data-l="${list}" data-source="${source}" aria-label="Lire ${source}">${icon('play', 'p')}${icon('pause', 'q')}</button>`;

/** Bouton lecture sur une pochette, montré au survol (`.pick` dans app.css). `from` : playlist, liked, week, album, artist, style ou ready. */
export const pickButton = (name, id, from = 'playlist') => html`
<button class="play pick" data-act="pick" data-from="${from}" data-id="${id}" data-name="${name}" aria-label="Lire ${name}">${icon('play', 'p')}${icon('pause', 'q')}<i class="spin"></i></button>`;
/** Le même sur un titre : `i` est sa place dans la liste `list` de la page. */
export const trackPick = (t, list, i, act = 'pick') => html`
<button class="play pick" data-act="${act}" data-from="track" data-id="${t.id || ''}" data-name="${t.title}" data-l="${list}" data-i="${i}" aria-label="Lire ${t.title}">${icon('play', 'p')}${icon('pause', 'q')}</button>`;
export const LIKED_SOURCE = 'tes titres likés';
/** Les titres que lance ce bouton, avec les options de `playQueue`. */
export async function picked({ from, id, name }) {
  if (from === 'liked') return { tracks: await likes.tracks(), source: LIKED_SOURCE };
  if (from === 'week') return { tracks: mix.allowed((await mix.week()).find((w) => w.id === id)?.tracks || []), source: name };
  if (from === 'album') {
    const { album: a, tracks } = await api.album(id);
    return { tracks, source: `l’album ${albumTitle(a.title, name, tracks)}` };
  }
  if (from === 'artist') { const { artist: a, tracks } = await api.artist(id); return { tracks, source: a.name }; }
  if (from === 'style') return { tracks: mix.allowed((await api.style(genre(id), mix.dayNumber())).tracks), source: name };
  if (from === 'ready') return { tracks: await readyPlay.start(name, await api.readySongs(readyList(id), mix.dayNumber())), source: name, shuffle: false };
  const { playlist: p, tracks } = await api.playlist(id);
  looks.learn(id, tracks);
  return { tracks, source: `la playlist ${p.name}`, playlist: id };
}

const glyphTile = (name, color, cls) => html`<span class="art ${cls}" style="background:${color}">${icon(name)}</span>`;
const LIKED = '#3D78C2';
const ALT = '#22304A';

const albumCard = (a) => { know('album', a); return card(`#/album/${enc(a.id)}`, html`${art(a.image, a.id, { cls: 'fill', big: true })}${pickButton(a.title, a.id, 'album')}`, a.title, a.artist || a.year || 'Album'); };
const artistCard = (a) => { know('artist', a); return html`<li class="card person"><a class="hit" href="${artistRoute(a.id)}" aria-label="${a.name}"></a>${avatar(a, 'fill')}${pickButton(a.name, a.id, 'artist')}<b>${a.name}</b></li>`; };
const playlistCard = (p) => { know('playlist', p); return card(`#/playlist/${enc(p.id)}`, html`${playlistLook(p).art('fill', true)}${pickButton(p.name, p.id)}`, p.name, p.count ? titles(p.count) : 'Playlist'); };
export const showCard = (s) => { know('podcast', s); return card(`#/podcast/${enc(s.id)}`, art(s.image, s.id, { cls: 'fill', glyph: 'podcast' }), s.name, s.author); };
const trackCard = (list) => (t, i) => html`<li class="card" data-track="${t.id}"><button class="hit" data-act="play" data-l="${list}" data-i="${i}" aria-label="Lire ${t.title}"></button>${art(t.thumbnail, t.id, { cls: 'fill', big: true })}${styleBadge(t)}${trackPick(t, list, i)}<b>${t.title}</b><small>${t.artist}</small></li>`;

/* ---------- Playlists de la semaine ---------- */

let week = [];
/** Calculées après l'accueil : elles s'y ajoutent quand elles sont prêtes. */
const loadForYou = () => mix.week().then((list) => { if (list !== week) { week = list; looks.changed(); } }, (e) => console.warn('playlists de la semaine', e.message));
export const forYouCover = (w) => {
  const [, motif, glyph, color] = /^drawn:(\w+):(\w+):(#\w+)$/.exec(w.image || '') || [];
  return color ? (cls) => html`<span class="art ${cls}">${looks.drawing(motif, glyph, color)}</span>` : (cls) => art(w.image, w.id, { cls, big: true });
};
const forYouColor = (w) => /#\w{6}$/.exec(w.image?.startsWith('drawn:') ? w.image : '')?.[0];

/* ---------- Accueil ---------- */

export const greeting = () => { const h = new Date().getHours(); return h >= 5 && h < 12 ? 'Bonjour' : h >= 12 && h < 18 ? 'Bon après-midi' : 'Bonsoir'; };

/** « Pour toi » : le mix du jour en carte double, le bilan annoncé, puis `more` (d'autres cartes). '' s'il n'y a rien. */
export function forYou(picks, announced) {
  picks ||= [];
  const covers = [...new Map(picks.filter((t) => t.thumbnail).map((t) => [t.thumbnail, t])).values()].slice(0, 3);
  const names = [...new Set(picks.map((t) => t.artist).filter(Boolean))].slice(0, 3);
  const mixCard = picks.length > 0 && html`<li class="card wide"><a class="hit" href="#/mix" aria-label="Ouvrir ton mix du jour"></a>
    <span class="mix"><span class="fan">${[2, 1, 0].map((i) => art(covers[i]?.thumbnail, covers[i] ? seedOf(covers[i]) : `mix${i}`))}</span><span class="names">${names.map((n) => html`<small>${n}</small>`)}</span></span>
    ${playButton('ton mix du jour', '', 'mix')}<b>Ton mix du jour</b><small>${titles(picks.length)} d’après tes écoutes</small></li>`;
  const cards = [mixCard, announced && bilan.homeCard(announced), ...week.map((w) => card(`#/pourtoi/${w.id}`, html`${forYouCover(w)('fill')}${pickButton(w.name, w.id, 'week')}`, w.name, w.about))].filter(Boolean);
  return cards.length ? html`<div class="foryou">${section('Pour toi', shelf(cards))}</div>` : '';
}

/** L'historique à jour (ici et sur les autres appareils), puis ce que `loaded` a en plus. */
const withHistory = (loaded) => api.uniq([...log.history(), ...loaded]);

const home = {
  key: 'home',
  skeleton: () => html`<div class="${wide() ? 'hello' : 'pad'}"><h1>${greeting()}</h1></div>${skeleton()}`,
  async load() {
    // La bibliothèque sert aussi au mix : lue une seule fois.
    const lib = mix.library();
    const [me, releases, playlists, l, m, b] = await Promise.all([
      none(api.me(), null), none(api.newReleases()), none(api.myPlaylists()), none(lib, { artists: [], recent: [] }), none(mix.mix(), { tracks: [] }), none(bilan.announced(), null),
    ]);
    if (!me && !playlists.length && !m.tracks.length) await api.me(); // tout a échoué : montrer pourquoi
    const seed = l.artists[0] || null;
    const related = seed ? await none(api.relatedArtists(seed.id)) : [];
    loadForYou();
    homerows.load(l.artists);
    return { me, releases, playlists, artists: l.artists, recent: l.recent, mix: m, bilan: b, seed, related: related.filter((a) => a.id) };
  },
  view(d, ctx) {
    if (wide()) return desk.home({ ...d, recent: withHistory(d.recent) }, ctx);
    const f = ctx.filter ?? 0;
    const music = f !== 2, lists = f !== 1;
    const recent = withHistory(d.recent).slice(0, 12);
    const picks = d.mix.tracks.filter((t) => !log.isDisliked(t.id));
    ctx.lists = { recent: { tracks: recent, source: 'tes écoutes récentes' }, mix: { tracks: picks, source: 'ton mix du jour' } };
    const quick = [
      ['#/liked', glyphTile('heart', LIKED, 's56'), 'Titres likés', pickButton('Titres likés', '', 'liked')],
      ...homerows.shortcuts(d.playlists).map((p) => { know('playlist', p); return [`#/playlist/${enc(p.id)}`, playlistLook(p).art('s56'), p.name, pickButton(p.name, p.id)]; }),
    ];
    return html`${notice()}
      <header class="pad top"><h1>${greeting()} ${nameOf(d.me)}</h1>${meButton(d.me)}</header>
      ${chips(['Tout', 'Musique', 'Playlists'], f)}
      <ul class="quick">${quick.map(([href, pic, name, play]) => html`<li><a href="${href}">${pic}<b>${name}</b></a>${play}</li>`)}</ul>
      ${forYou(music && picks, music && d.bilan) || (music && section('Pour toi', empty('Écoute ou aime quelques titres et tes recommandations apparaîtront ici.')))}
      ${music && homerows.resume(ctx)}
      ${music && recent.length > 0 && section('Récemment écoutés', shelf(recent.map(trackCard('recent'))), html`<a href="#/recent">Tout voir</a>`)}
      ${!f && homerows.podcasts()}
      ${music && homerows.after(ctx)}
      ${music && d.artists.length > 0 && section('Tes artistes préférés', shelf(d.artists.map(artistCard)))}
      ${lists && section('Tes playlists', shelf([html`<li class="card"><button class="hit" data-act="newplaylist" aria-label="Nouvelle playlist"></button><span class="art fill new">${icon('add')}</span><b>Nouvelle playlist</b></li>`, ...d.playlists.map(playlistCard)]))}
      ${music && d.related.length > 0 && section(`Parce que tu écoutes ${d.seed.name}`, shelf(d.related.map(artistCard)))}
      ${music && d.releases.length > 0 && section('Nouveautés', shelf(d.releases.map(albumCard)))}`;
  },
  get acts() { return homerows.acts; },
};

/* ---------- Recherche ---------- */

function best(q, r) {
  const same = (s) => s.toLowerCase() === q.toLowerCase();
  const a = find.bestArtist(q, r);
  if (a) return { href: artistRoute(a.id), pic: avatar(a, 's84'), title: a.name, sub: 'Artiste' };
  const al = r.albums.find((x) => same(x.title)) || (!r.tracks.length && r.albums[0]);
  if (al) return { href: `#/album/${enc(al.id)}`, pic: art(al.image, al.id, { cls: 's84' }), title: al.title, sub: ['Album', al.artist].filter(Boolean).join(' · ') };
  const t = r.tracks[0];
  return t && { pic: art(t.thumbnail, t.id, { cls: 's84' }), title: t.title, sub: `Titre · ${t.artist}` };
}

/* ---------- Recherche avant la frappe ---------- */

const ABOUT = { artist: 'Artiste', album: 'Album', track: 'Titre', playlist: 'Playlist' };
/** Ce qu'une recherche récente montre et ouvre. `cls` : taille de l'image. */
function recentItem(s, i, ctx) {
  const id = s.id.slice(s.kind.length + 1), x = { id, image: s.image || null };
  const item = { title: s.title, sub: [ABOUT[s.kind], s.kind !== 'artist' && s.by].filter(Boolean).join(' · ') };
  if (s.kind === 'track') {
    ctx.lists[`recent${i}`] = { tracks: [s.track], source: s.title };
    return { ...item, attrs: html`data-act="play" data-l="recent${i}" data-i="0"`, pic: (cls) => html`${art(s.image, seedOf(s.track), { cls, big: cls === 'fill' })}${trackPick(s.track, `recent${i}`, 0)}` };
  }
  if (s.kind === 'artist') { const a = know('artist', { ...x, name: s.title }); return { ...item, href: artistRoute(id), pic: (cls) => html`${avatar(a, cls)}${pickButton(s.title, id, 'artist')}` }; }
  if (s.kind === 'album') { know('album', { ...x, title: s.title, artist: s.by || '' }); return { ...item, href: `#/album/${enc(id)}`, pic: (cls) => html`${art(s.image, id, { cls, big: cls === 'fill' })}${pickButton(s.title, id, 'album')}` }; }
  const p = know('playlist', { ...x, name: s.title });
  return { ...item, href: `#/playlist/${enc(id)}`, pic: (cls) => html`${playlistLook(p).art(cls, cls === 'fill')}${pickButton(s.title, id)}` };
}
/** Le bouton reste affiché sur le style en cours, et se montre au survol sur les autres. */
export const genreTile = (g) => html`<div class="genre" style="background:${looks.header(g.color, 0.18)}"><a class="hit" href="#/style/${g.id}" aria-label="${g.name}"></a><b>${g.name}</b><span>${looks.drawing(g.motif, '', g.color)}</span>${pickButton(g.name, g.id, 'style')}</div>`;

/** Recherches récentes, puis les styles à parcourir. */
function beforeTyping(ctx) {
  ctx.lists = {};
  const big = wide();
  const recent = log.searches().filter((s) => ABOUT[s.kind] && !log.isHidden(s.id.slice(9)) && (s.kind !== 'track' || s.track?.id)).map((s, i) => {
    const r = recentItem(s, i, ctx);
    const hit = r.href ? html`<a class="hit" href="${r.href}" aria-label="${r.title}"></a>` : html`<button class="hit" ${r.attrs} aria-label="Lire ${r.title}"></button>`;
    const drop = html`<button class="${big ? 'disc' : 'ib'} unsee" data-act="forget" data-id="${s.id}" title="Retirer" aria-label="Retirer ${r.title}">${icon('close')}</button>`;
    return big ? html`<li class="card">${hit}${r.pic('fill')}<b>${r.title}</b><small>${r.sub}</small>${drop}</li>`
      : html`<li class="row">${hit}${r.pic('s46')}<span class="txt"><b>${r.title}</b><small>${r.sub}</small></span>${drop}</li>`;
  });
  return html`<div class="before">${recent.length > 0 && section('Recherches récentes', html`<ul class="${big ? 'shelf' : 'rows'}">${recent}</ul>`, html`<button data-act="forget" data-id="${ALL}">Effacer</button>`)}
    ${section('Parcourir par style', html`<div class="genres">${byTaste(log.heardStyles()).map(genreTile)}</div>`)}</div>`;
}

const search = {
  key: 'search', live: true,
  load: async () => { log.askStyles(); return null; },
  // Sur grand écran, le champ est dans la barre du haut.
  view: (_, ctx) => wide() ? html`<div id="results" aria-live="polite">${search.results(ctx)}</div>` : html`
    <div class="pad stick asking"><h1>Recherche</h1><label class="find">${icon('search')}<input type="search" id="q" value="${ctx.query || ''}" placeholder="Titres, artistes, albums, playlists" aria-label="Rechercher" autocomplete="off" autocapitalize="off" spellcheck="false" enterkeyhint="search"></label>
    ${chips(['Titres', 'Albums', 'Artistes', 'Playlists'], ctx.filter ?? null)}</div><div id="results" aria-live="polite">${search.results(ctx)}</div>`,
  results(ctx) {
    const q = (ctx.query || '').trim();
    if (q.length < 2) return beforeTyping(ctx);
    if (wide()) return desk.results(ctx);
    const r = ctx.found, f = ctx.filter ?? null;
    if (ctx.error) return empty(ctx.error);
    if (!r) return skeleton(6);
    const all = f === null;
    ctx.lists = { main: { tracks: r.tracks, source: `Recherche « ${q} »` } };
    const lists = { 0: r.tracks, 1: r.albums, 2: r.artists, 3: r.playlists };
    if (all ? !Object.values(lists).some((l) => l.length) : !lists[f].length) return empty(f === 3 ? 'Aucune de tes playlists ne porte ce nom.' : 'Aucun résultat.');
    const b = all && best(q, r);
    // « Tout » montre un aperçu de chaque type ; les filtres donnent la liste complète.
    const block = (i, title, rows, max = 6) => (all || f === i) && lists[i].length > 0 && html`${all && html`<header class="sec"><h2>${title}</h2></header>`}<ul class="rows">${(all ? lists[i].slice(0, max) : lists[i]).map(rows)}</ul>`;
    return html`${b && html`<div class="best">${b.href ? html`<a class="hit" href="${b.href}" aria-label="${b.title}"></a>` : html`<button class="hit" data-act="play" data-i="0" aria-label="Lire ${b.title}"></button>`}${b.pic}<span class="txt"><small>MEILLEUR RÉSULTAT</small><b>${b.title}</b><small>${b.sub}</small></span></div>`}
      ${block(2, 'Artistes', (a) => { know('artist', a); return linkRow(artistRoute(a.id), html`${avatar(a, 's48')}${pickButton(a.name, a.id, 'artist')}`, a.name, 'Artiste'); }, 3)}
      ${block(0, 'Titres', (t, i) => trackRow(t, i))}
      ${block(1, 'Albums', (a) => { know('album', a); return linkRow(`#/album/${enc(a.id)}`, html`${art(a.image, a.id, { cls: 's48' })}${pickButton(a.title, a.id, 'album')}`, a.title, ['Album', a.artist].filter(Boolean).join(' · ')); })}
      ${block(3, 'Playlists', playlistRow)}`;
  },
  async run(q) {
    const [r, mine, more] = await Promise.all([api.searchAll(q), none(playlists()), none(api.searchPlaylists(q))]);
    const local = mine.filter((p) => find.matches(p.name, q));
    return { ...r, playlists: api.uniq([...local, ...more]) };
  },
  /** Un résultat vient d'être ouvert ou lancé : il rejoint les recherches récentes. */
  picked(ctx, el) {
    const b = el.closest('#results a[href], #results [data-act="play"], #results [data-act="playartist"]');
    // Le nom d'artiste ou d'album écrit dans la ligne d'un titre ne compte pas.
    if (!b || (b.matches('a') && b.closest('.track'))) return;
    if (b.dataset.act === 'play') {
      const t = ctx.lists[b.dataset.l || 'main'].tracks[b.dataset.i];
      return remember('track', t, t.title, t.artist, t.thumbnail, { track: log.trackJson(t) });
    }
    const [, kind, raw] = b.dataset.act ? ['', 'artist', enc(b.dataset.id)] : /^#\/(artist|album|playlist)\/(.+)$/.exec(b.getAttribute('href')) || [];
    if (!kind) return;
    const id = decodeURIComponent(raw), x = previews.get(`${kind}:${id}`) || (id.startsWith('name:') && { id, name: id.slice(5) });
    if (x) remember(kind, x, x.name || x.title, kind === 'album' && x.artist, x.image);
  },
  acts: {
    forget(_, b) { log.add('search', { search: { id: b.dataset.id }, on: false }); },
    kind(ctx, b) { ctx.kind = Number(b.dataset.i); ctx.redraw(); },
    async playartist(_, b) {
      try {
        const { tracks } = await api.artist(b.dataset.id);
        if (tracks.length) player.playQueue(tracks, 0, { source: b.dataset.name, shuffle: false });
      } catch (e) { fail(e, 'Impossible de lire cet artiste'); }
    },
  },
};

const remember = (kind, x, title, by, image, more) => log.add('search', { search: { id: `${kind}:${x.id}`, kind, title, ...(by ? { by } : {}), ...(image ? { image } : {}), ...more }, on: true });

const playlistRow = (p) => { know('playlist', p); return linkRow(`#/playlist/${enc(p.id)}`, html`${playlistLook(p).art('s48')}${pickButton(p.name, p.id)}`, p.name, ['Playlist', p.count && titles(p.count)].filter(Boolean).join(' · ')); };

/* ---------- Bibliothèque ---------- */

let mine = null;
/** Tes playlists, partagées entre les pages. */
export const playlists = (fresh) => { if (fresh || !mine) mine = api.myPlaylists().catch((e) => { mine = null; throw e; }); return mine; };

const library = {
  key: 'library',
  async load() {
    const [p, a, r] = await Promise.all([playlists(true), none(api.savedAlbums()), none(api.followedArtists())]);
    return { playlists: p, albums: a, artists: r };
  },
  view(d, ctx) {
    const f = ctx.filter ?? null, all = f === null;
    return html`<header class="pad top"><h1>Bibliothèque</h1><button class="ib" data-act="newplaylist" aria-label="Nouvelle playlist">${icon('add')}</button></header>
      ${chips(['Playlists', 'Albums', 'Artistes'], f)}
      <ul class="rows">
      ${(all || f === 0) && [linkRow('#/liked', html`${glyphTile('heart', LIKED, 's48')}${pickButton('Titres likés', '', 'liked')}`, 'Titres likés', 'Playlist'), linkRow('#/recent', glyphTile('history', ALT, 's48'), 'Récemment écoutés', 'Historique'), linkRow('#/bilan', glyphTile('bilan', '#2E7D6B', 's48'), 'Bilan', 'Ton mois et ton année en musique'), ...d.playlists.map(playlistRow)]}
      ${(all || f === 1) && d.albums.map((a) => { know('album', a); return linkRow(`#/album/${enc(a.id)}`, html`${art(a.image, a.id, { cls: 's48' })}${pickButton(a.title, a.id, 'album')}`, a.title, ['Album', a.artist].filter(Boolean).join(' · ')); })}
      ${(all || f === 2) && d.artists.map((a) => { know('artist', a); return linkRow(artistRoute(a.id), html`${avatar(a, 's48')}${pickButton(a.name, a.id, 'artist')}`, a.name, 'Artiste'); })}
      </ul>
      ${f === 1 && !d.albums.length && empty('Aucun album enregistré. Ouvre un album et touche le cœur.')}
      ${f === 2 && !d.artists.length && empty('Tu ne suis aucun artiste pour l’instant.')}`;
  },
};

/* ---------- Listes de titres ---------- */

export const head = ({ pic, kind, title, sub, description, buttons, color }) => html`
<header class="head" style="--head:${color || HEADER}"><button class="ib back" data-act="back" aria-label="Retour">${icon('back')}</button>
  ${pic}<div class="who">${kind && html`<small>${kind}</small>`}<h1>${title}</h1>${sub && html`<p>${sub}</p>`}${description && html`<p class="desc">${description}</p>`}</div>
  <div class="acts">${buttons}</div></header>`;
const shuffleButton = html`<button class="ib" data-act="shuffle" aria-label="Lecture aléatoire">${icon('shuffle')}</button>`;

function trackPage(ctx, { tracks, source, playlist = null, numbered, before, lead, after, none: nothing, ...h }) {
  ctx.lists = { main: { tracks, source, playlist } };
  return html`${head({ ...h, buttons: html`${before}${shuffleButton}<span class="grow"></span>${playButton(source)}` })}
    ${lead}${tracks.length ? html`<ul class="rows">${tracks.map((t, i) => trackRow(t, i, { numbered }))}</ul>` : nothing}${after}`;
}
export const waiting = (h) => html`${wide() ? desk.head(h) : head(h)}${skeleton()}`;

const simple = (key, title, source, load, sub, nothing, now = (tracks) => tracks) => ({
  key, load,
  color: (d) => d[0]?.thumbnail,
  skeleton: () => waiting(wide() ? desk.simpleHead(key, title) : { pic: art(null, title, { cls: 'xl' }), title }),
  view(loaded, ctx) {
    const tracks = now(loaded);
    if (wide()) return desk.simple(key, title, source, tracks, ctx);
    return trackPage(ctx, { tracks, source, title, color: ctx.color, pic: art(tracks[0]?.thumbnail, title, { cls: 'xl', big: true }), sub: sub(tracks), none: empty(nothing) });
  },
});

const liked = simple('liked', 'Titres likés', LIKED_SOURCE, likes.tracks, (l) => `Playlist · ${titles(l.length)}`, 'Touche le cœur d’un titre pour le retrouver ici.');
const recent = simple('recent', 'Récemment écoutés', 'tes écoutes récentes', api.recentlyPlayed, (l) => titles(l.length), 'Tes prochaines écoutes apparaîtront ici.', withHistory);
const mixPage = simple('mix', 'Ton mix du jour', 'ton mix du jour', async () => (await mix.mix()).tracks, (l) => `${titles(l.length)} · pour toi`, 'Écoute ou aime quelques titres pour avoir ton mix.');

const kept = new Set();
const pourtoi = (id) => ({
  key: `pourtoi:${id}`,
  async load() {
    const [list, own] = await Promise.all([mix.week(), none(playlists())]);
    const w = list.find((x) => x.id === id);
    if (!w) throw new Error('Cette playlist n’est plus proposée.');
    if (own.some((p) => p.name === savedName(w))) kept.add(savedName(w)); else kept.delete(savedName(w));
    return w;
  },
  color: (w) => { const c = forYouColor(w); return c ? { fixed: looks.header(c) } : w.image; },
  skeleton: () => { const w = week.find((x) => x.id === id); return waiting({ pic: w ? forYouCover(w)('xl') : art(null, id, { cls: 'xl' }), kind: 'Playlist pour toi', title: w?.name || ' ', tint: pcTint(id) }); },
  view(w, ctx) {
    const c = forYouColor(w), tracks = mix.allowed(w.tracks), done = kept.has(savedName(w));
    const page = { tracks, source: w.name, kind: 'Playlist pour toi', title: w.name, description: w.about, pic: forYouCover(w)('xl'), sub: `${titles(tracks.length)} · nouvelle sélection lundi` };
    const label = done ? 'Enregistrée dans tes playlists' : 'Enregistrer dans tes playlists', off = done ? html`disabled` : '';
    if (wide()) return desk.trackPage(ctx, { ...page, tint: c ? looks.header(c) : pcTint(id), after: desk.round('keep', done ? 'check' : 'add', label, off) });
    return trackPage(ctx, { ...page, color: c ? looks.header(c) : ctx.color, before: html`<button class="custom" data-act="keep" aria-label="${label}" ${off}>${icon(done ? 'check' : 'add')}${done ? 'Enregistrée' : 'Enregistrer'}</button>`, none: empty('Aucun titre.') });
  },
  acts: {
    /** Une copie dans tes playlists : elle reste quand la sélection change. */
    async keep(ctx) {
      const name = savedName(ctx.data);
      if (kept.has(name)) return;
      kept.add(name);
      ctx.redraw();
      try {
        const p = await api.createPlaylist(name);
        if (!p.id) throw new Error('SB’Music n’a pas créé la playlist.');
        await api.addToPlaylist(p.id, mix.allowed(ctx.data.tracks).map((t) => t.id));
        toast(`Playlist « ${name} » créée`);
      } catch (e) { kept.delete(name); ctx.redraw(); fail(e, 'Impossible d’enregistrer la playlist'); }
      await none(playlists(true));
      ctx.stale('library', 'home');
    },
  },
});
/** Page d'un style : les artistes du jour et leurs titres. */
const style = (id) => {
  const g = genre(id);
  if (!g) return search;
  const tint = looks.header(g.color);
  const top = { pic: html`<span class="art xl">${looks.drawing(g.motif, '', g.color)}</span>`, kind: 'Style', title: g.name, tint, color: tint };
  return {
    key: `style:${id}`,
    load: () => api.style(g, mix.dayNumber()),
    color: () => ({ fixed: tint }),
    skeleton: () => waiting(top),
    broken: () => (wide() ? desk.head(top) : head(top)),
    view(d, ctx) {
      const tracks = mix.allowed(d.tracks), big = wide();
      const lead = html`${section('Artistes', big ? html`<div style="--card:150px">${shelf(d.artists.map(desk.artistCard))}</div>` : shelf(d.artists.map(artistCard)))}<header class="sec"><h2>Titres</h2></header>`;
      const page = { ...top, tracks, source: g.name, sub: `${titles(tracks.length)} · nouveau choix chaque jour`, lead };
      return big ? desk.trackPage(ctx, page) : trackPage(ctx, { ...page, none: empty('Aucun titre.') });
    },
  };
};

/** Toutes les playlists toutes prêtes, par famille. */
const pretes = {
  key: 'pretes',
  load: async () => null,
  view: () => html`<div class="${wide() ? 'hello' : 'pad stick'}"><h1>Playlists toutes prêtes</h1></div>${GROUPS.map((g) => section(g.name, homerows.readyRow(g.lists)))}`,
};
const READY_SUB = { TOP: 'mis à jour chaque jour', KEEP: 'mis à jour par Deezer', MIX: 'nouvel ordre chaque jour' };
/** Une playlist toute prête : ses titres viennent de Deezer et sont cherchés sur SB'Music quand on les lance. */
const prete = (id) => {
  const r = readyList(id);
  if (!r) return pretes;
  const tint = looks.header(r.color);
  const top = { pic: homerows.readyCover(r, 'xl'), kind: 'Playlist toute prête', title: r.name, description: r.about, tint, color: tint };
  return {
    key: `prete:${id}`,
    load: () => api.readySongs(r, mix.dayNumber()),
    color: () => ({ fixed: tint }),
    skeleton: () => waiting(top),
    broken: () => (wide() ? desk.head(top) : head(top)),
    view(songs, ctx) {
      ctx.songs = { main: { songs, source: r.name } };
      const busy = ctx.songBusy === 'all' ? 'busy' : '';
      const play = html`<button class="play ${busy}" data-act="playready" data-source="${r.name}" aria-label="Lire ${r.name}">${icon('play', 'p')}${icon('pause', 'q')}<i class="spin"></i></button>`;
      const h = { ...top, sub: `${titles(songs.length)} · ${READY_SUB[r.order]}` };
      return html`${wide() ? desk.head({ ...h, buttons: html`${play}${desk.round('mixready', 'shuffle', 'Lecture aléatoire')}` })
        : head({ ...h, buttons: html`<button class="ib" data-act="mixready" aria-label="Lecture aléatoire">${icon('shuffle')}</button><span class="grow"></span>${play}` })}${homerows.songRows(ctx, 'main', songs, r.order === 'TOP')}`;
    },
    acts: {
      song: homerows.acts.song,
      songmenu: homerows.acts.songmenu,
      playready: (ctx) => player.playOrToggle(r.name, () => startReady(ctx, r.name, ctx.data)),
      mixready: (ctx) => startReady(ctx, r.name, player.shuffled(ctx.data)),
    },
  };
};
async function startReady(ctx, source, songs) {
  if (ctx.songBusy) return;
  ctx.songBusy = 'all';
  ctx.redraw();
  try {
    await player.playQueue(await readyPlay.start(source, songs), 0, { source, shuffle: false });
  } catch (e) { fail(e, 'Impossible de lancer la lecture'); } finally { ctx.songBusy = null; ctx.redraw(); }
}

/** « Mix Ninho (21/12) » : deux semaines enregistrées ne se confondent pas. */
const savedName = (w) => `${w.name} (${new Date(mix.mondayOf(mix.dayNumber()) * 86_400_000).toLocaleDateString('fr-FR', { day: '2-digit', month: '2-digit', timeZone: 'UTC' })})`;

const album = (id) => ({
  key: `album:${id}`,
  async load() {
    const [p, saved] = await Promise.all([api.album(id), none(api.savedAlbums())]);
    const title = albumTitle(p.album.title, previews.get(`album:${id}`)?.title, p.tracks);
    return { ...p, album: { ...p.album, title }, saved: saved.some((a) => a.id === p.album.id) };
  },
  color: (d) => d.album.image,
  skeleton: () => { const a = previews.get(`album:${id}`); return waiting({ pic: art(a?.image, id, { cls: 'xl', big: wide() }), kind: 'Album', title: a?.title || ' ', sub: a?.artist, tint: pcTint(id) }); },
  view({ album: a, tracks, saved }, ctx) {
    if (wide()) {
      const min = Math.round(tracks.reduce((n, t) => n + (t.duration || 0), 0) / 60);
      return desk.trackPage(ctx, {
        tracks, source: `l’album ${a.title}`, album: false, kind: 'Album', title: a.title, tint: pcTint(id), pic: art(a.image, id, { cls: 'xl', big: true }),
        sub: [a.artist, tracks.length && titles(tracks.length), min && `${min} min`].filter(Boolean).join(' · '),
        after: html`<button class="disc" data-act="savealbum" aria-pressed="${String(saved)}" title="${saved ? 'Retirer de' : 'Ajouter à'} ta bibliothèque" aria-label="Enregistrer l’album">${icon(saved ? 'heart' : 'heartO')}</button>`,
      });
    }
    const artistId = a.artistId || tracks.find((t) => t.artistId)?.artistId;
    return trackPage(ctx, {
      tracks, source: `l’album ${a.title}`, numbered: 'only', kind: 'Album', title: a.title, color: ctx.color, pic: art(a.image, id, { cls: 'xl', big: true }),
      sub: html`${a.artist && html`<a href="${artistRoute(artistId, a.artist)}">${a.artist}</a> · `}${a.year && `${a.year} · `}${titles(tracks.length)}`,
      before: html`<button class="ib" data-act="savealbum" aria-pressed="${String(saved)}" aria-label="Enregistrer l’album">${icon(saved ? 'heart' : 'heartO')}</button>`, none: empty('Album vide.'),
    });
  },
  acts: {
    async savealbum(ctx) {
      const on = (ctx.data.saved = !ctx.data.saved);
      ctx.redraw();
      try { await api.setAlbumSaved([ctx.data.album.id], on); ctx.stale('library'); } catch (e) { ctx.data.saved = !on; ctx.redraw(); fail(e, 'Impossible d’enregistrer l’album'); }
    },
  },
});

const playlist = (id) => ({
  key: `playlist:${id}`,
  async load() { const [p, own] = await Promise.all([api.playlist(id), none(playlists())]); looks.learn(id, p.tracks); return { ...p, own: own.some((x) => x.id === id) }; },
  color: async (d) => { const l = playlistLook(d.playlist, d.tracks), c = await l.tone(); return c ? { fixed: looks.header(c) } : l.image; },
  skeleton: () => { const p = previews.get(`playlist:${id}`) || { id, name: ' ' }; return waiting({ pic: playlistLook(p).art('xl'), kind: 'Playlist', title: p.name, tint: pcTint(id) }); },
  view({ playlist: p, tracks, own }, ctx) {
    const look = playlistLook(p, tracks), c = look.color;
    const page = wide() ? desk.trackPage(ctx, {
      tracks, source: `la playlist ${p.name}`, playlist: id, title: looks.nameOf(p), tint: c ? looks.header(c) : pcTint(id), pic: look.art('xl', true),
      sub: `${titles(tracks.length)}${looks.transitionText(look.settings)}`, description: look.settings?.description?.trim(),
      after: own && html`${desk.round('customize', 'edit', 'Personnaliser')}${desk.round('playlistdelete', 'trash', 'Supprimer')}`,
      none: 'Cette playlist est vide. Ajoute des titres avec un clic droit sur un titre.',
    }) : trackPage(ctx, {
      tracks, source: `la playlist ${p.name}`, playlist: id, kind: 'Playlist', title: looks.nameOf(p), color: c ? looks.header(c) : ctx.color, pic: look.art('xl', true),
      sub: `${titles(tracks.length)}${looks.transitionText(look.settings)}`, description: look.settings?.description,
      before: own && html`<button class="custom" data-act="customize">${icon('edit')}Personnaliser</button><button class="ib" data-act="playlistmenu" aria-label="Options de la playlist">${icon('more')}</button>`,
      none: empty('Playlist vide. Ajoute des titres avec le bouton ⋮ de n’importe quel titre.'),
    });
    return c ? html`<div class="tinted" style="--accent:${looks.vivid(c)};--accent-text:${looks.vivid(c)};--on-header:rgb(255 255 255 / .76)">${page}</div>` : page;
  },
  acts: {
    customize(ctx) {
      editPlaylist(ctx.data.playlist, ctx.data.tracks, {
        renamed(n) { player.renamePlaylist(id, `la playlist ${n}`); ctx.data.playlist.name = n; ctx.redraw(); ctx.stale('library', 'home'); },
      });
    },
    playlistdelete: (ctx) => deletePlaylist(ctx.data.playlist, ctx).catch((e) => fail(e, 'Action impossible')),
    playlistmenu(ctx) {
      const name = ctx.data.playlist.name;
      sheet(html`<h2>${name}</h2>${sheetItem('rename', 'edit', 'Renommer')}${sheetItem('delete', 'trash', 'Supprimer la playlist', 'danger')}`, {
        async onClick(what, _, d) {
          d.close();
          try {
            if (what === 'rename') {
              const n = await prompt('Renommer la playlist', 'Renommer', name);
              if (!n || n === name) return;
              await api.renamePlaylist(id, n);
              player.renamePlaylist(id, `la playlist ${n}`);
              ctx.data.playlist.name = n;
              ctx.redraw();
              ctx.stale('library', 'home');
            } else await deletePlaylist(ctx.data.playlist, ctx);
          } catch (e) { fail(e, 'Action impossible'); }
        },
      });
    },
  },
});

async function deletePlaylist({ id, name }, ctx) {
  const sure = wide() ? confirm('Supprimer la playlist ?', `« ${name} » sera supprimée de ton compte SB'Music.`, 'Supprimer')
    : confirm(`Supprimer « ${name} » ?`, 'La playlist sera supprimée de ta bibliothèque.', 'Supprimer');
  if (!(await sure)) return;
  const gone = await api.deletePlaylist(id);
  looks.forget(id);
  toast(gone ? 'Playlist supprimée' : 'Playlist retirée de l’app (SB’Music ne permet pas encore de la supprimer)');
  if (location.hash === `#/playlist/${enc(id)}`) history.back();
  ctx.stale('library', 'home');
}

/** Clic droit sur une playlist de la bibliothèque. */
export function playlistMenu(at, p, ctx) {
  menu(at, html`${menuItem('edit', '', 'Personnaliser')}${menuItem('rename', '', 'Renommer')}${menuItem('delete', '', 'Supprimer')}`, {
    async onClick(what, _, d) {
      d.close();
      try {
        if (what === 'edit') { editNext = p.id; location.hash = `#/playlist/${enc(p.id)}`; openEditor(ctx); } else if (what === 'delete') await deletePlaylist(p, ctx);
        else {
          const n = await prompt('Renommer la playlist', 'Renommer', p.name);
          if (!n || n === p.name) return;
          await api.renamePlaylist(p.id, n);
          player.renamePlaylist(p.id, `la playlist ${n}`);
          ctx.stale('library', 'home', `playlist:${p.id}`);
          if (location.hash === `#/playlist/${enc(p.id)}`) ctx.reload();
        }
      } catch (e) { fail(e, 'Action impossible'); }
    },
  });
}
let editNext = null;
/** « Personnaliser » demandé avant que la page de la playlist soit chargée. */
export function openEditor(ctx) {
  const id = editNext;
  if (!id || location.hash !== `#/playlist/${enc(id)}` || ctx?.data?.playlist?.id !== id) return;
  editNext = null;
  playlist(id).acts.customize(ctx);
}

/* ---------- Artiste ---------- */

const artist = (id) => ({
  key: `artist:${id}`,
  async load() {
    const [p, followed] = await Promise.all([api.artist(id), none(api.followedArtists())]);
    return { ...p, on: followed.some((a) => a.id === p.artist.id || a.id.toLowerCase() === id.toLowerCase()) };
  },
  // Sans photo : la couleur de l'artiste mêlée au bleu nuit.
  color: (d) => d.artist.image || { fixed: headerColor(tile(d.artist.id), 0.5) },
  skeleton: () => { const a = previews.get(`artist:${id}`) || { id, name: id.startsWith('name:') ? id.slice(5) : ' ' }; return wide() ? desk.artistWait(a) : waiting({ pic: avatar(a, 'xl'), kind: 'Artiste', title: a.name }); },
  view(d, ctx) {
    if (wide()) return desk.artist(d, ctx);
    const { artist: a, tracks, albums, related, on } = d;
    const full = ctx.all && ctx.songs;
    const songs = full || tracks;
    ctx.lists = { main: { tracks: songs, source: a.name } };
    const shown = ctx.all ? songs : songs.slice(0, 5);
    return html`${head({
      pic: avatar(a, 'xl'), kind: 'Artiste', title: a.name, color: ctx.color, sub: albums.length > 0 && `${albums.length} album${albums.length > 1 ? 's' : ''}`,
      buttons: html`<button class="follow" data-act="follow" aria-pressed="${String(on)}">${icon(on ? 'check' : 'add')}${on ? 'Abonné' : 'Suivre'}</button><span class="grow"></span>${tracks.length > 0 && html`${shuffleButton}${playButton(a.name)}`}`,
    })}
    ${section(full ? `Toutes les chansons (${full.length})` : 'Titres phares', tracks.length ? html`<ul class="rows">${shown.map((t, i) => trackRow(t, i, { numbered: true, sub: t.album || '' }))}</ul>` : empty('Aucun titre phare.'))}
    ${ctx.all && !full ? skeleton(3) : tracks.length > 0 && html`<p class="center"><button class="line" data-act="all">${ctx.all ? 'Voir moins' : 'Voir toutes les chansons'}</button></p>`}
    ${albums.length > 0 && section('Albums', shelf(albums.map((x) => albumCard({ ...x, artist: x.year || 'Album' }))))}
    ${related.length > 0 && section('Artistes similaires', shelf(related.map(artistCard)))}`;
  },
  acts: {
    async all(ctx) {
      ctx.all = !ctx.all;
      ctx.redraw();
      if (!ctx.all || ctx.songs) return;
      ctx.songs = await api.allArtistTracks(ctx.data).catch(() => ctx.data.tracks);
      ctx.redraw();
    },
    artistmenu(ctx, b) {
      const { tracks, on } = ctx.data, off = tracks.length ? '' : html`disabled`;
      menu(b, html`${menuItem('follow', '', on ? 'Ne plus suivre' : 'Suivre')}${menuItem('next', '', 'Lire ensuite les titres phares', off)}${menuItem('queue', '', 'Ajouter les titres phares à la file', off)}`, {
        cls: 'w220',
        onClick(what, _, d) {
          d.close();
          if (what === 'follow') return artist(id).acts.follow(ctx);
          if (what === 'next') { tracks.toReversed().forEach(player.playNext); toast('Titres phares lus ensuite'); } else { tracks.forEach(player.enqueue); toast('Titres phares ajoutés à la file d’attente'); }
        },
      });
    },
    async follow(ctx) {
      const on = (ctx.data.on = !ctx.data.on);
      ctx.redraw();
      try { await api.setFollowing(ctx.data.artist, on); ctx.stale('library'); } catch (e) { ctx.data.on = !on; ctx.redraw(); fail(e, 'Action impossible'); }
    },
  },
});

const FIXED = { '': home, search, library, liked, recent, mix: mixPage, pretes, party, radios, podcasts, get bilan() { return bilan.page(); } };
const WITH_ID = { bilan: bilan.page, album, playlist, pourtoi, style, prete, artist, podcast };
export function route(hash) {
  const [name = '', id] = hash.replace(/^#?\/?/, '').split('/');
  let decoded;
  try { decoded = id && decodeURIComponent(id); } catch { decoded = null; }
  // Sur grand écran, la bibliothèque est la colonne de gauche.
  if (name === 'library' && wide()) return home;
  if (decoded && WITH_ID[name]) return WITH_ID[name](decoded);
  return FIXED[name] || home;
}

/* ---------- Actions sur un titre ---------- */

export async function newPlaylist(track) {
  const name = await prompt('Nouvelle playlist', 'Créer', '', { placeholder: wide() ? 'Nom de la playlist' : 'Ma playlist n°1' });
  if (!name) return null;
  const p = await api.createPlaylist(name);
  if (track && p.id) await api.addToPlaylist(p.id, track.id);
  await none(playlists(true));
  toast(`Playlist « ${name} » créée`);
  return p;
}

const playlistChoices = (list) => html`${menuItem('new', 'add', 'Nouvelle playlist')}<hr><div class="long">${list.map((p) => menuItem('add', '', p.name, html`data-id="${p.id}"`))}</div>`;

/** Le menu d'un titre dans l'app PC. `at` : le bouton, ou l'endroit du clic droit. */
async function trackPopup(at, t, ctx, playlistId) {
  const list = await none(playlists());
  const names = splitArtists(t.artist || '');
  menu(at, html`${menuItem('next', 'playO', 'Lire après')}${menuItem('queue', 'queue', 'Ajouter à la file d’attente')}
    <button data-sub aria-haspopup="true">${icon('enqueue')}<span>Ajouter à une playlist</span><i class="tri"></i></button>
    ${playlistId && menuItem('remove', 'trash', 'Retirer de cette playlist')}<hr>
    ${t.albumId && html`<a href="#/album/${enc(t.albumId)}">Aller à l'album</a>`}
    ${names.map((n) => html`<a href="${artistRoute(names.length < 2 ? t.artistId : null, n)}">${names.length > 1 ? `Aller à ${n}` : 'Aller à l’artiste'}</a>`)}`, {
    sub: playlistChoices(list),
    async onClick(what, b, d) {
      d.close();
      try {
        if (what === 'next') { player.playNext(t); toast('Sera lu juste après'); }
        if (what === 'queue') { player.enqueue(t); toast('Ajouté à la file d’attente'); }
        if (what === 'remove') await removeFrom(playlistId, t, ctx);
        if (what === 'new' && (await newPlaylist(t))) ctx.stale('library', 'home');
        if (what === 'add') await addTo(list.find((p) => p.id === b.dataset.id), t, ctx);
      } catch (e) { fail(e, 'Action impossible'); }
    },
  });
}
async function removeFrom(id, t, ctx) {
  await api.removeFromPlaylist(id, t.id);
  toast('Retiré de la playlist');
  ctx.stale(`playlist:${id}`, 'library');
  ctx.reload();
}
async function addTo(p, t, ctx) {
  await api.addToPlaylist(p.id, t.id);
  ctx.stale(`playlist:${p.id}`, 'library');
  toast(`Ajouté à « ${p.name} »`);
}

export function trackMenu(t, ctx, playlistId, at) {
  if (wide()) return trackPopup(at, t, ctx, playlistId);
  const title = html`<div class="row">${art(t.thumbnail, t.id, { cls: 's48' })}<span class="txt"><b>${t.title}</b><small>${t.artist}</small></span></div>`;
  const no = log.isDisliked(t.id);
  sheet(html`${title}${sheetItem('add', 'playlistAdd', 'Ajouter à une playlist')}${sheetItem('next', 'queue', 'Lire après')}${sheetItem('last', 'add', 'Ajouter à la file')}${sheetItem('like', 'heart', 'Aimer')}
    ${sheetItem('dislike', no ? 'down' : 'downO', no ? 'Annuler « Je n’aime pas »' : 'Je n’aime pas')}
    ${playlistId && sheetItem('remove', 'remove', 'Retirer de cette playlist')}
    ${t.albumId && html`<a class="item" href="#/album/${enc(t.albumId)}">${icon('album')}<span>Voir l’album</span></a>`}
    ${t.artist && html`<a class="item" href="${artistRoute(t.artistId, t.artist.split(/ & |, | feat/i)[0])}">${icon('person')}<span>Voir l’artiste</span></a>`}`, {
    async onClick(what, _, d) {
      d.close();
      try {
        if (what === 'next') { player.playNext(t); toast('Sera lu juste après'); }
        if (what === 'last') { player.enqueue(t); toast('Ajouté à la file d’attente'); }
        if (what === 'like') { await likes.set(t.id, true); ctx.stale('liked'); toast('Ajouté à tes titres likés'); }
        if (what === 'dislike') { await log.add('dislike', { track: log.trackJson(t), on: !no }); toast(no ? 'Ce titre peut revenir dans ton mix' : 'Tu ne verras plus ce titre dans ton mix'); }
        if (what === 'remove') await removeFrom(playlistId, t, ctx);
        if (what === 'add') await pickPlaylist(t, ctx, title);
      } catch (e) { fail(e, 'Action impossible'); }
    },
  });
}

/** Le choix d'une playlist. `at` : le bouton cliqué, sous lequel s'ouvre le menu sur ordinateur. */
export async function pickPlaylist(t, ctx, title, at) {
  const list = await playlists();
  const onClick = async (what, b, d) => {
    d.close();
    try {
      if (what === 'new') { if (await newPlaylist(t)) ctx.stale('library', 'home'); return; }
      await addTo(list.find((p) => p.id === b.dataset.id), t, ctx);
    } catch (e) { fail(e, 'Impossible d’ajouter le titre'); }
  };
  if (at && wide()) return menu(at, playlistChoices(list), { onClick });
  sheet(html`${title || html`<h2>Ajouter à une playlist</h2>`}${sheetItem('new', 'add', 'Nouvelle playlist')}<ul class="rows">${list.map((p) => html`<li class="row"><button class="hit" data-do="add" data-id="${p.id}" aria-label="${p.name}"></button>${playlistLook(p).art('s48')}<span class="txt"><b>${p.name}</b><small>${p.count ? titles(p.count) : 'Playlist'}</small></span></li>`)}</ul>`, { onClick });
}
