// Les outils donnés à Claude. Chacun rend un texte pour lui (avec les identifiants à réutiliser) et, pour
// ceux qui ont une carte (claude-card.mjs), de quoi la dessiner.
import crypto from 'node:crypto';
import { SITE } from './claude-auth.mjs';
import { Failure, api } from './claude-api.mjs';
import * as store from './claude-store.mjs';
import * as onair from './onair.mjs';
import { positionOf } from './public/js/playback.js';
import * as sleep from './public/js/sleep.js';

const TZ = 'Europe/Paris';
export const CARD = 'ui://mamusique/carte';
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
    if (d?.online && done(d.state)) return { ok: true, list: r.list, d };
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

/** Les titres d'une demande de lecture. */
async function toPlay(a, { type = 'titres', id, titres, position = 1, aleatoire = false }) {
  let r;
  if (type === 'titres') {
    const ids = (titres || []).slice(0, 200), onAir = ids.filter((x) => /^(radio|podcast):/.test(x));
    r = { tracks: await a.tracks(ids), name: null };
    if (onAir.some((x) => !r.tracks.some((t) => t.id === x))) throw new Failure('Radio ou épisode inconnu : cherche-le d’abord avec « chercher ».');
  } else if (type === 'titres_likes') r = { tracks: await a.liked(), name: 'Titres likés' };
  else if (!id) throw new Failure('Il manque « id ».');
  else r = await a[type](id);
  if (!r.tracks.length) throw new Failure('Aucun titre à lire.');
  const tracks = [...r.tracks];
  let index = Math.min(Math.max(0, position - 1), tracks.length - 1);
  if (aleatoire) {
    for (let i = tracks.length - 1; i > 0; i--) { const j = crypto.randomInt(i + 1); [tracks[i], tracks[j]] = [tracks[j], tracks[i]]; }
    index = 0;
  }
  return { tracks, index, shuffle: aleatoire, source: r.name, playlist: type === 'playlist' ? { id, name: r.name } : null };
}

/* ---------- Réglages ---------- */

const flag = { type: 'boolean' }, number = (minimum, maximum) => ({ type: 'number', minimum, maximum });
const SETTINGS = {
  transition: ['transition', { type: 'string', enum: ['dj', 'fade', 'off'] }, 'Transition entre les titres : DJ, fondu ou aucune'],
  duree_transition: ['transition_secs', number(2, 20), 'Durée des transitions, en secondes'],
  decouvertes: ['discovery_share', number(0, 100), 'Part de titres jamais écoutés dans les mix, en pour cent'],
  invites_pilotent: ['party_control', flag, 'Les invités d’une soirée peuvent piloter la lecture'],
  qualite_audio: ['show_audio_quality', flag, 'Montrer la qualité audio'],
  style_des_titres: ['show_style', flag, 'Montrer le style des titres'],
  podcasts_accueil: ['home_podcasts', flag, 'Montrer les podcasts sur l’accueil'],
  statut_discord: ['discord_status', flag, 'Montrer le titre en cours sur Discord'],
  pseudo: ['profile_name', { type: 'string', maxLength: 30 }, 'Pseudo dans MaMusique'],
};
/** Prochain 5 h du matin à Paris (pause.js). */
export function resumeAt(now = Date.now()) {
  const hour = (t) => Number(new Intl.DateTimeFormat('fr-FR', { timeZone: TZ, hour: 'numeric', hourCycle: 'h23' }).formatToParts(t).find((p) => p.type === 'hour').value);
  let t = Math.ceil((now + 1) / 3600_000) * 3600_000;
  while (hour(t) !== 5) t += 3600_000;
  return t;
}

/* ---------- Outils ---------- */

const text = { type: 'string', minLength: 1, maxLength: 200 };
const ids = { type: 'array', items: { type: 'string', maxLength: 200 }, maxItems: 200 };
const device = { type: 'string', description: '« telephone », « pc », « site », ou l’id donné par lecture_en_cours' };
const object = (properties, required = []) => ({ type: 'object', properties, required, additionalProperties: false });
const READ = { readOnlyHint: true, openWorldHint: false }, WRITE = { readOnlyHint: false, destructiveHint: false, openWorldHint: false }, DESTROY = { readOnlyHint: false, destructiveHint: true, openWorldHint: false };

