//! L'aurore du bilan : le temps écouté heure par heure, un voile de lumière par artiste, au-dessus de l'horizon.
//! Même calcul, point par point, que web/public/js/aurora.js, pc/src/aurora.rs et ui/components/Aurora.kt.

use std::sync::LazyLock;

/// L'instant des images fixes (cases, image à partager).
pub const STILL: f64 = 4.0;

fn fract(x: f64) -> f64 {
    x - x.floor()
}

fn hash(x: f64, y: f64) -> f64 {
    let (a, b) = (fract(x * 123.34), fract(y * 456.21));
    let d = a * (a + 45.32) + b * (b + 45.32);
    fract((a + d) * (b + d))
}

fn noise(x: f64, y: f64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (x - i, y - j);
    let (s, t) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let (a, b, c, d) = (hash(i, j), hash(i + 1.0, j), hash(i, j + 1.0), hash(i + 1.0, j + 1.0));
    a + (b - a) * s + (c + (d - c) * s - a - (b - a) * s) * t
}

fn cloud(x: f64, y: f64) -> f64 {
    noise(x, y) * 0.55 + noise(x * 2.1 + 3.7, y * 2.1 + 3.7) * 0.3 + noise(x * 4.3 + 9.1, y * 4.3 + 9.1) * 0.15
}

fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn table(f: impl Fn(f64) -> f64, to: f64) -> [f64; 513] {
    std::array::from_fn(|i| f(i as f64 / 512.0 * to))
}

/// Les trois courbes du voile, calculées une fois : sous l'horizon, au-dessus, et l'éclat final.
static UNDER: LazyLock<[f64; 513]> = LazyLock::new(|| table(|d| (-d * d / 0.0011).exp(), 0.1));
static OVER: LazyLock<[f64; 513]> = LazyLock::new(|| table(|z| (-z.powf(1.25) * 1.9).exp(), 4.0));
static SHINE: LazyLock<[f64; 513]> = LazyLock::new(|| table(|c| 1.0 - (-c * 1.55).exp(), 6.0));

/// Le dosage « Lignes dans l'aurore » : force du voile, des autres, de la ligne de crête (et sa
/// largeur) et de la lumière sous la crête.
const VEIL: f64 = 0.95;
const OTHERS: f64 = 0.4;
const LINE: f64 = 1.008;
const WIDE: f64 = 0.014;
const BODY: f64 = 0.5;

fn read(tab: &[f64; 513], x: f64, to: f64) -> f64 {
    let p = (x / to * 512.0).min(511.999);
    let i = p as usize;
    tab[i] + (tab[i + 1] - tab[i]) * (p - i as f64)
}

/// La part de chaque artiste, heure par heure, adoucie : 256 points par couche, l'artiste le plus
/// écouté d'abord. `layers` : valeurs cumulées, de la plus large à la plus étroite (l'heure la plus
/// écoutée vaut 1).
pub fn veils(layers: &[([u8; 3], [f64; 24])]) -> Vec<[f64; 256]> {
    let one = |n: usize| -> [f64; 256] {
        let own: [f64; 24] = std::array::from_fn(|h| (layers[n].1[h] - layers.get(n + 1).map_or(0.0, |l| l.1[h])).max(0.0));
        std::array::from_fn(|i| {
            let h = i as f64 / 256.0 * 24.0;
            let (mut v, mut w) = (0.0, 0.0);
            for j in h.floor() as i32 - 3..=h.floor() as i32 + 3 {
                let g = (-((h - f64::from(j) - 0.5) / 1.15).powi(2)).exp();
                v += own[(j + 24) as usize % 24] * g;
                w += g;
            }
            (v / w).min(0.5)
        })
    };
    (0..layers.len()).rev().map(one).collect()
}

