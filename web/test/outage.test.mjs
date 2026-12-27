import assert from 'node:assert/strict';
import { test } from 'node:test';
import { AGAIN, closedMessage, isOutage, lookSb, watcher } from '../public/js/outage.js';

const OK = { net: 'ok', sb: 'ok', ma: 'ok', site: 'ok' };
/** Horloge et réponses choisies par le test. */
function bench(...answers) {
  const b = { t: 0, probes: 0, timers: [], back: [] };
  b.o = watcher(async () => { b.probes++; return { ...OK, ...(answers.length > 1 ? answers.shift() : answers[0]) }; },
    { now: () => b.t, wait: async (ms) => { b.t += ms; }, later: (fn, ms) => b.timers.push([fn, ms]), cancel: () => {} });
  b.o.onChange((back) => b.back.push(...back));
  return b;
}

test('une coupure d’une seconde n’affiche rien', async () => {
  const b = bench({ sb: 'ko' }, {});
  await b.o.report();
  assert.equal(b.probes, 2);
  assert.equal(b.o.any(), false);
  assert.equal(b.timers.length, 0);
});

test('une vraie panne est revérifiée toutes les 30 s, puis on dit ce qui remarche', async () => {
  const b = bench({ sb: 'ko' }, { sb: 'ko' }, { sb: 'ko' }, {});
  await b.o.report();
  assert.equal(b.o.isDown('sb'), true);
  assert.equal(b.o.failed, false);
  assert.equal(b.o.left(), 30);
  assert.equal(b.timers[0][1], AGAIN);
  await b.timers[0][0]();
  assert.equal(b.o.failed, true);
  assert.deepEqual(b.back, []);
  b.o.hidden = true;
  await b.o.check();
  assert.equal(b.o.any(), false);
  assert.equal(b.o.hidden, false);
  assert.deepEqual(b.back, ['sb']);
});

test('sans connexion, personne n’est accusé', async () => {
  const b = bench({ net: 'ko', sb: 'ko', ma: 'ko', site: 'ko' });
  await b.o.report();
  assert.equal(b.o.any(), false);
});

test('plusieurs échecs à la suite ne font qu’une vérification', async () => {
  const b = bench({});
  await Promise.all([b.o.report(), b.o.report(), b.o.report()]);
  await b.o.report();
  assert.equal(b.probes, 1);
  assert.equal(b.timers.length, 1); // revu à la fin du délai, pas oublié
  b.t += 11_000;
  await b.o.report();
  assert.equal(b.probes, 2);
});

test('une erreur de l’API n’est pas une panne', () => {
  assert.deepEqual([200, 401, 404, 429, 500].filter(isOutage), []);
  assert.deepEqual([0, 502, 503, 504, 522].filter(isOutage), [0, 502, 503, 504, 522]);
});

test('fermé au public : le message de SB’Music, sauf pour un compte débloqué', async () => {
  const shut = { status: 503, text: '{"error":"closed","closed":true,"message":"Fermé."}' }, none = { status: 401, text: '' };
  const look = (answer, token) => lookSb(async (t) => answer(t), async () => token);
  assert.deepEqual(await look(() => shut, null), { sb: 'ko', closed: 'Fermé.' });
  assert.deepEqual(await look(() => shut, 'x'), { sb: 'ko', closed: 'Fermé.' });
  assert.deepEqual(await look((t) => (t ? { status: 200, text: '{}' } : shut), 'x'), { sb: 'ok' });
  assert.deepEqual(await look(() => none, 'x'), { sb: 'ok' });
  assert.deepEqual(await look(() => ({ status: 502, text: 'bad' }), 'x'), { sb: 'ko', closed: undefined });
  assert.equal(closedMessage('{"closed":false,"message":"x"}'), undefined);
  assert.equal(closedMessage('{"closed":true}'), 'SB’Music est fermé au public.');
});