const TOOLS = {
  chercher: {
    title: 'Chercher', card: true, annotations: READ,
    description: 'Cherche dans le catalogue SB’Music (titres, artistes, albums), les playlists de la personne, les radios ou les podcasts. Rend des identifiants à utiliser avec les autres outils. Pour une envie vague, cherche plusieurs titres ou artistes précis plutôt qu’une phrase.',
    input: object({ texte: text, quoi: { type: 'string', enum: ['musique', 'radios', 'podcasts'], default: 'musique' } }, ['texte']),
    async run({ a }, { texte, quoi = 'musique' }) {
      if (quoi === 'radios') {
        const list = (await onair.directoryPage('stations', { q: texte })).slice(0, 15).map((s) => a.seen({ id: `radio:${s.id}`, title: s.name, artist: s.about, album: s.about, thumbnail: s.image, url: s.url }));
        return { text: `Radios (à lancer avec lire, type titres) :\n${listed(list, 15)}`, data: { view: 'search', tracks: list.slice(0, 5).map(small) } };
      }
      if (quoi === 'podcasts') {
        const list = await onair.directoryPage('shows', { q: texte });
        return { text: `Podcasts (épisodes avec ouvrir, type podcast) :\n${listed(list, 12, (s) => `- ${s.name} · ${s.author} [id: ${s.id}]`)}` };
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
    description: 'Liste les titres d’une playlist, d’un album ou d’un artiste, ou les épisodes d’un podcast.',
    input: object({ type: { type: 'string', enum: ['playlist', 'album', 'artist', 'podcast'] }, id: text }, ['type', 'id']),
    async run({ a }, { type, id }) {
      if (type === 'podcast') {
        const p = await onair.directoryPage('show', { id });
        return { text: `${p.show.name}\n${listed(p.episodes.map((e) => a.seen(e.track)), 30)}` };
      }
      const r = await a[type](id);
      return { text: `${r.name} · ${many(r.tracks.length, 'titre')} · ${span(total(r.tracks))}\n${listed(r.tracks, 200)}` };
    },
  },
  bibliotheque: {
    title: 'Voir la bibliothèque', annotations: READ,
    description: 'Ce que la personne a gardé et écouté : playlists, titres likés, albums, artistes suivis, écoutes récentes, titres et artistes les plus écoutés, radios et podcasts gardés.',
    input: object({ quoi: { type: 'string', enum: ['playlists', 'titres_likes', 'albums', 'artistes', 'recents', 'top_titres', 'top_artistes', 'radios_podcasts'] } }, ['quoi']),
    async run({ a }, { quoi }) {
      const named = (x) => `- ${x.name} [id: ${x.id}]`;
      switch (quoi) {
        case 'playlists': return { text: listed(await a.playlists(), 200, (p) => `- ${p.name}${p.count ? ` · ${many(p.count, 'titre')}` : ''} [id: ${p.id}]`) };
        case 'titres_likes': return { text: listed(await a.liked(), 200) };
        case 'albums': return { text: listed(await a.albums(), 100, (x) => `- ${x.title} · ${x.artist || ''} [id: ${x.id}]`) };
        case 'artistes': return { text: listed(await a.artists(), 100, named) };
        case 'recents': return { text: listed(await a.recent(), 60) };
        case 'top_titres': return { text: listed(await a.topTracks(), 50) };
        case 'top_artistes': return { text: listed(await a.topArtists(), 50, named) };
        default: {
          const k = await a.kept();
          return { text: `Radios :\n${listed(k.stations.map((s) => a.seen({ id: `radio:${s.id}`, title: s.name, artist: s.about || '', album: s.about || '', thumbnail: s.image, url: s.url })), 50)}\n\nPodcasts :\n${listed(k.shows, 50, named)}` };
        }
      }
    },
  },
  bilan: {
    title: 'Voir le bilan d’écoute', annotations: READ,
    description: 'Le bilan d’écoute d’un mois ou d’une année : temps, artistes, titres, style, moments.',
    input: object({ periode: { type: 'string', pattern: '^\\d{4}(-\\d{2})?$', description: 'AAAA-MM ou AAAA' } }, ['periode']),
    async run({ a }, { periode }) {
      const b = await a.server(`/v1/bilan?${new URLSearchParams({ period: periode, tz: TZ })}`, { wait: 25_000 });
      return { text: JSON.stringify(Object.fromEntries(['title', 'text', 'stats', 'artists', 'titles', 'moments', 'style', 'soundtrack', 'note'].filter((k) => b[k] !== undefined && b[k] !== null).map((k) => [k, b[k]])), (k, v) => (['image', 'thumbnail', 'color', 'cover'].includes(k) ? undefined : v)) };
    },
  },
  recommander: {
    title: 'Recommander', annotations: READ,
    description: 'Des titres proches de titres ou d’artistes donnés (identifiants), sans ceux que la personne n’aime pas.',
    input: object({ titres: { ...ids, maxItems: 3 }, artistes: { ...ids, maxItems: 2 }, nombre: { type: 'integer', minimum: 1, maximum: 50, default: 25 } }),
    async run({ a }, { titres = [], artistes = [], nombre = 25 }) { return { text: listed(await a.recommendations(titres, artistes.filter((x) => !x.startsWith('name:')), nombre), 50) }; },
  },
  lecture_en_cours: {
    title: 'Voir la lecture en cours', card: true, annotations: READ,
    description: 'Les appareils de la personne (téléphone, PC, site), ouverts ou non, et ce qui joue : titre, position, file d’attente, volume.',
    input: object({}),
    async run({ a }) {
      const { list } = await a.devices(), d = lastUsed(list.filter((x) => x.online));
      if (!list.length) return { text: 'Aucun appareil n’a MaMusique ouvert.' };
      const show = (x) => {
        const s = x.state, t = s?.track;
        return `- ${x.name} [id: ${x.id}] · ${x.online ? 'ouvert' : 'fermé'}${x.party ? ' · tient une soirée' : ''}${t ? ` · ${s.playing ? 'joue' : 'en pause sur'} « ${t.title} » de ${t.artist} (${clock(positionOf(s))} sur ${clock(t.duration)}) [id: ${t.id}] · volume ${Math.round(s.volume * 100)} %` : ''}`;
      };
      const next = d?.state?.queue.slice(d.state.index + 1) || [];
      return { text: `${list.map(show).join('\n')}${next.length ? `\n\nÀ suivre sur ${d.name} :\n${listed(next, 15)}` : ''}`, data: d?.state?.track ? playerView(list, d) : null };
    },
  },
  lire: {
    title: 'Lancer la musique', card: true, annotations: WRITE,
    description: 'Lance de la musique, une radio ou un épisode sur un appareil de la personne. Donne « titres » (identifiants, dans l’ordre voulu), ou « type » et « id ». IMPORTANT : laisse « appareil » vide sauf si la personne nomme un appareil. Sans lui, la musique part toute seule sur l’appareil d’où elle te parle : son téléphone si elle est sur son téléphone, son PC si elle est sur son PC.',
    input: object({
      type: { type: 'string', enum: ['titres', 'playlist', 'album', 'artist', 'titres_likes'], default: 'titres' }, id: text, titres: ids,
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
    title: 'Piloter la lecture', app: true, annotations: WRITE,
    description: 'Agit sur ce qui joue. Actions : lecture, pause, suivant, precedent ; aller_a (secondes) ; volume (0 à 100) ; aleatoire (vrai ou faux) ; repeter (off, all, one) ; minuteur (minutes avant l’arrêt, « fin » pour la fin du titre, 0 pour l’enlever) ; transferer (continuer la musique sur « appareil »).',
    input: object({ action: { type: 'string', enum: ['lecture', 'pause', 'suivant', 'precedent', 'aller_a', 'volume', 'aleatoire', 'repeter', 'minuteur', 'transferer'] }, valeur: { type: ['number', 'string', 'boolean'] }, appareil: device }, ['action']),
    async run({ a }, { action, valeur, appareil }) {
      const { list } = await a.devices();
      if (action === 'transferer') {
        const from = lastUsed(list.filter((x) => x.state?.track)), to = choose(list, appareil);
        if (!from) throw new Failure('Rien à transférer : aucune musique en cours.');
        if (from.party || to.party) throw new Failure('Une soirée est en cours : elle se transfère depuis l’app.');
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
      return { text: `${r.ok ? 'Fait' : 'Demande envoyée, pas encore confirmée'} sur ${d.name}.${s?.track ? ` ${s.playing ? 'Joue' : 'En pause sur'} « ${s.track.title} » de ${s.track.artist}.` : ''}`, data: playerView(r.list, r.d || d) };
    },
  },
  file_attente: {
    title: 'Changer la file d’attente', annotations: WRITE,
    description: 'Ajoute des titres juste après celui en cours (ensuite) ou à la fin (ajouter), ou retire des titres à venir (retirer), sans couper la musique.',
    input: object({ action: { type: 'string', enum: ['ensuite', 'ajouter', 'retirer'] }, titres: { ...ids, minItems: 1 }, appareil: device }, ['action', 'titres']),
    async run({ a }, { action, titres, appareil }) {
      const d = choose((await a.devices()).list, appareil), s = d.state;
      if (!s?.track) throw new Failure(`Rien n’est en cours sur ${d.name}. Utilise lire.`);
      const adding = action !== 'retirer', tracks = adding ? await a.tracks(titres) : [];
      if (adding && !tracks.length) throw new Failure('Titres introuvables.');
      if (d.party) {
        if (adding) await a.command(d, { action: action === 'ensuite' ? 'party_next' : 'party_add', code: d.party.code, tracks });
        else for (const id of titres) await a.command(d, { action: 'party_remove', code: d.party.code, id });
        return { text: `File de la soirée changée sur ${d.name}.` };
      }
      const past = s.queue.slice(0, s.index + 1), next = s.queue.slice(s.index + 1), mine = tracks.map((t) => ({ ...t, chosen: true }));
      // Les suggestions automatiques passent après les titres demandés.
      const auto = next.findIndex((t) => t.auto), end = auto < 0 ? next.length : auto;
      const queue = [...past, ...(action === 'ensuite' ? [...mine, ...next] : adding ? next.toSpliced(end, 0, ...mine) : next.filter((t) => !titres.includes(t.id)))];
      await a.command(d, { action: 'queue', state: a.pack({ ...s, position: positionOf(s), queue }) });
      return { text: `${adding ? `${many(tracks.length, 'titre')} ajouté${tracks.length > 1 ? 's' : ''}` : 'File changée'} sur ${d.name}.` };
    },
  },
  creer_playlist: {
    title: 'Créer une playlist', card: true, annotations: WRITE,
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
    title: 'Modifier une playlist', card: true, annotations: WRITE,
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
      return { text: gone ? `« ${p.name} » est supprimée.` : `« ${p.name} » est masquée dans MaMusique : SB’Music ne permet pas de la supprimer.` };
    },
  },
  noter: {
    title: 'Aimer, suivre ou écarter', app: true, annotations: WRITE,
    description: 'Aimer ou ne plus aimer des titres, garder ou retirer des albums, suivre ou ne plus suivre des artistes. « deteste » (titres seulement) : ne plus jamais les recommander.',
    input: object({ type: { type: 'string', enum: ['titres', 'albums', 'artistes'] }, ids: { ...ids, minItems: 1 }, avis: { type: 'string', enum: ['aime', 'retire', 'deteste'] } }, ['type', 'ids', 'avis']),
    async run({ g, a }, { type, ids: list, avis }) {
      const on = avis === 'aime', all = [...new Set(list)];
      if (avis === 'deteste') {
        if (type !== 'titres') throw new Failure('« deteste » ne vaut que pour des titres.');
        for (const t of await a.tracks(all)) await a.event('dislike', { track: { id: t.id, title: t.title, artist: t.artist }, on: true });
        return { text: 'Ces titres ne seront plus recommandés.' };
      }
      if (type === 'artistes') for (const id of all) await a.setFollowing(id, on);
      else for (let i = 0; i < all.length; i += 50) await a[type === 'titres' ? 'setLiked' : 'setAlbumSaved'](all.slice(i, i + 50), on);
      const [t] = type === 'titres' && all.length === 1 ? await a.tracks(all) : [];
      const what = t ? t.title : many(all.length, type.slice(0, -1));
      if (type === 'titres') store.note(g, 'heart', `${what} ${on ? 'ajouté aux' : 'retiré des'} titres likés`);
      else store.note(g, 'heart', `${what} ${on ? 'ajouté' : 'retiré'}${all.length > 1 ? 's' : ''}`);
      return { text: 'Fait.' };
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
      return { text: `${Object.keys(args).length ? 'Changé. ' : ''}Réglages :\n${all.join('\n')}\n- couper_styles : ${s.styles_pause_until > now ? (s.muted_styles || '').split('|').join(', ') : 'rien'}\n- pause_recommandations : ${s.reco_pause_until > now}` };
    },
  },

  /* Réservés à la carte : Claude ne les voit pas. */
  carte_lancer: {
    only: 'app', annotations: WRITE, input: object({ ticket: text, type: text, id: text, titres: ids, mobile: flag }),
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
const listView = (id, name, tracks) => ({ view: 'playlist', id, name, count: tracks.length, about: `${many(tracks.length, 'titre')}${total(tracks) ? ` · ${span(total(tracks))}` : ''}`, tracks: tracks.slice(0, 4).map(small), url: `${SITE}/#/playlist/${encodeURIComponent(id)}` });

export const list = () => Object.entries(TOOLS).map(([name, t]) => ({
  name, title: t.title || name, description: t.description || 'Réservé à la carte MaMusique.', inputSchema: t.input, annotations: { title: t.title || name, ...t.annotations },
  ...(t.card || t.app || t.only ? { _meta: { ui: { ...(t.card ? { resourceUri: CARD } : {}), visibility: t.only ? ['app'] : t.app || t.card ? ['model', 'app'] : ['model'] } } } : {}),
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
