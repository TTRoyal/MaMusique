import test from 'node:test';
import assert from 'node:assert/strict';
import { commitNotes, releaseNotes } from '../../.github/notes.mjs';
import { versionNotes } from '../public/js/notes.js';

test('les lignes « Note » remplacent le titre du commit', () => {
  const c = commitNotes({ title: 'Refonte (#30)', files: ['app/a.kt', 'pc/b.rs'], body: 'Détails.\n\nNote : liste dépliante des nouveautés.\nNote Android : fenêtre retirée\n* Note PC et site : autre chose\n' });
  assert.deepEqual(c, { Android: ['Liste dépliante des nouveautés', 'Fenêtre retirée'], PC: ['Liste dépliante des nouveautés', 'Autre chose'], Web: ['Liste dépliante des nouveautés', 'Autre chose'] });
});

test('sans ligne « Note », le titre va aux appareils touchés', () => {
  assert.deepEqual(commitNotes({ title: 'Android : app allégée (#24)', files: ['app/a', 'pc/b'] }), { Android: ['App allégée'], PC: [], Web: [] });
  assert.deepEqual(commitNotes({ title: 'Bilan : le mois', files: ['web/public/a.js'] }), { Android: [], PC: [], Web: ['Bilan : le mois'] });
  assert.deepEqual(commitNotes({ title: 'Serveur : tests', files: ['web/server.mjs'] }), { Android: [], PC: [], Web: [] });
  assert.deepEqual(commitNotes({ title: 'Essai', files: ['web/test/a.mjs', 'web/README.md'] }).Web, []);
});

test('les sorties précédentes suivent, sans celles où rien n’a changé', () => {
  const one = releaseNotes([{ title: 'PC : un', files: ['pc/a'] }], { build: 9, body: '## PC\n• Améliorations et corrections.\n' });
  const two = releaseNotes([{ title: 'Android : deux', files: ['app/a'] }], { build: 10, body: one });
  const three = releaseNotes([{ title: 'PC : trois', files: ['pc/a'] }], { build: 11, body: two });
  assert.equal(three, '## Android\nRien de nouveau sur Android dans cette version.\n\n### Version 11\n• Deux\n\n## PC\n• Trois\n\n### Version 10\n• Un\n\n## Web\nRien de nouveau sur le site dans cette version.\n');
});

test('le site montre chaque version avec ses phrases', () => {
  assert.deepEqual(versionNotes('• Trois\n• Quatre\n\n### Version 10\n• Un'), [{ title: '', lines: ['Trois', 'Quatre'] }, { title: 'Version 10', lines: ['Un'] }]);
  assert.deepEqual(versionNotes('Rien de nouveau.'), [{ title: '', lines: ['Rien de nouveau.'] }]);
  assert.deepEqual(versionNotes(''), []);
});
