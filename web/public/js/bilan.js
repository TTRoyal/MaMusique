// Bilan d'écoute : le mois, l'année et le récap plein écran. Tout est calculé par le serveur
// MaMusique (server/src/bilan.rs) ; ici on ne fait que mettre en page, comme pc/src/ui/bilan.rs et BilanScreen.kt.
import * as api from './api.js';
import * as player from './deck.js';
import * as log from './log.js';
import { nameOf } from './profile.js';
import { kv } from './store.js';
import { NIGHT, PEAK, aurora, best, share as part, span, ticks } from './aurora.js';
import { $, art, artistRoute, card, fail, html, icon, section, sheet, toast, wide } from './ui.js';

export const TAB = ['bilan', 'bilan', 'Bilan'];

/* ---------- Données ---------- */

const ask = (path, params, ms = 20_000) => {
  const q = new URLSearchParams({ tz: Intl.DateTimeFormat().resolvedOptions().timeZone || '', ...params });
  return log.server(`/v1/bilan${path}?${q}`, { signal: AbortSignal.timeout(ms) });
};
let myName = null;
const name = async () => nameOf(null) || (myName ??= (await api.me().catch(() => null))?.name ?? null) || '';

/** Dernier bilan ouvert ici : sa carte de l'accueil n'est plus « Nouveau ». */
const SEEN = 'bilan-vu';
/** Le bilan d'une période, ou le dernier gardé ici quand le serveur ne répond pas. */
async function read(period) {
  const key = `bilan:${period}`;
  try {
    const d = await (await ask('', { period, name: period.length === 4 ? await name() : '' })).json();
    await kv.set(key, d).catch(() => {});
    try { localStorage.setItem(SEEN, period); } catch { /* stockage refusé */ }
    return d;
  } catch (e) {
    const kept = await kv.get(key).catch(() => null);
    if (kept) return kept;
    console.warn('bilan', e);
    throw new Error('Ton bilan n’a pas pu se charger. Vérifie ta connexion.');
  }
}

/** Ce que l'accueil annonce, ou null. L'accueil n'attend pas longtemps. */
export const announced = async () => (await ask('/home', {}, 4000)).json();

const cards = new Map();
/** La carte à partager : { blob, url }. */
function cardOf(period, format) {
  const key = `${period}:${format}:${nameOf(null)}`;
  if (!cards.has(key)) {
    const p = name().then((n) => ask('/card', { period, format, name: n })).then((r) => r.blob()).then((blob) => ({ blob, url: URL.createObjectURL(blob) }));
    p.catch(() => cards.delete(key));
    cards.set(key, p);
  }
  return cards.get(key);
}

/* ---------- L'aurore ---------- */

/**
 * `<mm-aurora>` : l'image seule dans une case ; avec `chart`, le graphique entier (échelle, heures,
 * heure pointée, légende chiffrée). Mêmes mesures que `aurora_chart` (pc/src/ui/bilan.rs) et `AuroraChart` (BilanViews.kt).
 */
