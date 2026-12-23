// L'animation du mode DJ : deux platines qui suivent exactement ce que fait le son (scratch,
// rembobinage, boucles…), à la place de la pochette. Même dessin que pc/src/ui/decks.rs.
import { LABELS, platters, scratchLevel, smooth } from './dj.js';
import * as player from './deck.js';
import { $, tile } from './ui.js';

/** 33 tours par minute. */
const TURNS = 33.333 / 60, TAU = 2 * Math.PI;
const BG = '#0B1018', SURFACE2 = '#22304A', TEXT = '#F2F6FF', SOFT = '#C3D3EE';
const calm = matchMedia('(prefers-reduced-motion: reduce)');

/** Où dessiner : la pochette du lecteur, celle du panneau « En cours », celle de la barre. */
const places = [['#full .pic .art', scene], ['#now .art.fill', scene], ['.bar .art', mini]]
  .map(([where, draw]) => ({ where, draw, canvas: Object.assign(document.createElement('canvas'), { className: 'decks' }) }));
let frame = 0;

export function mount() {
  places.forEach((p) => p.canvas.setAttribute('aria-hidden', 'true'));
  player.subscribe(() => { if (!frame && player.mixing()) frame = requestAnimationFrame(draw); });
}

function draw() {
  frame = player.mixing() ? requestAnimationFrame(draw) : 0;
  const v = player.mixView();
  const accent = v && getComputedStyle(document.body).getPropertyValue('--accent').trim();
  for (const p of places) {
    const host = v && $(p.where), size = host ? host.clientWidth : 0;
    if (!size) { p.canvas.remove(); continue; }
    if (p.canvas.parentNode !== host) host.append(p.canvas);
    const px = Math.round(size * Math.min(2, devicePixelRatio));
    if (p.canvas.width !== px) p.canvas.width = p.canvas.height = px;
    const g = p.canvas.getContext('2d');
    g.setTransform(px / size, 0, 0, px / size, 0, 0);
    g.clearRect(0, 0, size, size);
    // Apparaît et disparaît en douceur autour du mix.
    p.canvas.style.opacity = smooth(0, 0.4, v.at) * (1 - smooth(v.end - 0.6, v.end, v.at));
    p.draw(g, size, v, accent);
  }
}

const pulseAt = (v) => Math.exp(-((v.at / v.plan.beat) % 1) * 4);

/** Fader : 0 = titre sortant, 1 = titre suivant. */
function fader({ plan: p, at }) {
  if (p.gesture === 'blend') return 0.5 * smooth(0, p.drop * 0.6, at) + 0.5 * smooth(p.drop, p.over, at);
  // Le fader claque à chaque coup de scratch.
  if (p.gesture === 'scratch' && at < p.drop) return 0.5 * scratchLevel(p, at);
  return smooth(p.drop - 0.12, p.drop, at);
}

function scene(g, s, v, accent) {
  const { plan } = v, since = v.at - plan.drop, pulse = pulseAt(v), f = fader(v);
  g.fillStyle = BG;
  g.fillRect(0, 0, s, s);
  // Un éclair quand le titre suivant tombe.
  if (since >= 0 && !calm.matches) {
    g.globalAlpha = 0.35 * Math.exp(-since * 3);
    g.fillStyle = accent;
    g.fillRect(0, 0, s, s);
    g.globalAlpha = 1;
  }
  const small = Math.max(10, s * 0.034);
  g.textAlign = 'center';
  g.textBaseline = 'middle';
  write(g, 'Mode DJ', s / 2, s * 0.085, `700 ${small}px Manrope, sans-serif`, SOFT);
  write(g, LABELS[plan.gesture], s / 2, s * 0.155, `800 ${Math.max(17, s * 0.072)}px Manrope, sans-serif`, TEXT);

  const [a, b] = platters(plan, v.at), r = s * 0.205, y = s * 0.46;
  for (const [x, track, turn, on] of [[s * 0.265, v.from, a, 1 - f], [s * 0.735, v.to, b, f]]) {
    // Halo au rythme de la musique, sur la platine qu'on entend.
    g.globalAlpha = 0.15 + 0.85 * on;
    ring(g, x, y, r * (1.05 + 0.05 * pulse * on), s * 0.012 * (0.35 + on), accent);
    g.globalAlpha = 1;
    disc(g, track, x, y, r, turn, 0.45 + 0.55 * on);
    arm(g, x, y, r, s, x > s / 2 ? 1 : -1, on);
    write(g, track.title, x, y + r + s * 0.055 + small * 0.7, `700 ${small * 1.15}px Manrope, sans-serif`, TEXT, s * 0.42);
  }

  const x0 = s * 0.3, w = s * 0.4, fy = s * 0.855, kx = x0 + w * f;
  box(g, x0, fy - s * 0.006, w, s * 0.012, 3, SURFACE2);
  box(g, kx - s * 0.018, fy - s * 0.0375, s * 0.036, s * 0.075, Math.max(2, s * 0.01), TEXT);
  line(g, kx, fy - s * 0.0235, kx, fy + s * 0.0235, Math.max(1, s * 0.006), accent);

  // Les quatre temps de la mesure ; le titre suivant tombe toujours sur le premier.
  const beat = ((Math.floor(since / plan.beat) % 4) + 4) % 4;
  for (let i = 0; i < 4; i++) {
    const lit = i === beat;
    dot(g, s * (0.5 + (i - 1.5) * 0.045), s * 0.945, s * (lit ? 0.011 + 0.004 * pulse : 0.009), lit ? accent : SURFACE2);
  }
}

