// Mêmes règles que les tests de pc/src/shared.rs.
import assert from 'node:assert/strict';
import test from 'node:test';

const kept = new Map();
globalThis.location ??= { origin: 'http://localhost' };
globalThis.localStorage ??= { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v), removeItem: (k) => kept.delete(k) };
globalThis.document ??= { addEventListener() {} };
globalThis.addEventListener ??= () => {};
const { valid } = await import('../public/js/shared.js');
const { face, nameOf } = await import('../public/js/profile.js');
const { settings } = await import('../public/js/store.js');

test('un réglage de profil invalide est ignoré', () => {
  assert.equal(valid('profile_name', '  DJ \n Test  '), 'DJ Test');
  assert.equal([...valid('profile_name', '🎧'.repeat(40))].length, 30);
  assert.equal(valid('profile_name', ''), '');
  assert.equal(valid('profile_name', 3), null);
  assert.equal(valid('profile_photo', '/9j/4AAQ'), '/9j/4AAQ');
  assert.equal(valid('profile_photo', '"><script>'), null);
  assert.equal(valid('profile_photo', `/9j/${'A'.repeat(8000)}`), null);
  assert.equal(valid('profile_color', '#B5562B'), '#B5562B');
  assert.equal(valid('profile_color', 'red;x'), null);
});

test('le profil choisi remplace celui de SB’Music, vide il lui rend sa place', () => {
  const me = { name: 'compte', image: 'https://x/a.jpg' };
  assert.equal(nameOf(me), 'compte');
  assert.match(String(face(me)), /^C<img src="https:/);
  settings.set('profile_name', 'zoé');
  settings.set('profile_color', '#B5562B');
  assert.equal(nameOf(null), 'zoé');
  assert.equal(String(face(me)), 'Z');
  settings.set('profile_photo', '/9j/4AAQ');
  assert.match(String(face(me)), /data:image\/jpeg;base64,\/9j\/4AAQ/);
  settings.set('profile_name', '');
  assert.equal(nameOf(me), 'compte');
});
