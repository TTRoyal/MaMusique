// Mise à jour par GitHub Actions (.github/workflows/release.yml), sans secret partagé : GitHub signe un
// jeton qui dit de quel dépôt et de quelle branche vient l'envoi, et on vérifie sa signature.
// dev remplace la Bêta et le code du serveur, main remplace la Prod.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';

const ISSUER = process.env.OIDC_ISSUER || 'https://token.actions.githubusercontent.com';
const AUDIENCE = 'https://mamusique-web.dev.tweastly.com';
// Numéro du dépôt : contrairement à son nom, il ne peut pas être repris par quelqu'un d'autre.
const REPOSITORY_ID = '1504610807';
const WORKFLOW = '/.github/workflows/release.yml@';
const CHANNELS = { 'refs/heads/dev': 'dev', 'refs/heads/main': 'prod' };
/** Toujours là ; les autres `.mjs` à côté d'eux font aussi partie du serveur. */
const CODE = ['server.mjs', 'deploy.mjs'];
const isCode = (name) => /^[a-z][a-z-]*\.mjs$/.test(name);

class Refused extends Error {}

let keys = { at: 0, list: [] };
async function key(kid) {
  const find = () => keys.list.find((k) => k.kid === kid);
  const age = Date.now() - keys.at;
  // Clé inconnue : GitHub en a peut-être changé, mais pas plus d'une demande par minute.
  if (age > 3600_000 || (!find() && age > 60_000)) {
    const res = await fetch(`${ISSUER}/.well-known/jwks`, { signal: AbortSignal.timeout(10_000) });
    if (!res.ok) throw new Error(`Clés de GitHub : erreur ${res.status}`);
    keys = { at: Date.now(), list: (await res.json()).keys };
  }
  return find();
}

/** Canal que ce jeton a le droit de mettre à jour. */
export async function authorize(header) {
  const [head, body, signature] = (header || '').replace(/^Bearer /, '').split('.');
  let h, c;
  try { [h, c] = [head, body].map((x) => JSON.parse(Buffer.from(x, 'base64url'))); } catch { throw new Refused('Jeton illisible'); }
  if (h?.alg !== 'RS256' || !signature) throw new Refused('Jeton refusé');
  const jwk = await key(h.kid);
  if (!jwk || !crypto.verify('RSA-SHA256', Buffer.from(`${head}.${body}`), crypto.createPublicKey({ key: jwk, format: 'jwk' }), Buffer.from(signature, 'base64url'))) {
    throw new Refused('Signature refusée');
  }
  const now = Date.now() / 1000;
  if (c.iss !== ISSUER || c.aud !== AUDIENCE || !(c.exp > now) || c.nbf > now + 60) throw new Refused('Jeton périmé ou destiné à un autre site');
  if (c.repository_id !== REPOSITORY_ID || !c.workflow_ref?.includes(WORKFLOW) || !['push', 'workflow_dispatch'].includes(c.event_name)) throw new Refused('Origine refusée');
  if (!Object.hasOwn(CHANNELS, c.ref)) throw new Refused('Seules les branches dev et main se publient');
  return CHANNELS[c.ref];
}

/** Démarre la nouvelle version à côté : un serveur cassé ne doit jamais remplacer celui qui marche. */
async function trial(dir) {
  const port = 20_000 + crypto.randomInt(20_000);
  const child = spawn(process.execPath, [path.join(dir, 'server.mjs')], { env: { ...process.env, PORT: String(port) }, stdio: ['ignore', 'ignore', 'pipe'] });
  let stderr = '';
  child.stderr.on('data', (d) => { stderr = (stderr + d).slice(-2000); });
  try {
    for (let i = 0; i < 40; i++) {
      await new Promise((r) => setTimeout(r, 250));
      if (child.exitCode !== null) break;
      if (await fetch(`http://127.0.0.1:${port}/health`).then((r) => r.ok, () => false)) return;
    }
    throw new Error(`Le nouveau serveur ne démarre pas : ${stderr}`);
  } finally {
    child.kill();
  }
}

function swap(from, to) {
  fs.rmSync(`${to}.old`, { recursive: true, force: true });
  if (fs.existsSync(to)) fs.renameSync(to, `${to}.old`);
  fs.renameSync(from, to);
}

let busy = false;
/** Installe les fichiers `{chemin: base64}`. Rend vrai si le serveur doit redémarrer. */
export async function install(channel, files, { web, prod }) {
  if (busy) throw new Error('Une mise à jour est déjà en cours');
  busy = true;
  const next = path.join(web, '.next');
  try {
    fs.rmSync(next, { recursive: true, force: true });
    for (const [name, content] of Object.entries(files)) {
      const ok = isCode(name) || /^public(\/[\w-][\w.-]*)+$/.test(name);
      if (!ok || typeof content !== 'string') throw new Refused(`Fichier refusé : ${name}`);
      fs.mkdirSync(path.dirname(path.join(next, name)), { recursive: true });
      fs.writeFileSync(path.join(next, name), Buffer.from(content, 'base64'));
    }
    for (const name of [...CODE, 'public/index.html']) if (!fs.existsSync(path.join(next, name))) throw new Refused(`Fichier manquant : ${name}`);
    const code = Object.keys(files).filter(isCode);
    const same = (name) => fs.existsSync(path.join(web, name)) && fs.readFileSync(path.join(next, name)).equals(fs.readFileSync(path.join(web, name)));
    // Le serveur est commun aux deux versions : il suit dev.
    const restart = channel === 'dev' && !code.every(same);
    if (restart) await trial(next);
    swap(path.join(next, 'public'), channel === 'prod' ? prod : path.join(web, 'public'));
    if (restart) for (const name of code) fs.renameSync(path.join(next, name), path.join(web, name));
    return restart;
  } finally {
    fs.rmSync(next, { recursive: true, force: true });
    busy = false;
  }
}

export const isRefusal = (e) => e instanceof Refused;
