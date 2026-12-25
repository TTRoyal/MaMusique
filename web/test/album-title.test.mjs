import test from 'node:test';
import assert from 'node:assert/strict';
import { album, albumTitle, track, UNNAMED_ALBUM } from '../public/js/normalize.js';

test('un titre vide compte comme absent', () => {
  assert.equal(album({ id: 'a', title: '', name: 'GAUCHE DROITE' }).title, 'GAUCHE DROITE');
  assert.equal(album({ id: 'a', title: ' ' }).title, UNNAMED_ALBUM);
  assert.equal(track({ id: 't', title: 'GAUCHE DROITE', album: '' }).album, null);
  assert.equal(track({ id: 't', title: 'GAUCHE DROITE', album: { id: 'a', title: '' } }).album, null);
});

test('un album sans nom garde le titre déjà affiché', () => {
  const one = [{ title: 'GAUCHE DROITE' }];
  assert.equal(albumTitle('Pandemonium', 'Autre', one), 'Pandemonium');
  assert.equal(albumTitle(UNNAMED_ALBUM, 'Connu', one), 'Connu');
  assert.equal(albumTitle(UNNAMED_ALBUM, '', one), 'GAUCHE DROITE');
  assert.equal(albumTitle(UNNAMED_ALBUM, undefined, []), UNNAMED_ALBUM);
});
