// Lancé par .github/workflows/release.yml : envoie cette version au site, puis vérifie qu'il la sert.
import fs from 'node:fs';
import path from 'node:path';

const SITE = 'https://mamusique-web.dev.tweastly.com';
const web = path.join(import.meta.dirname, '..');
const channel = process.env.GITHUB_REF_NAME === 'main' ? 'prod' : 'dev';
// Même numéro que l'APK et l'exe de cette sortie.
const version = String(200 + Number(process.env.GITHUB_RUN_NUMBER));

const files = { 'public/version.txt': Buffer.from(version).toString('base64') };
const add = (name) => { files[name] = fs.readFileSync(path.join(web, name)).toString('base64'); };
// Nouveautés du site, affichées dans les réglages.
const notes = fs.readFileSync(path.join(web, 'notes.md'), 'utf8').split('## Web\n')[1].trim();
files['public/notes.txt'] = Buffer.from(notes).toString('base64');
fs.readdirSync(web).filter((name) => name.endsWith('.mjs')).forEach(add); // le serveur
for (const e of fs.readdirSync(path.join(web, 'public'), { recursive: true, withFileTypes: true })) {
  if (e.isFile()) add(path.relative(web, path.join(e.parentPath, e.name)).split(path.sep).join('/'));
}

const id = await fetch(`${process.env.ACTIONS_ID_TOKEN_REQUEST_URL}&audience=${encodeURIComponent(SITE)}`, {
  headers: { Authorization: `Bearer ${process.env.ACTIONS_ID_TOKEN_REQUEST_TOKEN}` },
}).then((r) => r.json());
const res = await fetch(`${SITE}/deploy`, {
  method: 'POST', headers: { Authorization: `Bearer ${id.value}`, 'Content-Type': 'application/json' }, body: JSON.stringify(files),
});
if (!res.ok) throw new Error(`Envoi refusé (${res.status}) : ${await res.text()}`);

for (let i = 0; i < 20; i++) {
  await new Promise((r) => setTimeout(r, 2000));
  const now = await fetch(`${SITE}/config.json`, { headers: { Cookie: `mm_channel=${channel}` } }).then((r) => r.json()).catch(() => ({}));
  if (now.channel === channel && now.version === version) {
    console.log(`${channel === 'prod' ? 'Prod' : 'Bêta'} à jour : ${version}`);
    process.exit(0);
  }
}
throw new Error('Le site ne sert pas la nouvelle version');
