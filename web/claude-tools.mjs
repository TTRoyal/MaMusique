// Les outils donnés à Claude. Chacun rend un texte pour lui (avec les identifiants à réutiliser) et de quoi
// dessiner la carte (claude-card.mjs) : toute action de Claude se voit dans la conversation.
import crypto from 'node:crypto';
import { SITE } from './claude-auth.mjs';
import { Failure, api, today } from './claude-api.mjs';
import * as store from './claude-store.mjs';
import * as onair from './onair.mjs';
import * as party from './claude-party.mjs';
import { artistsToWatch, when } from './public/js/homerows.js';
import { positionOf } from './public/js/playback.js';
import { GROUPS } from './public/js/ready.js';
import * as sleep from './public/js/sleep.js';

const TZ = 'Europe/Paris';
/** À changer quand la carte change : Claude garde une adresse déjà lue. */
export const CARD = 'ui://mamusique/carte-3';
/** Temps laissé à la carte pour dire d'où la personne parle. Au-delà (Claude Code), la musique part sur le dernier appareil utilisé. */
const CARD_WAIT = Number(process.env.CLAUDE_CARD_WAIT || 6000);
const TICKET = 60_000;
/** Attente de la confirmation de l'appareil. */
const START = 7000;

/* ---------- Mise en forme ---------- */

const clock = (s) => (s > 0 ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}` : '');
const span = (s) => { const m = Math.round(s / 60); return m >= 60 ? `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')}` : `${m} min`; };
const many = (n, word) => `${n} ${word}${n > 1 ? 's' : ''}`;
const total = (tracks) => tracks.reduce((a, t) => a + (t.duration || 0), 0);
const say = (t) => `- ${t.title}${t.artist ? ` · ${t.artist}` : ''}${t.album ? ` · album « ${t.album} »` : ''}${t.duration ? ` · ${clock(t.duration)}` : ''} [id: ${t.id}]`;
const listed = (list, max, line = say) => `${list.slice(0, max).map(line).join('\n') || '(rien)'}${list.length > max ? `\n… et ${list.length - max} de plus` : ''}`;
const cover = (url) => { const p = store.coverPath(url); return p && SITE + p; };
const small = (t) => ({ id: t.id, title: t.title, artist: t.artist || '', duration: t.duration || 0, image: cover(t.thumbnail) });
/** Carte de liste : ce que Claude a trouvé ou fait. `what` d'une ligne : ce que lance son bouton Lire. */
const SHOWN = 5;
const sheet = (icon, title, about = '', { rows = [], count = rows.length, ...more } = {}) => ({ view: 'list', icon, title, about, rows: rows.slice(0, SHOWN), more: Math.max(0, count - SHOWN), ...more });
const songs = (list) => list.slice(0, SHOWN).map((t) => ({ ...small(t), what: { type: 'titres', titres: [t.id] } }));
const songSheet = (icon, title, list) => sheet(icon, title, many(list.length, 'titre'), { rows: songs(list), count: list.length });
const things = (list, type, about) => list.slice(0, SHOWN).map((x) => ({ id: x.id, title: x.title || x.name, artist: about(x) || '', image: cover(x.image), ...(type ? { what: { type, id: x.id } } : {}) }));
const DEVICE = { android: 'Téléphone', pc: 'PC', web: 'Site' };
const isPhone = (d) => d.kind === 'android' || (d.kind === 'web' && /Android|iPhone|iPad/.test(d.name));

/* ---------- Appareils ---------- */

const lastUsed = (list) => list.toSorted((a, b) => !!b.party - !!a.party || (b.state?.playing || 0) - (a.state?.playing || 0) || (b.state?.used || 0) - (a.state?.used || 0))[0] || null;
const best = (list) => list.toSorted((a, b) => (b.kind !== 'web') - (a.kind !== 'web') || (b.state?.used || 0) - (a.state?.used || 0))[0] || null;

/** L'appareil demandé : `telephone`, `pc`, `site` ou un identifiant ; sans rien, celui qui joue ou le dernier utilisé. */
export function choose(list, wanted) {
  const on = list.filter((d) => d.online);
  if (!wanted) {
    const d = lastUsed(on);
    if (!d) throw new Failure('Aucun appareil n’a MaMusique ouvert. Ouvre MaMusique sur ton téléphone, ton PC ou le site, puis réessaie.');
    return d;
  }
  const d = wanted === 'telephone' ? best(on.filter(isPhone)) : wanted === 'pc' ? best(on.filter((x) => !isPhone(x))) : wanted === 'site' ? best(on.filter((x) => x.kind === 'web')) : on.find((x) => x.id === wanted);
  if (d) return d;
  const where = { telephone: 'ton téléphone', pc: 'ton PC', site: 'le site' }[wanted] || 'cet appareil';
  throw new Failure(`MaMusique n’est pas ouvert sur ${where}. Ouvre-le, puis réessaie.${on.length ? ` Ouvert en ce moment : ${on.map((x) => x.name).join(', ')}.` : ''}`);
}

/** Ce que montre la carte du lecteur. */
function playerView(list, d) {
  const s = d?.state;
  return {
    view: 'player', device: d?.id || null, playing: !!s?.playing, position: s?.track ? positionOf(s) : 0,
    track: s?.track ? small(s.track) : null,
    devices: list.filter((x) => x.online).map((x) => ({ id: x.id, name: DEVICE[x.kind] || x.name, full: x.name, kind: x.kind })),
  };
}

/** Attend que l'appareil confirme (`done(state)`), et rend son dernier état connu. */
async function confirm(a, id, done, ms = START) {
  const until = Date.now() + ms;
  let r = await a.devices(), d;
  for (;;) {
    d = r.list.find((x) => x.id === id);
    if (d?.online && done(d.state, d)) return { ok: true, list: r.list, d };
    const left = until - Date.now();
    if (left <= 0) return { ok: false, list: r.list, d };
    r = await Promise.race([a.devices(r.rev), new Promise((ok) => setTimeout(ok, left, r))]);
  }
}

async function launch(a, d, { tracks, index = 0, position = 0, shuffle = false, source = null, playlist = null }) {
  const track = tracks[index];
  if (d.party) await a.command(d, { action: 'party_play', code: d.party.code, tracks: tracks.slice(0, 200), index });
  else {
    const queue = tracks.map((t, i) => (i === index ? { ...t, chosen: true } : t));
    await a.command(d, { action: 'take', state: a.pack({ queue, index, position, playing: true, volume: d.state?.volume ?? 1, shuffle, repeat: 'off', source: source || '', playlist }) });
  }
  return confirm(a, d.id, (s) => s?.playing && s.track?.id === track.id);
}
const started = (r, d, t) => (r.ok ? `« ${t.title} » de ${t.artist || 'artiste inconnu'} joue sur ${d.name}.`
  : `La demande est partie vers ${d.name}, mais il n’a pas encore confirmé. Sur le site, le navigateur peut bloquer le son tant qu’on n’a pas cliqué dans la page.`);

/* ---------- Lecture lancée par la carte ---------- */

const tickets = new Map();
/** La carte dira si la personne est sur son téléphone ou son ordinateur. Sans elle, le dernier appareil utilisé. */
function ticket(g, a, what) {
  const id = crypto.randomUUID(), t = { grant: g.id, what, run: null };
  t.timer = setTimeout(() => {
    t.run = (async () => { const d = choose((await a.devices()).list); const r = await launch(a, d, what); store.note(g, 'play', `${what.tracks[what.index].title} lancé`); return { r, d }; })();
    t.run.catch(() => {});
  }, CARD_WAIT);
  tickets.set(id, t);
  setTimeout(() => tickets.delete(id), TICKET).unref();
  return id;
}

/** Les listes que l'app sait ouvrir et lancer. */
const LISTS = ['playlist', 'album', 'artist', 'podcast', 'mix_du_jour', 'semaine', 'prete'];
const LIST_HELP = '« mix_du_jour » n’a pas besoin d’id ; « semaine » et « prete » : id donné par bibliotheque';
async function collection(a, type, id) {
  if (type === 'mix_du_jour') return a.mix();
  if (!id) throw new Failure('Il manque « id ».');
  if (type === 'semaine') return a.week(id);
  if (type === 'prete') return a.ready(id);
  if (type !== 'podcast') return a[type](id);
  const p = await onair.directoryPage('show', { id });
  return { name: p.show.name, tracks: p.episodes.map((e) => a.seen(e.track)) };
}

