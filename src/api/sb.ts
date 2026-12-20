/**
 * Fonctions d'accès à l'API SB'Music v1.
 *
 * La doc ne décrit le format de réponse que pour /search. Pour les autres
 * routes, les fonctions `normalize*` acceptent plusieurs formes courantes
 * (tableau direct, `{ items }`, `{ tracks }`, champs `title`/`name`, etc.).
 * Si un écran reste vide, c'est ici qu'il faut ajuster.
 */
import { SB_API_BASE } from '../config';
import { sbFetch } from './client';

export type Track = {
  id: string;
  title: string;
  artist: string;
  artistId?: string;
  album?: string;
  albumId?: string;
  duration?: number; // secondes
  thumbnail?: string;
};

export type Artist = { id: string; name: string; image?: string };
export type Album = { id: string; title: string; artist?: string; image?: string };
export type Playlist = { id: string; name: string; image?: string; count?: number };
export type User = { id: string; name: string; image?: string };

type Any = Record<string, any>;

const str = (v: unknown) => (v == null ? undefined : String(v));

function nameOf(v: unknown): string | undefined {
  if (v == null) return undefined;
  if (typeof v === 'string') return v;
  if (Array.isArray(v)) return v.map(nameOf).filter(Boolean).join(', ');
  if (typeof v === 'object') return str((v as Any).name ?? (v as Any).title);
  return String(v);
}

function imageOf(o: Any): string | undefined {
  const img =
    o.thumbnail ?? o.image ?? o.cover ?? o.artwork ?? o.picture ?? o.avatar ?? o.images?.[0];
  if (!img) return undefined;
  return typeof img === 'string' ? img : str(img.url);
}

/** Extrait un tableau d'une réponse (tableau direct ou enveloppé). */
export function listOf(res: unknown, ...keys: string[]): Any[] {
  if (Array.isArray(res)) return res;
  if (!res || typeof res !== 'object') return [];
  const o = res as Any;
  for (const k of [...keys, 'items', 'data', 'results']) {
    const v = o[k];
    if (Array.isArray(v)) return v;
    if (v && typeof v === 'object' && Array.isArray(v.items)) return v.items;
  }
  return [];
}

export function normalizeTrack(raw: Any): Track {
  const o = raw.track && typeof raw.track === 'object' ? raw.track : raw; // ex. { added_at, track }
  let duration = Number(o.duration ?? o.duration_s ?? NaN);
  if (!Number.isFinite(duration) && o.duration_ms) duration = Number(o.duration_ms) / 1000;
  if (duration > 10_000) duration = duration / 1000; // probablement en ms
  return {
    id: String(o.id ?? o._id),
    title: nameOf(o.title ?? o.name) ?? 'Sans titre',
    artist: nameOf(o.artist ?? o.artists) ?? '',
    artistId: str(o.artistId ?? o.artist?.id ?? o.artists?.[0]?.id),
    album: nameOf(o.album),
    albumId: str(o.albumId ?? o.album?.id),
    duration: Number.isFinite(duration) ? duration : undefined,
    thumbnail: imageOf(o) ?? (o.album && typeof o.album === 'object' ? imageOf(o.album) : undefined),
  };
}

export const normalizeArtist = (o: Any): Artist => ({
  id: String(o.id ?? o._id),
  name: nameOf(o.name ?? o.title) ?? 'Artiste',
  image: imageOf(o),
});

export const normalizeAlbum = (o: Any): Album => ({
  id: String(o.id ?? o._id),
  title: nameOf(o.title ?? o.name) ?? 'Album',
  artist: nameOf(o.artist ?? o.artists),
  image: imageOf(o),
});

export const normalizePlaylist = (o: Any): Playlist => ({
  id: String(o.id ?? o._id),
  name: nameOf(o.name ?? o.title) ?? 'Playlist',
  image: imageOf(o),
  count: Number(o.tracks_count ?? o.trackCount ?? o.tracks?.total ?? o.tracks?.length) || undefined,
});

