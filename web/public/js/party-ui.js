// Soirée : page, bandeau et affichage télé. Mêmes textes et mêmes règles que pc/src/ui/party.rs et PartyScreen.kt.
import * as devices from './devices.js';
import * as party from './party.js';
import { isRadio } from './onair.js';
import { outage } from './outage.js';
import { outagePage, tick } from './outage-ui.js';
import * as player from './player.js';
import { qrSvg } from './qr.js';
import * as shared from './shared.js';
import { settings } from './store.js';
import { $, HEADER, art, artColor, avatar, confirm, html, icon, menu, menuItem, sheet, sheetItem, time, toast, wide } from './ui.js';
import { waveBar } from './wave.js';

export const TAB = ['party', 'party', 'Soirée'];
export const banner = html`<a class="pbanner" id="pbanner" href="#/party" hidden></a>`;

const guestsText = (n) => (n ? `${n} invité${n > 1 ? 's' : ''}` : 'Aucun invité');
const nameOf = (v) => (v.host ? `Soirée chez ${v.host}` : 'Ta soirée');
function sinceText(since) {
  const m = Math.max(0, Math.floor((Date.now() - since) / 60_000));
  if (!m) return 'Elle vient de commencer';
  return m < 60 ? `En cours depuis ${m} min` : `En cours depuis ${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')}`;
}
function guestLine(p) {
  if (p.blocked) return 'Retiré de la soirée';
  const waiting = p.waiting ? `${p.waiting} titre${p.waiting > 1 ? 's' : ''} en attente` : 'Rien en attente';
  return p.control ? waiting : `${waiting} · ajouts seulement`;
}

/** Le lecteur de la soirée, qu'elle joue ici ou sur un autre de tes appareils. `key` désigne un titre à venir. */
function lecteur(v) {
  if (!v.device) return { cur: player.current(), next: player.upNext(), playing: player.state.playing && !player.state.loading, position: player.position, duration: player.duration };
  const st = v.device.state || {};
  return {
    cur: st.track || null, next: (st.queue || []).slice((st.index ?? -1) + 1).map((t) => ({ title: '', artist: '', ...t, key: t.id })), playing: !!st.playing,
    position: () => (v.device.state ? devices.positionOf(v.device.state) : 0), duration: () => st.track?.duration || 0,
  };
}

/** Chaque action, ici ou chez l'appareil qui tient la soirée. */
const to = (v, cmd, here) => (v.device ? devices.send(cmd, v.device) : here());
const jump = (v, key) => to(v, { action: 'party_jump', id: key }, () => player.jump(key));
const drop = (v, key) => to(v, { action: 'party_remove', id: key }, () => player.removeFromQueue(key));
const move = (v, key, before) => to(v, { action: 'party_move', id: key, ...(before && { before }) }, () => party.move(key, before));
const setGuest = (v, guest, rights) => to(v, { action: 'party_guest', guest, ...rights }, () => party.setGuest(guest, rights));

/** La musique de la soirée continue sur cet appareil ; le lien des invités ne change pas. */
async function takeHere(device) {
  player.unlock();
  await party.adopt(device.party, device.state);
  devices.soundHere();
}

/* ---------- Page ---------- */

let tab = 'queue';
let openGuest = null;
let wasOn = false;
let dragging = false;
let tint = HEADER;

const choice = (control, title, text, on) => html`<button class="pchoice" role="radio" aria-checked="${String(on === control)}" data-act="control" data-on="${String(control)}"><b>${title}</b><small>${text}</small></button>`;
const STEPS = [
  ['La file démarre vide', 'Ta file actuelle est mise de côté et revient à la fin de la soirée.'],
  ['Tu montres le QR code', 'Sur ton écran, sur la télé du salon ou avec un lien.'],
  ['La musique ne s’arrête pas', '« Remplir » complète la file avec des suggestions de ton compte. Les titres des invités passent toujours avant.'],
  ['Tes goûts restent les tiens', 'Ce qui passe pendant la soirée ne change pas tes recommandations.'],
];
const launch = (v) => html`<div class="plaunch"><div>
  <h1>Lancer une soirée</h1><p>Tes invités choisissent la musique depuis leur téléphone, sans appli ni compte.</p>
  <h3>Ce qu’ils peuvent faire</h3>
  <div class="pchoices" role="radiogroup" aria-label="Ce qu’ils peuvent faire">${choice(false, 'Ajouter des titres', 'Tu gardes la pause et le titre suivant.', v.control)}${choice(true, 'Ajouter et piloter', 'Ils peuvent aussi mettre en pause et changer de titre.', v.control)}</div>
  <small>Tu pourras changer d’avis pour chaque invité pendant la soirée.</small>
  <button class="pbtn main big" data-act="start" ${v.phase === 'starting' ? html`disabled` : ''}>${v.phase === 'starting' ? 'Ouverture…' : 'Lancer la soirée'}</button>
  ${v.error && html`<p class="err" role="alert">${v.error}</p>`}</div>
  <ol class="psteps">${STEPS.map(([t, x], i) => html`<li><i>${i + 1}</i><span><b>${t}</b><small>${x}</small></span></li>`)}</ol></div>`;