/** Les titres d'une demande de lecture. */
async function toPlay(a, { type = 'titres', id, titres, position = 1, aleatoire = false }) {
  let r;
  if (type === 'titres') {
    const ids = (titres || []).slice(0, 200), onAir = ids.filter((x) => /^(radio|podcast):/.test(x));
    r = { tracks: await a.tracks(ids), name: null };
    if (onAir.some((x) => !r.tracks.some((t) => t.id === x))) throw new Failure('Radio ou épisode inconnu : cherche-le d’abord avec « chercher ».');
  } else if (type === 'titres_likes') r = { tracks: await a.liked(), name: 'Titres likés' };
  else r = await collection(a, type, id);
  if (!r.tracks.length) throw new Failure('Aucun titre à lire.');
  const tracks = [...r.tracks];
  let index = Math.min(Math.max(0, position - 1), tracks.length - 1);
  if (aleatoire) {
    for (let i = tracks.length - 1; i > 0; i--) { const j = crypto.randomInt(i + 1); [tracks[i], tracks[j]] = [tracks[j], tracks[i]]; }
    index = 0;
  }
  // Un épisode reprend là où il en était.
  const at = /^podcast:/.test(tracks[index].id) ? await a.resumeAt(tracks[index].id).catch(() => 0) : 0;
  return { tracks, index, position: at, shuffle: aleatoire, source: r.name, playlist: type === 'playlist' ? { id, name: r.name } : null };
}

/* ---------- Réglages ---------- */

const flag = { type: 'boolean' }, number = (minimum, maximum) => ({ type: 'number', minimum, maximum });
const SETTINGS = {
  transition: ['transition', { type: 'string', enum: ['dj', 'fade', 'off'] }, 'Transition entre les titres : DJ, fondu ou aucune'],
  duree_transition: ['transition_secs', number(2, 20), 'Durée des transitions, en secondes'],
  decouvertes: ['discovery_share', number(0, 100), 'Part de titres jamais écoutés dans les mix, en pour cent'],
  invites_pilotent: ['party_control', flag, 'Les invités d’une soirée peuvent piloter la lecture'],
  qr_sur_la_tele: ['party_tv_qr', flag, 'Montrer le QR code sur l’écran télé d’une soirée'],
  compteur_requetes: ['show_quota', flag, 'Montrer le compteur de requêtes (bêta)'],
  qualite_audio: ['show_audio_quality', flag, 'Montrer la qualité audio'],
  style_des_titres: ['show_style', flag, 'Montrer le style des titres'],
  podcasts_accueil: ['home_podcasts', flag, 'Montrer les podcasts sur l’accueil'],
  statut_discord: ['discord_status', flag, 'Montrer le titre en cours sur Discord'],
  pseudo: ['profile_name', { type: 'string', maxLength: 30 }, 'Pseudo dans MaMusique'],
  couleur_profil: ['profile_color', { type: 'string', pattern: '^(#[0-9A-F]{6})?$' }, 'Couleur du profil, comme #3D78C2 (vide : celle d’origine)'],
};
/** Prochain 5 h du matin à Paris (pause.js). */
export function resumeAt(now = Date.now()) {
  const hour = (t) => Number(new Intl.DateTimeFormat('fr-FR', { timeZone: TZ, hour: 'numeric', hourCycle: 'h23' }).formatToParts(t).find((p) => p.type === 'hour').value);
  let t = Math.ceil((now + 1) / 3600_000) * 3600_000;
  while (hour(t) !== 5) t += 3600_000;
  return t;
}

/* ---------- Écoutes, à l'heure de Paris ---------- */

