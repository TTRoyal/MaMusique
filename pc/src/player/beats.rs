//! Analyse d'un titre pour le mode DJ (même méthode que BeatAnalyzer.kt sur Android).
//! On étudie séparément le début et la fin du titre (64 s chacun), là où les mix ont lieu :
//! tempo et temps calés à quelques millisecondes, premier temps des mesures, début des phrases
//! de 4 mesures, énergie de chaque mesure et tonalité.

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const SR: f64 = 48_000.0;
/// Pas de la courbe des attaques : 5 ms.
const HOP: usize = 240;
const HOP_S: f64 = 0.005;
/// Durée étudiée au début et à la fin.
const ZONE_S: f64 = 64.0;
/// En dessous, le rythme est trop flou pour caler quoi que ce soit dessus.
pub const MIN_CONF: f64 = 1.8;

/// Rythme et énergie d'un bout du titre.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Zone {
    pub bpm: f64,
    /// Un premier temps de phrase (4 mesures), en secondes depuis le début du titre.
    pub phrase0: f64,
    /// Netteté du rythme : attaques sur les temps / attaques moyennes.
    pub conf: f64,
    /// Tonalité : 0-11 majeur (do = 0), 12-23 mineur, -1 inconnue.
    pub key: i32,
    /// Énergie par mesure (dB) à partir de `bars0` : toutes fréquences et basses.
    pub bars0: f64,
    pub full: Vec<f32>,
    pub low: Vec<f32>,
}

