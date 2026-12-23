import assert from 'node:assert/strict';
import test from 'node:test';
import { SR, analyze, plan, render } from '../public/js/dj.js';

/** Un morceau tout simple : grosse caisse à chaque temps, caisse claire, accord ; il baisse sur la fin. */
function song(bpm, root, secs, fade) {
  const pcm = new Int16Array(secs * SR * 2), beat = (60 / bpm) * SR;
  let noise = 1;
  for (let i = 0; i < pcm.length / 2; i++) {
    const n = Math.floor(i / beat), t = (i - n * beat) / SR, s = i / SR;
    noise = (Math.imul(noise, 1103515245) + 12345) >>> 0;
    let x = 0.5 * Math.sin(2 * Math.PI * 55 * t) * Math.exp(-t * 14);
    if (n % 2) x += 0.2 * (noise / 2 ** 31 - 1) * Math.exp(-t * 25);
    for (const k of [1, 1.2599, 1.4983]) x += 0.06 * Math.sin(2 * Math.PI * root * k * s) * (n % 16 < 8 ? 1 : 0.7);
    x *= Math.min(1, (secs - s) / fade);
    pcm[i * 2] = pcm[i * 2 + 1] = x * 30_000;
  }
  return pcm;
}

test('chaque geste part avant la baisse et se raccorde sans trou aux deux titres', () => {
  const a = song(120, 220, 70, 15), b = song(122, 220, 50, 0.1);
  const from = analyze(a), to = analyze(b), seen = new Set();
  for (let turn = 0; turn < 8; turn++) {
    const p = plan(from, to, true, 16, turn, 20);
    if (seen.has(p.gesture)) continue;
    seen.add(p.gesture);
    assert.notEqual(p.gesture, 'fade');
    assert.ok(p.start + p.drop <= 57, `${p.gesture} : le titre suivant tombe à ${p.start + p.drop} s`);
    const m = render(p, a, 0, b), start = Math.floor(p.start * SR) * 2, end = Math.round(m.bEnd * SR) * 2, size = m.pcm.length;
    for (let i = 0; i < 20; i++) {
      assert.ok(Math.abs(m.pcm[i] - a[start + i]) < 1500, `${p.gesture} : début`);
      assert.ok(Math.abs(m.pcm[size - 20 + i] - b[end - 20 + i]) < 1500, `${p.gesture} : fin`);
    }
  }
  assert.ok(seen.size >= 4, [...seen].join());
});
