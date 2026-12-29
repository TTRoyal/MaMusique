// Les soirées pilotées par Claude (public/js/party.js côté hôte). Aucune app n'a de commande « démarre une
// soirée » : Claude l'ouvre sur le serveur, la montre un instant comme si elle jouait chez lui, puis
// l'appareil la reprend, exactement comme il reprend celle d'un autre appareil.
import { SITE } from './claude-auth.mjs';
import { Failure } from './claude-api.mjs';
import { qr } from './public/js/qr.js';

const TAKE = 9000;

/** L'appareil ouvert qui tient la soirée, ou null. */
export const host = (list) => list.filter((d) => d.online && d.party).sort((a, b) => (b.party.hop || 0) - (a.party.hop || 0))[0] || null;
export const linkOf = (party) => SITE + party.path;

/** `to` reprend la soirée `party` avec la musique `s` ({ queue, index, position }). Rend ce qu'en dit `confirm`. */
async function hand(a, confirm, to, party, s, play) {
  await a.publish(a.pack({ volume: 1, shuffle: false, repeat: 'off', source: '', playlist: null, used: 0, ...s, playing: false, party }));
  let r;
  try {
    await a.command(to, { action: 'party_take', code: party.code });
    r = await confirm(a, to.id, (_, d) => d.party?.code === party.code, TAKE);
  } finally { await a.publish({ gone: true }).catch(() => {}); }
  if (!r.ok || !play || !s.queue.length) return r;
  await a.command(to, { action: 'play' });
  const on = await confirm(a, to.id, (x) => x?.playing, 5000);
  return { ...on, ok: true, silent: !on.ok };
}

export async function start(a, confirm, d, { tracks = [], host: name, control }) {
  const made = await a.openParty();
  const party = { code: made.code, token: made.token, path: made.path, hop: 1, host: name, since: Date.now(), control, guests: 0, people: [], by: {}, filling: false, offline: false, error: null };
  const now = d.state?.playing ? d.state : null;
  // Comme dans l'app : le titre en cours continue, le reste de ta file est mis de côté.
  const s = tracks.length ? { queue: tracks.slice(0, 200), index: 0, position: 0 } : now ? { queue: [now.track], index: 0, position: now.position + (Date.now() - now.at) / 1000 } : { queue: [], index: 0, position: 0 };
  const r = await hand(a, confirm, d, party, s, !!(tracks.length || now)).catch(async (e) => { await a.closeParty(party); throw e; });
  if (r.ok) return r;
  await a.closeParty(party);
  throw new Failure(`${d.name} n’a pas lancé la soirée. Ouvre MaMusique dessus, puis réessaie.`);
}

/** La soirée continue sur `to`. L'ancien appareil la lâche en voyant que `to` l'a reprise. */
export async function move(a, confirm, from, to) {
  const s = from.state, r = await hand(a, confirm, to, from.party, { queue: s?.queue || [], index: s?.index || 0, position: s ? s.position + (s.playing ? (Date.now() - s.at) / 1000 : 0) : 0 }, !!s?.playing);
  if (!r.ok) throw new Failure(`${to.name} n’a pas repris la soirée. Elle continue sur ${from.name}.`);
  return r;
}

/** QR code en un tracé, marge comprise. */
function code(url) {
  const m = qr(url);
  return { size: m.length + 8, path: m.flatMap((row, r) => row.map((on, c) => (on ? `M${c + 4} ${r + 4}h1v1h-1z` : ''))).join('') };
}
export const people = (d) => (d.party.people || []).map((p) => ({ id: p.id, name: p.name || 'Invité', control: p.control !== false, blocked: p.blocked === true }));

/** Ce que montre la carte. Le jeton de la soirée n'en sort jamais. */
export function view(d) {
  const p = d.party, url = linkOf(p);
  return { view: 'party', url, qr: code(url), device: d.name, guests: p.guests || 0, control: p.control !== false, people: people(d).slice(0, 8), next: Math.max(0, (d.state?.queue.length || 0) - (d.state?.index || 0) - 1), playing: !!d.state?.playing };
}
