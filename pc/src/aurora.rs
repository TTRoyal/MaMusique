//! L'aurore du bilan : le temps écouté heure par heure, une bande de lumière par artiste.
//! Même calcul, point par point, que web/public/js/aurora.js, server/src/aurora.rs et ui/components/Aurora.kt.

/// Hauteur de l'heure la plus écoutée, en part de la hauteur de l'image : le reste est pour la lueur.
pub const PEAK: f64 = 0.84;

/// Courbe douce qui passe par chaque heure sans la dépasser (cubique monotone, minuit rejoint 23 h).
pub struct Smooth {
    v: [f64; 24],
    m: [f64; 24],
}

impl Smooth {
    pub fn new(v: [f64; 24]) -> Self {
        let d: [f64; 24] = std::array::from_fn(|i| v[(i + 1) % 24] - v[i]);
        let m = std::array::from_fn(|i| {
            let (a, b) = (d[(i + 23) % 24], d[i]);
            if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
        });
        Self { v, m }
    }

    pub fn at(&self, u: f64) -> f64 {
        let x = (u * 24.0 - 0.5).rem_euclid(24.0);
        let (i, t) = (x.floor() as usize % 24, x - x.floor());
        let (j, a, b) = ((i + 1) % 24, t * t, t * t * t);
        ((2.0 * b - 3.0 * a + 1.0) * self.v[i] + (b - 2.0 * a + t) * self.m[i] + (3.0 * a - 2.0 * b) * self.v[j] + (b - a) * self.m[j]).max(0.0)
    }
}

fn hash(n: f64) -> f64 {
    let x = (n * 127.1).sin() * 43758.5453;
    x - x.floor()
}

fn noise(x: f64) -> f64 {
    let (i, f) = (x.floor(), x - x.floor());
    hash(i) + (hash(i + 1.0) - hash(i)) * (f * f * (3.0 - 2.0 * f))
}

fn step(t: f64) -> f64 {
    let x = ((t + 0.6) / 1.2).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// L'image, en RGBA opaque sur `bg`, ligne du haut d'abord. `layers` : couleur et valeurs cumulées,
/// de la plus large à la plus étroite, l'heure la plus écoutée valant 1. `k` : points de l'image par
/// point d'écran.
pub fn aurora(layers: &[([u8; 3], [f64; 24])], w: usize, h: usize, k: f64, bg: [u8; 3]) -> Vec<u8> {
    let unit = |c: [u8; 3]| c.map(|v| f64::from(v) / 255.0);
    let n = layers.len();
    let curves: Vec<Smooth> = layers.iter().rev().map(|l| Smooth::new(l.1)).collect();
    let colors: Vec<[f64; 3]> = layers.iter().rev().map(|l| unit(l.0)).collect();
    let (back, px) = (unit(bg), h as f64 * PEAK);
    let mut out: Vec<u8> = (0..w * h).flat_map(|_| [bg[0], bg[1], bg[2], 255]).collect();
    if n == 0 {
        return out;
    }
    let glow = colors[n - 1].map(|v| v + (1.0 - v) * 0.15);
    let mut c = vec![0.0; n];
    for x in 0..w {
        let (u, r) = ((x as f64 + 0.5) / w as f64, x as f64 / (437.5 * k));
        let rays = 0.5 * noise(r * 46.0) + 0.32 * noise(r * 110.0) + 0.18 * noise(r * 230.0);
        for i in 0..n {
            c[i] = curves[i].at(u).max(if i > 0 { c[i - 1] } else { 0.0 });
        }
        let top = c[n - 1];
        if top < 0.004 {
            continue;
        }
        let slope = (curves[n - 1].at(u + 1.5 / w as f64) - top) * px / 1.5;
        let lean = 1.0 / (1.0 + slope * slope).sqrt();
        let rows = h.min((top * px + 64.0 * k).ceil() as usize);
        for j in 0..rows {
            let y = j as f64 + 0.5;
            let (mut a, mut sum, mut cover) = (0.0, [0.0; 3], 0.0);
            for i in 0..n {
                let b = c[i];
                if (b - a) * px > 0.4 {
                    let (low, high) = ((y - a * px) * lean, (b * px - y) * lean);
                    let m = step(low - if i > 0 { 0.9 * k } else { 0.0 }) * step(high);
                    if m > 0.0 {
                        let (t, up) = (((y / px - a) / (b - a)).clamp(0.0, 1.0), high.max(0.0));
                        let body = 0.46 + 0.42 * t * t + 0.42 * (rays - 0.35) * (0.35 + 0.65 * t);
                        let rim = (-up / (1.6 * k)).exp() * 0.75 + (-up / (7.0 * k)).exp() * 0.28;
                        for (s, p) in sum.iter_mut().zip(colors[i]) {
                            *s += (p * body + (p + (1.0 - p) * 0.28) * rim) * m;
                        }
                        cover += m;
                    }
                }
                a = b;
            }
            let o = (y - top * px) * lean;
            let halo = if o > 0.0 { (-o / (9.0 * k)).exp() * 0.26 * (0.5 + rays) } else { 0.0 };
            let (mix, div, at) = (cover.min(1.0), cover.max(1.0), ((h - 1 - j) * w + x) * 4);
            for ch in 0..3 {
                // Même arrondi que le Uint8ClampedArray du site.
                out[at + ch] = ((back[ch] + (sum[ch] / div - back[ch]) * mix + glow[ch] * halo) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// `#RRGGBB` en trois octets.
pub fn rgb(hex: &str) -> [u8; 3] {
    std::array::from_fn(|i| hex.get(1 + i * 2..3 + i * 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les mêmes points que web/test/aurora.test.mjs : les quatre dessins doivent rester identiques.
    #[test]
    fn same_as_the_site() {
        let mut total = [0.0; 24];
        (9..23).for_each(|h| total[h] = ((h * 7) % 10) as f64 / 10.0 + 0.1);
        total[18] = 1.0;
        let layers = [(rgb("#4A8FE0"), total), (rgb("#8B6CF6"), total.map(|v| v * 0.5)), (rgb("#1FAF8A"), total.map(|v| v * 0.2))];
        let img = aurora(&layers, 96, 64, 1.0, rgb("#0A1330"));
        let at = |x: usize, y: usize| [img[(y * 96 + x) * 4], img[(y * 96 + x) * 4 + 1], img[(y * 96 + x) * 4 + 2]];
        for (x, y, want) in SAMPLES {
            let got = at(x, y);
            assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1), "({x}, {y}) : {got:?} au lieu de {want:?}");
        }
        assert_eq!(Smooth::new(total).at(18.5 / 24.0), 1.0);
    }

    const SAMPLES: [(usize, usize, [u8; 3]); 6] = [(4, 4, [10, 19, 48]), (74, 12, [87, 140, 207]), (74, 40, [202, 169, 255]), (74, 58, [91, 255, 215]), (74, 62, [41, 113, 103]), (40, 60, [10, 20, 46])];
}
