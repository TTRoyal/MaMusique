// Mises à jour envoyées par GitHub : qui a le droit, et ce qui se passe si la nouvelle version est cassée.
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { after, before, test } from 'node:test';

const src = path.join(import.meta.dirname, '..');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-deploy-'));
const { publicKey, privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
const jwks = http.createServer((_, res) => res.end(JSON.stringify({ keys: [{ ...publicKey.export({ format: 'jwk' }), kid: 'k' }] })));
let issuer, site, child;

const b64 = (v) => Buffer.from(v).toString('base64url');
function token(change = {}, key = privateKey) {
  const now = Math.floor(Date.now() / 1000);
  const claims = {
    iss: issuer, aud: 'https://mamusique-web.dev.tweastly.com', exp: now + 300, nbf: now - 5, repository_id: '1504610807',
    ref: 'refs/heads/dev', event_name: 'push', workflow_ref: 'TTRoyal/MaMusique/.github/workflows/release.yml@refs/heads/dev', ...change,
  };
  const body = `${b64(JSON.stringify({ alg: 'RS256', kid: 'k' }))}.${b64(JSON.stringify(claims))}`;
  return `${body}.${crypto.sign('RSA-SHA256', Buffer.from(body), key).toString('base64url')}`;
}
const code = (name) => fs.readFileSync(path.join(src, name), 'utf8');
// Le code du serveur, et les règles qu'il partage avec le site.
const shared = [...fs.readdirSync(src).filter((f) => f.endsWith('.mjs')), ...fs.readdirSync(path.join(src, 'public/js')).map((f) => `public/js/${f}`)];
const bundle = (page, change = {}) => Object.fromEntries(Object.entries({
  ...Object.fromEntries(shared.map((f) => [f, code(f)])), 'public/index.html': page, 'public/version.txt': page, ...change,
}).map(([k, v]) => [k, Buffer.from(v).toString('base64')]));
const send = (files, jwt = token()) => fetch(`${site}/deploy`, { method: 'POST', headers: { Authorization: `Bearer ${jwt}` }, body: JSON.stringify(files) });
const served = (channel) => fetch(site, { headers: { Cookie: `mm_channel=${channel}` } }).then((r) => r.text());

before(async () => {
  await new Promise((r) => jwks.listen(0, '127.0.0.1', r));
  issuer = `http://127.0.0.1:${jwks.address().port}`;
  fs.mkdirSync(path.join(dir, 'web/public/js'), { recursive: true });
  for (const f of shared) fs.copyFileSync(path.join(src, f), path.join(dir, 'web', f));
  fs.writeFileSync(path.join(dir, 'web/public/index.html'), 'v0');
  const port = 20_000 + crypto.randomInt(20_000);
  site = `http://127.0.0.1:${port}`;
  child = spawn(process.execPath, [path.join(dir, 'web/server.mjs')], { env: { ...process.env, PORT: port, OIDC_ISSUER: issuer, PROD_DIR: '' } });
  for (let i = 0; i < 50 && !(await fetch(`${site}/health`).then((r) => r.ok, () => false)); i++) await new Promise((r) => setTimeout(r, 100));
});
after(() => { child.kill(); jwks.close(); fs.rmSync(dir, { recursive: true, force: true }); });

test('refuse tout ce qui ne vient pas du bon workflow', async () => {
  const other = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 }).privateKey;
  const bad = {
    vide: '', signature: token({}, other), dépôt: token({ repository_id: '1' }), branche: token({ ref: 'refs/heads/claude/x' }),
    site: token({ aud: 'https://exemple.fr' }), périmé: token({ exp: 1 }), workflow: token({ workflow_ref: 'TTRoyal/MaMusique/.github/workflows/x.yml@refs/heads/dev' }),
    événement: token({ event_name: 'pull_request' }),
  };
  for (const [why, jwt] of Object.entries(bad)) assert.equal((await send(bundle('pirate'), jwt)).status, 403, why);
  assert.equal(await served('dev'), 'v0');
});

test('refuse un fichier hors de public', async () => {
  for (const name of ['../x', 'public/../../x', '/etc/x', 'start.sh', 'public/.x', 'test/x.mjs', '.x.mjs']) assert.equal((await send(bundle('x', { [name]: '' }))).status, 403, name);
  assert.equal(await served('dev'), 'v0');
});

test('dev met à jour la Bêta, main la Prod, sans redémarrer', async () => {
  assert.deepEqual(await (await send(bundle('v1'))).json(), { channel: 'dev', restart: false });
  assert.equal(await served('dev'), 'v1');
  assert.equal((await send(bundle('p1', { 'server.mjs': 'ignoré' }), token({ ref: 'refs/heads/main' }))).status, 200);
  assert.equal(await served('prod'), 'p1');
  assert.equal(await served('dev'), 'v1');
});

test('un serveur cassé ne remplace pas celui qui marche', async () => {
  assert.equal((await send(bundle('v2', { 'server.mjs': 'cassé(' }))).status, 500);
  assert.equal(await served('dev'), 'v1');
});

test('un nouveau serveur est essayé, puis le processus s\'arrête pour être relancé', async () => {
  const exit = new Promise((r) => child.on('exit', r));
  assert.deepEqual(await (await send(bundle('v3', { 'server.mjs': `import './suite.mjs';\n${code('server.mjs')}`, 'suite.mjs': '// suite' }))).json(), { channel: 'dev', restart: true });
  assert.equal(await exit, 0);
  assert.match(fs.readFileSync(path.join(dir, 'web/suite.mjs'), 'utf8'), /\/\/ suite/);
  assert.equal(fs.readFileSync(path.join(dir, 'web/public/index.html'), 'utf8'), 'v3');
});
