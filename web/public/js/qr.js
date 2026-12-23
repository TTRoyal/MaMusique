// QR code (mode octets, correction M, versions 1 à 10 : 213 octets au plus). Norme ISO/IEC 18004.

/** Par version : octets de correction par bloc, puis [nombre de blocs, octets de données] de chaque groupe. */
const BLOCKS = [
  [10, [1, 16]], [16, [1, 28]], [26, [1, 44]], [18, [2, 32]], [24, [2, 43]],
  [16, [4, 27]], [18, [4, 31]], [22, [2, 38], [2, 39]], [22, [3, 36], [2, 37]], [26, [4, 43], [1, 44]],
];
const ALIGN = [[], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];

const EXP = [], LOG = [];
for (let i = 0, x = 1; i < 255; i++) { EXP[i] = x; LOG[x] = i; x = x & 128 ? (x << 1) ^ 0x11d : x << 1; }
const mul = (a, b) => (a && b ? EXP[(LOG[a] + LOG[b]) % 255] : 0);

/** Octets de correction (Reed-Solomon) de `data`. */
function correction(data, n) {
  let gen = [1];
  for (let i = 0; i < n; i++) gen = [...gen, 0].map((c, j) => c ^ (j ? mul(gen[j - 1], EXP[i]) : 0));
  const rest = [...data, ...Array(n).fill(0)];
  for (let i = 0; i < data.length; i++) { const k = rest[i]; gen.forEach((c, j) => { rest[i + j] ^= mul(c, k); }); }
  return rest.slice(data.length);
}

function codewords(bytes) {
  const size = (b) => b.slice(1).reduce((n, [count, len]) => n + count * len, 0);
  const v = BLOCKS.findIndex((b, i) => size(b) * 8 >= 4 + (i < 9 ? 8 : 16) + bytes.length * 8);
  if (v < 0) throw new Error('Texte trop long pour un QR code');
  const [ecc, ...groups] = BLOCKS[v];
  const total = size(BLOCKS[v]);
  const bin = (x, n) => x.toString(2).padStart(n, '0');
  let bits = '0100' + bin(bytes.length, v < 9 ? 8 : 16) + [...bytes].map((b) => bin(b, 8)).join('');
  bits += '0'.repeat(Math.min(4, total * 8 - bits.length));
  bits += '0'.repeat((8 - (bits.length % 8)) % 8);
  const data = bits.match(/.{8}/g).map((b) => parseInt(b, 2));
  for (let i = 0; data.length < total; i++) data.push(i % 2 ? 0x11 : 0xec);
  const blocks = groups.flatMap(([count, len]) => Array.from({ length: count }, () => data.splice(0, len)));
  const weave = (list) => Array.from({ length: Math.max(...list.map((b) => b.length)) }, (_, i) => list.map((b) => b[i])).flat().filter((x) => x !== undefined);
  return { version: v + 1, words: [...weave(blocks), ...weave(blocks.map((b) => correction(b, ecc)))] };
}

const MASKS = [
  (r, c) => (r + c) % 2, (r) => r % 2, (_, c) => c % 3, (r, c) => (r + c) % 3, (r, c) => ((r >> 1) + Math.floor(c / 3)) % 2,
  (r, c) => ((r * c) % 2) + ((r * c) % 3), (r, c) => (((r * c) % 2) + ((r * c) % 3)) % 2, (r, c) => (((r + c) % 2) + ((r * c) % 3)) % 2,
];
/** Ajoute à `value` son code de contrôle BCH. */
function checked(value, poly, bits) {
  let rest = value << bits;
  for (let i = 31 - Math.clz32(rest); i >= bits; i--) if ((rest >> i) & 1) rest ^= poly << (i - bits);
  return (value << bits) | rest;
}

