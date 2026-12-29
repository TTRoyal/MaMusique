// Ce que Claude fait au nom d'un compte : SB'Music (mêmes appels et mêmes replis que public/js/api.js), le
// journal et les appareils du serveur MaMusique (mêmes règles que log.js et devices.js).
import crypto from 'node:crypto';
import { fresh, maAgain } from './claude-auth.mjs';
import * as find from './public/js/find.js';
import * as homerows from './public/js/homerows.js';
import { cleanTitle } from './public/js/lyrics.js';
import * as n from './public/js/normalize.js';
import { pack, parse } from './public/js/playback.js';
import { quota } from './public/js/quota.js';
import { ordered, readyList } from './public/js/ready.js';
import { earliest, versions } from './public/js/versions.js';

const SB = process.env.SB_BASE || 'https://sb-music.com';
const MA = process.env.MA_BASE || 'https://mamusique.dev.tweastly.com';
const DEEZER = process.env.DEEZER_BASE || 'https://api.deezer.com';
const enc = encodeURIComponent;
const FORMAT = new Set([400, 404, 405, 415, 422]);
/** Titres d'une playlist toute prête cherchés sur SB'Music : assez pour lancer, sans épuiser les requêtes. */
const READY = 12;
/** Écoutes gardées en mémoire, les plus récentes. */
const KEPT = 10_000;
/** Numéro du jour à Paris, comme `dayNumber` de mix.js. */
export const today = (now = Date.now()) => Date.parse(`${new Intl.DateTimeFormat('en-CA', { timeZone: 'Europe/Paris' }).format(now)}T00:00:00Z`) / 86_400_000;
const quiet = (p, fallback) => p.catch(() => fallback);

export class Failure extends Error { constructor(message, status = 0) { super(message); this.status = status; } }

/** Un titre tel que le journal et le lecteur partagé l'écrivent (log.js). */
const line = (t) => Object.fromEntries(['id', 'title', 'artist', 'artistId', 'album', 'albumId', 'thumbnail', 'duration', 'url'].map((k) => [k, t[k]]).filter(([, v]) => v !== null && v !== undefined && v !== ''));

/** Ce qui se garde en mémoire d'un accès : limite de requêtes, titres vus, journal. */
const memories = new Map();
function memory(g) {
  let m = memories.get(g.id);
  if (!m) {
    if (memories.size > 50) memories.delete(memories.keys().next().value);
    memories.set(g.id, (m = { quota: quota(), tracks: new Map(), found: new Map(), cursor: 0, choices: new Map(), listens: [], syncing: Promise.resolve(), hidden: 0 }));
  }
  return m;
}