impl Zone {
    pub fn beat(&self) -> f64 {
        60.0 / self.bpm
    }
    pub fn bar(&self) -> f64 {
        240.0 / self.bpm
    }
    pub fn steady(&self) -> bool {
        self.bpm > 0.0 && self.conf >= MIN_CONF
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Analysis {
    pub duration: f64,
    /// Où le titre est vraiment audible : après le silence du début, avant le fondu de fin.
    pub start: f64,
    pub end: f64,
    /// Fin du plein volume : juste avant que le titre commence à baisser.
    pub loud: f64,
    /// Niveau de référence (médiane), en dBFS.
    pub level: f64,
    pub head: Zone,
    pub tail: Zone,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Saved {
    tracks: HashMap<String, Analysis>,
    /// Oubliés à la fermeture : un fichier illisible une fois peut être bon la suivante.
    #[serde(skip)]
    failed: HashSet<String>,
}

/// Changer ce nom quand l'analyse change : les titres sont réanalysés.
const FILE: &str = "dj-2.json";

pub struct Beats {
    saved: Mutex<Saved>,
    pending: Mutex<HashSet<String>>,
    /// Une analyse à la fois (décodage complet).
    worker: Mutex<()>,
}

impl Beats {
    pub fn new() -> Arc<Self> {
        Arc::new(Beats { saved: Mutex::new(crate::store::read_json(FILE).unwrap_or_default()), pending: Mutex::new(HashSet::new()), worker: Mutex::new(()) })
    }

    pub fn get(&self, id: &str) -> Option<Analysis> {
        self.saved.lock().unwrap().tracks.get(id).cloned()
    }

    fn start(self: &Arc<Self>, id: &str, job: impl FnOnce() -> Option<Analysis> + Send + 'static) {
        {
            let s = self.saved.lock().unwrap();
            if id.is_empty() || s.tracks.contains_key(id) || s.failed.contains(id) {
                return;
            }
        }
        if !self.pending.lock().unwrap().insert(id.to_string()) {
            return;
        }
        let me = self.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            let _w = me.worker.lock().unwrap_or_else(|e| e.into_inner());
            let a = job();
            {
                let mut s = me.saved.lock().unwrap();
                match a {
                    Some(a) => {
                        s.tracks.insert(id.clone(), a);
                    }
                    None => {
                        s.failed.insert(id.clone());
                    }
                }
                crate::store::write_json(FILE, &*s);
            }
            me.pending.lock().unwrap().remove(&id);
        });
    }

    /// Analyse un PCM déjà décodé (titre en cours).
    pub fn request_pcm(self: &Arc<Self>, id: &str, pcm: Arc<super::audio::Source>) {
        self.start(id, move || pcm.pcm.read().ok().and_then(|p| analyze(&p)));
    }

    /// Analyse un fichier du cache (titre suivant).
    pub fn request_file(self: &Arc<Self>, id: &str, file: PathBuf) {
        self.start(id, move || super::audio::decode_file_pcm(&file).ok().and_then(|(p, _)| analyze(&p)));
    }
}

/// PCM 48 kHz stéréo entier → analyse complète.
pub fn analyze(pcm: &[i16]) -> Option<Analysis> {
    let duration = (pcm.len() / 2) as f64 / SR;
    let (start, end, loud, level) = levels(pcm)?;
    let part = |from: f64, to: f64| {
        let i = ((from.max(0.0) * SR) as usize).min(pcm.len() / 2);
        let j = ((to.max(0.0) * SR) as usize).min(pcm.len() / 2);
        zone(&pcm[i * 2..j.max(i) * 2], i as f64 / SR)
    };
    let head = part(start, (start + ZONE_S).min(end));
    let tail = part((end - ZONE_S).max(start), end);
    Some(Analysis { duration, start, end, loud, level, head, tail })
}

/// Début audible, fin audible, fin du plein volume (s) et niveau de référence (dBFS).
/// Puissance par fenêtres de 1 s ; sous −60 dBFS : silence, ignoré ; référence = médiane des autres.
/// Fin audible = fin de la dernière fenêtre à au moins référence − 10 dB. Début audible = première
/// fenêtre de 50 ms à moins de 30 dB de la référence.
pub fn levels(pcm: &[i16]) -> Option<(f64, f64, f64, f64)> {
    let total = (pcm.len() / 2) as f64 / SR;
    if total < 10.0 {
        return None;
    }
    let power_db = |c: &[i16]| -> f64 {
        let e: f64 = c
            .chunks_exact(2)
            .map(|f| {
                let m = (f[0] as f64 + f[1] as f64) / 65_536.0;
                m * m
            })
            .sum::<f64>()
            / (c.len() / 2).max(1) as f64;
        10.0 * e.max(1e-12).log10()
    };
    let secs: Vec<f64> = pcm.chunks(48_000 * 2).map(power_db).collect();
    let mut loud: Vec<f64> = secs.iter().copied().filter(|d| *d >= -60.0).collect();
    if loud.is_empty() {
        return None;
    }
    loud.sort_by(f64::total_cmp);
    let level = loud[loud.len() / 2];
    let last = secs.iter().rposition(|d| *d >= level - 10.0)?;
    let mut end = ((last + 1) as f64).min(total);
    if end > total - 1.0 || end < total / 2.0 {
        end = total;
    }
    let start = pcm.chunks(2400 * 2).position(|c| power_db(c) >= level - 30.0).unwrap_or(0) as f64 * 0.05;
    Some((if start > 30.0 { 0.0 } else { start }, end, loud_end(&secs, end, level), level))
}

/// Fin du plein volume. On part de la dernière seconde forte et on remonte le temps tant que
/// c'était plus fort juste avant : on arrive ainsi en haut de la baisse, avant le fondu du titre.
fn loud_end(secs: &[f64], end: f64, level: f64) -> f64 {
    let n = (end.ceil() as usize).min(secs.len());
    // Niveau moyen sur 3 s : un coup de batterie manquant ne compte pas.
    let l: Vec<f64> = (0..n)
        .map(|k| {
            let w = &secs[k.saturating_sub(2)..=k];
            10.0 * (w.iter().map(|d| 10f64.powf(d / 10.0)).sum::<f64>() / w.len() as f64).log10()
        })
        .collect();
    // Une fin calme peut durer : on ne coupe pas plus de 25 s de musique, 45 s avec la baisse.
    let mut k = l.iter().rposition(|d| *d >= level - 4.0).unwrap_or(n - 1).max(n.saturating_sub(26));
    let floor = n.saturating_sub(46);
    loop {
        let mut best = k;
        for j in k.saturating_sub(4).max(floor)..k {
            if l[j] >= l[k] + 0.5 && l[j] > l[best] {
                best = j;
            }
        }
        if best == k {
            return ((k + 1) as f64).min(end);
        }
        k = best;
    }
}

fn zone(pcm: &[i16], at: f64) -> Zone {
    let none = Zone { key: -1, bars0: at, phrase0: at, ..Default::default() };
    let n = pcm.len() / 2 / HOP;
    if (n as f64) * HOP_S < 12.0 {
        return none;
    }
    // Énergie par pas de 5 ms : basses (< 150 Hz), aigus (> 2 kHz), tout.
    let (al, ah) = (1.0 - (-2.0 * PI * 150.0 / SR).exp(), 1.0 - (-2.0 * PI * 2000.0 / SR).exp());
    let (mut l1, mut l2, mut h1) = (0f64, 0f64, 0f64);
    let (mut low, mut high, mut full) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for c in pcm.chunks_exact(HOP * 2) {
        let (mut el, mut eh, mut ef) = (0f64, 0f64, 0f64);
        for f in c.chunks_exact(2) {
            let m = (f[0] as f64 + f[1] as f64) * 0.5;
            l1 += al * (m - l1);
            l2 += al * (l1 - l2);
            h1 += ah * (m - h1);
            el += l2 * l2;
            eh += (m - h1) * (m - h1);
            ef += m * m;
        }
        low.push(el / HOP as f64);
        high.push(eh / HOP as f64);
        full.push(ef / HOP as f64);
    }
    // Lissage sur 20 ms : une note grave tenue ne doit pas ressembler à des attaques.
    let flat = |e: &[f64]| -> Vec<f64> { (0..n).map(|k| (1.0 + e[k.saturating_sub(2)..(k + 2).min(n)].iter().sum::<f64>() / 4.0).ln()).collect() };
    let (lows_e, highs_e) = (flat(&low), flat(&high));
    // Attaques, grosse caisse d'abord.
    let mut on: Vec<f64> = (0..n).map(|k| rise(&lows_e, k) + 0.5 * rise(&highs_e, k)).collect();
    let mean = on.iter().sum::<f64>() / n as f64;
    // Presque aucune attaque : une nappe, pas un rythme.
    if mean < 0.02 {
        return none;
    }
    for v in on.iter_mut() {
        *v = (*v / mean).min(12.0);
    }
    let mean = on.iter().sum::<f64>() / n as f64;
    let Some((period, mut phase, conf)) = tempo(&on, mean) else { return none };
    // Premier temps de la mesure : là où l'accord change et où la grosse caisse appuie.
    let mut found = downbeat(pcm, &lows_e, phase, period);
    // Tempo lu à la moitié du vrai : les temps d'à côté sont aussi forts, on garde les plus logiques.
    let weight = |from: f64| -> f64 { (0..).map(|k| (from + k as f64 * period).round() as usize).take_while(|i| *i < n).map(|i| on[i]).sum() };
    let other = (phase + period / 2.0) % period;
    if weight(other) > 0.5 * weight(phase) {
        let alt = downbeat(pcm, &lows_e, other, period);
        if sharpness(pcm, other, alt.down, period) > sharpness(pcm, phase, found.down, period) {
            phase = other;
            found = alt;
        }
    }
    let Bars { down, changes, chroma: total, .. } = found;
    if changes.len() < 16 {
        return none;
    }

    // Énergie par mesure, puis début des phrases de 4 mesures : là où l'énergie ou l'accord bouge.
    let bar = period * 4.0;
    let bars0 = phase + down as f64 * period;
    let nb = ((n as f64 - bars0) / bar).floor().max(0.0) as usize;
    let db = |e: &[f64], k: usize| -> f32 {
        let i = (bars0 + k as f64 * bar) as usize;
        let j = ((bars0 + (k + 1) as f64 * bar) as usize).min(n);
        (10.0 * (e[i..j].iter().sum::<f64>() / (j - i).max(1) as f64 / (32_768.0 * 32_768.0)).max(1e-12).log10()) as f32
    };
    let fulls: Vec<f32> = (0..nb).map(|k| db(&full, k)).collect();
    let lows: Vec<f32> = (0..nb).map(|k| db(&low, k)).collect();
    let moves: Vec<f64> = (0..nb)
        .map(|k| {
            let jump = if k == 0 { 0.0 } else { ((fulls[k] - fulls[k - 1]).abs().min(12.0) + (lows[k] - lows[k - 1]).abs().min(12.0) - 1.5).max(0.0) as f64 / 6.0 };
            jump + 0.1 * changes.get(down + k * 4).copied().unwrap_or(0.0)
        })
        .collect();
    let phrase = if nb >= 8 { best_of(4, |p| share(&moves, 4, p)) } else { 0 };
    Zone {
        bpm: 60.0 / (period * HOP_S),
        phrase0: at + (bars0 + phrase as f64 * bar) * HOP_S,
        conf,
        key: key_of(&total),
        bars0: at + bars0 * HOP_S,
        full: fulls,
        low: lows,
    }
}

struct Bars {
    /// Numéro du temps (0 à 3) qui ouvre les mesures.
    down: usize,
    /// Changement d'accord à chaque temps.
    changes: Vec<f64>,
    /// Notes présentes sur toute la zone.
    chroma: [f64; 12],
}

/// Attaque : hausse du log de l'énergie sur 15 ms.
fn rise(e: &[f64], k: usize) -> f64 {
    if k < 4 { 0.0 } else { (e[k] - e[k - 3]).max(0.0) }
}

/// Part de `v` qui tombe tous les `step` à partir de `p` (1 = ni plus ni moins qu'ailleurs).
fn share(v: &[f64], step: usize, p: usize) -> f64 {
    v.iter().skip(p).step_by(step).sum::<f64>() / v.iter().sum::<f64>().max(1e-9) * step as f64
}

fn downbeat(pcm: &[i16], lows: &[f64], phase: f64, period: f64) -> Bars {
    let n = lows.len();
    let beats = (((n as f64 - 1.0) - phase) / period).floor().max(0.0) as usize;
    let mut chroma: Vec<[f64; 12]> = Vec::with_capacity(beats);
    let mut kick = Vec::with_capacity(beats);
    let mut total = [0f64; 12];
    for b in 0..beats {
        let t = phase + b as f64 * period;
        let c = chroma_at(pcm, (t * HOP as f64) as usize + 960);
        for i in 0..12 {
            total[i] += c[i];
        }
        chroma.push(c);
        let i = t.round() as usize;
        kick.push((i.saturating_sub(2)..(i + 4).min(n)).map(|k| rise(lows, k)).fold(0.0, f64::max));
    }
    let changes: Vec<f64> = (0..beats)
        .map(|b| {
            if b < 2 || b + 2 > beats {
                return 0.0;
            }
            let sum = |x: usize, y: usize| -> [f64; 12] { std::array::from_fn(|i| chroma[x][i] + chroma[y][i]) };
            1.0 - cosine(&sum(b - 2, b - 1), &sum(b, b + 1))
        })
        .collect();
    let down = best_of(4, |p| share(&changes, 4, p) + 0.7 * share(&kick, 4, p));
    Bars { down, changes, chroma: total }
}

/// Les accords changent-ils pile au début des mesures ? (juste avant comparé à juste après)
fn sharpness(pcm: &[i16], phase: f64, down: usize, period: f64) -> f64 {
    let n = (pcm.len() / 2 / HOP) as f64;
    let mut t = phase + down as f64 * period;
    let mut s = 0.0;
    while t < n {
        let before = ((t - period / 2.0) * HOP as f64).max(0.0) as usize + 960;
        s += 1.0 - cosine(&chroma_at(pcm, before), &chroma_at(pcm, (t * HOP as f64) as usize + 960));
        t += period * 4.0;
    }
    s
}

fn best_of(n: usize, score: impl Fn(usize) -> f64) -> usize {
    let mut best = 0;
    let mut top = f64::NEG_INFINITY;
    for p in 0..n {
        let s = score(p);
        if s > top + 1e-9 {
            top = s;
            best = p;
        }
    }
    best
}

/// Tempo (60 à 187 BPM, préférence autour de 120), phase et netteté. Unités : pas de 5 ms.
fn tempo(on: &[f64], mean: f64) -> Option<(f64, f64, f64)> {
    let n = on.len();
    let (min_lag, max_lag) = (64usize, 200usize);
    let mut ac = vec![0f64; max_lag + 2];
    // Attaques un peu élargies : l'autocorrélation tolère le jeu humain.
    let soft: Vec<f64> = (0..n).map(|i| (on[i.saturating_sub(1)] + 2.0 * on[i] + on[(i + 1).min(n - 1)]) / 4.0 - mean).collect();
    for (lag, v) in ac.iter_mut().enumerate().skip(min_lag - 1) {
        *v = (0..n - lag).map(|i| soft[i] * soft[i + lag]).sum::<f64>() / (n - lag) as f64;
    }
    let mut best = 0usize;
    let mut top = 0.0;
    for lag in min_lag..=max_lag {
        let z = (12_000.0 / lag as f64 / 120.0).log2() / 0.9;
        let s = ac[lag] * (-0.5 * z * z).exp();
        if s > top {
            top = s;
            best = lag;
        }
    }
    if best == 0 {
        return None;
    }
    // Période affinée sur toute la zone : on garde le peigne qui ramasse le plus d'attaques.
    let comb = |period: f64, phase: f64| -> f64 {
        let (mut s, mut k, mut t) = (0.0, 0usize, phase);
        while t < (n - 1) as f64 {
            let i = t as usize;
            let f = t - i as f64;
            s += soft[i] * (1.0 - f) + soft[i + 1] * f;
            k += 1;
            t += period;
        }
        s / k.max(1) as f64
    };
    let search = |lo: f64, hi: f64, dp: f64, phases: &dyn Fn(f64) -> (f64, f64, f64)| -> (f64, f64, f64) {
        let mut r = (f64::NEG_INFINITY, 0.0, 0.0);
        let mut p = lo;
        while p <= hi {
            let (a, b, st) = phases(p);
            let mut ph = a;
            while ph < b {
                let s = comb(p, ph);
                if s > r.0 {
                    r = (s, p, ph);
                }
                ph += st;
            }
            p += dp;
        }
        r
    };
    let b = best as f64;
    let coarse = search(b - 1.0, b + 1.0, 0.02, &|p| (0.0, p, 1.0));
    let fine = search(coarse.1 - 0.02, coarse.1 + 0.02, 0.004, &|p| {
        ((coarse.2 - 2.0).max(0.0), (coarse.2 + 2.0).min(p), 0.25)
    });
    let (score, period, phase) = fine;
    Some((period, phase, (score + mean) / mean))
}

fn cosine(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na: f64 = a.iter().map(|x| x * x).sum();
    let nb: f64 = b.iter().map(|x| x * x).sum();
    if na * nb <= 1e-12 { 1.0 } else { dot / (na * nb).sqrt() }
}

/// Notes présentes autour d'un instant (170 ms) : FFT de 2048 points à 12 kHz.
fn chroma_at(pcm: &[i16], from: usize) -> [f64; 12] {
    const N: usize = 2048;
    let mut re = vec![0f64; N];
    let mut im = vec![0f64; N];
    let mut out = [0f64; 12];
    if (from + N * 4) * 2 > pcm.len() {
        return out;
    }
    for (i, v) in re.iter_mut().enumerate() {
        let mut s = 0.0;
        for k in 0..4 {
            let j = (from + i * 4 + k) * 2;
            s += pcm[j] as f64 + pcm[j + 1] as f64;
        }
        *v = s / 262_144.0 * (0.5 - 0.5 * (2.0 * PI * i as f64 / N as f64).cos());
    }
    fft(&mut re, &mut im);
    for k in 22..340 {
        let f = k as f64 * 12_000.0 / N as f64;
        let note = (69.0 + 12.0 * (f / 440.0).log2()).round() as i64;
        out[note.rem_euclid(12) as usize] += (re[k] * re[k] + im[k] * im[k]).sqrt();
    }
    let sum: f64 = out.iter().sum();
    if sum > 1e-9 {
        for v in out.iter_mut() {
            *v /= sum;
        }
    }
    out
}

fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let a = -2.0 * PI / len as f64;
        for k in 0..len / 2 {
            let (s, c) = (a * k as f64).sin_cos();
            let mut i = k;
            while i < n {
                let m = i + len / 2;
                let (x, y) = (re[m] * c - im[m] * s, re[m] * s + im[m] * c);
                re[m] = re[i] - x;
                im[m] = im[i] - y;
                re[i] += x;
                im[i] += y;
                i += len;
            }
        }
        len <<= 1;
    }
}

