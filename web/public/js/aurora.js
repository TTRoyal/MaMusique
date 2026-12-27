// L'aurore du bilan : le temps écouté heure par heure, un voile de lumière par artiste, au-dessus de l'horizon.
// Même calcul, point par point, que pc/src/aurora.rs, ui/components/Aurora.kt et server/src/aurora.rs.

/** Fond des cases qui montrent une aurore. */
export const NIGHT = '#040716';
/** L'instant des images fixes (cases, image à partager). */
export const STILL = 4;

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
const fract = (x) => x - Math.floor(x);
const hash = (x, y) => { let a = fract(x * 123.34), b = fract(y * 456.21); const d = a * (a + 45.32) + b * (b + 45.32); a += d; b += d; return fract(a * b); };
const noise = (x, y) => {
  const i = Math.floor(x), j = Math.floor(y), u = x - i, v = y - j, s = u * u * (3 - 2 * u), t = v * v * (3 - 2 * v);
  const a = hash(i, j), b = hash(i + 1, j), c = hash(i, j + 1), d = hash(i + 1, j + 1);
  return a + (b - a) * s + (c + (d - c) * s - a - (b - a) * s) * t;
};
const cloud = (x, y) => noise(x, y) * 0.55 + noise(x * 2.1 + 3.7, y * 2.1 + 3.7) * 0.3 + noise(x * 4.3 + 9.1, y * 4.3 + 9.1) * 0.15;
const ramp = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };

// Les trois courbes du voile, calculées une fois : sous l'horizon, au-dessus, et l'éclat final.
const table = (f, to) => Float64Array.from({ length: 513 }, (_, i) => f(i / 512 * to));
const UNDER = table((d) => Math.exp(-d * d / 0.0011), 0.1), OVER = table((z) => Math.exp(-(z ** 1.25) * 1.9), 4), SHINE = table((c) => 1 - Math.exp(-c * 1.55), 6);
// Le dosage « Lignes dans l'aurore » : force du voile, des autres, de la ligne de crête (et sa largeur) et de la lumière sous la crête.
const VEIL = 0.95, OTHERS = 0.4, LINE = 1.008, WIDE = 0.014, BODY = 0.5;
const read = (tab, x, to) => { const p = Math.min(511.999, x / to * 512), i = Math.floor(p); return tab[i] + (tab[i + 1] - tab[i]) * (p - i); };

/**
 * La part de chaque artiste, heure par heure, adoucie : 256 points par couche, l'artiste le plus écouté d'abord.
 * `layers` : celles du serveur, cumulées, de la plus large à la plus étroite (l'heure la plus écoutée vaut 1).
 */
export function veils(layers) {
  return layers.map((l, n) => {
    const own = l.v.map((v, h) => Math.max(0, v - (layers[n + 1]?.v[h] ?? 0)));
    return Float64Array.from({ length: 256 }, (_, i) => {
      const h = i / 256 * 24;
      let v = 0, w = 0;
      for (let j = Math.floor(h) - 3; j <= h + 3; j++) { const g = Math.exp(-(((h - j - 0.5) / 1.15) ** 2)); v += own[(j + 24) % 24] * g; w += g; }
      return Math.min(0.5, v / w);
    });
  }).reverse();
}

/**
 * L'image, en RGBA opaque sur `bg`. `t` : l'instant, en secondes (l'aurore ondule). `x` : l'endroit pointé,
 * de 0 à 1, et `on` sa force, de 0 (rien de pointé) à 1 : la lumière monte là et baisse ailleurs.
 */
