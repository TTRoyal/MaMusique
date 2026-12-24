// Pages Radios, Podcasts et page d'un podcast, comme pc/src/ui/onair.rs et OnAirScreens.kt.
import * as desk from './desk.js';
import * as log from './log.js';
import * as onair from './onair.js';
import { head, previews, waiting } from './pages.js';
import * as player from './deck.js';
import { art, card, empty, fail, html, icon, menu, menuItem, pcTint, section, sheet, sheetItem, shelf, skeleton, toast, wide } from './ui.js';

const FRESH = 10 * 60_000;
const enc = encodeURIComponent;

const chips = (genres, on) => html`<div class="chips">${genres.map(([name], i) => html`<button data-act="genre" data-i="${i}" aria-pressed="${String(i === on)}">${name}</button>`)}</div>`;
const over = html`<span class="over">${icon('play', 'p')}${icon('pause', 'q')}</span>`;
const line = (p) => html`<i class="prog"><i style="width:${p.duration ? Math.min(100, (p.position / p.duration) * 100) : 0}%"></i></i>`;
const say = (p) => p.catch((e) => fail(e, 'Action impossible'));

/** Lance la liste, ou met en pause si c'est déjà ce son qui joue. Toujours dans l'ordre affiché. */
function air(ctx, b) {
  const { tracks, source } = ctx.lists[b.dataset.l || 'main'];
  const i = Number(b.dataset.i);
  if (player.current()?.id === tracks[i].id) return player.toggle();
  return player.playQueue(tracks, i, { source, shuffle: false });
}

/** Page avec une recherche et des genres. Ce qui est gardé reste visible même si l'annuaire ne répond pas. */
function finder({ key, title, hint, genres, fetch, run, view, mine, heading }) {
  function want(ctx, g) {
    const known = (ctx.genres ??= {})[g];
    if (known && (known.loading || Date.now() - known.at < FRESH)) return known;
    const mineNow = (ctx.genres[g] = { ...known, error: null, loading: true, at: Date.now() });
    fetch(genres[g][1])
      .then((list) => { mineNow.list = list; }, (e) => { if (!mineNow.list) mineNow.error = e.message; mineNow.at = 0; })
      .finally(() => { mineNow.loading = false; if (!ctx.query?.trim() && (ctx.genre || 0) === g) ctx.redraw(); });
    return mineNow;
  }
  const page = {
    key, run, live: true,
    load: async () => null,
    view: (_, ctx) => html`
      <div class="pad stick"><h1>${title}</h1><label class="find">${icon('search')}<input type="search" id="q" value="${ctx.query || ''}" placeholder="${hint}" aria-label="${hint}" autocomplete="off" autocapitalize="off" spellcheck="false" enterkeyhint="search"><button class="wipe" type="button" data-act="wipe" aria-label="Effacer">${icon('close')}</button></label>
      ${chips(genres, ctx.genre || 0)}</div><div id="results" aria-live="polite">${page.results(ctx)}</div>`,
    results(ctx) {
      const q = (ctx.query || '').trim(), g = ctx.genre || 0;
      ctx.lists = {};
      if (q) {
        const found = q.length < 2 ? empty('Tape au moins 2 lettres pour chercher.') : ctx.error ? empty(ctx.error) : !ctx.found ? skeleton(6) : ctx.found.length ? view(ctx.found, ctx) : empty('Aucun résultat.');
        return section('Résultats', found);
      }
      const w = want(ctx, g);
      return html`${!g && mine(ctx)}${section(heading(g), w.list ? (w.list.length ? view(w.list, ctx) : empty('Aucun résultat.'))
        : w.error ? html`${empty(w.error)}<p class="center"><button class="line" data-act="again">Réessayer</button></p>` : skeleton(6))}`;
    },
    acts: {
      air,
      genre(ctx, b) {
        ctx.genre = Number(b.dataset.i);
        // Choisir un genre quitte la recherche.
        const field = document.querySelector('#q');
        ctx.query = field.value = '';
        b.parentNode.querySelectorAll('button').forEach((x) => x.setAttribute('aria-pressed', String(x === b)));
        ctx.redraw();
      },
      wipe(ctx) { ctx.query = document.querySelector('#q').value = ''; ctx.redraw(); },
      again(ctx) { delete ctx.genres[ctx.genre || 0]; ctx.redraw(); },
      keep(ctx, b) {
        const s = onair.stationOf(ctx.lists[b.dataset.l].tracks[b.dataset.i]);
        const on = !log.isKept(s.id);
        say(onair.keep(s, on).then(() => toast(on ? 'Ajoutée à tes radios' : 'Retirée de tes radios')));
      },
    },
  };
  return page;
}

