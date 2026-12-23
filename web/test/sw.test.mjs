import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';

const root = new URL('../public/', import.meta.url);

test('tous les fichiers JS sont gardés pour le hors ligne', () => {
  const [, names] = fs.readFileSync(new URL('sw.js', root), 'utf8').match(/\.\.\.\[(.*?)\]\.map/s);
  const listed = [...names.matchAll(/'([^']+)'/g)].map((m) => `${m[1]}.js`).sort();
  assert.deepEqual(listed, fs.readdirSync(new URL('js/', root)).sort());
});