class Aurora extends HTMLElement {
  connectedCallback() {
    this.layers = JSON.parse(this.dataset.l);
    this.chart = this.hasAttribute('chart');
    this.hour = null;
    const label = 'Aurore : temps écouté heure par heure, une couleur par artiste';
    this.innerHTML = this.chart ? html`<div class="plot" tabindex="0" role="group" aria-label="${label}. Flèches gauche et droite pour lire une heure."><canvas></canvas><svg aria-hidden="true"></svg></div><ul class="legend" aria-live="polite"></ul>` : html`<canvas role="img" aria-label="${label}"></canvas>`;
    const box = this.chart ? $('.plot', this) : this;
    this.watch = new ResizeObserver(() => this.draw());
    this.watch.observe(box);
    if (!this.chart) return;
    const point = (e) => { const r = box.getBoundingClientRect(); this.pick(Math.max(0, Math.min(23, Math.floor((e.clientX - r.left) / r.width * 24)))); };
    box.addEventListener('pointermove', point);
    box.addEventListener('pointerdown', point);
    box.addEventListener('pointerleave', (e) => e.pointerType === 'mouse' && this.pick(null));
    box.addEventListener('blur', () => this.pick(null));
    box.addEventListener('keydown', (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (step) { e.preventDefault(); e.stopPropagation(); this.pick(this.hour === null ? best(this.layers) : (this.hour + step + 24) % 24); } else if (e.key === 'Escape' && this.hour !== null) { e.stopPropagation(); this.pick(null); }
    });
  }
  disconnectedCallback() { this.watch?.disconnect(); }
  pick(hour) { if (hour !== this.hour) { this.hour = hour; this.mark(); } }
  draw() {
    const c = $('canvas', this), w = c.clientWidth, h = c.clientHeight, k = Math.min(2, devicePixelRatio || 1);
    if (!w || !h) return;
    c.width = Math.round(w * k); c.height = Math.round(h * k);
    c.getContext('2d').putImageData(new ImageData(aurora(this.layers, c.width, c.height, k, this.dataset.bg || NIGHT), c.width, c.height), 0, 0);
    if (this.chart) this.mark();
  }
  mark() {
    const l = this.layers, c = $('canvas', this), w = c.clientWidth, h = c.clientHeight, max = l[0].max, at = this.hour ?? best(l), bg = this.dataset.bg || NIGHT;
    const y = (v) => h * (1 - v * PEAK), x = (at + 0.5) / 24 * w, top = y(l[0].v[at]), text = [this.hour !== null && `${at} h`, max && span(l[0].v[at] * max)].filter(Boolean).join(' · ');
    $('svg', this).innerHTML = html`${max && ticks(max).map((s) => html`<line class="tick" x2="${w}" y1="${y(s / max)}" y2="${y(s / max)}"/><text y="${y(s / max) - 6}">${span(s)}</text>`)}
      ${this.hour !== null && html`<rect width="${at / 24 * w}" height="${h}" fill="${bg}" opacity=".5"/><rect x="${(at + 1) / 24 * w}" width="${w - (at + 1) / 24 * w}" height="${h}" fill="${bg}" opacity=".5"/><line class="head" x1="${x}" x2="${x}" y1="${top}" y2="${h}"/><circle cx="${x}" cy="${top}" r="5" stroke="${bg}"/>`}
      <line class="base" x2="${w}" y1="${h}" y2="${h}"/>${text && html`<text class="val" stroke="${bg}" x="${Math.min(w - 44, Math.max(44, x))}" y="${Math.max(14, top - 12)}">${text}</text>`}
      ${Array.from({ length: w < 420 ? 4 : 8 }, (_, i) => i * (w < 420 ? 6 : 3)).map((n) => html`<text class="hr" x="${(n + 0.5) / 24 * w}" y="${h + 18}">${n} h</text>`)}`;
    $('.legend', this).innerHTML = html`${l.map((layer, i) => html`<li><i style="background:${layer.color}"></i><span>${layer.name}</span>${max && html`<b>${span(part(l, i, this.hour))}</b>`}</li>`).reverse()}`;
  }
}
if (globalThis.customElements && !customElements.get('mm-aurora')) customElements.define('mm-aurora', Aurora);

/** Une première lueur, pour la page d'un bilan qui n'a pas encore assez d'écoutes. */
const FIRST_LIGHT = { color: '#4A8FE0', v: Array.from({ length: 24 }, (_, h) => ({ 19: 0.4, 20: 1, 21: 0.5 })[h] ?? 0) };
/** `chart` : le graphique entier. `bg` : fond sur lequel l'aurore est posée. */
const print = (layers, { chart = false, bg = '' } = {}) => html`<mm-aurora ${chart ? html`chart` : ''} data-l="${JSON.stringify(layers)}" data-bg="${bg}"></mm-aurora>`;

/* ---------- Morceaux ---------- */

const pct = (v) => `${Math.max(1, v * 100)}%`;
const bars = (list) => html`<div class="bars ${list.length > 7 ? 'many' : ''}">${list.map((b) => html`<div class="${b.top ? 'top' : ''}"><b>${b.time}</b><i style="--v:${b.v}"></i><small>${b.label}</small></div>`)}</div>`;
const artists = (list) => html`<ol class="blist">${list.map((a, i) => html`<li class="brow"><a class="hit" href="${artistRoute(null, a.name)}" aria-label="${a.name}"></a><span class="n">${i + 1}</span>${art(a.track?.thumbnail, `name:${a.name}`, { cls: 'round s48', glyph: 'person' })}
  <span class="grow"><span class="bpair"><b>${a.name}</b><b>${a.time}</b></span><span class="gauge"><i style="width:${pct(a.v)};background:${a.color}"></i></span><small>${a.tracks}</small></span></li>`)}</ol>`;
