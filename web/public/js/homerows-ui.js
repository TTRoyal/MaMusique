// Les rangées de l'accueil « Reprendre », « Podcasts », « Nouveautés de tes artistes », « Tes styles » et « Le top du
// moment », sur téléphone comme sur grand écran. Comme pc/src/ui/home_rows.rs et HomeRowsScreen.kt.
import * as api from './api.js';
import * as player from './deck.js';
import { drawing } from './playlists.js';
import * as readyPlay from './ready-play.js';
import { featured } from './ready.js';
import { byTaste } from './genres.js';
import { PODCASTS, artistsToWatch, heardFirst, heardPlaylists, homeShows, lastOfAlbum, nextIn, releaseId, resumeOrder, when } from './homerows.js';
import * as log from './log.js';
import { dayNumber } from './mix.js';
import * as onair from './onair.js';
import { genreTile, know, pickButton, showCard, trackPick } from './pages.js';
import { changed } from './playlists.js';
import { settings } from './store.js';
import { art, card, fail, html, icon, menu, menuItem, section, seedOf, sheet, sheetItem, shelf, toast, wide } from './ui.js';

const enc = encodeURIComponent;
let releases = [];
let top = [];
let topDay = null;
/** Titres des albums en cours, par identifiant ; `null` pendant la lecture ou après un échec. */
const albums = new Map();

/** Lues après l'accueil : elles s'y ajoutent quand elles sont prêtes. */
export function load(favorites) {
  const day = dayNumber();
  log.askStyles();
  const known = settings.get('releases');
  if (known?.day === day) releases = known.list;
  else {
    api.followedArtists().catch(() => []).then(async (followed) => {
      const list = await api.releases(artistsToWatch(followed.map((a) => a.name), favorites.map((a) => a.name)), day);
      releases = list;
      // Rien trouvé : Deezer n'a peut-être pas répondu, on redemandera.
      if (list.length) { settings.set('releases', { day, list }); changed(); }
    }).catch((e) => console.warn('sorties', e.message));
  }
  if (topDay !== day) api.topSongs().then((list) => { if (list.length) { top = list; topDay = day; changed(); } });
}
export function forget() { settings.set('releases', null); releases = []; albums.clear(); }

/** Les playlists des raccourcis, après « Titres likés ». */
export const shortcuts = (playlists) => heardFirst(playlists, heardPlaylists(log.tastes().listens, player.state.playlist)).slice(0, 7);

/** Réglage éteint : aucun podcast sur l'accueil, pas même un épisode commencé. */
const podcastsOn = () => settings.get(PODCASTS, false);

/* ---------- Reprendre ---------- */

/** L'album commencé et la place du titre à jouer. Ses titres sont lus une fois, puis la page est redessinée. */
function album() {
  const last = lastOfAlbum(log.tastes().listens, Date.now());
  if (!last) return [];
  if (!albums.has(last.albumId)) {
    albums.set(last.albumId, null);
    api.album(last.albumId).then((p) => { albums.set(last.albumId, p); changed(); }, (e) => console.warn('album à reprendre', e.message));
  }
  const p = albums.get(last.albumId), at = p ? nextIn(p.tracks, last.id) : -1;
  return at < 0 ? [] : [{ kind: 'album', id: last.albumId, title: last.album || p.album.title, tracks: p.tracks, at, image: p.album.image || last.thumbnail }];
}

const line = (share) => html`<i class="prog"><i style="width:${Math.min(100, share * 100)}%"></i></i>`;
const playIcons = html`${icon('play', 'p')}${icon('pause', 'q')}`;
const cardOf = {
  episode: ({ p }, i) => ({
    track: p.track.id, title: p.track.title, glyph: 'podcast', image: p.track.thumbnail, seed: p.track.id,
    sub: p.duration > p.position ? `Reste ${onair.minutes(p.duration - p.position)}` : p.track.artist, more: line(p.duration ? p.position / p.duration : 0),
  }),
  album: (a) => ({ source: `l’album ${a.title}`, title: a.title, image: a.image, seed: a.id, sub: `Titre ${a.at + 1} sur ${a.tracks.length}`, more: line(a.at / a.tracks.length) }),
  station: ({ t }) => ({ track: t.id, title: t.title, glyph: 'radio', image: t.thumbnail, seed: t.id, sub: t.album || 'Radio', more: html`<em class="live">En direct</em>` }),
};

