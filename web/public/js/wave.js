// Barre de progression « Vague douce » (specs validées, mêmes valeurs que WaveSeekBar.kt).
import { time } from './ui.js';

const LAYERS = [
  { l: 64, a: 7, color: '#5AB8FF', alpha: 0.75, period: 2200 },
  { l: 96, a: 10, color: '#9BE7FF', alpha: 0.45, period: 3400 },
  { l: 140, a: 8, color: '#F2F6FF', alpha: 0.30, period: 4800 },
];
const smooth = (t) => { const c = Math.min(1, Math.max(0, t)); return c * c * (3 - 2 * c); };
const still = matchMedia('(prefers-reduced-motion: reduce)');

/** `get()` rend {position, duration, playing, background}. `knob` : rond à la position, `scale` : agrandissement.
 *  Rend une fonction qui arrête la barre. */
export function waveBar(el, { get, onPreview, onSeek, knob = true, scale = () => 1 }) {
  const canvas = el.querySelector('canvas');
  const layer = document.createElement('canvas');
  let clock = 0, last = 0, drag = null, frame = 0, spoken = '', stopped = false;

  function draw(now) {
    if (stopped) return;
    frame = requestAnimationFrame(draw);
    const { position, duration, playing, background } = get();
    if (playing && !still.matches) clock += Math.min(100, now - last);
    last = now;
    const z = scale(), w = el.clientWidth / z, h = el.clientHeight / z, dpr = (devicePixelRatio || 1) * z;
    if (!w) return;
    for (const c of [canvas, layer]) if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
    const base = h - 12;
    const x = w * (drag ?? (duration ? Math.min(1, position / duration) : 0));
    const g = canvas.getContext('2d');
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    if (x > 2) { waves(layer.getContext('2d'), x, base, w, h, dpr); g.drawImage(layer, 0, 0, w, h); }
    g.lineCap = 'round';
    g.lineWidth = 6;
    for (const [color, to] of [['#2B4A7A', w - 3], ['#5AB8FF', Math.min(x, w - 3)]]) {
      if (to < 3) continue;
      g.strokeStyle = color;
      g.beginPath(); g.moveTo(3, base); g.lineTo(to, base); g.stroke();
    }
    if (!knob) return;
    const r = drag === null ? 9 : 11, cx = Math.min(w - r, Math.max(r, x));
    g.fillStyle = 'rgb(0 0 0 / .25)';
    g.beginPath(); g.arc(cx, base + 2, r + 2, 0, 7); g.fill();
    g.fillStyle = background; g.strokeStyle = '#F2F6FF'; g.lineWidth = 2.5;
    g.beginPath(); g.arc(cx, base, r - 1.25, 0, 7); g.fill(); g.stroke();
    const text = `${time(position)} sur ${time(duration)}`;
    if (text !== spoken) {
      spoken = text;
      el.setAttribute('aria-valuetext', text);
      el.setAttribute('aria-valuemax', Math.round(duration));
      el.setAttribute('aria-valuenow', Math.round(position));
    }
  }

  function waves(g, end, base, w, h, dpr) {
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    for (const { l, a, color, alpha, period } of LAYERS) {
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
      g.fillStyle = color;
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
