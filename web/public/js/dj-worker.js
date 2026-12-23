// Calculs du mode DJ, hors du fil de l'interface : un mix se fabrique sans figer l'écran.
import { SR, analyze, plan, render } from './dj.js';

/** Son des derniers titres analysés : celui en cours et le suivant. */
const sounds = new Map();

const answers = {
  /** `left`, `right` : son décodé à 48 kHz. */
  analyze({ id, left, right }) {
    const pcm = new Int16Array(left.length * 2);
    for (let i = 0; i < left.length; i++) {
      pcm[i * 2] = Math.max(-32_768, Math.min(32_767, Math.round(left[i] * 32_768)));
      pcm[i * 2 + 1] = Math.max(-32_768, Math.min(32_767, Math.round(right[i] * 32_768)));
    }
    sounds.delete(id);
    sounds.set(id, { pcm, info: analyze(pcm) });
    while (sounds.size > 2) sounds.delete(sounds.keys().next().value);
    return { ok: !!sounds.get(id).info };
  },
  plan: ({ from, to, dj, secs, turn, after }) => {
    const a = sounds.get(from)?.info, b = sounds.get(to)?.info;
    return a && b ? plan(a, b, dj, secs, turn, after) : null;
  },
  /** Le mix, précédé de `lead` s du titre en cours et suivi de `rest` s du suivant, en WAV. */
  mix({ from, to, plan: p, lead, rest }) {
    const a = sounds.get(from)?.pcm, b = sounds.get(to)?.pcm;
    if (!a || !b) return null;
    const m = render(p, a, 0, b);
    const start = Math.floor(p.start * SR), end = Math.round(m.bEnd * SR);
    const before = a.subarray((start - lead * SR) * 2, start * 2), after = b.subarray(end * 2, (end + rest * SR) * 2);
    const size = (before.length + m.pcm.length + after.length) * 2;
    const wav = new ArrayBuffer(44 + size), v = new DataView(wav);
    const text = (at, s) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
    text(0, 'RIFF'); v.setUint32(4, 36 + size, true); text(8, 'WAVEfmt ');
    v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 2, true);
    v.setUint32(24, SR, true); v.setUint32(28, SR * 4, true); v.setUint16(32, 4, true); v.setUint16(34, 16, true);
    text(36, 'data'); v.setUint32(40, size, true);
    const out = new Int16Array(wav, 44);
    out.set(before);
    out.set(m.pcm, before.length);
    out.set(after, before.length + m.pcm.length);
    return { wav, length: m.pcm.length / 2 / SR, bDrop: m.bDrop, bEnd: m.bEnd };
  },
};

onmessage = ({ data: { n, what, ...args } }) => {
  try {
    const r = answers[what](args);
    postMessage({ n, r }, r?.wav ? [r.wav] : []);
  } catch (e) { postMessage({ n, error: String(e) }); }
};