/** Petite platine de la barre du bas. */
function mini(g, s, v, accent) {
  const [a, b] = platters(v.plan, v.at), before = v.at < v.plan.drop, r = s / 2;
  g.fillStyle = BG;
  g.fillRect(0, 0, s, s);
  disc(g, before ? v.from : v.to, r, r, r - 3.5, before ? a : b, 1);
  g.globalAlpha = 0.35 + 0.65 * pulseAt(v);
  ring(g, r, r, r - 1.5, 1.5, accent);
  g.globalAlpha = 1;
}

const pictures = new Map();
function picture(url) {
  if (!url) return null;
  if (!pictures.has(url)) {
    if (pictures.size > 5) pictures.delete(pictures.keys().next().value);
    pictures.set(url, Object.assign(new Image(), { src: url }));
  }
  const img = pictures.get(url);
  return img.complete && img.naturalWidth ? img : null;
}

/** Un vinyle, avec la pochette comme étiquette. `secs` : position du disque. */
function disc(g, t, x, y, r, secs, light) {
  const turn = ((secs * TURNS) % 1) * TAU;
  dot(g, x, y, r, '#05070B');
  for (const k of [0.94, 0.86, 0.78, 0.7, 0.62]) ring(g, x, y, r * k, 1, 'rgb(255 255 255 / .055)');
  // Deux reflets fixes à la lumière, un repère qui tourne : on voit bien le disque bouger.
  for (const at of [0.6, 0.6 + Math.PI]) wedge(g, x, y, r * 0.55, r * 0.97, at, 0.28, 'rgb(255 255 255 / .06)');
  wedge(g, x, y, r * 0.6, r * 0.95, turn, 0.035, 'rgb(255 255 255 / .47)');
  const label = r * 0.53, img = picture(t.thumbnail);
  g.save();
  g.beginPath();
  g.arc(x, y, label, 0, TAU);
  g.clip();
  g.translate(x, y);
  g.rotate(turn);
  if (img) {
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    g.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, -label, -label, label * 2, label * 2);
  } else {
    g.fillStyle = tile(t.album_id || t.id);
    g.fillRect(-label, -label, label * 2, label * 2);
    dot(g, label * 0.5, 0, label * 0.12, TEXT);
  }
  g.fillStyle = `rgb(0 0 0 / ${1 - light})`;
  g.fillRect(-label, -label, label * 2, label * 2);
  g.restore();
  dot(g, x, y, Math.max(1.5, r * 0.035), BG);
}

/** Bras de lecture : posé sur la platine qu'on entend, relevé sur l'autre. */
function arm(g, x, y, r, s, side, on) {
  const px = x + side * r * 0.98, py = y - r * 0.98, k = Math.sqrt(Math.max(0, on));
  let dx = side * (0.12 - 0.54 * k), dy = 1 - 0.1 * k;
  const n = Math.hypot(dx, dy);
  dx /= n; dy /= n;
  const tx = px + dx * r * 1.05, ty = py + dy * r * 1.05;
  line(g, px, py, tx, ty, Math.max(1.5, s * 0.009), SOFT);
  line(g, tx - dx * r * 0.16, ty - dy * r * 0.16, tx, ty, Math.max(3, s * 0.02), SOFT);
  dot(g, px, py, Math.max(3, s * 0.022), SURFACE2);
  dot(g, px, py, Math.max(1.5, s * 0.01), SOFT);
}

function write(g, text, x, y, font, color, max = Infinity) {
  g.font = font;
  g.fillStyle = color;
  if (g.measureText(text).width > max) {
    while (text && g.measureText(`${text}…`).width > max) text = text.slice(0, -1);
    text = `${text.trimEnd()}…`;
  }
  g.fillText(text, x, y);
}
function dot(g, x, y, r, color) { g.beginPath(); g.arc(x, y, r, 0, TAU); g.fillStyle = color; g.fill(); }
function ring(g, x, y, r, width, color) { g.beginPath(); g.arc(x, y, r, 0, TAU); g.lineWidth = width; g.strokeStyle = color; g.stroke(); }
function line(g, x0, y0, x1, y1, width, color) { g.beginPath(); g.moveTo(x0, y0); g.lineTo(x1, y1); g.lineWidth = width; g.strokeStyle = color; g.stroke(); }
function box(g, x, y, w, h, r, color) { g.beginPath(); g.roundRect(x, y, w, h, r); g.fillStyle = color; g.fill(); }
/** Secteur de couronne. */
function wedge(g, x, y, r0, r1, mid, half, color) {
  g.beginPath();
  g.arc(x, y, r1, mid - half, mid + half);
  g.arc(x, y, r0, mid + half, mid - half, true);
  g.fillStyle = color;
  g.fill();
}