const switchRow = (act, text, on, id = '') => html`<label class="pswitch"><span>${text}</span><input type="checkbox" class="sw" data-act="${act}" data-id="${id}" ${on ? html`checked` : ''}></label>`;
const face = (v, id, name, cls) => avatar({ id, name }, cls);

function chosenBy(v, t) {
  const [guest, name] = v.added[t.id] || [];
  return guest ? html`<small class="pby">${face(v, guest, name, 's24')}Choisi par ${name}</small>` : html`<small class="pby">En ce moment</small>`;
}

const row = (v) => (t) => {
  const [guest, name] = v.added[t.id] || [];
  return html`<li class="row prow" data-key="${t.key}"><button class="hit" data-act="title" data-key="${t.key}" aria-label="Options pour ${t.title}"></button>
    <button class="ib pgrip" data-key="${t.key}" aria-label="Déplacer ${t.title} : flèches haut et bas">${icon('grip')}</button>${art(t.thumbnail, t.id, { cls: 's40' })}
    <span class="txt"><b>${t.title}</b><small>${name && html`<i class="pname">${name} · </i>`}${t.artist}</small></span>
    ${guest && html`<span class="pwho">${face(v, guest, name, 's24')}<b>${name}</b></span>`}<span class="dur">${t.duration ? time(t.duration) : ''}</span>
    <button class="ib pdrop" data-act="drop" data-key="${t.key}" aria-label="Retirer ${t.title} de la file">${icon('close')}</button></li>`;
};