/* ---------- Radios ---------- */

function stationList(list, ctx, l, source) {
  ctx.lists[l] = { tracks: list.map(onair.stationTrack), source };
  return html`<ul class="stations">${list.map((s, i) => {
    const kept = log.isKept(s.id);
    return html`<li class="row on-air" data-track="radio:${s.id}"><button class="hit" data-act="air" data-l="${l}" data-i="${i}" aria-label="Écouter ${s.name}"></button>
      <span class="thumb">${art(onair.logo(s.name, s.image), `radio:${s.id}`, { cls: 's56', glyph: 'radio' })}${over}</span><span class="txt"><b>${s.name}</b><small>${s.about}</small></span>
      <button class="ib" data-act="keep" data-l="${l}" data-i="${i}" aria-pressed="${String(kept)}" aria-label="${kept ? 'Retirer' : 'Ajouter'} ${s.name} ${kept ? 'de' : 'à'} tes radios">${icon(kept ? 'heart' : 'heartO')}</button></li>`;
  })}</ul>`;
}

export const radios = finder({
  key: 'radios', title: 'Radios', hint: 'Chercher une radio…', genres: onair.RADIO_GENRES,
  fetch: onair.stations, run: onair.searchStations,
  heading: (g) => (g ? `Radios ${onair.RADIO_GENRES[g][0].toLowerCase()}` : 'Les plus écoutées en France'),
  view: (list, ctx) => stationList(list, ctx, 'main', 'les radios'),
  mine(ctx) { const l = log.stations(); return l.length > 0 && section('Tes radios', stationList(l, ctx, 'mine', 'tes radios')); },
});

/* ---------- Podcasts ---------- */

const showCard = (s) => { previews.set(`podcast:${s.id}`, s); return card(`#/podcast/${enc(s.id)}`, art(s.image, s.id, { cls: 'fill', glyph: 'podcast' }), s.name, s.author); };

/** Épisodes commencés : toucher reprend là où tu en étais. */
function resume(ctx) {
  const l = onair.started();
  if (!l.length) return '';
  ctx.lists.resume = { tracks: l.map((p) => p.track), source: 'tes épisodes commencés' };
  return section('Reprendre', html`<ul class="shelf resume">${l.map((p, i) => html`<li class="row on-air" data-track="${p.track.id}"><button class="hit" data-act="resume" data-i="${i}" aria-label="Reprendre ${p.track.title}"></button>
    <span class="thumb">${art(p.track.thumbnail, p.track.id, { cls: 's56', glyph: 'podcast' })}${over}</span>
    <span class="txt"><b>${p.track.title}</b><small>${p.duration > p.position ? `Reste ${onair.minutes(p.duration - p.position)}` : p.track.artist}</small>${line(p)}</span></li>`)}</ul>`);
}

export const podcasts = finder({
  key: 'podcasts', title: 'Podcasts', hint: 'Chercher un podcast…', genres: onair.PODCAST_GENRES,
  fetch: onair.topShows, run: onair.searchShows,
  heading: (g) => (g ? `Les plus écoutés : ${onair.PODCAST_GENRES[g][0]}` : 'Les plus écoutés en France'),
  view: (list) => html`<ul class="${wide() ? 'grid' : 'cards'}">${list.map(showCard)}</ul>`,
  mine(ctx) { const l = log.shows(); return html`${resume(ctx)}${l.length > 0 && section('Tes podcasts', html`<div style="--card:150px">${shelf(l.map(showCard))}</div>`)}`; },
});
// « Reprendre » doit connaître ce qui vient d'être écouté ailleurs.
podcasts.load = async () => { log.wake(); return null; };
podcasts.acts.resume = (ctx, b) => {
  const t = ctx.lists.resume.tracks[b.dataset.i];
  if (player.current()?.id === t.id) return player.toggle();
  return player.playQueue([t], 0, { source: t.artist, shuffle: false });
};

