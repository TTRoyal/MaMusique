// Le kit de Discord : on ne dépose que lui, et seul le workflow de sortie le reprend.
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { after, before, test } from 'node:test';

const kit = crypto.randomBytes(300_000);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-kit-'));
const { publicKey, privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
const jwks = http.createServer((_, res) => res.end(JSON.stringify({ keys: [{ ...publicKey.export({ format: 'jwk' }), kid: 'k' }] })));
let issuer, site, child;

function token(change = {}) {
  const now = Math.floor(Date.now() / 1000);
  const b64 = (v) => Buffer.from(JSON.stringify(v)).toString('base64url');
  const body = `${b64({ alg: 'RS256', kid: 'k' })}.${b64({
    iss: issuer, aud: 'https://mamusique-web.dev.tweastly.com', exp: now + 300, nbf: now - 5, repository_id: '1504610807',
    ref: 'refs/heads/dev', event_name: 'push', workflow_ref: 'TTRoyal/MaMusique/.github/workflows/release.yml@refs/heads/dev', ...change,
  })}`;
  return `${body}.${crypto.sign('RSA-SHA256', Buffer.from(body), privateKey).toString('base64url')}`;
}
const put = (body) => fetch(`${site}/p/discord-kit`, { method: 'POST', body });
const get = (jwt) => fetch(`${site}/kit`, { headers: { Authorization: `Bearer ${jwt}` } });

before(async () => {
  await new Promise((r) => jwks.listen(0, '127.0.0.1', r));
  issuer = `http://127.0.0.1:${jwks.address().port}`;
  const port = 20_000 + crypto.randomInt(20_000);
  site = `http://127.0.0.1:${port}`;
  child = spawn(process.execPath, [path.join(import.meta.dirname, '../server.mjs')], {
    env: { ...process.env, PORT: port, OIDC_ISSUER: issuer, KIT_DIR: dir, KIT_SIZE: kit.length, KIT_SHA256: crypto.createHash('sha256').update(kit).digest('hex') },
  });
  for (let i = 0; i < 50 && !(await fetch(`${site}/health`).then((r) => r.ok, () => false)); i++) await new Promise((r) => setTimeout(r, 100));
});
after(() => { child.kill(); jwks.close(); fs.rmSync(dir, { recursive: true, force: true }); });

test('refuse un autre fichier, même de la bonne taille', async () => {
  assert.equal((await put(crypto.randomBytes(kit.length))).status, 400);
  assert.equal((await put(crypto.randomBytes(10))).status, 400);
  assert.deepEqual(fs.readdirSync(dir), []);
  assert.equal((await get(token())).status, 404);
  assert.match(await (await fetch(`${site}/p/discord-kit`)).text(), /type="file"/);
});

test('garde le kit et ne le rend qu\'au workflow de sortie', async () => {
  assert.equal((await put(kit)).status, 200);
  assert.ok(Buffer.from(await (await get(token())).arrayBuffer()).equals(kit));
  for (const jwt of ['', token({ repository_id: '1' }), token({ event_name: 'pull_request' }), token({ ref: 'refs/heads/pr/x' })]) assert.equal((await get(jwt)).status, 403);
  assert.match(await (await fetch(`${site}/p/discord-kit`)).text(), /déjà là/);
});