const titles = (list) => html`<ol class="blist">${list.map(({ track: t, time, plays }, i) => html`<li class="brow track" data-track="${t.id}"><button class="hit" data-act="play" data-l="top" data-i="${i}" aria-label="Lire ${t.title}"></button><span class="n">${i + 1}</span>${art(t.thumbnail, t.id, { cls: 's48' })}
  <span class="txt"><b>${t.title}</b><small>${t.artist}</small></span><span class="much"><b>${plays}</b><small>${time}</small></span></li>`)}</ol>`;
const GLYPHS = { night: 'moon', loop: 'repeat', heart: 'heart', first: 'flag', day: 'day', car: 'route' };
const moments = (list) => html`<ul class="moments">${list.map((m) => html`<li class="k-${m.kind}">${icon(GLYPHS[m.kind] || 'star')}<b>${m.title}</b><p>${m.text}</p></li>`)}</ul>`;
const style = (s) => html`<div class="bstyle"><h3>${s.title}</h3><p>${s.text}</p><div class="share">${s.styles.map((d) => html`<i style="flex-grow:${d.v};background:${d.color}"></i>`)}</div>
  <ul>${s.styles.map((d) => html`<li><i style="background:${d.color}"></i><span><b>${d.name}</b>${d.text && html`<small>${d.text}</small>`}</span><em>${d.time}</em></li>`)}</ul></div>`;
const stats = (list) => html`<div class="stats">${list.map(([v, l]) => html`<div><b>${v}</b><small>${l}</small></div>`)}</div>`;

const arrow = (id, glyph, label) => (id ? html`<a class="ib" href="#/bilan/${id}" aria-label="${label}">${icon(glyph)}</a>` : html`<span class="ib off" aria-hidden="true">${icon(glyph)}</span>`);
const when = (d) => html`<div class="when">${arrow(d.previous, 'back', 'Période précédente')}<b>${d.label}</b>${arrow(d.next, 'forward', 'Période suivante')}</div>`;
const isYear = (d) => d.period.length === 4;
const top = (d) => html`<header class="btop"><button class="ib" data-act="back" aria-label="Retour">${icon('back')}</button><h1>Bilan</h1>
  <nav class="seg2" aria-label="Période">${[['Mois', d?.month, d && !isYear(d)], ['Année', d?.year, d && isYear(d)]].map(([l, id, on]) => html`<a href="#/bilan/${id || ''}" ${on ? html`aria-current="page"` : ''}>${l}</a>`)}</nav></header>`;

/* ---------- Pages ---------- */

const month = (d) => html`
  <div class="bhero">
    <div class="say">${when(d)}<h2>${d.title}</h2><p>${d.text}</p>${stats(d.stats.slice(0, 3))}
      <div class="does"><button class="bbtn main" data-act="playall">${icon('play')}<span><i class="w">Écouter t</i><i class="p">T</i>a bande-son</span></button><button class="bbtn" data-act="share" aria-label="Partager">${icon('share')}<span class="w">Partager</span></button></div></div>
    <div class="draw">${print(d.print, { chart: true })}</div></div>
  <div class="bbody">
    <div class="two">${section('Tes artistes', artists(d.artists))}${section('Tes titres', titles(d.titles))}</div>
    <div class="${d.style ? 'two' : ''}">${d.style && section('Ton style musical', style(d.style))}${section('Jour par jour', bars(d.bars))}</div>
    ${d.moments.length > 0 && section('Ce qui n’arrive qu’à toi', moments(d.moments))}
    <p class="bnote">${d.note}</p></div>`;

const collection = (list) => html`<ul class="prints">${list.map((m) => (m.print ? html`<li><a href="#/bilan/${m.period}">${print(m.print)}<b>${m.label}</b><small>${m.title}</small></a></li>` : html`<li class="none"><i></i><b>${m.label}</b></li>`))}</ul>`;

const year = (d) => html`
  <div class="brecap">${print(d.print)}<div><h2>${d.recap.title}</h2><p>${d.recap.text}</p><button class="bbtn dark" data-act="recap">${icon('play')}<span>Lancer le récap</span></button></div></div>
  <div class="bbody">${(d.previous || d.next) && when(d)}${stats(d.stats)}
    ${section('Ta collection d’empreintes', html`<p class="under">Une par mois. Chacune prend la forme de tes heures et la couleur de tes artistes.</p>${collection(d.prints)}`)}
    <p class="bnote">${d.note}</p></div>`;