export function resume(ctx) {
  ctx.resume = resumeOrder(
    podcastsOn() ? onair.started().map((p) => ({ kind: 'episode', p })) : [], album(), log.stations().map((s) => ({ kind: 'station', t: onair.stationTrack(s) })),
  );
  if (!ctx.resume.length) return '';
  return section('Reprendre', html`<ul class="shelf goon">${ctx.resume.map((x, i) => {
    const c = cardOf[x.kind](x);
    return html`<li class="row on-air" ${c.track ? html`data-track="${c.track}"` : ''}><button class="hit" data-act="goon" data-i="${i}" aria-label="Reprendre ${c.title}"></button>
      ${art(c.image, c.seed, { cls: 's64', glyph: c.glyph })}<span class="txt"><b>${c.title}</b><small>${c.sub}</small>${c.more}</span>
      <span class="play" ${c.source ? html`data-source="${c.source}"` : ''}>${playIcons}</span></li>`;
  })}</ul>`);
}

/* ---------- Podcasts ---------- */

const RETRY = 60_000;
/** Les plus écoutés : `day` où ils ont été lus, `asked` dernière demande. */
let shows = { day: null, asked: 0, list: [] };

function askShows() {
  const day = dayNumber();
  if (shows.day === day || Date.now() - shows.asked < RETRY) return;
  shows.asked = Date.now();
  onair.topShows(0).then((list) => { if (list.length) { shows = { ...shows, day, list }; changed(); } }, (e) => console.warn('podcasts', e.message));
}

export function podcasts() {
  if (!podcastsOn()) return '';
  askShows();
  const list = homeShows(log.shows(), shows.list);
  return list.length > 0 && section('Podcasts', wide() ? html`<div style="--card:170px">${shelf(list.map(showCard))}</div>` : shelf(list.map(showCard)), html`<a href="#/podcasts">Tout voir</a>`);
}

/* ---------- Sorties, styles et top ---------- */

function newCards(today) {
  return releases.map((r) => {
    const id = releaseId(r);
    know('album', { id, title: r.title, artist: r.artist, image: r.image });
    return card(`#/album/${enc(id)}`, html`${art(r.image, id, { cls: 'fill', big: true })}${pickButton(r.title, id, 'album')}`, r.title, `${r.artist} · ${when(r.day, today)}`);
  });
}

/** Des titres Deezer, sur trois colonnes en grand écran. `list` : leur nom dans `ctx.songs` ; `all` : tous les titres de la liste. */
export function songRows(ctx, list, shown, ranked = true) {
  const rows = wide() ? Math.ceil(shown.length / 3) : shown.length;
  return html`<ol class="ranking ${ranked ? '' : 'unranked'}" style="--rows:${rows}">${shown.map((s, i) => html`
    <li class="row ${ctx.songBusy === `${list}:${i}` ? 'busy' : ''}" data-track="${api.topId(s) || ''}"><button class="hit" data-act="song" data-l="${list}" data-i="${i}" aria-label="Lire ${s.title}"></button>
      ${ranked && html`<span class="place">${i + 1}</span>`}${art(s.image, seedOf({ id: s.title }), { cls: 's44' })}${trackPick({ id: api.topId(s), title: s.title }, list, i, 'song')}<span class="txt"><b>${s.title}</b><small>${s.artist}</small></span><i class="spin"></i>${!wide() && html`<button class="ib" data-act="songmenu" data-l="${list}" data-i="${i}" aria-label="Options pour ${s.title}">${icon('more')}</button>`}</li>`)}</ol>`;
}
function ranking(ctx) {
  const few = wide() ? 9 : 5;
  ctx.songs = { ...ctx.songs, top: { songs: top, source: 'le top du moment' } };
  return section('Le top du moment', songRows(ctx, 'top', ctx.topAll ? top : top.slice(0, few)),
    top.length > few && html`<button data-act="topall">${ctx.topAll ? 'Voir moins' : 'Tout voir'}</button>`);
}