const PARTS = new Intl.DateTimeFormat('en-CA', { timeZone: TZ, year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
/** « 2026-12-28T21:30 » */
const local = (ms) => { const p = Object.fromEntries(PARTS.formatToParts(ms).map((x) => [x.type, x.value])); return `${p.year}-${p.month}-${p.day}T${p.hour}:${p.minute}`; };
/** L'instant d'une date ou d'une heure de Paris. Une date seule : son début, ou sa fin avec `end`. */
export function instant(v, end = false) {
  const day = /^\d{4}-\d{2}-\d{2}$/.test(v), wanted = Date.parse(`${v}${day ? 'T00:00' : ''}Z`) + (day && end ? 86_400_000 : 0);
  if (!Number.isFinite(wanted)) throw new Failure(`Date invalide : ${v}.`);
  let t = wanted;
  for (let i = 0; i < 2; i++) t += wanted - Date.parse(`${local(t)}Z`);
  return t;
}
const DAY = new Intl.DateTimeFormat('fr-FR', { timeZone: TZ, weekday: 'long', day: 'numeric', month: 'long' });
const hour = (ms) => local(ms).slice(11).replace(':', ' h ');
const WHERE = { android: 'téléphone', pc: 'PC', web: 'site' };
/** Classe des écoutes par `key`, la plus longue d'abord : [nom, secondes, fois]. */
function ranked(list, key) {
  const sums = new Map();
  for (const e of list) { const k = key(e); if (k) { const s = sums.get(k) || [k, 0, 0]; s[1] += e.played || 0; s[2]++; sums.set(k, s); } }
  return [...sums.values()].sort((a, b) => b[1] - a[1]);
}
async function heard(a, from, to) {
  if (to <= from) throw new Failure('« jusqua » doit venir après « depuis ».');
  const { list, since } = await a.listens(from, to), secs = list.reduce((s, e) => s + (e.played || 0), 0);
  const oneDay = local(from).slice(0, 10) === local(to - 1).slice(0, 10), about = `${DAY.format(from)}, ${hour(from)}, à ${oneDay ? '' : `${DAY.format(to - 1)}, `}${hour(to - 60_000)}`;
  const songs1 = ranked(list, (e) => e.track.id), of = (id) => list.find((e) => e.track.id === id).track;
  const row = (e) => `- ${oneDay ? '' : `${DAY.format(e.start)} `}${hour(e.start)} · ${e.track.title} · ${e.track.artist} · écouté ${clock(e.played) || '0:00'}${e.duration ? ` sur ${clock(e.duration)}` : ''}${e.end === 'skip' ? ' · passé' : ''} · ${e.car ? 'voiture' : WHERE[e.device] || 'autre'} [id: ${e.track.id}]`;
  const top = (l, name = (x) => x) => l.slice(0, 10).map(([k, s, n]) => `- ${name(k)} · ${span(s)} · ${n} fois`).join('\n');
  const now = Date.now(), last = list.slice(-300);
  return {
    text: `Il est ${hour(now)}, ${DAY.format(now)} (Paris). Écoutes, ${about} : ${list.length}, ${span(secs)} en tout.${since && since > from ? ` Écoutes connues depuis le ${local(since).slice(0, 10)} seulement.` : ''}\n\nArtistes :\n${top(ranked(list, (e) => e.track.artist)) || '(rien)'}\n\nTitres :\n${top(songs1, (id) => `${of(id).title} · ${of(id).artist}`) || '(rien)'}\n\nDans l’ordre${last.length < list.length ? ` (les ${last.length} dernières)` : ''} :\n${last.map(row).join('\n') || '(rien)'}`,
    data: sheet('note', oneDay ? DAY.format(from).replace(/^./, (c) => c.toUpperCase()) : 'Tes écoutes', oneDay ? `De ${hour(from)} à ${hour(to - 60_000)}` : about, {
      stats: [[span(secs), 'd’écoute'], [String(songs1.length), songs1.length > 1 ? 'titres' : 'titre'], [String(ranked(list, (e) => e.track.artist).length), 'artistes']],
      rows: songs1.slice(0, SHOWN).map(([id, s]) => ({ ...songs([a.seen(of(id))])[0], right: span(s) })), count: songs1.length,
    }),
  };
}

/* ---------- Apparence des playlists (playlists.js) ---------- */

const COLORS = { Bleu: '#3D78C2', Turquoise: '#2E7D6B', Vert: '#4E7F37', Ambre: '#A87820', Orange: '#B5562B', Rouge: '#983A3A', Ardoise: '#4A5A8A', Graphite: '#56606F' };
const COVERS = { dessin: 'drawn', mosaique: 'mosaic', premiere: 'first', defaut: 'default' };

/** La suite `next`, avec `ids` placés dans cet ordre avant le titre `before`, ou à la fin. */
function moved(next, ids, before) {
  const mine = ids.map((id) => next.find((t) => t.id === id)).filter(Boolean).map((t) => ({ ...t, auto: undefined, chosen: true }));
  const rest = next.filter((t) => t.id === before || !ids.includes(t.id)), at = before ? rest.findIndex((t) => t.id === before) : rest.length;
  return rest.toSpliced(at, 0, ...mine.filter((t) => t.id !== before));
}

/* ---------- Outils ---------- */

const text = { type: 'string', minLength: 1, maxLength: 200 };
const ids = { type: 'array', items: { type: 'string', maxLength: 200 }, maxItems: 200 };
const device = { type: 'string', description: '« telephone », « pc », « site », ou l’id donné par lecture_en_cours' };
const object = (properties, required = []) => ({ type: 'object', properties, required, additionalProperties: false });
const READ = { readOnlyHint: true, openWorldHint: false }, WRITE = { readOnlyHint: false, destructiveHint: false, openWorldHint: false }, DESTROY = { readOnlyHint: false, destructiveHint: true, openWorldHint: false };

const TOOLS = {
  chercher: {
    title: 'Chercher', annotations: READ,
    description: 'Cherche dans le catalogue SB’Music (titres, artistes, albums), les playlists de la personne, les radios ou les podcasts. Rend des identifiants à utiliser avec les autres outils. Pour une envie vague, cherche plusieurs titres ou artistes précis plutôt qu’une phrase.',
    input: object({ texte: text, quoi: { type: 'string', enum: ['musique', 'radios', 'podcasts'], default: 'musique' } }, ['texte']),
    async run({ a }, { texte, quoi = 'musique' }) {
      if (quoi === 'radios') {
        const list = (await onair.directoryPage('stations', { q: texte })).slice(0, 15).map((s) => a.seen({ id: `radio:${s.id}`, title: s.name, artist: s.about, album: s.about, thumbnail: s.image, url: s.url }));
        return { text: `Radios (à lancer avec lire, type titres) :\n${listed(list, 15)}`, data: { view: 'search', tracks: list.slice(0, 5).map(small) } };
      }
      if (quoi === 'podcasts') {
        const list = await onair.directoryPage('shows', { q: texte });
        return { text: `Podcasts (épisodes avec ouvrir, type podcast) :\n${listed(list, 12, (s) => `- ${s.name} · ${s.author} [id: ${s.id}]`)}`, data: sheet('note', 'Podcasts', `« ${texte} »`, { rows: things(list, null, (s) => s.author), count: list.length }) };
      }
      const [r, mine] = await Promise.all([a.searchAll(texte), a.playlists().catch(() => [])]);
      const words = texte.toLowerCase(), own = mine.filter((p) => p.name.toLowerCase().includes(words));
      return {
        text: `Titres :\n${listed(r.tracks, 25)}\n\nArtistes :\n${listed(r.artists, 6, (x) => `- ${x.name} [id: ${x.id}]`)}\n\nAlbums :\n${listed(r.albums, 10, (x) => `- ${x.title} · ${x.artist || ''} [id: ${x.id}]`)}${own.length ? `\n\nSes playlists :\n${listed(own, 5, (p) => `- ${p.name} [id: ${p.id}]`)}` : ''}`,
        data: { view: 'search', tracks: r.tracks.slice(0, 4).map(small) },
      };
    },
  },
  ouvrir: {
    title: 'Voir les titres', annotations: READ,
    description: `Liste les titres d’une playlist, d’un album, d’un artiste, du mix du jour, d’une playlist de la semaine ou toute prête, ou les épisodes d’un podcast. ${LIST_HELP}.`,
    input: object({ type: { type: 'string', enum: LISTS }, id: text }, ['type']),
    async run({ a }, { type, id }) {
      if (type === 'podcast') {
        const { name, tracks: list } = await collection(a, type, id);
        return { text: `${name}\n${listed(list, 30)}`, data: sheet('note', name, many(list.length, 'épisode'), { rows: songs(list), count: list.length }) };
      }
      const r = await collection(a, type, id);
      return { text: `${r.name} · ${many(r.tracks.length, 'titre')} · ${span(total(r.tracks))}\n${listed(r.tracks, 200)}`, data: listView(id, r.name, r.tracks, type) };
    },
  },
  bibliotheque: {
    title: 'Voir la bibliothèque', annotations: READ,
    description: 'Ce que la personne a gardé et écouté : playlists, titres likés, albums, artistes suivis, écoutes récentes, titres et artistes les plus écoutés, radios et podcasts gardés, épisodes à reprendre, titres écartés (ecartes). Et ce que MaMusique lui propose : mix du jour et playlists de la semaine (pour_toi), playlists toutes prêtes par ambiance ou époque (playlists_pretes), dernières sorties de ses artistes (nouveautes).',
    input: object({ quoi: { type: 'string', enum: ['playlists', 'titres_likes', 'albums', 'artistes', 'recents', 'top_titres', 'top_artistes', 'radios_podcasts', 'a_reprendre', 'ecartes', 'pour_toi', 'playlists_pretes', 'nouveautes'] } }, ['quoi']),
    async run({ a }, { quoi }) {
      const named = (x) => `- ${x.name} [id: ${x.id}]`;
      switch (quoi) {
        case 'playlists': {
          const list = await a.playlists(), size = (p) => (p.count ? many(p.count, 'titre') : '');
          return { text: listed(list, 200, (p) => `- ${p.name}${p.count ? ` · ${size(p)}` : ''} [id: ${p.id}]`), data: sheet('queue', 'Tes playlists', many(list.length, 'playlist'), { rows: things(list, 'playlist', size), count: list.length }) };
        }
        case 'albums': {
          const list = await a.albums();
          return { text: listed(list, 100, (x) => `- ${x.title} · ${x.artist || ''} [id: ${x.id}]`), data: sheet('album', 'Tes albums', many(list.length, 'album'), { rows: things(list, 'album', (x) => x.artist), count: list.length }) };
        }
        case 'artistes': case 'top_artistes': {
          const mine = quoi === 'artistes', list = await (mine ? a.artists() : a.topArtists());
          return { text: listed(list, mine ? 100 : 50, named), data: sheet('star', mine ? 'Artistes suivis' : 'Tes artistes les plus écoutés', many(list.length, 'artiste'), { rows: things(list, 'artist', () => ''), count: list.length }) };
        }
        case 'pour_toi': {
          const [mix, week] = await Promise.all([a.mix().catch(() => null), a.weekly().catch(() => [])]);
          if (!mix && !week.length) throw new Failure('Rien n’est encore prêt : MaMusique le prépare à l’ouverture de l’app. Ouvre-la, puis réessaie.');
          const list = [...(mix ? [{ type: 'mix_du_jour', id: 'mix', name: mix.name, tracks: mix.tracks }] : []), ...week.map((w) => ({ type: 'semaine', ...w }))];
          return {
            text: list.map((x) => `- ${x.name}${x.about ? ` (${x.about})` : ''} · ${many(x.tracks.length, 'titre')} [type: ${x.type}, id: ${x.id}]`).join('\n'),
            data: sheet('star', 'Pour toi', '', { rows: list.map((x) => ({ id: x.id, title: x.name, artist: many(x.tracks.length, 'titre'), image: cover(x.tracks[0]?.thumbnail), what: { type: x.type, id: x.id } })) }),
          };
        }
        case 'playlists_pretes': {
          const all = GROUPS.flatMap((x) => x.lists), row = (r) => `- ${r.name} · ${r.about} [type: prete, id: ${r.id}]`;
          return { text: GROUPS.map((x) => `${x.name} :\n${x.lists.map(row).join('\n')}`).join('\n\n'), data: sheet('queue', 'Playlists toutes prêtes', many(all.length, 'playlist'), { rows: GROUPS.map(({ lists: [r] }) => ({ id: r.id, title: r.name, artist: r.about, what: { type: 'prete', id: r.id } })), count: all.length }) };
        }
        case 'nouveautes': {
          const [mine, top] = await Promise.all([a.artists(), a.topArtists().catch(() => [])]), day = today();
          const list = await a.releases(artistsToWatch(mine.map((x) => x.name), top.map((x) => x.name)));
          return { text: `Pour lancer une sortie, cherche-la d’abord.\n${listed(list, 12, (r) => `- ${r.title} · ${r.artist} · ${when(r.day, day)}`)}`, data: sheet('star', 'Nouveautés de tes artistes', '', { rows: list.map((r) => ({ id: r.title, title: r.title, artist: `${r.artist} · ${when(r.day, day)}`, image: cover(r.image) })) }) };
        }
        case 'a_reprendre': {
          const list = await a.episodes();
          return { text: listed(list, 12, (e) => `${say(a.seen(e.track))} · arrêté à ${clock(e.position)}`), data: sheet('note', 'À reprendre', many(list.length, 'épisode'), { rows: songs(list.map((e) => e.track)), count: list.length }) };
        }
        case 'ecartes': { const list = await a.dislikes(); return { text: listed(list, 100), data: songSheet('remove', 'Jamais recommandés', list) }; }
        case 'titres_likes': case 'recents': case 'top_titres': {
          const [read, max, icon, title] = { titres_likes: [a.liked, 200, 'heart', 'Titres likés'], recents: [a.recent, 60, 'note', 'Écoutés récemment'], top_titres: [a.topTracks, 50, 'star', 'Tes titres les plus écoutés'] }[quoi];
          const list = await read();
          return { text: listed(list, max), data: songSheet(icon, title, list) };
        }
        default: {
          const k = await a.kept(), stations = k.stations.map((s) => a.seen({ id: `radio:${s.id}`, title: s.name, artist: s.about || '', album: s.about || '', thumbnail: s.image, url: s.url }));
          return {
            text: `Radios :\n${listed(stations, 50)}\n\nPodcasts :\n${listed(k.shows, 50, named)}`,
            data: sheet('note', 'Radios et podcasts', `${many(stations.length, 'radio')}, ${many(k.shows.length, 'podcast')}`, { rows: [...songs(stations), ...things(k.shows, null, (s) => s.author)], count: stations.length + k.shows.length }),
          };
        }
      }
    },
  },
  bilan: {
    title: 'Voir le bilan d’écoute', annotations: READ,
    description: 'Le bilan d’écoute d’un mois ou d’une année : temps, artistes, titres, style, moments. Pour un jour, une soirée ou des heures précises, utilise ecoutes.',
    input: object({ periode: { type: 'string', pattern: '^\\d{4}(-\\d{2}){0,2}$', description: 'AAAA-MM ou AAAA (AAAA-MM-JJ donne les écoutes de ce jour)' } }, ['periode']),
    async run({ a }, { periode }) {
      if (periode.length === 10) return heard(a, instant(periode), instant(periode, true));
      const b = await a.server(`/v1/bilan?${new URLSearchParams({ period: periode, tz: TZ })}`, { wait: 25_000 });
      const top = (b.titles || []).filter((x) => x.track).slice(0, SHOWN);
      return { data: sheet('star', b.title || 'Bilan', b.text || '', { stats: (b.stats || []).slice(0, 3), rows: top.map((x) => ({ ...songs([x.track])[0], right: x.time })), url: `${SITE}/#/bilan/${periode}` }), text: JSON.stringify(Object.fromEntries(['title', 'text', 'stats', 'artists', 'titles', 'moments', 'style', 'soundtrack', 'note'].filter((k) => b[k] !== undefined && b[k] !== null).map((k) => [k, b[k]])), (k, v) => (['image', 'thumbnail', 'color', 'cover'].includes(k) ? undefined : v)) };
    },
  },
  ecoutes: {
    title: 'Voir les écoutes', annotations: READ,
    description: 'Ce que la personne a écouté, avec l’heure de chaque titre, l’appareil et la durée écoutée, pour un jour, une soirée ou la période voulue. Répond à « qu’est-ce que j’ai écouté hier soir ? ». Sans date : les dernières 24 heures. Le résultat dit aussi la date et l’heure actuelles.',
    input: object(Object.fromEntries([['depuis', 'Début'], ['jusqua', 'Fin (une date seule est comprise en entier)']].map(([k, about]) => [k, { type: 'string', pattern: '^\\d{4}-\\d{2}-\\d{2}(T\\d{2}:\\d{2})?$', description: `${about} : AAAA-MM-JJ ou AAAA-MM-JJTHH:MM, heure de Paris` }]))),
    async run({ a }, { depuis, jusqua }) {
      const now = Date.now(), to = jusqua ? Math.min(instant(jusqua, true), now + 60_000) : now + 60_000;
      return heard(a, depuis ? instant(depuis) : to - 86_400_000, to);
    },
  },
  recommander: {
    title: 'Recommander', annotations: READ,
    description: 'Des titres proches de titres ou d’artistes donnés (identifiants), sans ceux que la personne n’aime pas.',
    input: object({ titres: { ...ids, maxItems: 3 }, artistes: { ...ids, maxItems: 2 }, nombre: { type: 'integer', minimum: 1, maximum: 50, default: 25 } }),
    async run({ a }, { titres = [], artistes = [], nombre = 25 }) {
      const list = await a.recommendations(titres, artistes.filter((x) => !x.startsWith('name:')), nombre);
      return { text: listed(list, 50), data: songSheet('star', 'Recommandations', list) };
    },
  },
  lecture_en_cours: {
    title: 'Voir la lecture en cours', annotations: READ,
    description: 'Les appareils de la personne (téléphone, PC, site), ouverts ou non, et ce qui joue : titre, position, file d’attente, volume.',
    input: object({}),
    async run({ a }) {
      const { list } = await a.devices(), d = lastUsed(list.filter((x) => x.online));
      if (!list.length) return { text: 'Aucun appareil n’a MaMusique ouvert.', data: { ...playerView([], null), done: 'MaMusique n’est ouvert sur aucun appareil.' } };
      const show = (x) => {
        const s = x.state, t = s?.track;
        return `- ${x.name} [id: ${x.id}] · ${x.online ? 'ouvert' : 'fermé'}${x.party ? ' · tient une soirée' : ''}${t ? ` · ${s.playing ? 'joue' : 'en pause sur'} « ${t.title} » de ${t.artist} (${clock(positionOf(s))} sur ${clock(t.duration)}) [id: ${t.id}] · volume ${Math.round(s.volume * 100)} %` : ''}`;
      };
      const next = d?.state?.queue.slice(d.state.index + 1) || [];
      return { text: `${list.map(show).join('\n')}${next.length ? `\n\nÀ suivre sur ${d.name} :\n${listed(next, 15)}` : ''}`, data: playerView(list, d) };
    },
  },
  lire: {
    title: 'Lancer la musique', annotations: WRITE,
    description: 'Lance de la musique, une radio ou un épisode sur un appareil de la personne. Donne « titres » (identifiants, dans l’ordre voulu), ou « type » et « id » (mix_du_jour, playlist, podcast, toute prête…). Pendant une soirée, les titres passent avant ceux des invités sans les retirer. IMPORTANT : laisse « appareil » vide sauf si la personne nomme un appareil. Sans lui, la musique part toute seule sur l’appareil d’où elle te parle : son téléphone si elle est sur son téléphone, son PC si elle est sur son PC.',
    input: object({
      type: { type: 'string', enum: ['titres', 'titres_likes', ...LISTS], default: 'titres', description: LIST_HELP }, id: text, titres: ids,
      position: { type: 'integer', minimum: 1, description: 'Commencer à ce numéro de la liste' }, aleatoire: flag, appareil: device,
    }),
    async run({ g, a }, args) {
      const what = await toPlay(a, args), t = what.tracks[what.index];
      if (!args.appareil) {
        return {
          text: `« ${t.title} » de ${t.artist} part sur l’appareil d’où la personne te parle (${many(what.tracks.length, 'titre')} dans la file). Ne nomme pas l’appareil : la carte le montre. Pour vérifier, utilise lecture_en_cours.`,
          data: { view: 'player', ticket: ticket(g, a, what), device: null, playing: true, position: 0, track: small(t), devices: [] },
        };
      }
      const d = choose((await a.devices()).list, args.appareil), r = await launch(a, d, what);
      store.note(g, 'play', `${t.title} lancé`);
      return { text: started(r, d, t), data: r.ok ? playerView(r.list, r.d) : { ...playerView(r.list, d), track: small(t), position: 0, playing: false } };
    },
  },
  piloter: {
    title: 'Piloter la lecture', annotations: WRITE,
    description: 'Agit sur ce qui joue. Actions : lecture, pause, suivant, precedent ; aller_a (secondes) ; volume (0 à 100) ; aleatoire (vrai ou faux) ; repeter (off, all, one) ; minuteur (minutes avant l’arrêt, « fin » pour la fin du titre, 0 pour l’enlever) ; transferer (continuer la musique sur « appareil »).',
    input: object({ action: { type: 'string', enum: ['lecture', 'pause', 'suivant', 'precedent', 'aller_a', 'volume', 'aleatoire', 'repeter', 'minuteur', 'transferer'] }, valeur: { type: ['number', 'string', 'boolean'] }, appareil: device }, ['action']),
    async run({ a }, { action, valeur, appareil }) {
      const { list } = await a.devices();
      if (action === 'transferer') {
        const from = lastUsed(list.filter((x) => x.state?.track)), to = choose(list, appareil);
        if (!from) throw new Failure('Rien à transférer : aucune musique en cours.');
        if (from.party && from.id !== to.id) {
          const r = await party.move(a, confirm, from, to);
          return { text: `La soirée continue sur ${to.name}.`, data: { ...playerView(r.list, r.d), done: 'La soirée continue ici' } };
        }
        if (to.party && from.id !== to.id) throw new Failure(`Une soirée est en cours sur ${to.name} : sa file ne se remplace pas.`);
        const s = from.state, r = from.id === to.id ? { ok: true, list, d: to } : await launch(a, to, { tracks: s.queue, index: s.index, position: positionOf(s), shuffle: s.shuffle, source: s.source, playlist: s.playlist });
        return { text: started(r, to, s.track), data: playerView(r.list, r.d || to) };
      }
      const d = choose(list, appareil), num = Number(valeur);
      if (!d.state?.track && action !== 'volume') throw new Failure(`Rien n’est en cours sur ${d.name}. Utilise lire.`);
      const real = (min, max) => { if (typeof valeur === 'boolean' || valeur === undefined || valeur === '' || !Number.isFinite(num)) throw new Failure('Il manque « valeur ».'); return Math.min(max, Math.max(min, num)); };
      const before = d.state?.track?.id;
      const [cmd, done] = {
        lecture: () => [{ action: 'play' }, (s) => s?.playing],
        pause: () => [{ action: 'pause' }, (s) => s && !s.playing],
        suivant: () => [{ action: 'next' }, (s) => s?.track?.id !== before],
        precedent: () => [{ action: 'previous' }, (s) => s?.track?.id !== before || positionOf(s) < 3],
        aller_a: () => { const p = real(0, d.state.track.duration || 86_400); return [{ action: 'seek', position: p }, (s) => s && Math.abs(positionOf(s) - p) < 5]; },
        volume: () => { const v = real(0, 100) / 100; return [{ action: 'volume', value: v }, (s) => s && Math.abs(s.volume - v) < 0.02]; },
        aleatoire: () => { const v = valeur === true || valeur === 'true'; return [{ action: 'shuffle', value: v }, (s) => s?.shuffle === v]; },
        repeter: () => { if (!['off', 'all', 'one'].includes(valeur)) throw new Failure('« valeur » : off, all ou one.'); return [{ action: 'repeat', value: valeur }, (s) => s?.repeat === valeur]; },
        minuteur: () => { const timer = valeur === 'fin' ? { end: true } : real(0, 720) > 0 ? sleep.after(real(0, 720)) : null; return [{ action: 'sleep', value: sleep.write(timer) }, (s) => !!s?.sleep === !!timer]; },
      }[action]();
      await a.command(d, cmd);
      const r = await confirm(a, d.id, done, 4000), s = r.d?.state;
      // Ce que le lecteur de la carte ne montre pas.
      const told = !r.ok ? `Demande envoyée, ${d.name} n’a pas encore répondu.` : {
        volume: () => `Volume à ${Math.round(real(0, 100))} %`, aleatoire: () => (s.shuffle ? 'Lecture aléatoire activée' : 'Lecture aléatoire coupée'),
        repeter: () => ({ off: 'Répétition coupée', all: 'La file se répète', one: 'Le titre se répète' })[valeur],
        minuteur: () => (!s.sleep ? 'Minuteur enlevé' : valeur === 'fin' ? 'Arrêt à la fin du titre' : `Arrêt dans ${span(real(0, 720) * 60)}`),
      }[action]?.();
      return { text: `${r.ok ? 'Fait' : 'Demande envoyée, pas encore confirmée'} sur ${d.name}.${s?.track ? ` ${s.playing ? 'Joue' : 'En pause sur'} « ${s.track.title} » de ${s.track.artist}.` : ''}`, data: { ...playerView(r.list, r.d || d), ...(told ? { done: told } : {}) } };
    },
  },
  file_attente: {
    title: 'Changer la file d’attente', annotations: WRITE,
    description: 'Change ce qui vient après le titre en cours, sans couper la musique, en soirée aussi : ajoute des titres juste après (ensuite) ou à la fin (ajouter), en retire (retirer), en déplace (deplacer, avant le titre « avant » ou à la fin), ou enlève tout (vider). « aller » saute tout de suite au premier titre donné. Les identifiants de la file viennent de lecture_en_cours.',
    input: object({ action: { type: 'string', enum: ['ensuite', 'ajouter', 'retirer', 'deplacer', 'aller', 'vider'] }, titres: ids, avant: text, appareil: device }, ['action']),
    async run({ a }, { action, titres = [], avant, appareil }) {
      const { list } = await a.devices(), d = choose(list, appareil), s = d.state;
      if (!s?.track) throw new Failure(`Rien n’est en cours sur ${d.name}. Utilise lire.`);
      if (!titres.length && action !== 'vider') throw new Failure('Il manque « titres ».');
      const adding = action === 'ensuite' || action === 'ajouter', tracks = adding ? await a.tracks(titres) : [];
      const past = s.queue.slice(0, s.index + 1), next = s.queue.slice(s.index + 1);
      const gone = action === 'vider' ? next.map((t) => t.id) : titres;
      if (!adding && action !== 'vider' && !next.some((t) => titres.includes(t.id))) throw new Failure('Ces titres ne sont pas dans la suite de la file. Regarde lecture_en_cours.');
      if (action === 'deplacer' && avant && !next.some((t) => t.id === avant)) throw new Failure('« avant » n’est pas dans la suite de la file.');
      if (adding && !tracks.length) throw new Failure('Titres introuvables.');
      if (d.party) {
        if (adding) await a.command(d, { action: action === 'ensuite' ? 'party_next' : 'party_add', code: d.party.code, tracks });
        else {
          const one = { aller: 'party_jump', deplacer: 'party_move' }[action] || 'party_remove';
          const list = action === 'aller' ? gone.slice(0, 1) : gone;
          for (const [i, id] of list.entries()) {
            // Le serveur garde 20 commandes en attente au plus.
            if (i && i % 12 === 0) await new Promise((ok) => setTimeout(ok, 1500));
            await a.command(d, { action: one, code: d.party.code, id, ...(one === 'party_move' && avant ? { before: avant } : {}) });
          }
        }
        return { text: `File de la soirée changée sur ${d.name}.`, data: { ...playerView(list, d), done: 'File de la soirée changée' } };
      }
      if (action === 'aller') {
        const index = s.index + 1 + next.findIndex((t) => t.id === titres[0]), t = s.queue[index];
        await a.command(d, { action: 'take', state: a.pack({ ...s, index, position: 0, playing: true, source: s.source || '' }) });
        const r = await confirm(a, d.id, (x) => x?.playing && x.track?.id === t.id);
        return { text: started(r, d, t), data: playerView(r.list, r.d || d) };
      }
      const mine = tracks.map((t) => ({ ...t, chosen: true }));
      // Les suggestions automatiques passent après les titres demandés.
      const auto = next.findIndex((t) => t.auto), end = auto < 0 ? next.length : auto;
      const queue = [...past, ...(action === 'ensuite' ? [...mine, ...next] : adding ? next.toSpliced(end, 0, ...mine) : action === 'deplacer' ? moved(next, titres, avant) : next.filter((t) => !gone.includes(t.id)))];
      await a.command(d, { action: 'queue', state: a.pack({ ...s, position: positionOf(s), queue }) });
      const what = adding ? `${tracks.length === 1 ? `« ${tracks[0].title} »` : many(tracks.length, 'titre')} ajouté${tracks.length > 1 ? 's' : ''} ${action === 'ensuite' ? 'juste après' : 'à la file'}` : { deplacer: 'Ordre de la file changé', vider: 'La suite de la file est vide' }[action] || 'Titres retirés de la file';
      return { text: `${what}, sur ${d.name}.`, data: { ...playerView(list, d), done: what } };
    },
  },
  soiree: {
    title: 'Gérer une soirée', annotations: WRITE,
    description: 'Les soirées MaMusique : des invités scannent un QR code et ajoutent leurs titres, sans compte ni app. Actions : etat (lien, invités et qui a ajouté quoi) ; demarrer (sur « appareil », sinon celui qui joue ; « titres » pour commencer avec cette musique) ; remplir (ajoute des suggestions) ; invite (change un invité : « invite » est son id, « pilote » s’il peut mettre pause ou passer, « retire » pour l’exclure ou, à faux, le reprendre) ; invites_pilotent (« pilote » vaut pour les prochains invités) ; terminer (coupe le lien des invités, seulement si la personne le demande). Pour la file, utilise file_attente ; pour changer d’appareil, piloter transferer.',
    input: object({ action: { type: 'string', enum: ['etat', 'demarrer', 'remplir', 'invite', 'invites_pilotent', 'terminer'] }, appareil: device, titres: ids, invite: text, pilote: flag, retire: flag }, ['action']),
    async run({ g, a }, { action, appareil, titres = [], invite, pilote, retire }) {
      const { list } = await a.devices(), d = party.host(list);
      if (action === 'demarrer') {
        if (d) throw new Failure(`Une soirée est déjà en cours sur ${d.name}.`);
        const to = choose(list, appareil), tracks = await a.tracks(titres), s = await a.settings();
        if (titres.length && !tracks.length) throw new Failure('Titres introuvables.');
        const name = s.profile_name || (await a.me().catch(() => null))?.name || '';
        const r = await party.start(a, confirm, to, { tracks, host: name, control: s.party_control !== false });
        store.note(g, 'play', 'Soirée lancée');
        return { text: `La soirée est lancée sur ${to.name}. Lien des invités : ${party.linkOf(r.d.party)}. La carte montre le QR code.${r.silent ? ' La musique n’a pas démarré : il faut appuyer sur Lecture dans l’app.' : ''}`, data: party.view(r.d) };
      }
      if (!d) {
        if (action === 'etat') return { text: 'Aucune soirée en cours.', data: sheet('person', 'Aucune soirée en cours') };
        throw new Failure('Aucune soirée en cours. Lance-la avec demarrer.');
      }
      const send = (cmd) => a.command(d, { ...cmd, code: d.party.code }), before = d.state?.queue.length || 0;
      const done = async (test, text, ms) => {
        const r = await confirm(a, d.id, test, ms);
        return { text: r.ok ? `${text}.` : `Demande envoyée à ${d.name}, pas encore confirmée.`, data: { ...party.view(r.d?.party ? r.d : d), done: r.ok ? text : 'Demande envoyée, pas encore confirmée' } };
      };
      switch (action) {
        case 'remplir':
          await send({ action: 'party_fill' });
          return done((s, x) => (s?.queue.length || 0) > before && !x.party?.filling, 'Des suggestions sont ajoutées à la file', 15_000);
        case 'invites_pilotent':
          if (pilote === undefined) throw new Failure('Il manque « pilote ».');
          await send({ action: 'party_control', value: pilote });
          return done((_, x) => (x.party?.control !== false) === pilote, pilote ? 'Les prochains invités pourront piloter' : 'Les prochains invités ne pourront pas piloter');
        case 'invite': {
          const p = party.people(d).find((x) => x.id === invite);
          if (!p) throw new Failure('Invité inconnu. Regarde etat.');
          if (pilote === undefined && retire === undefined) throw new Failure('Il manque « pilote » ou « retire ».');
          await send({ action: 'party_guest', guest: invite, ...(pilote === undefined ? {} : { control: pilote }), ...(retire === undefined ? {} : { blocked: retire }) });
          const ok = (_, x) => { const now = x.party && party.people(x).find((y) => y.id === invite); return now && (pilote === undefined || now.control === pilote) && (retire === undefined || now.blocked === retire); };
          return done(ok, retire ? `${p.name} est retiré de la soirée` : retire === false ? `${p.name} est de retour` : `${p.name} ${pilote ? 'peut' : 'ne peut plus'} piloter`);
        }
        case 'terminer': {
          await send({ action: 'party_end' });
          const r = await confirm(a, d.id, (_, x) => !x.party);
          if (!r.ok) throw new Failure(`${d.name} n’a pas encore terminé la soirée.`);
          store.note(g, 'play', 'Soirée terminée');
          return { text: 'La soirée est terminée. Le lien des invités ne marche plus.', data: sheet('person', 'Soirée terminée', 'Le lien des invités ne marche plus.') };
        }
        default: {
          const by = d.party.by || {}, next = d.state?.queue.slice(d.state.index + 1) || [];
          return {
            text: `Soirée sur ${d.name}. Lien des invités : ${party.linkOf(d.party)}. Les prochains invités ${d.party.control !== false ? 'peuvent' : 'ne peuvent pas'} piloter.\nInvités (${d.party.guests || 0} présents) :\n${listed(party.people(d), 50, (p) => `- ${p.name}${p.blocked ? ' · retiré' : p.control ? ' · pilote' : ' · ne pilote pas'} [id: ${p.id}]`)}\nÀ suivre :\n${listed(next, 30, (t) => `${say(t)}${by[t.id] ? ` · ajouté par ${by[t.id][1]}` : ''}`)}`,
            data: party.view(d),
          };
        }
      }
    },
  },
  creer_playlist: {
    title: 'Créer une playlist', annotations: WRITE,
    description: 'Crée une playlist sur le compte, avec des titres (identifiants obtenus avec chercher, recommander ou bibliotheque), dans l’ordre donné. Vise 15 à 30 titres si la personne ne dit rien.',
    input: object({ nom: { ...text, maxLength: 100 }, titres: ids }, ['nom']),
    async run({ g, a }, { nom, titres = [] }) {
      const tracks = await a.tracks([...new Set(titres)]);
      if (titres.length && !tracks.length) throw new Failure('Aucun de ces titres n’existe. Cherche-les d’abord.');
      const id = await a.createPlaylist(nom, tracks.map((t) => t.id));
      store.note(g, 'list', `Playlist « ${nom} » créée`);
      return { text: `Playlist « ${nom} » créée avec ${many(tracks.length, 'titre')} [id: ${id}].${tracks.length < new Set(titres).size ? ' Certains titres étaient introuvables.' : ''}`, data: listView(id, nom, tracks) };
    },
  },
  modifier_playlist: {
    title: 'Modifier une playlist', annotations: WRITE,
    description: 'Renomme une playlist, y ajoute ou en retire des titres.',
    input: object({ id: text, nom: { ...text, maxLength: 100 }, ajouter: ids, retirer: ids }, ['id']),
    async run({ g, a }, { id, nom, ajouter = [], retirer = [] }) {
      const old = await a.playlist(id), has = new Set(old.tracks.map((t) => t.id));
      const add = (await a.tracks([...new Set(ajouter)])).filter((t) => !has.has(t.id)), drop = [...new Set(retirer)].filter((x) => has.has(x));
      if (!nom && !add.length && !drop.length) throw new Failure(ajouter.length ? 'Ces titres y sont déjà, ou sont introuvables.' : 'Rien à changer.');
      if (nom) await a.rename(id, nom);
      if (add.length) await a.addTo(id, add.map((t) => t.id));
      for (const x of drop) await a.removeFrom(id, x);
      const now = await a.playlist(id), name = nom || old.name;
      store.note(g, 'list', `Playlist « ${name} » modifiée`);
      return { text: `« ${name} » : ${[nom && 'renommée', add.length && `${many(add.length, 'titre')} en plus`, drop.length && `${many(drop.length, 'titre')} en moins`].filter(Boolean).join(', ')}. Elle a maintenant ${many(now.tracks.length, 'titre')}.`, data: listView(id, name, now.tracks) };
    },
  },
  personnaliser_playlist: {
    title: 'Personnaliser une playlist', annotations: WRITE,
    description: 'Change l’apparence et la lecture d’une playlist sur tous les appareils : description, cover (dessin avec couleur, motif et icône ; mosaique de pochettes ; premiere pochette ; defaut), couleur du lecteur, transition propre à la playlist, lecture aléatoire, et suite automatique à la fin. Pour le nom et les titres, utilise modifier_playlist.',
    input: object({
      id: text, description: { type: 'string', maxLength: 200 }, cover: { type: 'string', enum: Object.keys(COVERS) }, couleur: { type: 'string', description: `${Object.keys(COLORS).join(', ')}, ou #RRGGBB` },
      motif: { type: 'string', enum: ['uni', 'vagues', 'disque', 'bandes'] }, icone: { type: 'string', enum: ['note', 'route', 'coeur', 'eclair', 'lune', 'soleil', 'sport', 'casque'] },
      teinter_lecteur: flag, transition: { type: 'string', enum: ['app', 'dj', 'fade', 'off'], description: 'app : comme partout' }, duree_transition: number(2, 20), aleatoire: flag, continuer: flag,
    }, ['id']),
    async run({ g, a }, { id, ...v }) {
      const p = (await a.playlists()).find((x) => x.id === id);
      if (!p) throw new Failure('Playlist introuvable.', 404);
      if (!Object.keys(v).length) throw new Failure('Rien à changer.');
      const color = v.couleur && (COLORS[Object.keys(COLORS).find((k) => k.toLowerCase() === v.couleur.toLowerCase())] || (/^#[0-9a-f]{6}$/i.test(v.couleur) && v.couleur.toUpperCase()));
      if (v.couleur && !color) throw new Failure(`Couleur inconnue. Possibles : ${Object.keys(COLORS).join(', ')}, ou #RRGGBB.`);
      const old = await a.look(id), drawn = v.motif || v.icone;
      // Les champs d'une version plus récente des apps restent.
      const look = {
        description: '', color: null, tint_player: false, transition: 'app', transition_secs: 8, shuffle: false, continue: true, ...old,
        cover: { kind: 'default', motif: 'vagues', icon: 'note', photo: null, ...old?.cover, ...(v.cover ? { kind: COVERS[v.cover] } : drawn ? { kind: 'drawn' } : {}), ...(v.motif ? { motif: v.motif } : {}), ...(v.icone ? { icon: v.icone } : {}) },
      };
      const set = { description: 'description', teinter_lecteur: 'tint_player', transition: 'transition', aleatoire: 'shuffle', continuer: 'continue' };
      for (const [k, field] of Object.entries(set)) if (v[k] !== undefined) look[field] = v[k];
      if (color) look.color = color;
      if (v.duree_transition) look.transition_secs = Math.round(v.duree_transition);
      await a.event('playlist', { playlist: { id }, settings: look });
      store.note(g, 'list', `Playlist « ${p.name} » personnalisée`);
      const names = { description: 'Description', cover: 'Cover', couleur: 'Couleur', motif: 'Motif', icone: 'Icône', teinter_lecteur: 'Lecteur à sa couleur', transition: 'Transition', duree_transition: 'Durée de la transition', aleatoire: 'Toujours en aléatoire', continuer: 'Suite automatique' };
      return { text: `« ${p.name} » est personnalisée. Tous les appareils la montrent ainsi.`, data: sheet('tune', p.name, 'Playlist personnalisée', { url: `${SITE}/#/playlist/${encodeURIComponent(id)}`, facts: Object.entries(v).map(([k, x]) => [names[k], typeof x === 'boolean' ? (x ? 'Oui' : 'Non') : k === 'duree_transition' ? `${Math.round(x)} s` : x || 'Aucune']) }) };
    },
  },
  infos_titre: {
    title: 'Voir les infos d’un titre', annotations: READ,
    description: 'Le style, la date de sortie, l’album et la durée d’un titre, et s’il est dans les titres likés.',
    input: object({ id: text }, ['id']),
    async run({ a }, { id }) {
      const [t] = await a.tracks([id]);
      if (!t || /^(radio|podcast):/.test(id)) throw new Failure('Titre introuvable.', 404);
      const [styles, day, [liked]] = await Promise.all([a.styles([t]).catch(() => ({})), a.released(t).catch(() => ''), a.areLiked([id]).catch(() => [])]);
      const facts = [['Artiste', t.artist], ['Album', t.album], ['Style', (styles[id] || []).join(', ')], ['Sortie', day && new Intl.DateTimeFormat('fr-FR', { dateStyle: 'long', timeZone: 'UTC' }).format(new Date(day))], ['Durée', clock(t.duration)], ['Titre liké', liked === undefined ? '' : liked ? 'Oui' : 'Non']].filter(([, x]) => x);
      return { text: `${t.title}\n${facts.map(([k, x]) => `- ${k} : ${x}`).join('\n')}`, data: sheet('note', t.title, '', { facts }) };
    },
  },
  supprimer_playlist: {
    title: 'Supprimer une playlist', annotations: DESTROY,
    description: 'Supprime une playlist pour toujours. Demande d’abord à la personne de confirmer, en nommant la playlist, et mets « confirme » à vrai seulement après son oui.',
    input: object({ id: text, confirme: flag }, ['id', 'confirme']),
    async run({ g, a }, { id, confirme }) {
      const p = (await a.playlists()).find((x) => x.id === id);
      if (!p) throw new Failure('Playlist introuvable.', 404);
      if (confirme !== true) throw new Failure(`Demande d’abord à la personne si elle veut vraiment supprimer « ${p.name} ».`);
      const gone = await a.deletePlaylist(id);
      store.note(g, 'list', `Playlist « ${p.name} » supprimée`);
      return { text: gone ? `« ${p.name} » est supprimée.` : `« ${p.name} » est masquée dans MaMusique : SB’Music ne permet pas de la supprimer.`, data: sheet('trash', gone ? 'Playlist supprimée' : 'Playlist masquée', p.name) };
    },
  },
  noter: {
    title: 'Aimer, suivre ou écarter', annotations: WRITE,
    description: 'Aimer ou ne plus aimer des titres, garder ou retirer des albums, des radios ou des podcasts, suivre ou ne plus suivre des artistes. Pour des titres seulement : « deteste » pour ne plus jamais les recommander, « pardonne » pour les recommander de nouveau.',
    input: object({ type: { type: 'string', enum: ['titres', 'albums', 'artistes', 'radios', 'podcasts'] }, ids: { ...ids, minItems: 1 }, avis: { type: 'string', enum: ['aime', 'retire', 'deteste', 'pardonne'] } }, ['type', 'ids', 'avis']),
    async run({ g, a }, { type, ids: list, avis }) {
      const on = avis === 'aime', all = [...new Set(list)];
      if (avis === 'deteste' || avis === 'pardonne') {
        const no = avis === 'deteste';
        if (type !== 'titres') throw new Failure('« deteste » et « pardonne » ne valent que pour des titres.');
        const list = await a.tracks(all);
        for (const t of list) await a.event('dislike', { track: { id: t.id, title: t.title, artist: t.artist }, on: no });
        return { text: `Ces titres ${no ? 'ne seront plus' : 'peuvent de nouveau être'} recommandés.`, data: songSheet(no ? 'remove' : 'check', no ? 'Ne sera plus recommandé' : 'De nouveau recommandé', list) };
      }
      if (type === 'radios' || type === 'podcasts') {
        const kept = await a.kept(), list = [];
        for (const id of all) {
          if (type === 'radios') {
            const [t] = await a.tracks([id]), s = t ? { id: id.replace(/^radio:/, ''), name: t.title, url: t.url, image: t.thumbnail || null, about: t.album || '' } : kept.stations.find((x) => `radio:${x.id}` === id);
            if (!s) throw new Failure('Radio inconnue : cherche-la d’abord avec chercher.');
            await a.event('station', { station: s, on });
            list.push(s);
          } else {
            const s = kept.shows.find((x) => x.id === id) || (await onair.directoryPage('show', { id })).show;
            await a.event('show', { show: { id: s.id, name: s.name, author: s.author || '', image: s.image || null }, on });
            list.push(s);
          }
        }
        store.note(g, 'heart', `${list[0].name} ${on ? 'ajouté' : 'retiré'}`);
        return { text: 'Fait.', data: sheet(on ? 'heart' : 'heartO', `${type === 'radios' ? 'Radio' : 'Podcast'} ${on ? 'dans ta bibliothèque' : `retiré${type === 'radios' ? 'e' : ''}`}`, '', { rows: list.map((s) => ({ id: s.id, title: s.name, artist: s.about || s.author || '', image: cover(s.image) })) }) };
      }
      if (type === 'artistes') for (const id of all) await a.setFollowing(id, on);
      else for (let i = 0; i < all.length; i += 50) await a[type === 'titres' ? 'setLiked' : 'setAlbumSaved'](all.slice(i, i + 50), on);
      const known = type === 'titres' ? await a.tracks(all.slice(0, SHOWN)).catch(() => []) : [], t = all.length === 1 ? known[0] : null;
      const what = t ? t.title : many(all.length, type.slice(0, -1));
      if (type === 'titres') store.note(g, 'heart', `${what} ${on ? 'ajouté aux' : 'retiré des'} titres likés`);
      else store.note(g, 'heart', `${what} ${on ? 'ajouté' : 'retiré'}${all.length > 1 ? 's' : ''}`);
      const title = { titres: on ? 'Ajouté aux titres likés' : 'Retiré des titres likés', albums: on ? 'Album gardé' : 'Album retiré', artistes: on ? 'Artiste suivi' : 'Artiste plus suivi' }[type];
      return { text: 'Fait.', data: sheet(on ? 'heart' : 'heartO', title, many(all.length, type.slice(0, -1)), { rows: songs(known), count: known.length && all.length }) };
    },
  },
  reglages: {
    title: 'Voir et changer les réglages', annotations: WRITE,
    description: 'Sans argument, montre les réglages communs à tous les appareils. Sinon change ceux qui sont donnés. « couper_styles » : styles à sauter jusqu’à 5 h du matin (liste vide pour arrêter). « pause_recommandations » : ne rien noter des écoutes jusqu’à 5 h.',
    input: object({ ...Object.fromEntries(Object.entries(SETTINGS).map(([k, [, schema, description]]) => [k, { ...schema, description }])), couper_styles: { type: 'array', items: { type: 'string', maxLength: 60 }, maxItems: 30 }, pause_recommandations: flag }),
    async run({ g, a }, args) {
      const set = (id, value) => a.event('setting', { setting: { id }, value });
      for (const [k, v] of Object.entries(args)) {
        if (k === 'couper_styles') {
          if (v.length) {
            const { styles } = await a.server('/v1/styles?all'), known = v.map((s) => styles.find((x) => x.toLowerCase() === s.toLowerCase()));
            if (known.includes(undefined)) throw new Failure(`Style inconnu : ${v.filter((_, i) => !known[i]).join(', ')}. Possibles : ${styles.slice(0, 60).join(', ')}.`);
            await set('muted_styles', known.join('|'));
          }
          await set('styles_pause_until', v.length ? resumeAt() : 0);
        } else if (k === 'pause_recommandations') await set('reco_pause_until', v ? resumeAt() : 0);
        else await set(SETTINGS[k][0], typeof v === 'number' ? Math.round(v) : v);
      }
      if (Object.keys(args).length) store.note(g, 'tune', 'Réglages changés');
      const s = await a.settings(), now = Date.now();
      const all = Object.entries(SETTINGS).map(([k, [id, , about]]) => `- ${k} : ${s[id] ?? 'par défaut'} (${about})`);
      const paused = s.styles_pause_until > now ? (s.muted_styles || '').split('|').join(', ') : 'Rien', said = { true: 'Oui', false: 'Non', dj: 'DJ', fade: 'Fondu', off: 'Aucune' };
      const facts = [...Object.entries(SETTINGS).map(([k, [id, , about]]) => [k, about.split(/,| :/)[0], s[id] === undefined ? 'Par défaut' : `${said[s[id]] ?? s[id]}${{ duree_transition: ' s', decouvertes: ' %' }[k] || ''}`]),
        ['couper_styles', 'Styles coupés jusqu’à 5 h', paused], ['pause_recommandations', 'Écoutes notées', s.reco_pause_until > now ? 'Non, jusqu’à 5 h' : 'Oui']];
      const touched = Object.keys(args), data = sheet('tune', touched.length ? 'Réglages changés' : 'Réglages', '', { facts: facts.filter(([k]) => !touched.length || touched.includes(k)).map(([, ...f]) => f) });
      return { data, text: `${Object.keys(args).length ? 'Changé. ' : ''}Réglages :\n${all.join('\n')}\n- couper_styles : ${s.styles_pause_until > now ? (s.muted_styles || '').split('|').join(', ') : 'rien'}\n- pause_recommandations : ${s.reco_pause_until > now}` };
    },
  },

  /* Réservés à la carte : Claude ne les voit pas. */
  carte_lancer: {
    only: 'app', annotations: WRITE, input: object({ ticket: text, type: { type: 'string', enum: ['titres', ...LISTS] }, id: text, titres: ids, mobile: flag }),
    async run({ g, a }, { ticket: id, mobile, type, id: what, titres }) {
      const { list } = await a.devices(), wanted = mobile ? 'telephone' : 'pc';
      if (!id) {
        const w = await toPlay(a, { type, id: what, titres }), d = choose(list, wanted), r = await launch(a, d, w);
        store.note(g, 'play', `${w.tracks[w.index].title} lancé`);
        return { text: started(r, d, w.tracks[w.index]), data: playerView(r.list, r.d || d) };
      }
      const t = tickets.get(id);
      // Conversation rouverte plus tard : la carte montre ce qui joue, sans rien relancer.
      if (!t || t.grant !== g.id) { const d = lastUsed(list.filter((x) => x.online)); return { text: 'Lecture déjà traitée.', data: { ...playerView(list, d), old: true } }; }
      clearTimeout(t.timer);
      tickets.delete(id);
      const ran = t.run && await t.run.catch(() => null), d = choose(list, wanted);
      if (ran?.d.id === d.id) return { text: started(ran.r, d, t.what.tracks[t.what.index]), data: playerView(ran.r.list, ran.r.d || d) };
      const r = await launch(a, d, t.what);
      if (!ran) store.note(g, 'play', `${t.what.tracks[t.what.index].title} lancé`);
      return { text: started(r, d, t.what.tracks[t.what.index]), data: playerView(r.list, r.d || d) };
    },
  },
  carte_etat: {
    only: 'app', annotations: READ, input: object({ aime: flag }),
    async run({ a }, { aime }) {
      const { list } = await a.devices(), d = lastUsed(list.filter((x) => x.online)), data = playerView(list, d);
      if (aime && data.track && !/^(radio|podcast):/.test(data.track.id)) data.liked = (await a.areLiked([data.track.id]).catch(() => []))[0] === true;
      return { text: 'État', data };
    },
  },
};
const listView = (id, name, tracks, type = 'playlist') => ({ view: 'playlist', what: { type, id }, name, count: tracks.length, about: `${many(tracks.length, 'titre')}${total(tracks) ? ` · ${span(total(tracks))}` : ''}`, tracks: tracks.slice(0, 4).map(small), url: `${SITE}/#/${type === 'mix_du_jour' ? 'mix' : `${{ semaine: 'pourtoi' }[type] || type}/${encodeURIComponent(id)}`}` });

export const list = () => Object.entries(TOOLS).map(([name, t]) => ({
  name, title: t.title || name, description: t.description || 'Réservé à la carte MaMusique.', inputSchema: t.input, annotations: { title: t.title || name, ...t.annotations },
  _meta: { ui: t.only ? { visibility: ['app'] } : { resourceUri: CARD, visibility: ['model', 'app'] } },
}));

/** Le strict nécessaire de JSON Schema pour nos outils. Rend l'erreur, ou null. */
export function invalid(schema, v, at = 'arguments') {
  const types = [schema.type].flat(), is = Array.isArray(v) ? 'array' : v === null ? 'null' : typeof v;
  if (!types.includes(is) && !(types.includes('integer') && Number.isInteger(v))) return `${at} : ${types.join(' ou ')} attendu`;
  if (schema.enum && !schema.enum.includes(v)) return `${at} : ${schema.enum.join(', ')}`;
  if (is === 'string' && (v.length < (schema.minLength || 0) || v.length > (schema.maxLength ?? Infinity) || (schema.pattern && !new RegExp(schema.pattern).test(v)))) return `${at} : texte invalide`;
  if (is === 'number' && (!Number.isFinite(v) || v < (schema.minimum ?? -Infinity) || v > (schema.maximum ?? Infinity))) return `${at} : hors limites`;
  if (is === 'array') {
    if (v.length < (schema.minItems || 0) || v.length > (schema.maxItems ?? Infinity)) return `${at} : ${schema.maxItems} éléments au plus`;
    for (const x of v) { const e = invalid(schema.items, x, at); if (e) return e; }
  }
  if (is === 'object') {
    for (const k of schema.required) if (v[k] === undefined) return `« ${k} » manque`;
    for (const [k, x] of Object.entries(v)) { const e = Object.hasOwn(schema.properties, k) ? invalid(schema.properties[k], x, `« ${k} »`) : `« ${k} » inconnu`; if (e) return e; }
  }
  return null;
}

export const has = (name) => Object.hasOwn(TOOLS, name);
export async function call(g, name, args) {
  const t = TOOLS[name], bad = invalid(t.input, args);
  if (bad) throw new Failure(`Demande invalide. ${bad}.`);
  return t.run({ g, a: api(g) }, args);
}
