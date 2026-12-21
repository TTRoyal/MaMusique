//! Analyse du tempo sur le PC (même méthode que l'app Android) : attaques dans les basses
//! (grosse caisse), BPM par autocorrélation, phase des temps par peigne.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BeatGrid {
    pub bpm: f64,
    pub offset_ms: f64,
}

impl BeatGrid {
    pub fn period(&self) -> f64 {
        60.0 / self.bpm
    }
    pub fn offset(&self) -> f64 {
        self.offset_ms / 1000.0
    }
}

/// Où le titre est vraiment audible : après le silence du début, avant le fondu de fin.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Levels {
    pub start_ms: f64,
    pub end_ms: f64,
}

impl Levels {
    pub fn start(&self) -> f64 {
        self.start_ms / 1000.0
    }
    pub fn end(&self) -> f64 {
        self.end_ms / 1000.0
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Saved {
    grids: HashMap<String, BeatGrid>,
    failed: HashSet<String>,
    #[serde(default)]
    levels: HashMap<String, Levels>,
}

pub struct Beats {
    saved: Mutex<Saved>,
    pending: Mutex<HashSet<String>>,
    /// Une analyse à la fois (décodage complet).
    worker: Mutex<()>,
}

impl Beats {
    pub fn new() -> Arc<Self> {
        Arc::new(Beats { saved: Mutex::new(crate::store::read_json("beats.json").unwrap_or_default()), pending: Mutex::new(HashSet::new()), worker: Mutex::new(()) })
    }

    pub fn get(&self, id: &str) -> Option<BeatGrid> {
        self.saved.lock().unwrap().grids.get(id).copied()
    }

    pub fn levels(&self, id: &str) -> Option<Levels> {
        self.saved.lock().unwrap().levels.get(id).copied()
    }

    fn known(&self, id: &str) -> bool {
        let s = self.saved.lock().unwrap();
        (s.grids.contains_key(id) || s.failed.contains(id)) && s.levels.contains_key(id)
    }

    fn store(&self, id: &str, g: Option<BeatGrid>, lv: Option<Levels>) {
        let mut s = self.saved.lock().unwrap();
        if let Some(lv) = lv {
            s.levels.insert(id.to_string(), lv);
        }
        match g {
            Some(g) => {
                s.grids.insert(id.to_string(), g);
            }
            None => {
                s.failed.insert(id.to_string());
            }
        }
        crate::store::write_json("beats.json", &*s);
    }

    /// Analyse un PCM déjà décodé (titre en cours).
    pub fn request_pcm(self: &Arc<Self>, id: &str, pcm: Arc<super::audio::Source>) {
        if id.is_empty() || self.known(id) || !self.pending.lock().unwrap().insert(id.to_string()) {
            return;
        }
        let me = self.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            let _w = me.worker.lock().unwrap();
            let (g, lv) = pcm.pcm.read().map(|p| (analyze(&p), levels(&p))).unwrap_or((None, None));
            me.store(&id, g, lv);
            me.pending.lock().unwrap().remove(&id);
        });
    }

    /// Analyse un fichier du cache (titre suivant).
    pub fn request_file(self: &Arc<Self>, id: &str, file: PathBuf) {
        if id.is_empty() || self.known(id) || !self.pending.lock().unwrap().insert(id.to_string()) {
            return;
        }
        let me = self.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            let _w = me.worker.lock().unwrap();
            let (g, lv) = super::audio::decode_file_pcm(&file).map(|p| (analyze(&p), levels(&p))).unwrap_or((None, None));
            me.store(&id, g, lv);
            me.pending.lock().unwrap().remove(&id);
        });
    }
}

/// Niveau sonore (même règle que l'app Android) : puissance par fenêtres de 1 s, en dBFS.
/// Fenêtres sous −60 dBFS ignorées (silence) ; référence = médiane des autres.
/// Fin audible = fin de la dernière fenêtre à au moins référence − 10 dB, gardée seulement
/// si elle est à plus de 1 s de la fin du fichier et après la moitié du titre.
/// Début audible = première fenêtre de 50 ms à moins de 30 dB de la référence.
/// Sert à caler les transitions avant un fondu de sortie déjà présent dans le morceau.
pub fn levels(pcm: &[i16]) -> Option<Levels> {
    let frames = pcm.len() / 2;
    let total = frames as f64 / 48_000.0;
    if total < 10.0 {
        return None;
    }
    let power_db = |c: &[i16]| -> f32 {
        let e: f64 = c.chunks_exact(2).map(|f| {
            let m = (f[0] as f64 + f[1] as f64) / 2.0 / 32768.0;
            m * m
        }).sum::<f64>() / (c.len() / 2).max(1) as f64;
        (10.0 * e.max(1e-12).log10()) as f32
    };
    let secs: Vec<f32> = pcm.chunks(48_000 * 2).map(power_db).collect();
    let mut loud: Vec<f32> = secs.iter().copied().filter(|d| *d >= -60.0).collect();
    if loud.is_empty() {
        return None;
    }
    loud.sort_by(|a, b| a.total_cmp(b));
    let reference = loud[loud.len() / 2];
    let last = secs.iter().rposition(|d| *d >= reference - 10.0)?;
    let mut end = ((last + 1) as f64).min(total);
    if end > total - 1.0 || end < total / 2.0 {
        end = total;
    }
    let start = pcm.chunks(2400 * 2).position(|c| power_db(c) >= reference - 30.0).unwrap_or(0) as f64 * 0.05;
    Some(Levels { start_ms: start * 1000.0, end_ms: end * 1000.0 })
}