/// L'image, en RGBA opaque sur `bg`, ligne du haut d'abord. `t` : l'instant, en secondes (l'aurore
/// ondule). `x` : l'endroit pointé, de 0 à 1, et `on` sa force, de 0 (rien de pointé) à 1 : la
/// lumière monte là et baisse ailleurs.
pub fn aurora(layers: &[([u8; 3], [f64; 24])], w: usize, h: usize, t: f64, x: f64, on: f64, bg: [u8; 3]) -> Vec<u8> {
    let unit = |c: [u8; 3]| c.map(|v| f64::from(v) / 255.0);
    let n = layers.len();
    let data = veils(layers);
    let colors: Vec<[f64; 3]> = layers.iter().rev().map(|l| unit(l.0)).collect();
    let (back, ratio, blink) = (unit(bg), w as f64 / h as f64, t * 1.3);
    let (under, over, shine) = (&*UNDER, &*OVER, &*SHINE);
    let mut out = vec![255; w * h * 4];
    let (mut base, mut tall, mut gain) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let (mut top, mut line, mut body) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    for px in 0..w {
        let u = (px as f64 + 0.5) / w as f64;
        let near = (-((u - x) / 0.11).powi(2)).exp() * on;
        let dim = 1.0 - on * 0.42 * (1.0 - near);
        // Près des bords et du haut, la lumière se fond dans la nuit : jamais de coupure nette.
        let edge = ramp(0.0, 0.1, u) * ramp(0.0, 0.1, 1.0 - u);
        for a in 0..n {
            let k = a as f64;
            let wave = (u * 9.0 + t * 0.5 + k * 1.9).sin() * 0.5 + (u * 21.0 - t * 0.35 + k).sin() * 0.25;
            let p = (u + wave * 0.03 + (k - 1.5) * 0.03).clamp(0.004, 0.996) * 256.0 - 0.5;
            let i = (p.floor().max(0.0) as usize).min(254);
            let f = (p - i as f64).clamp(0.0, 1.0);
            let v = data[a][i] + (data[a][i + 1] - data[a][i]) * f;
            let fold = u * ratio + (u * 13.0 + t * 0.3 + k * 2.0).sin() * 0.08 + wave * 0.06;
            let ray = 0.8 + 0.35 * cloud(fold * 16.0 + k * 5.0, t * 0.22);
            base[a] = 0.25 + (1.5 - k) * 0.035 + wave * 0.05;
            tall[a] = (0.045 + v * 1.15) * (1.0 + 0.4 * near) * (0.9125 + 0.15 * ray);
            // « Les autres » (le dernier voile) restent en retrait, pour laisser voir les artistes.
            let others = a == n - 1 && n > 1;
            let lit = (1.0 + 0.6 * near) * dim * edge * if others { OTHERS } else { 1.0 };
            gain[a] = (0.3 + v * 2.3) * ray * lit * VEIL;
            // La crête de chaque artiste : une ligne douce en haut de son voile, et sa lumière en dessous.
            let s = if others { 0.0 } else { ramp(0.004, 0.05, v * lit) };
            top[a] = tall[a] * 0.78;
            line[a] = s * (0.7 + v * lit * 3.0) * LINE;
            body[a] = s * (0.6 + v * lit * 1.6) * (0.7 + 0.3 * ray) * BODY;
        }
        let sx = u * ratio * 46.0;
        let (si, sf) = (sx.floor(), sx - sx.floor());
        for py in 0..h {
            let q = (h as f64 - py as f64 - 0.5) / h as f64;
            let lid = ramp(0.0, 0.28, 1.0 - q);
            let mut c = [0.0; 3];
            for a in 0..n {
                let d = q - base[a];
                let mut m = if d < 0.0 { read(under, -d, 0.1) } else { read(over, d / tall[a], 4.0) } * gain[a] * lid;
                if line[a] > 0.0 {
                    let e = (d - top[a]) / WIDE;
                    if e > -3.0 && e < 3.0 {
                        m += line[a] * (-e * e).exp();
                    }
                    if d > -0.01 && d < top[a] {
                        m += body[a] * (0.12 + 0.75 * (d.max(0.0) / top[a]).powf(2.2));
                    }
                }
                (0..3).for_each(|i| c[i] += colors[a][i] * m);
            }
            if q > 0.35 {
                let sy = q * 46.0;
                let sj = sy.floor();
                let r = hash(si, sj);
                if r >= 0.9 {
                    let (dx, dy) = (sf - hash(si + 7.0, sj + 7.0) * 0.7 - 0.15, sy - sj - hash(si + 13.0, sj + 13.0) * 0.7 - 0.15);
                    let s = (1.0 - ramp(0.0, 0.075, dx.hypot(dy))) * (0.35 + 0.45 * (blink + r * 90.0).sin()) * ramp(0.35, 0.9, q) * 0.6;
                    c = [c[0] + 0.8 * s, c[1] + 0.88 * s, c[2] + s];
                }
            }
            let at = (py * w + px) * 4;
            (0..3).for_each(|i| out[at + i] = ((back[i] + read(shine, c[i].max(0.0), 6.0) * (1.0 - back[i])) * 255.0) as u8);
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
        let layers = [(rgb("#5F8FC4"), total), (rgb("#965AFF"), total.map(|v| v * 0.5)), (rgb("#4696FF"), total.map(|v| v * 0.2))];
        for (t, x, on, want) in [(4.0, 0.5, 0.0, CALM), (9.5, 0.77, 1.0, LIT)] {
            let img = aurora(&layers, 96, 64, t, x, on, rgb("#040716"));
            for ((x, y), want) in SAMPLES.into_iter().zip(want) {
                let got = [img[(y * 96 + x) * 4], img[(y * 96 + x) * 4 + 1], img[(y * 96 + x) * 4 + 2]];
                assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1), "({x}, {y}) : {got:?} au lieu de {want:?}");
            }
        }
        assert_eq!(aurora(&[], 2, 2, 4.0, 0.0, 0.0, rgb("#040716"))[..4], [4, 7, 22, 255]);
        assert!(veils(&layers)[2][40] < 1e-6);
    }

    const SAMPLES: [(usize, usize); 7] = [(4, 4), (74, 12), (74, 40), (74, 46), (74, 58), (3, 46), (40, 30)];
    const CALM: [[u8; 3]; 7] = [[4, 7, 22], [15, 18, 41], [162, 173, 230], [165, 149, 219], [4, 7, 22], [19, 21, 49], [12, 14, 36]];
    const LIT: [[u8; 3]; 7] = [[4, 7, 22], [39, 42, 82], [201, 209, 247], [176, 200, 240], [4, 7, 22], [21, 25, 56], [7, 11, 28]];
}