/* ---------- Recherche & catalogue ---------- */

export async function search(q: string, limit = 20) {
  const res = await sbFetch<Any>(
    `/search?q=${encodeURIComponent(q)}&type=track,artist,album&limit=${limit}`,
  );
  return {
    tracks: listOf(res?.tracks).map(normalizeTrack),
    artists: listOf(res?.artists).map(normalizeArtist),
    albums: listOf(res?.albums).map(normalizeAlbum),
  };
}

export async function getAlbum(id: string) {
  const [album, tracks] = await Promise.all([
    sbFetch<Any>(`/albums/${encodeURIComponent(id)}`),
    sbFetch<Any>(`/albums/${encodeURIComponent(id)}/tracks`),
  ]);
  const info = normalizeAlbum(album?.album ?? album);
  return {
    album: info,
    tracks: listOf(tracks, 'tracks').map((t) => {
      const n = normalizeTrack(t);
      return { ...n, album: n.album ?? info.title, thumbnail: n.thumbnail ?? info.image };
    }),
  };
}

export async function getArtist(id: string) {
  const e = encodeURIComponent(id);
  const [artist, top, albums] = await Promise.all([
    sbFetch<Any>(`/artists/${e}`),
    sbFetch<Any>(`/artists/${e}/top-tracks`).catch(() => null),
    sbFetch<Any>(`/artists/${e}/albums`).catch(() => null),
  ]);
  return {
    artist: normalizeArtist(artist?.artist ?? artist),
    topTracks: listOf(top, 'tracks').map(normalizeTrack),
    albums: listOf(albums, 'albums').map(normalizeAlbum),
  };
}

export async function getNewReleases() {
  const res = await sbFetch<Any>('/browse/new-releases');
  return listOf(res, 'albums').map(normalizeAlbum);
}

/* ---------- Bibliothèque ---------- */

export async function getMe(): Promise<User> {
  const o = await sbFetch<Any>('/me');
  const u = o?.user ?? o;
  return { id: String(u.id ?? u._id), name: nameOf(u.name ?? u.username ?? u.display_name) ?? '', image: imageOf(u) };
}

export async function getLikedTracks() {
  const res = await sbFetch<Any>('/me/tracks');
  return listOf(res, 'tracks').map(normalizeTrack);
}

export async function getRecentlyPlayed() {
  const res = await sbFetch<Any>('/me/player/recently-played');
  return listOf(res, 'tracks').map(normalizeTrack);
}

export async function likeTracks(ids: string[], like: boolean) {
  await sbFetch(`/me/tracks?ids=${ids.map(encodeURIComponent).join(',')}`, {
    method: like ? 'PUT' : 'DELETE',
  });
}

export async function areLiked(ids: string[]): Promise<boolean[]> {
  const res = await sbFetch<unknown>(`/me/tracks/contains?ids=${ids.map(encodeURIComponent).join(',')}`);
  if (Array.isArray(res)) return res.map(Boolean);
  const o = (res ?? {}) as Any;
  return ids.map((id) => Boolean(o[id]));
}

/* ---------- Playlists ---------- */

export async function getMyPlaylists() {
  const res = await sbFetch<Any>('/me/playlists');
  return listOf(res, 'playlists').map(normalizePlaylist);
}

export async function getPlaylist(id: string) {
  const res = await sbFetch<Any>(`/playlists/${encodeURIComponent(id)}`);
  const p = res?.playlist ?? res;
  return { playlist: normalizePlaylist(p), tracks: listOf(p?.tracks ?? res, 'tracks').map(normalizeTrack) };
}

/* ---------- Streaming ---------- */

/** URL du flux audio (Ogg/Opus, Range supporté). À appeler avec le header Authorization. */
export const streamUrl = (trackId: string) => `${SB_API_BASE}/streams/${encodeURIComponent(trackId)}`;
