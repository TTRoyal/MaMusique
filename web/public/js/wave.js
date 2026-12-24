// Barre de progression « Vague douce » (specs validées, mêmes valeurs que WaveSeekBar.kt).
import { time, wide } from './ui.js';

const LAYERS = [
  { l: 64, a: 7, alpha: 0.75, period: 2200 },
  { l: 96, a: 10, alpha: 0.45, period: 3400 },
  { l: 140, a: 8, color: '#F2F6FF', alpha: 0.30, period: 4800 },
];
const smooth = (t) => { const c = Math.min(1, Math.max(0, t)); return c * c * (3 - 2 * c); };
const still = matchMedia('(prefers-reduced-motion: reduce)');

/** `get()` rend {position, duration, playing, background, colors}. `colors` : [vague, vague claire, piste].
 *  `knob` : rond à la position, `scale` : agrandissement. Rend une fonction qui arrête la barre. */
export function waveBar(el, { get, onPreview, onSeek, knob = true, scale = () => 1 }) {
  const canvas = el.querySelector('canvas');
  const layer = document.createElement('canvas');
  let clock = 0, last = 0, drag = null, frame = 0, spoken = '', stopped = false;

  function draw(now) {
    if (stopped) return;
    frame = requestAnimationFrame(draw);
    const { position, duration, playing, background, colors = ['#5AB8FF', '#9BE7FF', '#2B4A7A'] } = get();
    if (playing && !still.matches) clock += Math.min(100, now - last);
    last = now;
    // Sur grand écran, le dessin déborde de chaque côté : le pouce n'est jamais retenu au bord (pc.css).
    const out = knob && wide() ? 12 : 0;
    const z = scale(), w = el.clientWidth / z, h = el.clientHeight / z, dpr = (devicePixelRatio || 1) * z;
    if (!w) return;
    for (const c of [canvas, layer]) if (c.width !== Math.round((w + 2 * out) * dpr) || c.height !== Math.round(h * dpr)) { c.width = Math.round((w + 2 * out) * dpr); c.height = Math.round(h * dpr); }
    const base = h - 12;
    const x = w * (drag ?? (duration ? Math.min(1, position / duration) : 0));
    const g = canvas.getContext('2d');
    g.setTransform(dpr, 0, 0, dpr, out * dpr, 0);
    g.clearRect(-out, 0, w + 2 * out, h);
    if (out) { if (x > 2) pcWaves(g, x, base, colors); } else if (x > 2) { waves(layer.getContext('2d'), x, base, w, h, dpr, colors); g.drawImage(layer, 0, 0, w, h); }
    g.lineCap = 'round';
    g.lineWidth = 6;
    for (const [color, to] of [[colors[2], w - 3], [colors[0], Math.min(x, w - 3)]]) {
      if (to < 3) continue;
      g.strokeStyle = color;
      g.beginPath(); g.moveTo(3, base); g.lineTo(to, base); g.stroke();
    }
    if (!knob) return;
    const r = drag === null ? 9 : 11, cx = out ? x : Math.min(w - r, Math.max(r, x));
    if (out) Object.assign(g, { shadowColor: 'rgb(0 0 0 / .4)', shadowBlur: 10 * dpr, shadowOffsetY: 2 * dpr });
    else { g.fillStyle = 'rgb(0 0 0 / .25)'; g.beginPath(); g.arc(cx, base + 2, r + 2, 0, 7); g.fill(); }
    g.fillStyle = background; g.strokeStyle = '#F2F6FF'; g.lineWidth = 2.5;
    g.beginPath(); g.arc(cx, base, r - 1.25, 0, 7); g.fill(); g.shadowColor = 'transparent'; g.stroke();
    const text = `${time(position)} sur ${time(duration)}`;
    if (text !== spoken) {
      spoken = text;
      el.setAttribute('aria-valuetext', text);
      el.setAttribute('aria-valuemax', Math.round(duration));
      el.setAttribute('aria-valuenow', Math.round(position));
    }
  }

  /** Vagues de l'app PC (wave_progress) : hauteur et opacité s'effacent aux deux bouts. */
  function pcWaves(g, end, base, colors) {
    for (const [i, { l, a, color, alpha, period }] of LAYERS.entries()) {
      const shift = ((clock % period) / period) * l;
      const fade = (x) => [smooth(x / 150), smooth((end - x) / 90)];
      const ink = g.createLinearGradient(0, 0, end, 0);
      const n = Math.min(80, Math.ceil(end / 6));
      const [r, v, b] = [1, 3, 5].map((at) => parseInt((color || colors[i]).slice(at, at + 2), 16));
      for (let k = 0; k <= n; k++) { const [s0, s1] = fade((k / n) * end); ink.addColorStop(k / n, `rgb(${r} ${v} ${b} / ${s0 * s1 * alpha})`); }
      g.beginPath();
      g.moveTo(0, base);
      for (let x = 0; ; x += 1) {
        const p = Math.min(x, end), [s0, s1] = fade(p), u = ((p + shift) % l) / l;
        g.lineTo(p, base - 4 * a * u * (1 - u) * s0 * s0 * s1);
        if (p >= end) break;
      }
      g.lineTo(end, base);
      g.fillStyle = ink;
      g.fill();
    }
  }

  function waves(g, end, base, w, h, dpr, colors) {
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    for (const [i, { l, a, color, alpha, period }] of LAYERS.entries()) {
      const shift = ((clock % period) / period) * l;
      g.beginPath();
      g.moveTo(0, base);
      for (let x = 0; ; x += 2) {
        const p = Math.min(x, end);
        const t = ((p + shift) % l) / l;
        g.lineTo(p, base - 4 * a * t * (1 - t) * smooth(p / 140) ** 2 * smooth((end - p) / 56));
        if (p >= end) break;
      }
      g.lineTo(end, base);
      g.globalAlpha = alpha;
      g.fillStyle = color || colors[i];
      g.fill();
    }
    g.globalAlpha = 1;
    // Fondu vers le pouce.
    g.globalCompositeOperation = 'destination-in';
    const fade = g.createLinearGradient(end - 40, 0, end, 0);
    fade.addColorStop(0, '#000');
    fade.addColorStop(1, 'transparent');
    g.fillStyle = fade;
    g.fillRect(0, 0, w, h);
    g.globalCompositeOperation = 'source-over';
  }

  const at = (e) => { const r = el.getBoundingClientRect(); return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)); };
  const on = (type, fn) => el.addEventListener(type, fn);
  on('pointerdown', (e) => {
    if (!get().duration || e.button) return;
    e.stopPropagation();
    el.setPointerCapture(e.pointerId);
    onPreview((drag = at(e)) * get().duration);
  });
  on('pointermove', (e) => { if (drag !== null) onPreview((drag = at(e)) * get().duration); });
  on('pointerup', () => { if (drag === null) return; onSeek(drag * get().duration); drag = null; onPreview(null); });
  on('pointercancel', () => { drag = null; onPreview(null); });
  on('keydown', (e) => {
    const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key];
    if (by) { e.preventDefault(); e.stopPropagation(); onSeek(get().position + by); }
  });
  frame = requestAnimationFrame(draw);
  return () => { stopped = true; cancelAnimationFrame(frame); };
}