/// PCM 48 kHz stéréo → grille rythmique.
pub fn analyze(pcm: &[i16]) -> Option<BeatGrid> {
    let env = envelope(pcm)?;
    grid(&env)
}

/// Courbe des attaques dans les basses, une valeur toutes les 10 ms.
fn envelope(pcm: &[i16]) -> Option<Vec<f32>> {
    let hop = 480; // 10 ms à 48 kHz
    let alpha = (2.0 * std::f64::consts::PI * 150.0 / 48_000.0) as f32; // passe-bas ~150 Hz
    let mut energies = Vec::with_capacity(pcm.len() / 2 / hop + 1);
    let (mut lp, mut acc, mut count) = (0f32, 0f32, 0usize);
    for fr in pcm.chunks_exact(2) {
        let m = (fr[0] as f32 + fr[1] as f32) / 2.0;
        lp += alpha * (m - lp);
        acc += lp * lp;
        count += 1;
        if count >= hop {
            energies.push(acc / count as f32);
            acc = 0.0;
            count = 0;
        }
    }
    if energies.len() < 1000 {
        return None;
    }
    let mut env = vec![0f32; energies.len()];
    let mut prev = (1.0 + energies[0]).ln();
    for k in 1..energies.len() {
        let e = (1.0 + energies[k]).ln();
        env[k] = (e - prev).max(0.0);
        prev = e;
    }
    Some(env)
}

/// Tempo par autocorrélation (60 à 187 BPM, préférence autour de 120), phase par peigne.
fn grid(env: &[f32]) -> Option<BeatGrid> {
    let n = env.len();
    let mean = env.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
    let x: Vec<f64> = env.iter().map(|v| *v as f64 - mean).collect();
    let (min_lag, max_lag) = (32usize, 100usize);
    let mut ac = vec![0f64; max_lag + 2];
    for lag in (min_lag - 1)..=(max_lag + 1) {
        let mut s = 0.0;
        for i in 0..n.saturating_sub(lag) {
            s += x[i] * x[i + lag];
        }
        ac[lag] = s / (n - lag) as f64;
    }
    let mut best = 0usize;
    let mut best_score = f64::NEG_INFINITY;
    for lag in min_lag..=max_lag {
        let bpm = 6000.0 / lag as f64;
        let z = (bpm / 120.0).ln() / 2f64.ln() / 0.9;
        let score = ac[lag] * (-0.5 * z * z).exp();
        if score > best_score {
            best_score = score;
            best = lag;
        }
    }
    if best == 0 || ac[best] <= 0.0 {
        return None;
    }
    let (y0, y1, y2) = (ac[best - 1], ac[best], ac[best + 1]);
    let den = y0 - 2.0 * y1 + y2;
    let d = if den.abs() < 1e-12 { 0.0 } else { 0.5 * (y0 - y2) / den };
    let lag = best as f64 + d.clamp(-0.5, 0.5);
    let bpm = 6000.0 / lag;
    let mut best_phase = 0usize;
    let mut best_sum = -1.0;
    for phase in 0..=(lag as usize) {
        let mut s = 0.0;
        let mut t = phase as f64;
        while t < n as f64 {
            s += env[(t.round() as usize).min(n - 1)] as f64;
            t += lag;
        }
        if s > best_sum {
            best_sum = s;
            best_phase = phase;
        }
    }
    Some(BeatGrid { bpm, offset_ms: best_phase as f64 * 10.0 })
}

#[cfg(test)]
mod tests {
    #[test]
    fn trims_fade_out_and_leading_silence() {
        // 2 s de silence, 50 s de son, 10 s de fondu linéaire jusqu'à zéro.
        let rate = 48_000usize;
        let mut pcm = Vec::new();
        for n in 0..rate * 62 {
            let t = n as f64 / rate as f64;
            let amp = if t < 2.0 { 0.0 } else if t < 52.0 { 0.5 } else { 0.5 * (62.0 - t) / 10.0 };
            let v = (amp * (2.0 * std::f64::consts::PI * 220.0 * t).sin() * 32767.0) as i16;
            pcm.push(v);
            pcm.push(v);
        }
        let lv = super::levels(&pcm).unwrap();
        println!("{lv:?}");
        assert!((lv.start() - 2.0).abs() < 0.1, "début {}", lv.start());
        assert!(lv.end() > 55.0 && lv.end() < 59.5, "fin {}", lv.end());
    }

    #[test]
    fn finds_tempo() {
        // Clic grave (60 Hz) à 124 BPM pendant 40 s, premier temps à 0,25 s.
        let rate = 48_000.0;
        let bpm = 124.0;
        let period = 60.0 / bpm;
        let n = (40.0 * rate) as usize;
        let mut pcm = vec![0i16; n * 2];
        let mut t0 = 0.25;
        while t0 < 40.0 {
            let start = (t0 * rate) as usize;
            for k in 0..(0.08 * rate) as usize {
                let i = start + k;
                if i >= n {
                    break;
                }
                let env = (-(k as f64) / (0.02 * rate)).exp();
                let v = (2.0 * std::f64::consts::PI * 60.0 * k as f64 / rate).sin() * env * 20_000.0;
                pcm[i * 2] = v as i16;
                pcm[i * 2 + 1] = v as i16;
            }
            t0 += period;
        }
        let g = super::analyze(&pcm).expect("grille");
        println!("{g:?}");
        assert!((g.bpm - bpm).abs() < 1.0, "{g:?}");
        let ph = ((g.offset() - 0.25) / period).rem_euclid(1.0);
        assert!(ph < 0.08 || ph > 0.92, "{g:?}");
    }
}