const early = (d) => html`<div class="bearly">${print([FIRST_LIGHT])}
  <h2>${d.title}</h2><p>${d.text}</p><a class="bbtn main" href="#/mix">${icon('play')}<span>Ouvrir ton mix du jour</span></a>${d.previous && html`<a class="again" href="#/bilan/${d.previous}">${isYear(d) ? 'Revoir l’année précédente' : 'Revoir le mois précédent'}</a>`}</div>`;

export function page(id) {
  const now = new Date();
  const period = /^\d{4}(-\d\d)?$/.test(id || '') ? id : `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`;
  return {
    key: `bilan:${period}`,
    load: () => read(period),
    skeleton: () => html`<div class="bilan">${top(null)}<p class="wait"><i class="spin"></i></p></div>`,
    view(d, ctx) {
      if (d.enough) {
        ctx.lists = { main: { tracks: d.soundtrack.tracks, source: d.soundtrack.name }, top: { tracks: d.titles.map((t) => t.track), source: d.soundtrack.name } };
      }
      return html`<div class="bilan">${top(d)}${!d.enough ? early(d) : isYear(d) ? year(d) : month(d)}</div>`;
    },
    acts: { share: () => share(period), recap: (ctx) => recap(ctx.data) },
  };
}

export const homeCard = (b) => {
  if (!b?.print) return '';
  let seen = null;
  try { seen = localStorage.getItem(SEEN); } catch { /* stockage refusé */ }
  // Le serveur envoie une phrase entière ; la carte n'en garde que le début.
  const title = b.title.replace(/ est prêt$/, ''), sub = b.text.split(',')[0];
  return card(`#/bilan/${b.period}`, html`<span class="art fill bprint">${print(b.print)}${seen !== b.period && html`<i>Nouveau</i>`}</span>`, title, sub);
};

/* ---------- Partage ---------- */

function share(period) {
  let format = 'story';
  const shareable = !!navigator.canShare?.({ files: [new File([''], 'a.png', { type: 'image/png' })] });
  const action = (id, glyph, label) => html`<button data-do="${id}"><i>${icon(glyph)}</i>${label}</button>`;
  const d = sheet(html`<header><h2>Partager</h2><button class="ib" data-do="close" aria-label="Fermer">${icon('close')}</button></header><div class="pic" data-c></div>
    <div class="seg2">${[['story', 'Story'], ['square', 'Carré']].map(([id, l]) => html`<button data-do="format" data-id="${id}" aria-pressed="${String(id === format)}">${l}</button>`)}</div>
    <div class="ways">${action('save', 'download', 'Enregistrer')}${window.ClipboardItem && action('copy', 'copy', 'Copier')}${shareable && action('send', 'share', 'Envoyer')}</div>`, {
    cls: 'bshare',
    async onClick(what, b) {
      if (what === 'close') return d.close();
      if (what === 'format') {
        format = b.dataset.id;
        d.querySelectorAll('.seg2 button').forEach((x) => x.setAttribute('aria-pressed', String(x === b)));
        return draw();
      }
      const file = `mamusique-${period}${format === 'square' ? '-carre' : ''}.png`;
      try {
        if (what === 'copy') {
          // Safari veut la promesse, pas l'image déjà lue.
          await navigator.clipboard.write([new ClipboardItem({ 'image/png': cardOf(period, format).then((c) => c.blob) })]);
          return toast('Image copiée');
        }
        const { blob, url } = await cardOf(period, format);
        if (what === 'save') { Object.assign(document.createElement('a'), { href: url, download: file }).click(); toast('Image enregistrée'); }
        if (what === 'send') await navigator.share({ files: [new File([blob], file, { type: 'image/png' })] });
      } catch (e) { if (e.name !== 'AbortError') fail(e, 'Impossible de partager l’image'); }
    },
  });
  async function draw() {
    const box = $('[data-c]', d), mine = format;
    box.innerHTML = html`<i class="spin"></i>`;
    try { const { url } = await cardOf(period, mine); if (mine === format) box.innerHTML = html`<img src="${url}" alt="Ta carte à partager">`; } catch { if (mine === format) box.innerHTML = html`<p>L’image n’a pas pu se charger.</p>`; }
  }
  draw();
}