/// Tonalité la plus proche des profils de Krumhansl ; -1 si rien ne ressort.
fn key_of(chroma: &[f64; 12]) -> i32 {
    const MAJ: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let corr = |p: &[f64; 12], root: usize| -> f64 {
        let (mp, mc) = (p.iter().sum::<f64>() / 12.0, chroma.iter().sum::<f64>() / 12.0);
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let (x, y) = (p[i] - mp, chroma[(i + root) % 12] - mc);
            a += x * y;
            b += x * x;
            c += y * y;
        }
        if b * c <= 1e-15 { 0.0 } else { a / (b * c).sqrt() }
    };
    let mut best = (0.5, -1);
    for root in 0..12 {
        for (minor, p) in [&MAJ, &MIN].into_iter().enumerate() {
            let s = corr(p, root);
            if s > best.0 {
                best = (s, (root + 12 * minor) as i32);
            }
        }
    }
    best.1
}

/// Deux tonalités qui se superposent bien : la même, la relative, ou une quinte d'écart.
/// Inconnue : on ne bloque pas.
pub fn keys_match(a: i32, b: i32) -> bool {
    if a < 0 || b < 0 {
        return true;
    }
    // Place sur le cercle des quintes, une mineure à la place de sa relative majeure.
    let wheel = |k: i32| -> i32 {
        let major = if k >= 12 { (k - 12 + 3) % 12 } else { k };
        (major * 7) % 12
    };
    let d = (wheel(a) - wheel(b)).rem_euclid(12);
    d.min(12 - d) <= 1
}