const SECTIONS = {
  head: (v) => html`<div class="txt"><h1>${nameOf(v)}</h1>${v.device && !v.device.online ? html`<p class="err">${v.device.name} ne répond plus. Continue la soirée avec « Écouter ici ».</p>`
    : v.offline ? html`<p class="err">Connexion au serveur perdue, nouvel essai…</p>` : html`<p>${v.device ? `Sur ${v.device.name} · ` : ''}${sinceText(v.since)}</p>`}</div>
    ${v.device && html`<button class="pbtn main" data-act="here">Écouter ici</button>`}<button class="pbtn alt ptvbtn" data-act="tv">${icon('expand')}<b><span>Afficher sur la </span><i>télé</i></b></button><button class="pbtn" data-act="end">Terminer</button>
    ${v.error && html`<p class="err" role="alert">${v.error}</p>`}`,
  tabs: (v) => [['queue', 'File'], ['people', v.guests ? `Invités · ${v.guests}` : 'Invités'], ['code', 'Inviter']].map(([id, name]) => html`<button role="tab" data-act="tab" data-id="${id}" aria-selected="${String(tab === id)}">${name}</button>`),
  cur: (v, l) => (l.cur ? html`<div class="pcur" style="background:${tint}">${art(l.cur.thumbnail, l.cur.id, { cls: 's92' })}<span class="txt">${chosenBy(v, l.cur)}<b>${l.cur.title}</b><small>${l.cur.artist}</small></span></div>`
    : html`<div class="pcur"><span class="txt"><b>La file est vide</b><small>Le premier titre ajouté démarre tout de suite.</small></span></div>`),
  queue(v, l) {
    const at = l.next.findIndex((t) => t.auto), n = at < 0 ? l.next.length : at;
    return html`<header class="psec"><h2>À suivre</h2>${n > 0 && html`<small>${n} titre${n > 1 ? 's' : ''} choisi${n > 1 ? 's' : ''}</small>`}</header>
      ${n ? html`<ul class="rows">${l.next.slice(0, n).slice(0, 200).map(row(v))}</ul>` : html`<p class="pnote">Personne n’a encore choisi de titre. Tu peux aussi en ajouter avec la recherche.</p>`}
      <header class="psec"><span class="txt"><h2>Ensuite, tes suggestions</h2><small>Elles jouent quand plus personne n’a de titre en attente.</small></span>
      <button class="pbtn main" data-act="fill" ${v.filling ? html`disabled` : ''}>${!v.filling && icon('star')}${v.filling ? 'Recherche…' : 'Remplir'}</button></header>
      <ul class="rows">${l.next.slice(n, n + 200).map(row(v))}</ul>`;
  },
  code: (v) => html`<div class="pcode">${v.url && html`<span data-qr="${v.url}"></span>`}<b>Scanne pour choisir la musique</b>
    <button class="pbtn" data-act="link">${canShare() ? html`${icon('share')}Partager le lien` : html`${icon('link')}Copier le lien`}</button></div>`,
  people: (v) => html`<header class="psec"><h2>Invités</h2><small>${v.guests} en ligne</small></header>
    ${!v.people.length && html`<p class="pnote">Tes invités apparaîtront ici. ${wide() ? 'Clique sur' : 'Touche'} l’un d’eux pour le limiter ou le retirer.</p>`}
    <ul>${v.people.map((p) => { const on = openGuest === p.id; return html`<li class="pguest ${on && 'open'}"><button class="pface" data-act="guest" data-id="${p.id}" aria-expanded="${String(on)}">${face(v, p.id, p.name, 's36')}<span class="txt"><b>${p.name}</b><small>${guestLine(p)}</small></span>${icon(on ? 'up' : 'collapse')}</button>
      ${on && (p.blocked ? html`<div><button class="pbtn alt wide" data-act="back2" data-id="${p.id}">Reprendre dans la soirée</button></div>`
    : html`<div>${switchRow('pilot', 'Peut piloter la lecture', p.control, p.id)}<button class="pbtn red wide" data-act="kick" data-id="${p.id}">Retirer de la soirée</button><small>Ses titres en attente partent avec lui. Tu pourras le reprendre.</small></div>`)}</li>`; })}</ul>
    ${switchRow('newcomers', 'Les nouveaux invités peuvent piloter la lecture', v.control)}`,
};
const canShare = () => !!navigator.share && matchMedia('(pointer: coarse)').matches;

const live = html`<div class="plive"><div class="pmain"><header class="phead" data-s="head"></header><div class="ptabs" role="tablist" data-s="tabs"></div><div data-s="cur"></div><div data-s="queue"></div></div>
  <aside class="pside"><div data-s="code"></div><div data-s="people"></div></aside></div>`;

/** Redessine seulement ce qui a changé, sans perdre le bouton sélectionné au clavier. */
function paint() {
  const root = $('#party');
  if (!root || dragging) return;
  const v = party.view(), on = v.phase === 'on';
  if (on && !wasOn) tab = v.people.length ? 'queue' : 'code'; // on vient de la lancer : le QR code d'abord
  wasOn = on;
  if (root.dataset.on !== String(on)) { root.dataset.on = String(on); root.innerHTML = on ? live : ''; root.old = null; }
  root.dataset.tab = tab;
  if (!on) return put(root, v.phase === 'off' && outage.isDown('ma') ? outagePage('party') : launch(v)), tick();
  const l = lecteur(v);
  artColor(l.cur?.thumbnail).then((c) => { if (c !== tint) { tint = c; paint(); } });
  root.querySelectorAll('[data-s]').forEach((el) => put(el, html`${SECTIONS[el.dataset.s](v, l)}`));
  root.querySelectorAll('[data-qr]:empty').forEach((el) => { el.innerHTML = qrSvg(el.dataset.qr); });
}
function put(el, content) {
  const text = String(content);
  if (el.old === text) return;
  const { act, id, key, on } = (el.contains(document.activeElement) && document.activeElement.dataset) || {};
  el.old = text;
  el.innerHTML = text;
  if (act || key) [...el.querySelectorAll('[data-act], .pgrip')].find((x) => x.dataset.act === act && x.dataset.id === id && x.dataset.key === key && x.dataset.on === on)?.focus({ preventScroll: true });
}