export function api(g) {
  const mem = memory(g);
  const seen = (t) => { if (t?.id && t.title !== n.UNTITLED) { mem.tracks.delete(t.id); mem.tracks.set(t.id, t); if (mem.tracks.size > 5000) mem.tracks.delete(mem.tracks.keys().next().value); } return t; };

  /* ---------- SB'Music ---------- */

  async function call(path, method = 'GET', body, retry = true) {
    const token = await fresh(g);
    await mem.quota.wait(method !== 'GET');
    let res;
    try {
      res = await fetch(`${SB}/api/v1${path}`, {
        method, body: body === undefined ? undefined : JSON.stringify(body), signal: AbortSignal.timeout(25_000),
        headers: { Accept: 'application/json', Authorization: `Bearer ${token}`, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) },
      });
    } catch { throw new Failure('SB’Music ne répond pas.'); }
    if (res.status === 401 && retry) { await res.body?.cancel(); await fresh(g, token); return call(path, method, body, false); }
    if (res.status === 429 && retry) { await res.body?.cancel(); mem.quota.refused(res.headers.get('retry-after')); return call(path, method, body, false); }
    let v = null;
    try { v = JSON.parse(await res.text()); } catch { /* corps vide ou texte */ }
    if (!res.ok) throw new Failure([v?.error, v?.message ?? v?.detail].filter((s) => typeof s === 'string').join(' : ') || `SB’Music a répondu une erreur (${res.status}).`, res.status);
    return v;
  }

  async function allPages(path, keys, firstPage) {
    const sep = path.includes('?') ? '&' : '?';
    let withLimit = true, page = firstPage;
    if (!page) {
      try { page = await call(`${path}${sep}limit=50`); } catch (e) {
        if (e.status !== 400 && e.status !== 422) throw e;
        withLimit = false;
        page = await call(path);
      }
    }
    const keyOf = (v) => String(v?.id ?? (v?.track || v?.album || v?.artist || v?.playlist)?.id ?? JSON.stringify(v));
    const known = new Set(), all = [];
    for (let i = 0; i < 200; i++) {
      const list = n.items(page, keys), before = all.length;
      for (const it of list) { const k = keyOf(it); if (!known.has(k)) { known.add(k); all.push(it); } }
      const holder = keys.map((k) => page?.[k]).find((v) => v && !Array.isArray(v) && typeof v === 'object') || page;
      const total = holder?.total ?? page?.total, next = holder?.next !== undefined ? holder.next : page?.next;
      const counted = typeof total === 'number';
      if (!list.length || all.length === before || (next !== undefined && !next) || (counted && all.length >= total) || (!counted && !next && list.length < 20)) break;
      const url = typeof next === 'string' && next ? next.replace(/^https?:\/\/[^/]+\/api\/v1/, '') : `${path}${sep}${withLimit ? 'limit=50&' : ''}offset=${all.length}`;
      if (!url.startsWith('/')) break;
      try { page = await call(url); } catch { break; }
    }
    return all;
  }

  /** Titres connus par leur identifiant, dans le même ordre ; ceux qui n'existent pas sont laissés de côté. */
  async function tracks(ids) {
    const missing = [...new Set(ids.filter((id) => !mem.tracks.has(id) && !/^(radio|podcast):/.test(id)))];
    for (let i = 0; i < missing.length; i += 50) {
      const v = await quiet(call(`/tracks?ids=${missing.slice(i, i + 50).map(enc).join(',')}`), null);
      n.items(v, ['tracks']).map(n.track).forEach(seen);
    }
    await Promise.all(missing.filter((id) => !mem.tracks.has(id)).slice(0, 15).map(async (id) => {
      const v = await quiet(call(`/tracks/${enc(id)}`), null);
      if (v) seen({ ...n.track(n.unwrap(v, 'track')), id });
    }));
    return ids.map((id) => mem.tracks.get(id)).filter(Boolean);
  }
  async function hydrate(list) {
    list.forEach(seen);
    const bare = list.filter((t) => t.id && t.title === n.UNTITLED && !t.artist).map((t) => t.id);
    if (!bare.length) return list;
    const found = new Map((await tracks(bare)).map((t) => [t.id, t]));
    return list.map((t) => found.get(t.id) || t);
  }
  const tracksOf = (list) => hydrate(list.map(n.track).filter((t) => t.id));

  async function search(q, limit = 50) {
    const base = `/search?q=${enc(q)}&limit=${limit}`, empty = (r) => !r.tracks.length && !r.artists.length && !r.albums.length;
    let r = n.searchResults(await call(`${base}&type=track,artist,album`));
    if (empty(r)) r = await quiet(call(base).then(n.searchResults), r);
    r.tracks.forEach(seen);
    return r;
  }
  async function deezer(path) {
    try {
      const res = await fetch(DEEZER + path, { signal: AbortSignal.timeout(4000) });
      return res.ok ? await res.json() : null;
    } catch { return null; }
  }
  const deezerArtists = async (q) => find.publicArtists(await deezer(`/search/artist?q=${enc(q)}&limit=10`));
  async function searchAll(q) {
    const [r, known] = await Promise.all([search(q), deezerArtists(q)]);
    return { tracks: n.uniqBy(r.tracks, (t) => t.id), artists: find.artistsFor(q, r.artists, r.tracks, known), albums: find.albumsFor(q, r.albums, r.tracks) };
  }

  async function album(id) {
    try {
      const [a, list] = await Promise.all([call(`/albums/${enc(id)}`), quiet(allPages(`/albums/${enc(id)}/tracks`, ['tracks']), [])]);
      const inner = n.unwrap(a, 'album'), al = { ...n.album(inner), id };
      const read = (list.length ? list : n.items(inner?.tracks, ['tracks'])).map(n.track).filter((t) => t.id);
      if (al.title === n.UNNAMED_ALBUM) al.title = read.find((t) => t.album)?.album || al.title;
      return { name: al.title, artist: al.artist, image: al.image, tracks: await hydrate(read.map((t) => ({ ...t, album: t.album || al.title, albumId: t.albumId || id, thumbnail: t.thumbnail || al.image, artist: t.artist || al.artist || '' }))) };
    } catch (e) {
      if (e.status !== 404) throw e;
      // Sans identifiant d'album, la recherche donne celui d'un de ses titres.
      const [t] = await tracks([id]);
      if (!t) throw new Failure('Album introuvable.', 404);
      if (t.albumId && t.albumId !== id) return album(t.albumId);
      const same = t.album ? find.songsOf(n.splitArtists(t.artist)[0] || '', (await search(`${t.album} ${n.splitArtists(t.artist)[0] || ''}`)).tracks).filter((x) => find.fold(x.album) === find.fold(t.album)) : [];
      return { name: t.album || t.title, artist: t.artist, image: t.thumbnail, tracks: same.length ? same : [t] };
    }
  }
  async function artist(id) {
    if (!id.startsWith('name:')) {
      const [a, top] = await Promise.all([call(`/artists/${enc(id)}`), quiet(call(`/artists/${enc(id)}/top-tracks`).then((v) => tracksOf(n.items(v, ['tracks']))), [])]);
      const x = n.artist(n.unwrap(a, 'artist'));
      if (top.length) return { name: x.name, image: x.image, tracks: top };
      id = `name:${x.name}`;
    }
    const name = n.cleanName(id.slice(5)), r = await search(name);
    return { name, image: null, tracks: n.uniqBy(find.songsOf(name, r.tracks), (t) => t.id) };
  }

  /* ---------- Préparé par MaMusique ---------- */

  const prepared = (list) => (list || []).filter((t) => t?.id && mem.choices.get(`dislike:${t.id}`)?.on !== true).map((t) => seen({ title: '', artist: '', ...t }));
  const ofDay = (path) => server(path).catch((e) => { throw e.status === 404 ? new Failure('Ce n’est pas encore prêt : MaMusique le prépare à l’ouverture de l’app. Ouvre-la, puis réessaie.', 404) : e; });
  async function mix() {
    await journal();
    return { name: 'Ton mix du jour', tracks: prepared((await ofDay(`/v1/mix/${today()}`)).tracks) };
  }
  /** Les playlists de la semaine : [{ id, name, about, tracks }]. */
  async function weekly() {
    await journal();
    const day = today();
    return ((await ofDay(`/v1/week/${day - ((day + 3) % 7)}`)).playlists || []).filter((x) => x.id && x.name).map((x) => ({ ...x, tracks: prepared(x.tracks) }));
  }
  async function week(id) {
    const w = (await weekly()).find((x) => x.id === id);
    if (!w) throw new Failure('Cette playlist de la semaine n’existe pas.', 404);
    return w;
  }
  /** Un titre du catalogue public, trouvé sur SB'Music, ou null. */
  async function findSong(s) {
    const key = `${s.title}|${s.artist}`;
    if (mem.found.has(key)) return mem.found.get(key);
    for (const q of homerows.songQueries(s).slice(0, 2)) {
      const t = homerows.findSong(s, (await search(q, 20)).tracks);
      if (t) { mem.found.set(key, t); return t; }
    }
    return null;
  }
  async function ready(id) {
    const r = readyList(id);
    if (!r) throw new Failure('Playlist toute prête inconnue. Regarde bibliotheque, playlists_pretes.', 404);
    const songs = ordered(r, homerows.topSongs(await deezer(`/playlist/${r.deezer}/tracks?limit=100`), 100), today());
    if (!songs.length) throw new Failure('Cette playlist ne répond pas. Réessaie plus tard.');
    const found = await Promise.all(songs.slice(0, READY).map((s) => quiet(findSong(s), null)));
    return { name: r.name, tracks: n.uniqBy(found.filter((t) => t && mem.choices.get(`dislike:${t.id}`)?.on !== true), (t) => t.id) };
  }
  /** Dernières sorties des artistes suivis et préférés. */
  async function releases(names) {
    const lists = await Promise.all(names.map(async (raw) => {
      const artist = n.cleanName(raw), known = (await deezerArtists(artist)).filter((a) => find.fold(a.name) === find.fold(artist)).sort((a, b) => b.fans - a.fans)[0];
      return { artist, albums: (known && (await deezer(`/artist/${known.id}/albums?limit=100`))?.data) || [] };
    }));
    return homerows.releasesOf(lists, today());
  }
  /** « 2011-10-28 », ou '' : la première sortie d'un titre. */
  async function released(t) {
    const list = (await deezer(`/search/track?q=${enc(`${n.splitArtists(t.artist)[0] ?? t.artist} ${cleanTitle(t.title)}`)}&limit=25`))?.data || [];
    return earliest((await Promise.all(versions(list, t).map((id) => deezer(`/track/${id}`)))).map((s) => s?.release_date));
  }

  async function firstWorking(variants) {
    let error;
    for (const v of variants) {
      try { return await v(); } catch (e) { if (!FORMAT.has(e.status)) throw e; error ??= e; }
    }
    throw error;
  }
  const saver = (kind) => (ids, on) => {
    const m = on ? 'PUT' : 'DELETE', q = ids.map(enc).join(',');
    return firstWorking([
      () => call(`/me/${kind}?ids=${q}`, m, { ids }), () => call(`/me/${kind}?ids=${q}`, m), () => call(`/me/${kind}`, m, { ids }),
      async () => { for (const id of ids) await call(`/me/${kind}/${enc(id)}`, m); },
    ]);
  };

  async function playlists() {
    await journal();
    return n.uniqBy((await allPages('/me/playlists', ['playlists'])).map(n.playlist), (p) => p.id).filter((p) => p.id && mem.choices.get(`hide:${p.id}`)?.on !== true);
  }
  async function playlist(id) {
    const res = await call(`/playlists/${enc(id)}`), p = n.unwrap(res, 'playlist');
    let list = n.items(p?.tracks, ['tracks']);
    if (!list.length) list = n.items(res, ['tracks']);
    const total = p?.tracks?.total ?? p?.total_tracks ?? p?.track_count;
    if (list.length >= 20 && (total === undefined || total > list.length)) {
      const more = await quiet(allPages(`/playlists/${enc(id)}/tracks`, ['tracks'], { tracks: list, total }), []);
      if (more.length > list.length) list = more;
    }
    const x = n.playlist(p);
    return { name: x.name, image: x.image, tracks: await tracksOf(list) };
  }
  function addTo(id, ids) {
    const add = (body) => call(`/playlists/${enc(id)}/tracks`, 'POST', body), all = (body) => () => add(body);
    const each = (body) => async () => { for (const t of ids) await add(body(t)); };
    return firstWorking([
      all({ ids }), each((t) => ({ trackId: t })), each((t) => ({ track_id: t })), all({ trackIds: ids }), all({ track_ids: ids }),
      all({ tracks: ids }), all({ tracks: ids.map((t) => ({ id: t })) }), each((t) => ({ id: t })),
    ]);
  }
  async function deletePlaylist(id) {
    const e = enc(id);
    let deleted = false;
    for (const [path, body] of [[`/playlists/${e}`], [`/me/playlists/${e}`], [`/me/playlists?ids=${e}`], ['/me/playlists', { ids: [id] }], [`/playlists/${e}/followers`]]) {
      try { await call(path, 'DELETE', body); deleted = true; break; } catch (x) {
        if (x.status === 0 || x.status === 401 || x.status === 429 || (x.status >= 500 && x.status !== 501)) throw x;
      }
    }
    // Pas vidée : masquée, elle peut encore revenir.
    await event('hide', { playlist: { id }, on: true });
    return deleted;
  }

  /* ---------- Serveur MaMusique ---------- */

  async function server(path, { method = 'GET', body, wait = 15_000 } = {}, retry = true) {
    let res;
    try {
      res = await fetch(MA + path, { method, body: body === undefined ? undefined : JSON.stringify(body), signal: AbortSignal.timeout(wait), headers: { Authorization: `Bearer ${g.ma.token}`, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) } });
    } catch { throw new Failure('Le serveur MaMusique ne répond pas.'); }
    if (res.status === 401 && retry) { await res.body?.cancel(); await maAgain(g); return server(path, { method, body, wait }, false); }
    if (!res.ok) { await res.body?.cancel(); throw new Failure(`Le serveur MaMusique a répondu une erreur (${res.status}).`, res.status); }
    const text = await res.text();
    return text ? JSON.parse(text) : null;
  }

  function choiceKey(e) {
    switch (e.type) {
      case 'dislike': return e.track?.id && `dislike:${e.track.id}`;
      case 'hide': return e.playlist?.id && `hide:${e.playlist.id}`;
      case 'setting': return e.setting?.id && `setting:${e.setting.id}`;
      case 'playlist': return e.playlist?.id && `playlist:${e.playlist.id}`;
      case 'episode': return e.track?.id && `episode:${e.track.id}`;
      case 'follow': return e.artist?.name && `follow:${n.cleanName(e.artist.name).toLowerCase()}`;
      case 'station': return e.station?.id && `station:${e.station.id}`;
      case 'show': return e.show?.id && `show:${e.show.id}`;
    }
  }
  function take(e) {
    if (e?.type === 'listen') { if (e.track?.id) mem.listens.push(e); return; }
    const key = e && choiceKey(e), old = key && mem.choices.get(key);
    if (!key || (old && ((old.at || 0) - (e.at || 0) || (old.uid > e.uid ? 1 : -1)) > 0)) return;
    mem.choices.set(key, e);
  }
  /** Met le journal à jour, en envoyant `events` au passage. Une synchro à la fois. */
  function journal(events = []) {
    const run = mem.syncing.then(async () => {
      for (let more = true, first = true; more; first = false) {
        const r = await server('/v1/sync', { method: 'POST', body: { cursor: mem.cursor, events: first ? events : [] } });
        r.events.forEach(take);
        mem.cursor = r.cursor;
        more = r.more;
      }
      mem.listens.sort((a, b) => a.at - b.at);
      mem.listens.splice(0, Math.max(0, mem.listens.length - KEPT));
    });
    mem.syncing = run.catch(() => {});
    return run;
  }
  const event = (type, data) => journal([{ v: 1, uid: crypto.randomUUID(), device: 'web', deviceId: g.ma.deviceId, type, at: Date.now(), ...data }]);
  const active = (type) => [...mem.choices.values()].filter((e) => e.type === type && e.on).sort((a, b) => b.at - a.at);

  /** Les appareils du compte, avec leur lecteur. `rev` : attend du nouveau. */
  async function devices(rev = 0) {
    // Claude ne joue pas de son : il se dit fermé, pour que les apps ne le proposent pas comme appareil.
    if (Date.now() - mem.hidden > 60_000) { mem.hidden = Date.now(); await quiet(server('/v1/player', { method: 'POST', body: { gone: true } }), null); }
    const r = await server(`/v1/player?rev=${rev}`, { wait: 32_000 }), now = Date.now();
    const list = (r.devices || []).filter((d) => d.name !== 'Claude').map((d) => {
      const online = d.online === true && d.state?.gone !== true, state = parse(d.state, online ? d.age_ms : 0, now);
      return { id: d.id, name: d.name || 'Appareil', kind: d.kind, online, party: d.state?.party || null, state: state && { ...state, playing: state.playing && online } };
    });
    return { rev: r.rev, list };
  }
  const command = (d, cmd) => server('/v1/player/cmd', { method: 'POST', body: { to: d.id, cmd } }).catch((e) => { throw e.status === 404 ? new Failure(`MaMusique vient de se fermer sur « ${d.name} ».`, 404) : e; });

  /** Montre `state` comme si Claude jouait, le temps qu'un appareil le reprenne (claude-party.mjs). */
  const publish = (state) => { mem.hidden = Date.now(); return server('/v1/player', { method: 'POST', body: state }); };
  const openParty = () => server('/party', { method: 'POST', body: {} }).catch((e) => { throw e.status === 409 ? new Failure('Une soirée est déjà en cours sur un de tes appareils.', 409) : e; });
  const closeParty = (p) => quiet(fetch(`${MA}/party/${p.code}`, { method: 'DELETE', headers: { Authorization: `Bearer ${p.token}` }, signal: AbortSignal.timeout(8000) }).then((r) => r.body?.cancel()), null);
  /** Épisodes commencés, le plus récent d'abord, avec l'endroit où reprendre. */
  const started = () => [...mem.choices.values()].filter((e) => e.type === 'episode' && e.position > 0 && !(e.duration > 0 && e.position >= e.duration - 30)).sort((a, b) => b.at - a.at);

  return {
    mix, weekly, week, ready, releases, released, publish, openParty, closeParty,
    me: async () => { const u = n.unwrap(await call('/me'), 'user'); return n.user(u); },
    async episodes() { await journal(); return started(); },
    async resumeAt(id) { await journal(); return started().find((e) => e.track.id === id)?.position || 0; },
    /** Les écoutes entre deux instants (ms), dans l'ordre. `at` d'une écoute est sa fin. `since` : la plus ancienne connue. */
    async listens(from, to) {
      await journal();
      const start = (e) => e.at - (e.played || 0) * 1000;
      return { since: mem.listens[0] && start(mem.listens[0]), list: mem.listens.filter((e) => e.at > from && start(e) < to).map((e) => ({ ...e, start: start(e), track: { title: '', artist: '', ...e.track } })) };
    },
    async dislikes() { await journal(); return [...mem.choices.values()].filter((e) => e.type === 'dislike' && e.on).sort((a, b) => b.at - a.at).map((e) => seen({ title: '', artist: '', ...mem.tracks.get(e.track.id), ...e.track })); },
    async look(id) { await journal(); return mem.choices.get(`playlist:${id}`)?.settings || null; },
    async styles(list) { return (await server('/v1/styles', { method: 'POST', body: { tracks: list.map(({ id, title, artist }) => ({ id, title, artist })) } })).tracks || {}; },
    call, tracks, seen, searchAll, album, artist, playlists, playlist, deletePlaylist, server, journal, event, devices, command,
    pack: (state) => pack(state, line),
    setLiked: saver('tracks'), setAlbumSaved: saver('albums'),
    liked: async () => tracksOf(await allPages('/me/tracks', ['tracks'])),
    areLiked: async (ids) => n.booleans(await call(`/me/tracks/contains?ids=${ids.map(enc).join(',')}`), ids),
    albums: async () => (await allPages('/me/albums', ['albums'])).map((v) => n.album(n.unwrap(v, 'album'))).filter((a) => a.id),
    topTracks: async () => tracksOf(n.items(await call('/me/top/tracks'), ['tracks'])),
    topArtists: async () => n.items(await call('/me/top/artists'), ['artists']).map(n.artist).filter((a) => a.id),
    async artists() {
      await journal();
      const mine = active('follow').map((e) => { const name = n.cleanName(e.artist.name); return { id: `name:${name}`, name }; });
      return [...mine, ...(await quiet(allPages('/me/following?type=artist', ['artists']), [])).map((v) => n.artist(n.unwrap(v, 'artist'))).filter((a) => a.id)];
    },
    setFollowing(id, on) {
      if (id.startsWith('name:')) return event('follow', { artist: { name: n.cleanName(id.slice(5)) }, on });
      const m = on ? 'PUT' : 'DELETE';
      return firstWorking([() => call(`/me/following?type=artist&ids=${enc(id)}`, m), () => call('/me/following?type=artist', m, { ids: [id] })]);
    },
    async recent() { await journal(); return n.recentTracks([], mem.listens).map(seen); },
    async recommendations(seedTracks, seedArtists, limit) {
      await journal();
      const q = [...(seedTracks.length ? [`seed_tracks=${seedTracks.slice(0, 3).map(enc).join(',')}`] : []), ...(seedArtists.length ? [`seed_artists=${seedArtists.slice(0, 2).map(enc).join(',')}`] : []), `limit=${limit}`].join('&');
      const list = await tracksOf(n.items(await call(`/recommendations?${q}`), ['tracks', 'recommendations']));
      return n.uniqBy(list, (t) => t.id).filter((t) => mem.choices.get(`dislike:${t.id}`)?.on !== true);
    },
    async createPlaylist(name, ids) {
      const p = n.playlist(n.unwrap(await call('/me/playlists', 'POST', { name, public: false }), 'playlist'));
      if (!p.id) throw new Failure('SB’Music n’a pas créé la playlist.');
      if (ids.length) await addTo(p.id, ids);
      return p.id;
    },
    addTo, rename: (id, name) => call(`/playlists/${enc(id)}`, 'PUT', { name }),
    removeFrom: (id, trackId) => call(`/playlists/${enc(id)}/tracks/${enc(trackId)}`, 'DELETE'),
    async settings() { await journal(); return Object.fromEntries([...mem.choices.values()].filter((e) => e.type === 'setting').map((e) => [e.setting.id, e.value])); },
    async kept() { await journal(); return { stations: active('station').map((e) => e.station), shows: active('show').map((e) => e.show) }; },
  };
}
