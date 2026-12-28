// Paroles. SB'Music n'en donne pas : elles viennent de LRCLIB (base libre, sans compte ni clé).
// Mêmes règles que pc/src/api/lyrics.rs et api/Lyrics.kt : les modifier ensemble.
import { splitArtists } from './normalize.js';

/** Au-delà de cet écart de durée (s), c'est une autre version : ses temps ne tomberaient pas juste. */
const SYNC_GAP = 3;
const RANK = { none: 0, instrumental: 1, plain: 2, synced: 3 };

/**
 * Cherche les paroles d'un titre. Une erreur = réseau ou service en panne, pas « introuvable ».
 * Rend `{ kind, lines }` : `synced` a des lignes `{ at, text }` (texte vide = passage sans voix),
 * `plain` des lignes de texte, `instrumental` et `none` rien.
 */
export async function fetchLyrics(t) {
  const title = cleanTitle(t.title);
  const artist = splitArtists(t.artist)[0] ?? t.artist;
  let best = { kind: 'none' };
  for (const params of [{ track_name: title, artist_name: artist }, { q: `${title} ${artist}` }]) {
    let found;
    try {
      const res = await fetch(`/lyrics?${new URLSearchParams(params)}`, { signal: AbortSignal.timeout(12_000) });
      if (!res.ok) throw new Error(`Paroles : réponse ${res.status}`);
      found = pick(await res.json(), t);
    } catch (e) {
      // Le premier essai a déjà donné quelque chose : on le garde.
      if (best.kind !== 'none') break;
      throw e;
    }
    if (RANK[found.kind] > RANK[best.kind]) best = found;
    if (best.kind === 'synced') break;
  }
  return best;
}

/** Meilleure réponse pour ce titre : même titre, même artiste, durée la plus proche. */
export function pick(list, t) {
  const title = norm(cleanTitle(t.title));
  const artists = splitArtists(t.artist).map(norm).filter(Boolean);
  const ok = (Array.isArray(list) ? list : [])
    .filter((v) => norm(cleanTitle(v.trackName || '')) === title && splitArtists(v.artistName || '').some((a) => artists.includes(norm(a))))
    .map((v) => ({ v, gap: t.duration && v.duration ? Math.abs(t.duration - v.duration) : 0 }))
    .sort((a, b) => a.gap - b.gap);
  for (const { v, gap } of ok) {
    const lines = gap <= SYNC_GAP ? parseLrc(v.syncedLyrics || '') : [];
    if (lines.length) return { kind: 'synced', lines };
  }
  for (const { v } of ok) {
    const text = (v.plainLyrics || '').trim() || parseLrc(v.syncedLyrics || '').map((l) => l.text).join('\n').trim();
    if (text) return { kind: 'plain', lines: text.split('\n').map((l) => l.trim()) };
  }
  return { kind: ok.some(({ v }) => v.instrumental === true) ? 'instrumental' : 'none' };
}

/** « [01:23.45] texte » → { at: 83.45, text }. Plusieurs temps possibles sur une ligne. */
export function parseLrc(s) {
  const out = [];
  for (const line of s.split('\n')) {
    let rest = line.trim();
    const at = [];
    for (let m; (m = /^\[\s*(\d+)\s*:\s*(\d+(?:\.\d+)?)\s*\]\s*/.exec(rest)); rest = rest.slice(m[0].length)) at.push(m[1] * 60 + Number(m[2]));
    out.push(...at.map((a) => ({ at: a, text: rest })));
  }
  return out.sort((a, b) => a.at - b.at);
}

/** Ligne chantée à cet instant (-1 avant la première). */
export const lineAt = (lines, pos) => lines.findLastIndex((l) => l.at <= pos);

const NOISE = new Set(['feat', 'ft', 'featuring', 'official', 'officiel', 'video', 'audio', 'lyrics', 'remaster', 'remastered', 'clip']);
const noisy = (s) => s.toLowerCase().split(/[^\p{L}\p{N}]+/u).some((w) => NOISE.has(w));
/**
 * Retire ce qui ne change pas les paroles : « (feat. X) », « [Official Video] », « - Remastered 2011 ».
 * « Remix », « Live » ou « Acoustic » restent : ce sont d'autres versions.
 */
export function cleanTitle(s) {
  let out = s.replace(/\([^)]*\)|\[[^\]]*\]/g, (p) => (noisy(p) ? '' : p));
  const dash = out.lastIndexOf(' - ');
  if (dash >= 0 && noisy(out.slice(dash))) out = out.slice(0, dash);
  out = out.replace(/ (feat|ft)\.? .*$/i, '').split(/\s+/).filter(Boolean).join(' ');
  return out || s.trim();
}

/** Pour comparer : minuscules, sans accents ni ponctuation. */
export function norm(s) {
  const plain = s.toLowerCase().normalize('NFD').replace(/[^\p{L}\p{N}]/gu, '');
  // Titre fait seulement de signes (« ??? ») : on compare tel quel.
  return plain || s.trim().toLowerCase();
}
