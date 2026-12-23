// Mêmes valeurs que les tests de pc/src/playlists.rs : une playlist a la même apparence partout.
import assert from 'node:assert/strict';
import test from 'node:test';

globalThis.location ??= { origin: 'http://localhost' };
globalThis.localStorage ??= { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.document ??= { addEventListener() {} };
globalThis.addEventListener ??= () => {};
const { dominant, normal, transitionText, vivid } = await import('../public/js/playlists.js');

test('les réglages incomplets ou inconnus prennent les valeurs de départ, sans rien perdre', () => {
  const s = normal({ cover: { kind: 'hologramme', plus: 1 }, color: 'rouge', transition: 'zoom', transition_secs: 90, futur: true });
  assert.equal(s.cover.kind, 'default');
  assert.equal(s.cover.plus, 1);
  assert.equal(s.color, null);
  assert.equal(s.transition, 'app');
  assert.equal(s.transition_secs, 20);
  assert.equal(s.continue, true);
  assert.equal(s.futur, true);
});

test('couleurs', () => {
  assert.equal(vivid('#B5562B'), '#F1946A');
  // Un peu de rouge vif l'emporte sur beaucoup de gris.
  const px = [];
  for (let i = 0; i < 100; i++) px.push(...(i < 15 ? [200, 40, 40, 255] : [120, 120, 120, 255]));
  assert.match(dominant(px), /^#[89AB].[2-5].[2-5].$/);
  assert.match(dominant([120, 120, 120, 255]), /^#(..)\1\1$/);
});

test('transition affichée sous le nom', () => {
  assert.equal(transitionText(null), '');
  assert.equal(transitionText(normal({ transition: 'dj', transition_secs: 8 })), ' · transition DJ 8 s');
});
