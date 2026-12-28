// Lancé par .github/workflows/release.yml : prend le kit de Discord sur le site (voir web/kit.mjs) pour
// l'app Android. Pas encore déposé : l'app se compile sans lui, et sans statut Discord.
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { SHA256 } from '../kit.mjs';

const SITE = 'https://mamusique-web.dev.tweastly.com';
const id = await fetch(`${process.env.ACTIONS_ID_TOKEN_REQUEST_URL}&audience=${encodeURIComponent(SITE)}`, {
  headers: { Authorization: `Bearer ${process.env.ACTIONS_ID_TOKEN_REQUEST_TOKEN}` },
}).then((r) => r.json());
const res = await fetch(`${SITE}/kit`, { headers: { Authorization: `Bearer ${id.value}` } });
// Un site d'avant kit.mjs répond par la page de l'app.
if (res.status === 404 || /html/.test(res.headers.get('content-type'))) {
  console.log('::warning::Kit Discord absent : app Android sans statut Discord');
} else {
  if (!res.ok) throw new Error(`Kit refusé (${res.status}) : ${await res.text()}`);
  const kit = Buffer.from(await res.arrayBuffer());
  if (crypto.createHash('sha256').update(kit).digest('hex') !== SHA256) throw new Error('Kit abîmé');
  const dir = path.join(import.meta.dirname, '../../app/libs');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'discord_partner_sdk.aar'), kit);
  console.log('Kit Discord reçu');
}