/* ---------- Récap ---------- */

const VISUALS = {
  print: (s) => print(s.print, { chart: true, bg: s.bg }),
  artist: (s) => print(s.print, { chart: true, bg: s.bg }),
  time: (s) => bars(s.bars),
  styles: (s) => html`<ol class="race">${s.styles.map((x) => html`<li><span><span class="bpair"><b>${x.name}</b><b>${x.time}</b></span><i style="width:${pct(x.v)};background:${x.color}"></i></span></li>`)}</ol>`,
  titles: (s) => html`<ol class="race">${s.titles.map(({ track: t, time, v }) => html`<li>${art(t.thumbnail, t.id, { cls: 's48' })}<span><span class="bpair"><b>${t.title}</b><b>${time}</b></span><i style="width:${pct(v)}"></i></span></li>`)}</ol>`,
  night: (s) => html`<ol class="race hours">${s.tracks.map(({ at, track: t }) => html`<li><em>${at}</em>${art(t.thumbnail, t.id, { cls: 's48' })}<span class="txt"><b>${t.title}</b><small>${t.artist}</small></span></li>`)}</ol>`,
  loop: (s) => { const n = Math.min(s.count, 6); return html`<div class="pile">${Array.from({ length: n }, (_, i) => html`<i style="--i:${i}">${i === n - 1 ? s.count : i + 1}</i>`)}</div>`; },
  card: () => html`<div class="pic" data-c><i class="spin"></i></div>`,
};

function recap(data) {
  const slides = data.slides;
  let at = 0;
  const d = document.createElement('dialog');
  d.className = 'recap';
  d.setAttribute('aria-label', `Récap ${data.period}`);
  d.innerHTML = html`<header><div>${slides.map((_, i) => html`<button data-go="${i}" aria-label="Écran ${i + 1}"><i></i></button>`)}</div><button class="ib" data-go="close" aria-label="Fermer">${icon('close')}</button></header>
    <button class="side prev" data-go="prev" aria-label="Écran précédent">${icon('back')}</button><button class="side next" data-go="next" aria-label="Écran suivant">${icon('forward')}</button><section aria-live="polite"></section>`;
  const card = cardOf(data.period, 'story');
  const show = (i) => {
    if (i < 0 || i >= slides.length) return;
    at = i;
    const s = slides[i];
    d.style.setProperty('--hole', s.bg);
    $('section', d).className = `k-${s.kind}`;
    $('section', d).innerHTML = html`<div class="see">${VISUALS[s.kind]?.(s)}</div><div class="tell">${s.kind === 'night' && icon('moon')}${s.icon === 'car' && icon('route')}<h2>${s.title}</h2><p>${s.text}</p>
      ${s.kind === 'card' && html`<div class="does"><button class="bbtn main" data-go="share">${icon('share')}<span>Partager</span></button><button class="bbtn" data-go="play">${icon('play')}<span>Ta bande-son</span></button></div>`}</div>`;
    d.querySelectorAll('header div button').forEach((b, n) => b.classList.toggle('done', n <= i));
    $('.prev', d).disabled = !i;
    $('.next', d).disabled = i === slides.length - 1;
    const box = $('[data-c]', d);
    if (box) card.then(({ url }) => { box.innerHTML = html`<img src="${url}" alt="Ta carte ${data.period}">`; }, () => { box.innerHTML = ''; });
  };
  d.addEventListener('click', (e) => {
    const go = e.target.closest('[data-go]')?.dataset.go;
    if (go === undefined) return;
    if (go === 'close') d.close();
    else if (go === 'prev') show(at - 1);
    else if (go === 'next') show(at + 1);
    else if (go === 'share') share(data.period);
    else if (go === 'play') { player.playQueue(data.soundtrack.tracks, 0, { source: data.soundtrack.name }); d.close(); } else show(Number(go));
  });
  d.addEventListener('keydown', (e) => { if (e.key === 'ArrowRight') show(at + 1); if (e.key === 'ArrowLeft') show(at - 1); });
  d.addEventListener('close', () => d.remove());
  document.body.append(d);
  d.showModal();
  if (wide()) $('.next', d).focus();
  show(0);
}
