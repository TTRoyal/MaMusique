// Les accès donnés à Claude : un par connexion, avec le jeton SB'Music du compte. Gardés chiffrés hors des
// fichiers servis ; Claude ne reçoit que des jetons à nous, dont seule l'empreinte est gardée.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const DIR = process.env.CLAUDE_DIR || path.join(import.meta.dirname, '../claude');
const KEY = path.join(DIR, 'key'), FILE = path.join(DIR, 'access');
const PER_ACCOUNT = 5, ACTIONS = 20;
/** Un jeton d'accès sert une heure, et l'ancien jeton de renouvellement une minute de plus : sa réponse a pu se perdre. */
export const HOUR = 3600_000, GRACE = 60_000;
/** Sans aucun usage, l'accès s'éteint. */
const UNUSED = 180 * 24 * HOUR;

const hash = (v) => crypto.createHash('sha256').update(v).digest('base64url');
export const random = () => crypto.randomBytes(32).toString('base64url');

let grants = null, key = null;
/** Lu au premier usage : l'essai d'une nouvelle version (deploy.mjs) ne doit rien écrire. */
function open() {
  if (grants) return grants;
  fs.mkdirSync(DIR, { recursive: true, mode: 0o700 });
  if (!fs.existsSync(KEY)) fs.writeFileSync(KEY, crypto.randomBytes(32), { mode: 0o600, flag: 'wx' });
  key = fs.readFileSync(KEY);
  if (!fs.existsSync(FILE)) return (grants = []);
  const b = fs.readFileSync(FILE);
  const d = crypto.createDecipheriv('aes-256-gcm', key, b.subarray(0, 12));
  d.setAuthTag(b.subarray(12, 28));
  return (grants = JSON.parse(Buffer.concat([d.update(b.subarray(28)), d.final()])));
}

export function save() {
  const all = open(), iv = crypto.randomBytes(12);
  const c = crypto.createCipheriv('aes-256-gcm', key, iv);
  const body = Buffer.concat([c.update(JSON.stringify(all)), c.final()]);
  // Remplacé d'un coup : une coupure ne laisse jamais un fichier à moitié écrit.
  fs.writeFileSync(`${FILE}.part`, Buffer.concat([iv, c.getAuthTag(), body]), { mode: 0o600 });
  fs.renameSync(`${FILE}.part`, FILE);
}

/** Nouvel accès pour ce compte. `sb` : { access, refresh, expires } ; `ma` : { token, deviceId }. */
export function create({ sbId, name, sb, ma }) {
  const all = open(), now = Date.now();
  const g = { id: crypto.randomUUID(), sbId, name, sb, ma, at: now, used: now, access: [], refresh: [], actions: [] };
  // Une connexion que Claude n'a jamais terminée ne compte pas.
  const lost = (x) => !x.refresh.length && now - x.at > GRACE;
  const mine = all.filter((x) => x.sbId === sbId && !lost(x)).sort((a, b) => b.used - a.used);
  // Les actions déjà faites restent visibles après une reconnexion.
  g.actions = mine.flatMap((x) => x.actions).sort((a, b) => b.at - a.at).slice(0, ACTIONS);
  grants = [...all.filter((x) => now - x.used < UNUSED && !lost(x) && !mine.slice(PER_ACCOUNT - 1).includes(x)), g];
  save();
  return g;
}

/** Jetons remis à Claude. */
export function issue(g) {
  const access = random(), refresh = random(), now = Date.now();
  g.access = [...g.access.filter((t) => t.until > now), { h: hash(access), until: now + HOUR }].slice(-5);
  g.refresh = [...g.refresh.filter((t) => !t.until || t.until > now), { h: hash(refresh) }].slice(-5);
  g.used = now;
  save();
  return { access_token: access, token_type: 'Bearer', expires_in: HOUR / 1000, refresh_token: refresh, scope: 'mamusique' };
}

export function byAccess(token) {
  const h = hash(token), now = Date.now();
  return open().find((g) => g.access.some((t) => t.h === h && t.until > now)) || null;
}
/** Échange un jeton de renouvellement ; il ne sert plus ensuite. */
export function renew(token) {
  const h = hash(token), now = Date.now();
  for (const g of open()) {
    const t = g.refresh.find((x) => x.h === h && (!x.until || x.until > now));
    if (!t) continue;
    t.until ??= now + GRACE;
    return issue(g);
  }
  return null;
}

export const alive = (g) => open().includes(g);
export const ofAccount = (sbId) => open().filter((g) => g.sbId === sbId);
export function remove(list) {
  grants = open().filter((g) => !list.includes(g));
  save();
}
/** Ce que Claude vient de faire, montré dans les réglages. */
export function note(g, kind, text) {
  g.actions = [{ kind, text, at: Date.now() }, ...g.actions].slice(0, ACTIONS);
  g.used = Date.now();
  save();
}

const mac = (v) => { open(); return crypto.createHmac('sha256', key).update(v).digest('base64url'); };
/** Adresse d'une pochette à notre nom : les cartes affichées dans Claude n'ont le droit de lire que notre site. */
export const coverPath = (url) => (url ? `/claude/cover?${new URLSearchParams({ u: url, s: mac(url) })}` : null);
export function coverUrl(q) {
  const url = q.get('u') || '', a = Buffer.from(q.get('s') || ''), b = Buffer.from(mac(url));
  return a.length === b.length && crypto.timingSafeEqual(a, b) ? url : null;
}
