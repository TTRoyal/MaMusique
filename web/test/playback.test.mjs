import assert from 'node:assert/strict';
import test from 'node:test';
import { expect, pack, parse, pick, positionOf } from '../public/js/playback.js';

const t = (id, extra) => ({ id, title: id, artist: 'x', duration: 60, ...extra });
const line = ({ id, title, artist, duration }) => ({ id, title, artist, duration });
const ids = (s) => s.queue.map((x) => x.id).join('');

test('lit le lecteur d’un autre appareil', () => {
  const v = { playing: true, position: 10, repeat: 'one', index: 7, track: t('b'), queue: [t('a'), t('b', { auto: true })] };
  const s = parse(v, 5000, 100_000);
  assert.equal(positionOf(s, 100_000), 15);
  assert.equal(positionOf(s, 900_000), 60); // jamais au-delà de la fin
  assert.deepEqual([s.index, s.queue.length, s.queue[1].auto, s.repeat], [1, 2, true, 'one']); // index faux : retrouvé
  assert.equal(parse(null), null);
});

test('l’appareil montré suit le choix', () => {
  const now = 1e9;
  const d = (id, online, playing, used, party = null) => ({ id, online, party, state: { track: t('a'), playing, used } });
  const list = [d('salon', true, false, now - 1000), d('tel', true, true, now), d('off', false, false, now)];
  const who = (choice, playing = false, used = 0, l = list) => pick(choice, l, playing, used, now)?.id ?? null;
  assert.equal(who(null), 'tel');
  assert.equal(who(null, true), null); // on écoute déjà ici
  assert.equal(who('here'), null);
  assert.equal(who('salon', true), 'salon');
  assert.equal(who('off'), null); // éteint : retour ici
  assert.equal(who(null, false, 0, [d('tel', true, false, now - 601_000)]), null); // en pause depuis longtemps
  assert.equal(who(null, false, now, [list[0]]), null); // ici a servi plus récemment
  assert.equal(who(null, false, 0, [...list, d('hote', true, false, 1, { code: 'A' })]), 'hote');
});

test('montre l’effet d’une commande', () => {
  const s = parse({ playing: true, position: 1, index: 1, track: t('b'), queue: ['a', 'b', 'c', 'd'].map((x) => t(x)) }, 0, 0);
  assert.equal(expect(s, { action: 'next' }, 0).track.id, 'c');
  assert.equal(expect(s, { action: 'previous' }, 0).track.id, 'a');
  assert.equal(expect(s, { action: 'previous' }, 9000).track.id, 'b');
  const paused = expect(s, { action: 'pause' }, 4000);
  assert.deepEqual([paused.playing, positionOf(paused, 99_000)], [false, 5]);
  assert.equal(ids(expect(s, { action: 'party_move', id: 'd', before: 'c' }, 0)), 'abdc');
  assert.equal(ids(expect(s, { action: 'party_remove', id: 'c' }, 0)), 'abd');
});

test('une longue file tient dans la limite du serveur', () => {
  const queue = Array.from({ length: 900 }, (_, i) => t(`t${i}`, { title: 'é'.repeat(300) }));
  const v = pack({ queue, index: 400, playing: true, position: 3 }, line);
  assert.ok(new TextEncoder().encode(JSON.stringify(v)).length < 64 * 1024);
  assert.equal(v.queue[v.index].id, 't400');
  assert.equal(parse(v).track.id, 't400');
  assert.equal(pack({ queue: [], index: 0 }, line).track, null);
});