function penalty(m) {
  const n = m.length;
  let score = 0, dark = 0;
  for (const at of [(i, j) => m[i][j], (i, j) => m[j][i]]) {
    for (let i = 0; i < n; i++) {
      const line = Array.from({ length: n }, (_, j) => (at(i, j) ? 1 : 0)).join('');
      for (const run of line.match(/0{5,}|1{5,}/g) || []) score += run.length - 2;
      for (let j = 0; j + 11 <= n; j++) if (['10111010000', '00001011101'].includes(line.slice(j, j + 11))) score += 40;
    }
  }
  for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) {
    dark += m[r][c] ? 1 : 0;
    if (r && c && m[r][c] === m[r - 1][c] && m[r][c] === m[r][c - 1] && m[r][c] === m[r - 1][c - 1]) score += 3;
  }
  return score + Math.floor(Math.abs((dark * 100) / (n * n) - 50) / 5) * 10;
}

/** Tableau de lignes, vrai = module sombre, sans la marge. */
export function qr(text) {
  const { version, words } = codewords(new TextEncoder().encode(text));
  const n = version * 4 + 17;
  const grid = Array.from({ length: n }, () => Array(n).fill(null));
  const set = (r, c, on) => { if (r >= 0 && c >= 0 && r < n && c < n) grid[r][c] = !!on; };
  for (const [r, c] of [[3, 3], [3, n - 4], [n - 4, 3]]) {
    for (let i = -4; i <= 4; i++) for (let j = -4; j <= 4; j++) { const d = Math.max(Math.abs(i), Math.abs(j)); set(r + i, c + j, d !== 2 && d !== 4); }
  }
  const at = ALIGN[version - 1];
  for (const r of at) for (const c of at) {
    if (grid[r][c] !== null) continue;
    for (let i = -2; i <= 2; i++) for (let j = -2; j <= 2; j++) set(r + i, c + j, Math.max(Math.abs(i), Math.abs(j)) !== 1);
  }
  for (let i = 8; i < n - 8; i++) { set(6, i, i % 2 === 0); set(i, 6, i % 2 === 0); }
  const format = (m, bits) => {
    const f = (i) => (bits >> i) & 1;
    for (let i = 0; i < 15; i++) {
      m[i < 6 ? i : i < 8 ? i + 1 : n - 15 + i][8] = !!f(i);
      m[8][i < 8 ? n - 1 - i : i < 9 ? 7 : 14 - i] = !!f(i);
    }
    m[n - 8][8] = true;
  };
  format(grid, 0); // réserve la place
  if (version > 6) {
    const bits = checked(version, 0x1f25, 12);
    for (let i = 0; i < 18; i++) { const a = Math.floor(i / 3), b = n - 11 + (i % 3); set(a, b, (bits >> i) & 1); set(b, a, (bits >> i) & 1); }
  }
  const free = [];
  for (let c = n - 1, up = true; c > 0; c -= 2, up = !up) {
    if (c === 6) c--;
    for (let i = 0; i < n; i++) for (const x of [c, c - 1]) { const r = up ? n - 1 - i : i; if (grid[r][x] === null) free.push([r, x]); }
  }
  let best = null;
  MASKS.forEach((mask, k) => {
    const m = grid.map((row) => [...row]);
    free.forEach(([r, c], i) => { m[r][c] = (((words[i >> 3] ?? 0) >> (7 - (i & 7))) & 1) !== (mask(r, c) === 0 ? 1 : 0); });
    format(m, checked(k, 0x537, 10) ^ 0x5412); // correction M : 00
    const score = penalty(m);
    if (!best || score < best.score) best = { m, score };
  });
  return best.m;
}

/** Image SVG sombre sur blanc, avec la marge de 4 modules qu'attendent les appareils photo. */
export function qrSvg(text) {
  const m = qr(text);
  const d = m.flatMap((row, r) => row.map((on, c) => (on ? `M${c + 4} ${r + 4}h1v1h-1z` : ''))).join('');
  return `<svg class="qr" viewBox="0 0 ${m.length + 8} ${m.length + 8}" shape-rendering="crispEdges" role="img" aria-label="QR code de la soirée"><path fill="#fff" d="M0 0h999v999H0z"/><path fill="#07111D" d="${d}"/></svg>`;
}