async function end(v) {
  if (!(await confirm('Terminer la soirée ?', 'Le lien de tes invités ne marchera plus. Ta file d’avant revient.', 'Terminer'))) return;
  if (v.device?.online) devices.send({ action: 'party_end' }, v.device);
  else {
    if (v.device) await takeHere(v.device); // il ne répond plus : on la reprend, le temps de la terminer
    party.stop();
  }
  openGuest = null;
  toast('Soirée terminée');
}

/** Options d'un titre à venir. `at` : où ouvrir le menu sur grand écran. */
function titleMenu(v, key, at) {
  const { next } = lecteur(v);
  const t = next.find((x) => String(x.key) === key);
  if (!t) return;
  const first = next[0].key === t.key;
  const onClick = (what, _, d) => {
    d.close();
    if (what === 'now') jump(v, t.key);
    if (what === 'next') move(v, t.key, lecteur(party.view()).next[0]?.key);
    if (what === 'drop') drop(v, t.key);
  };
  if (wide()) return menu(at, html`${menuItem('now', '', 'Lire maintenant')}${!first && menuItem('next', '', 'Lire juste après')}${menuItem('drop', '', 'Retirer de la file')}`, { onClick });
  sheet(html`<div class="row">${art(t.thumbnail, t.id, { cls: 's48' })}<span class="txt"><b>${t.title}</b><small>${t.artist}</small></span></div>
    ${sheetItem('now', 'play', 'Lire maintenant')}${!first && sheetItem('next', 'queue', 'Lire juste après')}${sheetItem('drop', 'close', 'Retirer de la file')}`, { onClick });
}

async function link(v) {
  if (canShare()) return navigator.share({ title: nameOf(v), url: v.url }).catch(() => {});
  try { await navigator.clipboard.writeText(v.url); toast('Lien copié'); } catch { sheet(html`<h2>Lien de la soirée</h2><p style="user-select:all;overflow-wrap:anywhere">${v.url}</p>`); }
}

const keyOf = (v, b) => (v.device ? b.dataset.key : Number(b.dataset.key));
export const page = {
  key: 'party',
  load: async () => null,
  view: () => { queueMicrotask(paint); return html`<div id="party"></div>`; },
  acts: {
    start: () => party.start(),
    control: (_, b) => party.setControl(b.dataset.on === 'true'),
    here: () => takeHere(party.view().device),
    tv: () => openTv(),
    end: () => end(party.view()),
    fill: () => { const v = party.view(); to(v, { action: 'party_fill' }, party.fill); },
    link: () => link(party.view()),
    // Comme l'app PC : un clic de travers ne fait rien sur grand écran (double clic pour lire, clic droit ou Entrée pour le menu).
    title: (_, b) => { if (!wide() || b.matches(':focus-visible')) titleMenu(party.view(), b.dataset.key, b); },
    drop: (_, b) => { const v = party.view(); drop(v, keyOf(v, b)); },
    tab: (_, b) => { tab = b.dataset.id; paint(); },
    guest: (_, b) => { openGuest = openGuest === b.dataset.id ? null : b.dataset.id; paint(); },
    pilot: (_, b) => setGuest(party.view(), b.dataset.id, { control: b.checked }),
    kick: (_, b) => setGuest(party.view(), b.dataset.id, { blocked: true }),
    back2: (_, b) => setGuest(party.view(), b.dataset.id, { blocked: false }),
    newcomers: (_, b) => { const v = party.view(); to(v, { action: 'party_control', value: b.checked }, () => party.setControl(b.checked)); },
  },
};

