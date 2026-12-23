import test from 'node:test';
import assert from 'node:assert/strict';
import { recentTracks } from '../public/js/normalize.js';

const t = (id) => ({ id, title: id });
const heard = (id, at, played) => ({ track: t(id), at, played });
const ids = (l) => l.map((x) => x.id);

// Même jeu de données que `other_devices_are_included` dans pc/src/player/history.rs.
test('écoutes récentes : celles des autres appareils comptent, sans doublon', () => {
  const started = [{ track: t('en cours'), at: 1_000_000 }, { track: t('a'), at: 500_000 }];
  const listens = [heard('a', 600_000, 100), heard('téléphone', 900_000, 100), heard('avant', 1_002_000, 150), heard('a', 950_000, 10)];
  assert.deepEqual(ids(recentTracks(started, listens)), ['en cours', 'a', 'avant', 'téléphone']);
});

test('écoutes récentes : la liste reste courte', () => {
  const many = Array.from({ length: 300 }, (_, i) => heard(`t${i}`, i * 1000, 0));
  assert.equal(recentTracks([], many).length, 100);
  assert.equal(recentTracks([], many)[0].id, 't299');
});
