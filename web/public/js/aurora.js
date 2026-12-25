// L'aurore du bilan : le temps écouté heure par heure, une bande de lumière par artiste.
// Même calcul, point par point, que pc/src/aurora.rs, ui/components/Aurora.kt et server/src/aurora.rs.

/** Hauteur de l'heure la plus écoutée, en part de la hauteur de l'image : le reste est pour la lueur. */
export const PEAK = 0.84;
/** Fond des cases qui montrent une aurore. */
export const NIGHT = '#0A1330';

/** Courbe douce qui passe par chaque heure sans la dépasser (cubique monotone, minuit rejoint 23 h). */
export function smooth(v) {
  const d = v.map((x, i) => v[(i + 1) % 24] - x);
  const m = v.map((_, i) => { const a = d[(i + 23) % 24], b = d[i]; return a * b <= 0 ? 0 : 2 * a * b / (a + b); });
  return (u) => {
    const x = ((u * 24 - 0.5) % 24 + 24) % 24, i = Math.floor(x) % 24, t = x - Math.floor(x), j = (i + 1) % 24, a = t * t, b = a * t;
    return Math.max(0, (2 * b - 3 * a + 1) * v[i] + (b - 2 * a + t) * m[i] + (3 * a - 2 * b) * v[j] + (b - a) * m[j]);
  };
}

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
const fract = (x) => x - Math.floor(x);
const hash = (n) => fract(Math.sin(n * 127.1) * 43758.5453);
const noise = (x) => { const i = Math.floor(x), f = x - i, s = f * f * (3 - 2 * f); return hash(i) + (hash(i + 1) - hash(i)) * s; };
const step = (t) => { const x = Math.min(1, Math.max(0, (t + 0.6) / 1.2)); return x * x * (3 - 2 * x); };

/**
 * L'image, en RGBA opaque sur `bg`. `layers` : celles du serveur, de la plus large à la plus étroite
 * (valeurs cumulées, l'heure la plus écoutée vaut 1). `k` : points de l'image par point d'écran.
 */
export function aurora(layers, w, h, k, bg) {
  const n = layers.length, curves = layers.map((l) => smooth(l.v)).reverse(), colors = layers.map((l) => rgb(l.color)).reverse();
  const back = rgb(bg), out = new Uint8ClampedArray(w * h * 4), px = h * PEAK, c = new Float64Array(n);
  for (let i = 0; i < out.length; i += 4) { out[i] = back[0] * 255; out[i + 1] = back[1] * 255; out[i + 2] = back[2] * 255; out[i + 3] = 255; }
  if (!n) return out;
  const glow = colors[n - 1].map((v) => v + (1 - v) * 0.15);
  for (let x = 0; x < w; x++) {
    const u = (x + 0.5) / w, r = x / (437.5 * k);
    const rays = 0.5 * noise(r * 46) + 0.32 * noise(r * 110) + 0.18 * noise(r * 230);
    for (let i = 0; i < n; i++) c[i] = Math.max(curves[i](u), i ? c[i - 1] : 0);
    const top = c[n - 1];
    if (top < 0.004) continue;
    const slope = (curves[n - 1](u + 1.5 / w) - top) * px / 1.5, lean = 1 / Math.sqrt(1 + slope * slope);
    const rows = Math.min(h, Math.ceil(top * px + 64 * k));
    for (let j = 0; j < rows; j++) {
      const y = j + 0.5;
      let a = 0, red = 0, green = 0, blue = 0, cover = 0;
      for (let i = 0; i < n; i++) {
        const b = c[i];
        if ((b - a) * px > 0.4) {
          const low = (y - a * px) * lean, high = (b * px - y) * lean, m = step(low - (i ? 0.9 * k : 0)) * step(high);
          if (m > 0) {
            const t = Math.min(1, Math.max(0, (y / px - a) / (b - a))), up = Math.max(high, 0);
            const body = 0.46 + 0.42 * t * t + 0.42 * (rays - 0.35) * (0.35 + 0.65 * t);
            const rim = Math.exp(-up / (1.6 * k)) * 0.75 + Math.exp(-up / (7 * k)) * 0.28, p = colors[i];
            red += (p[0] * body + (p[0] + (1 - p[0]) * 0.28) * rim) * m;
            green += (p[1] * body + (p[1] + (1 - p[1]) * 0.28) * rim) * m;
            blue += (p[2] * body + (p[2] + (1 - p[2]) * 0.28) * rim) * m;
            cover += m;
          }
        }
        a = b;
      }
      const o = (y - top * px) * lean, halo = o > 0 ? Math.exp(-o / (9 * k)) * 0.26 * (0.5 + rays) : 0;
      const mix = Math.min(1, cover), div = Math.max(1, cover), at = ((h - 1 - j) * w + x) * 4;
      out[at] = (back[0] + (red / div - back[0]) * mix + glow[0] * halo) * 255;
      out[at + 1] = (back[1] + (green / div - back[1]) * mix + glow[1] * halo) * 255;
      out[at + 2] = (back[2] + (blue / div - back[2]) * mix + glow[2] * halo) * 255;
    }
  }
  return out;
}

/** « 1 h 24 », « 38 min ». */
export function span(secs) {
  const m = Math.round(secs / 60);
  return m < 60 ? `${m}\u00a0min` : `${Math.floor(m / 60)}\u00a0h${m % 60 ? `\u00a0${String(m % 60).padStart(2, '0')}` : ''}`;
}

/** Les repères de l'échelle, en secondes, pour une heure la plus écoutée de `max` secondes : deux ou trois lignes rondes. */
export function ticks(max) {
  const size = [5, 10, 15, 30, 60, 120, 180, 360, 720, 1440, 2880].map((m) => m * 60).find((s) => max / s < 3.5) ?? 5760 * 60;
  const out = [];
  for (let s = size; s <= max; s += size) out.push(s);
  return out;
}

/** Secondes d'une couche à une heure (`hour` nul : sur toute la période). Les couches sont cumulées. */
export function share(layers, i, hour) {
  const at = (h) => (layers[i].v[h] - (layers[i + 1]?.v[h] ?? 0)) * (layers[i].max ?? 0);
  return hour == null ? layers[i].v.reduce((s, _, h) => s + at(h), 0) : at(hour);
}
/** L'heure la plus écoutée. */
export const best = (layers) => layers[0].v.indexOf(Math.max(...layers[0].v));