/* ---------- Playlists toutes prêtes ---------- */

export const readyCover = (r, cls) => html`<span class="art ${cls}">${drawing(r.motif, r.icon, r.color)}</span>`;
export const readyRow = (lists) => html`<div class="fresh">${shelf(lists.map((r) => card(`#/prete/${r.id}`, html`${readyCover(r, 'fill')}${pickButton(r.name, r.id, 'ready')}`, r.name, r.about)))}</div>`;

/** Ce qui suit « Récemment écoutés ». */
export function after(ctx) {
  // Rangés à l'ouverture de l'accueil, pas pendant qu'il est affiché.
  ctx.styles ??= byTaste(log.heardStyles()).slice(0, 4);
  const news = newCards(dayNumber());
  return html`${news.length > 0 && section('Nouveautés de tes artistes', html`<div class="fresh">${shelf(news)}</div>`)}
    ${section('Tes styles', html`<div class="genres">${ctx.styles.map(genreTile)}</div>`, html`<a href="#/search">Tout voir</a>`)}
    ${section('Playlists toutes prêtes', readyRow(featured()), html`<a href="#/pretes">Tout voir</a>`)}
    ${top.length > 0 && ranking(ctx)}`;
}

/* ---------- Actions ---------- */

export const acts = {
  /** Reprend, ou met en pause si c'est ce qui joue déjà. */
  goon(ctx, b) {
    const x = ctx.resume[b.dataset.i];
    if (x.kind === 'album') {
      const source = `l’album ${x.title}`;
      return player.playOrToggle(source, () => player.playQueue(x.tracks, x.at, { source, shuffle: false }));
    }
    const t = x.kind === 'station' ? x.t : x.p.track;
    if (player.current()?.id === t.id) return player.toggle();
    return player.playQueue([t], 0, { source: x.kind === 'station' ? 'tes radios' : t.artist, shuffle: false });
  },
  topall(ctx) { ctx.topAll = !ctx.topAll; ctx.redraw(); },
  /** Menu d'un titre Deezer, cherché sur SB'Music une fois l'action choisie. `at` : l'endroit du clic droit. */
  songmenu(ctx, b, at = b) {
    const s = ctx.songs[b.dataset.l].songs[b.dataset.i];
    const onClick = async (what, _, d) => {
      d.close();
      try {
        const t = await readyPlay.one(s);
        if (what === 'next') player.playNext(t); else player.enqueue(t);
        toast(what === 'next' ? 'Sera lu juste après' : 'Ajouté à la file d’attente');
      } catch (e) { fail(e, 'Impossible d’ajouter ce titre'); }
    };
    if (wide()) return menu(at, html`${menuItem('next', 'playO', 'Lire après')}${menuItem('queue', 'queue', 'Ajouter à la file d’attente')}`, { onClick });
    sheet(html`<div class="row">${art(s.image, seedOf({ id: s.title }), { cls: 's48' })}<span class="txt"><b>${s.title}</b><small>${s.artist}</small></span></div>${sheetItem('next', 'queue', 'Lire après')}${sheetItem('queue', 'add', 'Ajouter à la file')}`, { onClick });
  },
  /** Ces titres viennent de Deezer : celui-ci et les suivants sont cherchés sur SB'Music au moment de les jouer. */
  async song(ctx, b) {
    const { songs, source } = ctx.songs[b.dataset.l], i = Number(b.dataset.i), here = api.topId(songs[i]);
    if (here && player.current()?.id === here) return player.toggle();
    if (ctx.songBusy) return;
    ctx.songBusy = `${b.dataset.l}:${i}`;
    ctx.redraw();
    try {
      await player.playQueue(await readyPlay.start(source, songs, i, true), 0, { source, shuffle: false, chosen: true });
    } catch (e) { fail(e, 'Impossible de lire ce titre'); } finally { ctx.songBusy = null; ctx.redraw(); }
  },
};