/** Glisser une ligne par sa poignée, ou la déplacer avec les flèches. */
function dragRows(root) {
  root.addEventListener('keydown', (e) => {
    const g = e.target.closest?.('.pgrip'), by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    if (!g || !by) return;
    e.preventDefault();
    const v = party.view(), { next } = lecteur(v), key = keyOf(v, g), i = next.findIndex((t) => t.key === key);
    if (i + by < 0 || i + by >= next.length) return;
    move(v, key, next[by < 0 ? i - 1 : i + 2]?.key);
  });
  const title = (e) => wide() && e.target.closest?.('.prow .hit');
  root.addEventListener('dblclick', (e) => { const b = title(e); if (b) { const v = party.view(); jump(v, keyOf(v, b)); } });
  root.addEventListener('contextmenu', (e) => {
    const b = title(e);
    if (!b) return;
    e.preventDefault();
    titleMenu(party.view(), b.dataset.key, { x: e.clientX, y: e.clientY });
  });
  root.addEventListener('pointerdown', (e) => {
    const g = e.target.closest?.('.pgrip');
    if (!g || e.button) return;
    e.preventDefault();
    const li = g.closest('.prow'), scroller = $('#page'), from = e.clientY + scroller.scrollTop;
    const others = [...document.querySelectorAll('#party .prow')].filter((x) => x !== li);
    let y = e.clientY, before = li, frame = 0;
    dragging = true;
    li.classList.add('drag');
    g.setPointerCapture(e.pointerId);
    const step = () => {
      frame = requestAnimationFrame(step);
      const r = scroller.getBoundingClientRect();
      // La liste défile quand on approche d'un bord.
      scroller.scrollTop += y < r.top + 70 ? -8 : y > r.bottom - 70 ? 8 : 0;
      li.style.transform = `translateY(${y + scroller.scrollTop - from}px)`;
      const target = others.find((x) => { const b = x.getBoundingClientRect(); return b.top + b.height / 2 > y; }) || null;
      if (target === before) return;
      before = target;
      others.forEach((x) => x.classList.toggle('above', x === target));
      others.at(-1)?.classList.toggle('below', !target);
    };
    const over = (done) => {
      cancelAnimationFrame(frame);
      dragging = false;
      li.classList.remove('drag');
      li.style.transform = '';
      others.forEach((x) => x.classList.remove('above', 'below'));
      const v = party.view(), key = keyOf(v, li);
      const list = lecteur(v).next, i = list.findIndex((t) => t.key === key);
      const goal = before && before !== li ? keyOf(v, before) : null;
      if (done && before !== li && i >= 0 && list[i + 1]?.key !== (goal ?? undefined)) move(v, key, goal);
      paint();
    };
    g.addEventListener('pointermove', (m) => { y = m.clientY; });
    g.addEventListener('pointerup', () => over(true), { once: true });
    g.addEventListener('pointercancel', () => over(false), { once: true });
    frame = requestAnimationFrame(step);
  });
}

/* ---------- Bandeau et menu ---------- */

function frame() {
  const v = party.view(), on = v.phase === 'on';
  const b = $('#pbanner');
  if (!b) return;
  b.hidden = !on || location.hash === '#/party';
  put(b, html`${icon('qr')}<b>${v.device ? `Soirée sur ${v.device.name}` : 'Soirée en cours'}</b><small class="${v.offline && 'err'}">${v.offline ? 'Hors ligne' : guestsText(v.guests)}</small>`);
  const item = $('.menu [data-tab="party"]');
  if (item) { let n = $('.pbadge', item); if (!on) n?.remove(); else { if (!n) item.append(n = Object.assign(document.createElement('i'), { className: 'pbadge' })); n.textContent = guestsText(v.guests); } }
  document.body.classList.toggle('on-party', location.hash === '#/party');
}

export function mount() {
  const all = () => { frame(); paint(); paintTv(); };
  party.subscribe(all);
  player.subscribe(all);
  devices.subscribe(all);
  addEventListener('hashchange', frame);
  setInterval(all, 20_000);
  dragRows($('#page'));
  frame();
}
export const leave = () => party.stop();

/* ---------- Affichage télé ---------- */

let tv = null;

function openTv() {
  if (tv) return;
  const el = document.createElement('div');
  el.id = 'tv';
  el.innerHTML = html`<main><header><img src="/icons/192.png" alt=""><b data-t="name"></b><button class="ib" aria-label="Options d’affichage" aria-haspopup="menu" aria-expanded="false">${icon('collapse')}</button>
      <div class="tvmenu" role="menu" hidden><button role="menuitem" data-tv="qr">${icon('qr')}<span></span></button><button role="menuitem" data-tv="quit">${icon('shrink')}<span>Quitter</span></button></div></header>
    <section data-t="cur"></section><footer data-t="next"></footer></main><aside data-t="side"></aside>`;
  document.body.append(el);
  $('.shell').inert = true;
  tv = { el, stopWave: null, lock: null };
  const menu = $('.tvmenu', el), arrow = $('header .ib', el);
  const open = (on) => { menu.hidden = !on; arrow.setAttribute('aria-expanded', String(on)); };
  el.addEventListener('click', (e) => {
    const what = e.target.closest('[data-tv]')?.dataset.tv;
    open(!what && menu.hidden && arrow.contains(e.target));
    if (what === 'quit') closeTv();
    if (what === 'qr') { shared.set('party_tv_qr', !settings.get('party_tv_qr', true)); paintTv(); }
  });
  tv.onKey = (e) => { if (e.key !== 'Escape') return; if (menu.hidden) closeTv(); else open(false); };
  tv.onFull = () => { if (!document.fullscreenElement) closeTv(); };
  tv.awake = () => { if (!document.hidden) navigator.wakeLock?.request('screen').then((l) => { if (tv) tv.lock = l; else l.release(); }).catch(() => {}); };
  addEventListener('keydown', tv.onKey);
  addEventListener('resize', fitTitle);
  document.addEventListener('visibilitychange', tv.awake);
  tv.awake();
  el.requestFullscreen?.().then(() => document.addEventListener('fullscreenchange', tv?.onFull)).catch(() => {});
  paintTv();
}