function episodeRow({ track: t, date, about }, i) {
  const p = onair.progressOf(t.id);
  const left = p && (onair.isDone(p) ? 'Écouté' : p.duration > p.position && `reste ${onair.minutes(p.duration - p.position)}`);
  return html`<li class="row on-air episode" data-track="${t.id}"><button class="hit" data-act="air" data-i="${i}" aria-label="Écouter ${t.title}"></button>
    <span class="thumb">${art(t.thumbnail, t.id, { cls: 's56', glyph: 'podcast' })}${over}</span>
    <span class="txt"><b>${t.title}</b><small>${about}</small><small class="info">${[onair.niceDate(date), t.duration && onair.minutes(t.duration), left].filter(Boolean).join(' · ')}${p && !onair.isDone(p) && line(p)}</small></span>
    <button class="ib" data-act="episode" data-i="${i}" aria-label="Options pour ${t.title}">${icon('more')}</button></li>`;
}

export const podcast = (id) => ({
  key: `podcast:${id}`,
  load: () => onair.show(id),
  color: (d) => d.show.image,
  skeleton() {
    const s = previews.get(`podcast:${id}`) || log.shows().find((x) => x.id === id);
    return waiting({ tint: pcTint(id), pic: art(s?.image, id, { cls: 'xl', glyph: 'podcast' }), kind: 'Podcast', title: s?.name || ' ', sub: s?.author });
  },
  view({ show: s, episodes }, ctx) {
    ctx.lists = { main: { tracks: episodes.map((e) => e.track), source: s.name } };
    const on = log.isSubscribed(id), n = episodes.length;
    return html`${(wide() ? desk.head : head)({
      tint: pcTint(id), pic: art(s.image, id, { cls: 'xl', glyph: 'podcast' }), kind: 'Podcast', title: s.name, color: ctx.color,
      sub: [s.author, `${n} épisode${n > 1 ? 's' : ''}`].filter(Boolean).join(' · '),
      buttons: html`<button class="follow" data-act="follow" aria-pressed="${String(on)}">${icon(on ? 'check' : 'add')}${on ? 'Abonné' : 'Suivre'}</button>`,
    })}${n ? html`<ul class="rows">${episodes.map(episodeRow)}</ul>` : empty('Aucun épisode à écouter.')}`;
  },
  acts: {
    air,
    follow(ctx) {
      const on = !log.isSubscribed(id);
      say(onair.follow(ctx.data.show, on).then(() => toast(on ? 'Podcast suivi' : 'Podcast retiré')));
    },
    episode(ctx, b, at = b) {
      const t = ctx.lists.main.tracks[b.dataset.i];
      if (wide()) {
        return menu(at, html`${menuItem('next', 'playO', 'Lire ensuite')}${menuItem('queue', 'queue', 'Ajouter à la file d’attente')}`, {
          onClick(what, _, d) { d.close(); if (what === 'next') player.playNext(t); else player.enqueue(t); toast(what === 'next' ? 'Sera lu ensuite' : 'Ajouté à la file d’attente'); },
        });
      }
      sheet(html`<div class="row">${art(t.thumbnail, t.id, { cls: 's48', glyph: 'podcast' })}<span class="txt"><b>${t.title}</b><small>${t.artist}</small></span></div>${sheetItem('next', 'queue', 'Lire ensuite')}`, {
        onClick(_, __, d) { d.close(); player.playNext(t); toast('Sera lu ensuite'); },
      });
    },
  },
});
