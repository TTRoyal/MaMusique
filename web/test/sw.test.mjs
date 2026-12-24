import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';

const root = new URL('../public/', import.meta.url);

test('tous les fichiers JS sont gardés pour le hors ligne', () => {
  const [, names] = fs.readFileSync(new URL('sw.js', root), 'utf8').match(/\.\.\.\[(.*?)\]\.map/s);
  const listed = [...names.matchAll(/'([^']+)'/g)].map((m) => `${m[1]}.js`).sort();
  assert.deepEqual(listed, fs.readdirSync(new URL('js/', root)).sort());
});

test('tous les styles de la page sont gardés avec elle', () => {
  const sw = fs.readFileSync(new URL('sw.js', root), 'utf8');
  const page = fs.readFileSync(new URL('index.html', root), 'utf8');
  for (const [, href] of page.matchAll(/rel="stylesheet" href="([^"]+)"/g)) assert.ok(sw.includes(`'${href}'`), href);
  assert.ok(sw.includes("'__VERSION__'"));
});