#[cfg(test)]
mod tests {
    use super::super::dj::tests::song;
    use super::*;

    #[test]
    fn trims_fade_out_and_leading_silence() {
        // 2 s de silence, 50 s de son, 10 s de fondu linéaire jusqu'à zéro.
        let mut pcm = Vec::new();
        for n in 0..48_000 * 62 {
            let t = n as f64 / SR;
            let amp = if t < 2.0 { 0.0 } else if t < 52.0 { 0.5 } else { 0.5 * (62.0 - t) / 10.0 };
            let v = (amp * (2.0 * PI * 220.0 * t).sin() * 32767.0) as i16;
            pcm.push(v);
            pcm.push(v);
        }
        let (start, end, _, _) = levels(&pcm).unwrap();
        assert!((start - 2.0).abs() < 0.1, "début {start}");
        assert!(end > 55.0 && end < 59.5, "fin {end}");
    }

    #[test]
    fn finds_tempo_bars_and_key() {
        for (bpm, root, minor, lead) in [(124.0, 0, false, 0.31), (93.7, 9, true, 0.0), (171.3, 5, false, 1.2), (100.0, 7, true, 0.77)] {
            let a = analyze(&song(bpm, root, minor, lead, 32)).unwrap();
            println!("{bpm} → {:?}", (a.start, a.end, a.head.bpm, a.head.conf, a.head.phrase0, a.head.key, a.tail.bpm, a.tail.phrase0, a.tail.key));
            for z in [&a.head, &a.tail] {
                // Le double ou la moitié du tempo conviennent aussi.
                let bpm = if z.bpm < bpm * 0.7 { bpm / 2.0 } else { bpm };
                assert!((z.bpm - bpm).abs() < 0.05, "{} pour {bpm}", z.bpm);
                assert!(z.steady());
                // À moins de 12 ms d'un vrai début de phrase (4 mesures).
                // (à la moitié du tempo, un vrai début de mesure suffit)
                let phrase = if bpm < 86.0 { 120.0 } else { 960.0 } / bpm;
                println!("  phrase {:.4}", (z.phrase0 - lead + phrase / 2.0).rem_euclid(phrase) - phrase / 2.0);
                let d = (z.phrase0 - lead + phrase / 2.0).rem_euclid(phrase) - phrase / 2.0;
                assert!(d.abs() < 0.012, "phrase décalée de {d} s à {bpm}");
                assert!(keys_match(z.key, root + if minor { 12 } else { 0 }), "tonalité {}", z.key);
            }
        }
    }

    #[test]
    fn no_grid_without_rhythm() {
        // Nappe sans attaque.
        let pcm: Vec<i16> = (0..48_000 * 40).flat_map(|n| {
            let t = n as f64 / SR;
            let v = ((2.0 * PI * 220.0 * t).sin() * (0.6 + 0.3 * (t * 0.7).sin()) * 12_000.0) as i16;
            [v, v]
        }).collect();
        let a = analyze(&pcm).unwrap();
        println!("nappe {:.2}", a.head.conf);
        assert!(!a.head.steady(), "{:?}", a.head.conf);
    }

    #[test]
    fn harmonic_neighbours() {
        assert!(keys_match(0, 21)); // do majeur, la mineur
        assert!(keys_match(0, 7)); // do, sol
        assert!(!keys_match(0, 6)); // do, fa dièse
        assert!(keys_match(-1, 6));
    }
}