export function aurora(layers, w, h, t, x, on, bg) {
  const n = layers.length, data = veils(layers), colors = layers.map((l) => rgb(l.color)).reverse(), back = rgb(bg), out = new Uint8ClampedArray(w * h * 4);
  const base = new Float64Array(n), tall = new Float64Array(n), gain = new Float64Array(n), top = new Float64Array(n), line = new Float64Array(n), body = new Float64Array(n), ratio = w / h, blink = t * 1.3;
  for (let px = 0; px < w; px++) {
    const u = (px + 0.5) / w, near = Math.exp(-(((u - x) / 0.11) ** 2)) * on, dim = 1 - on * 0.42 * (1 - near);
    // Près des bords et du haut, la lumière se fond dans la nuit : jamais de coupure nette.
    const edge = ramp(0, 0.1, u) * ramp(0, 0.1, 1 - u);
    for (let a = 0; a < n; a++) {
      const wave = Math.sin(u * 9 + t * 0.5 + a * 1.9) * 0.5 + Math.sin(u * 21 - t * 0.35 + a) * 0.25;
      const p = Math.min(0.996, Math.max(0.004, u + wave * 0.03 + (a - 1.5) * 0.03)) * 256 - 0.5, i = Math.min(254, Math.max(0, Math.floor(p))), f = Math.min(1, Math.max(0, p - i));
      const v = data[a][i] + (data[a][i + 1] - data[a][i]) * f;
      const fold = u * ratio + Math.sin(u * 13 + t * 0.3 + a * 2) * 0.08 + wave * 0.06, ray = 0.8 + 0.35 * cloud(fold * 16 + a * 5, t * 0.22);
      base[a] = 0.25 + (1.5 - a) * 0.035 + wave * 0.05;
      tall[a] = (0.045 + v * 1.15) * (1 + 0.4 * near) * (0.9125 + 0.15 * ray);
      // « Les autres » (le dernier voile) restent en retrait, pour laisser voir les artistes.
      const lit = (1 + 0.6 * near) * dim * edge * (a === n - 1 && n > 1 ? OTHERS : 1);
      gain[a] = (0.3 + v * 2.3) * ray * lit * VEIL;
      // La crête de chaque artiste : une ligne douce en haut de son voile, et sa lumière en dessous.
      const s = a === n - 1 && n > 1 ? 0 : ramp(0.004, 0.05, v * lit);
      top[a] = tall[a] * 0.78;
      line[a] = s * (0.7 + v * lit * 3) * LINE;
      body[a] = s * (0.6 + v * lit * 1.6) * (0.7 + 0.3 * ray) * BODY;
    }
    const sx = u * ratio * 46, si = Math.floor(sx), sf = sx - si;
    for (let py = 0; py < h; py++) {
      const q = (h - py - 0.5) / h, lid = ramp(0, 0.28, 1 - q);
      let red = 0, green = 0, blue = 0;
      for (let a = 0; a < n; a++) {
        const d = q - base[a], c = colors[a], e = (d - top[a]) / WIDE;
        let m = (d < 0 ? read(UNDER, -d, 0.1) : read(OVER, d / tall[a], 4)) * gain[a] * lid;
        if (line[a] > 0) {
          if (e > -3 && e < 3) m += line[a] * Math.exp(-e * e);
          if (d > -0.01 && d < top[a]) m += body[a] * (0.12 + 0.75 * (Math.max(0, d) / top[a]) ** 2.2);
        }
        red += c[0] * m; green += c[1] * m; blue += c[2] * m;
      }
      if (q > 0.35) {
        const sy = q * 46, sj = Math.floor(sy), r = hash(si, sj);
        if (r >= 0.9) {
          const dx = sf - hash(si + 7, sj + 7) * 0.7 - 0.15, dy = sy - sj - hash(si + 13, sj + 13) * 0.7 - 0.15;
          const s = (1 - ramp(0, 0.075, Math.sqrt(dx * dx + dy * dy))) * (0.35 + 0.45 * Math.sin(blink + r * 90)) * ramp(0.35, 0.9, q) * 0.6;
          red += 0.8 * s; green += 0.88 * s; blue += s;
        }
      }
      const at = (py * w + px) * 4;
      out[at] = (back[0] + read(SHINE, red, 6) * (1 - back[0])) * 255;
      out[at + 1] = (back[1] + read(SHINE, green, 6) * (1 - back[1])) * 255;
      out[at + 2] = (back[2] + read(SHINE, blue, 6) * (1 - back[2])) * 255;
      out[at + 3] = 255;
    }
  }
  return out;
}

/** « 1 h 24 », « 38 min ». */
export function span(secs) {
  const m = Math.round(secs / 60);
  return m < 60 ? `${m}\u00a0min` : `${Math.floor(m / 60)}\u00a0h${m % 60 ? `\u00a0${String(m % 60).padStart(2, '0')}` : ''}`;
}

/** Secondes d'une couche à une heure (`hour` nul : sur toute la période). Les couches sont cumulées. */
export function share(layers, i, hour) {
  const at = (h) => (layers[i].v[h] - (layers[i + 1]?.v[h] ?? 0)) * (layers[i].max ?? 0);
  return hour == null ? layers[i].v.reduce((s, _, h) => s + at(h), 0) : at(hour);
}
/**
 * Ce qu'on lit en grand au-dessus de l'aurore : le total, ou l'heure pointée et l'artiste qui y domine.
 * Sans `max` (ancien serveur), pas de durée.
 */
export function told(layers, hour) {
  const max = layers[0].max;
  if (hour == null) return [max ? span(layers[0].v.reduce((a, b) => a + b, 0) * max) : '', max ? 'au total' : ''];
  const secs = layers[0].v[hour] * (max ?? 0);
  const own = (i) => layers[i].v[hour] - (layers[i + 1]?.v[hour] ?? 0);
  let lead = 0;
  for (let i = 1; i < layers.length; i++) if (own(i) > (lead ? own(lead) : 0)) lead = i;
  // L'aurore d'une année : le serveur donne le nom de chaque tranche (« du 14 au 31 décembre »).
  const when = layers[0].slots?.[hour] ?? `de ${hour}\u00a0h à ${(hour + 1) % 24}\u00a0h`;
  return [!max ? '' : secs < 30 ? 'Silence' : span(secs), `${when}${lead ? `, surtout ${layers[lead].name}` : ''}`];
}
/** L'heure la plus écoutée. */
export const best = (layers) => layers[0].v.indexOf(Math.max(...layers[0].v));
