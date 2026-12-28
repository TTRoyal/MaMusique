// Le kit de Discord (statut depuis l'app Android) ne peut pas être publié : il n'est donc pas dans le
// dépôt. Il se dépose une fois sur /p/discord-kit, reste ici hors des fichiers servis, et n'est rendu
// qu'au workflow de sortie, reconnu comme dans deploy.mjs.
// Pas de mot de passe pour déposer : seul ce fichier précis est accepté, au bit près.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pipeline } from 'node:stream/promises';
import * as deploy from './deploy.mjs';

const PAGE = '/p/discord-kit'; // sous /p/, que sw.js laisse passer
const SIZE = Number(process.env.KIT_SIZE || 30196368);
export const SHA256 = process.env.KIT_SHA256 || '4001d396ee59ee5883440811c965993e63b0c4b7c0010f0d164b84e8508ed978';
const DIR = process.env.KIT_DIR || path.join(import.meta.dirname, '../kit');
const FILE = path.join(DIR, 'discord_partner_sdk.aar');

export const isKit = (pathname) => pathname === PAGE || pathname === '/kit';
const here = () => fs.existsSync(FILE);

let busy = false;
async function receive(req, res, json) {
  if (here()) return json(res, 200, { ok: true });
  if (Number(req.headers['content-length']) !== SIZE) return json(res, 400, { error: "Ce n'est pas le bon fichier" });
  if (busy) return json(res, 409, { error: 'Un envoi est déjà en cours' });
  busy = true;
  const part = `${FILE}.part`;
  try {
    fs.mkdirSync(DIR, { recursive: true });
    const hash = crypto.createHash('sha256');
    await pipeline(req, async function* (chunks) {
      for await (const c of chunks) { hash.update(c); yield c; }
    }, fs.createWriteStream(part), { signal: AbortSignal.timeout(10 * 60_000) });
    if (hash.digest('hex') !== SHA256) return json(res, 400, { error: "Ce n'est pas le bon fichier" });
    fs.renameSync(part, FILE);
    console.log('Kit Discord reçu');
    json(res, 200, { ok: true });
  } finally {
    fs.rmSync(part, { force: true });
    busy = false;
  }
}

async function give(req, res, json) {
  try { await deploy.authorize(req.headers.authorization); } catch (e) {
    return json(res, deploy.isRefusal(e) ? 403 : 500, { error: e.message });
  }
  if (!here()) return json(res, 404, { error: 'Kit pas encore déposé' });
  res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': SIZE, 'Cache-Control': 'no-store' });
  await pipeline(fs.createReadStream(FILE), res);
}

const SCRIPT = `
const pick = document.querySelector('input'), say = document.querySelector('p');
pick.onchange = () => {
  const file = pick.files[0];
  if (!file) return;
  const x = new XMLHttpRequest();
  const failed = (why) => { say.textContent = why; pick.disabled = false; pick.value = ''; };
  pick.disabled = true;
  x.upload.onprogress = (e) => { say.textContent = 'Envoi : ' + Math.round(e.loaded / e.total * 100) + ' %'; };
  x.onload = () => {
    if (x.status === 200) { say.textContent = 'Reçu, merci. Tu peux fermer cette page.'; pick.remove(); return; }
    let why; try { why = JSON.parse(x.responseText).error; } catch {}
    failed((why || 'Envoi refusé') + '. Réessaie.');
  };
  x.onerror = () => failed("L'envoi a été coupé. Réessaie.");
  x.open('POST', '${PAGE}');
  x.send(file);
};`;
const page = () => `<!doctype html><html lang="fr"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Kit Discord · MaMusique</title>
<style>body{font:17px/1.5 system-ui,sans-serif;background:#0b0b0f;color:#fff;max-width:480px;margin:15vh auto;padding:0 24px}h1{font-size:24px}input{font-size:16px;margin-top:12px}</style>
<h1>Kit Discord</h1>${here() ? '<p>Le kit est déjà là, il n’y a rien à faire.</p>' : `<p>Choisis le fichier discord_partner_sdk.aar.</p><input type="file" aria-label="Fichier du kit"><script>${SCRIPT}</script>`}</html>`;

export async function handle(req, res, pathname, { json }) {
  if (pathname === '/kit') return req.method === 'GET' ? give(req, res, json) : json(res, 405, { error: 'Méthode refusée' });
  if (req.method === 'POST') return receive(req, res, json);
  const hash = crypto.createHash('sha256').update(SCRIPT).digest('base64');
  res.writeHead(200, {
    'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff', 'Referrer-Policy': 'no-referrer',
    'Content-Security-Policy': `default-src 'none'; style-src 'unsafe-inline'; script-src 'sha256-${hash}'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'`,
  }).end(req.method === 'HEAD' ? undefined : page());
}