function closeTv() {
  if (!tv) return;
  const { el, stopWave, lock, onKey, onFull, awake } = tv;
  tv = null;
  stopWave?.();
  lock?.release();
  removeEventListener('keydown', onKey);
  removeEventListener('resize', fitTitle);
  document.removeEventListener('fullscreenchange', onFull);
  document.removeEventListener('visibilitychange', awake);
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  el.remove();
  $('.shell').inert = false;
  $('.ptvbtn')?.focus({ preventScroll: true });
}

shared.onReceive((key) => { if (key === 'party_tv_qr') paintTv(); });

function paintTv() {
  if (!tv) return;
  const v = party.view();
  if (v.phase !== 'on') return closeTv();
  const { el } = tv, l = lecteur(v), code = settings.get('party_tv_qr', true);
  const slot = (name) => $(`[data-t="${name}"]`, el);
  el.classList.toggle('nocode', !code);
  $('[data-tv="qr"] span', el).textContent = code ? 'Masquer le QR code' : 'Afficher le QR code';
  put(slot('name'), html`${nameOf(v)}`);
  const before = slot('cur').old;
  put(slot('cur'), l.cur ? html`${art(l.cur.thumbnail, l.cur.id, { cls: 'tvart', big: true })}<div>${chosenBy(v, l.cur)}<h1>${l.cur.title}</h1><p>${l.cur.artist}</p><div class="wave" aria-hidden="true"><canvas></canvas></div></div>`
    : html`<h1 class="tvempty">${code ? 'Scanne le code pour lancer la musique' : 'La file est vide'}</h1>`);
  if (before !== slot('cur').old) {
    tv.stopWave?.();
    const wave = $('.wave', el);
    tv.stopWave = wave && waveBar(wave, {
      knob: false, scale: () => wave.clientHeight / 48,
      get: () => { const now = lecteur(party.view()), live = isRadio(now.cur); return { position: live ? 1 : now.position(), duration: live ? 1 : now.duration(), playing: now.playing, background: HEADER }; },
      onPreview() {}, onSeek() {},
    });
  }
  put(slot('next'), l.next.length ? html`<h2>À suivre</h2><ul>${l.next.slice(0, 3).map((t) => html`<li>${art(t.thumbnail, t.id)}<span class="txt"><b>${t.title}</b><small>${t.artist}${v.added[t.id] && ` · ${v.added[t.id][1]}`}</small></span></li>`)}</ul>` : '');
  const present = v.people.filter((p) => !p.blocked).slice(0, 4);
  slot('side').hidden = !code;
  put(slot('side'), html`<h2>Choisis le prochain titre</h2><span data-qr="${v.url}"></span><p>Scanne avec l’appareil photo de ton téléphone. Sans appli, sans compte.</p><div class="tvfaces">${present.map((p) => face(v, p.id, p.name, ''))}<b>${guestsText(v.guests)}</b></div>`);
  const qr = $('[data-qr]:empty', el);
  if (qr?.dataset.qr) qr.innerHTML = qrSvg(qr.dataset.qr);
  fitTitle();
}

/** Le titre rétrécit jusqu'à tenir sur trois lignes sans couper un mot. */
function fitTitle() {
  const h = tv && $('[data-t="cur"] h1:not(.tvempty)', tv.el);
  if (!h) return;
  for (let size = 72; size >= 32; size -= 4) {
    h.style.setProperty('--size', size);
    if (h.scrollWidth <= h.clientWidth && h.offsetHeight <= parseFloat(getComputedStyle(h).fontSize) * 3.4) break;
  }
}
