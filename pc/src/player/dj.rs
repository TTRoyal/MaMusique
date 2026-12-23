//! Mode DJ : choisit le geste (échange des basses, scratch, rembobinage, montée, écho) et fabrique
//! le son du mix d'un seul tenant, à l'échantillon près. Le lecteur n'a plus qu'à jouer ce
//! morceau de son à la place des deux titres. Même code que DjMix.kt sur Android.

use super::beats::{Analysis, Zone, keys_match};
use std::f64::consts::PI;

const SR: f64 = 48_000.0;
/// Écart de tempo rattrapable sans que ça s'entende.
const MAX_STRETCH: f64 = 0.08;
/// Après la transition : retour au tempo et au niveau d'origine, puis un peu de marge.
const GLIDE_S: f64 = 8.0;
const REST_S: f64 = 2.5;
/// Le titre suivant s'ouvre un souffle avant le temps : l'attaque de la grosse caisse passe entière.
const AHEAD_S: f64 = 0.012;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Les deux titres calés ensemble, basses échangées d'un coup.
    Blend,
    /// Le titre suivant est scratché avant de tomber.
    Scratch,
    /// Boucles de plus en plus courtes, filtre et souffle qui montent.
    Rise,
    /// Rembobinage du vinyle.
    Spin,
    /// Le titre part en écho pendant que le suivant tombe.
    Echo,
    /// Simple fondu enchaîné.
    Fade,
}

impl Gesture {
    pub fn label(self) -> &'static str {
        match self {
            Gesture::Blend => "Échange des basses",
            Gesture::Scratch => "Scratch",
            Gesture::Rise => "Montée",
            Gesture::Spin => "Rembobinage",
            Gesture::Echo => "Écho",
            Gesture::Fade => "Fondu",
        }
    }
}

/// Une transition prévue. Temps en secondes ; sauf `start` et `b_in`, ils partent du début du mix.
#[derive(Clone, Debug)]
pub struct Plan {
    pub gesture: Gesture,
    /// Position du titre en cours où le mix commence.
    pub start: f64,
    /// Durée d'un temps.
    pub beat: f64,
    /// Le titre suivant prend le dessus.
    pub drop: f64,
    /// Le titre sortant est fini.
    pub over: f64,
    /// Entrée du titre suivant, et sa position à ce moment-là.
    pub b_at: f64,
    pub b_in: f64,
    /// Vitesse du titre suivant pour coller au tempo.
    pub rate: f64,
    /// Correction de volume du titre suivant.
    pub gain: f64,
}

impl Plan {
    pub fn total(&self) -> f64 {
        self.over + GLIDE_S + REST_S
    }

    /// Où en sont les deux disques à l'instant `at` du mix (s), pour l'animation.
    pub fn platters(&self, at: f64) -> (f64, f64) {
        let b = at / self.beat;
        let drop = self.drop / self.beat;
        let a = if self.gesture == Gesture::Fade { at } else { head(self.gesture, b, drop, self.beat * SR).0 * self.beat };
        let next = if self.gesture == Gesture::Scratch && at < self.drop {
            // Geste agrandi : à l'échelle réelle, on le verrait à peine.
            hand(b - drop + 4.0).0 * 2.5
        } else {
            (at - self.b_at).max(0.0) * self.rate
        };
        (a, next)
    }
}

/// Le son du mix, et où en est le titre suivant quand il prend le dessus et à la fin.
pub struct Mix {
    pub pcm: Vec<i16>,
    pub b_drop: f64,
    pub b_end: f64,
}

/// Prévoit la transition, commencée après `after` (s). `turn` fait tourner les gestes ; None si un
/// titre est trop court ou s'il est trop tard.
pub fn plan(a: &Analysis, b: &Analysis, dj: bool, secs: f64, turn: u32, after: f64) -> Option<Plan> {
    let fits = |p: &Plan| p.start > (a.start + 5.0).max(after) && p.b_in + p.total() - p.b_at < b.duration - 3.0;
    if dj {
        // Jamais de simple fondu en mode DJ : au pire, le titre part en écho.
        return plan_dj(a, b, secs, turn, after).filter(|p| fits(p)).or_else(|| echo_out(a, b, after).filter(|p| fits(p)));
    }
    let secs = secs.min(a.end / 3.0);
    let p = Plan {
        gesture: Gesture::Fade,
        start: a.end - secs - 0.1,
        beat: 0.5,
        drop: secs / 2.0,
        over: secs,
        b_at: 0.0,
        b_in: b.start,
        rate: 1.0,
        gain: 1.0,
    };
    Some(p).filter(|p| fits(p))
}

/// Volume du titre suivant ramené vers celui du titre en cours.
fn match_gain(a: &Analysis, b: &Analysis) -> f64 {
    10f64.powf((a.level - b.level).clamp(-4.0, 4.0) / 20.0)
}

/// Sans rythme à suivre : le titre part en écho et le suivant tombe dessus.
fn echo_out(a: &Analysis, b: &Analysis, after: f64) -> Option<Plan> {
    let drop = 4.0;
    let start = (a.loud - drop - 0.2).max(after + 0.05);
    let p = Plan { gesture: Gesture::Echo, start, beat: 0.5, drop, over: drop, b_at: drop - AHEAD_S, b_in: slam_entry(b), rate: 1.0, gain: match_gain(a, b) };
    Some(p).filter(|p| p.start + drop <= a.end)
}

fn plan_dj(a: &Analysis, b: &Analysis, secs: f64, turn: u32, after: f64) -> Option<Plan> {
    let (ta, hb) = (&a.tail, &b.head);
    let gain = match_gain(a, b);
    if !ta.steady() {
        return None;
    }
    let beat = ta.beat();
    let out = out_point(a);
    // Même tempo, au double ou à la moitié près.
    let rate = [1.0, 2.0, 0.5].iter().map(|o| ta.bpm / (hb.bpm.max(1.0) * o)).find(|r| (r - 1.0).abs() <= MAX_STRETCH);
    let together = hb.steady() && rate.is_some() && keys_match(ta.key, hb.key);
    if let Some(rate) = rate.filter(|_| together && turn % 2 == 0) {
        let want = secs / beat;
        let n = [16.0f64, 32.0, 64.0].into_iter().min_by(|x, y| (x / want).ln().abs().total_cmp(&(y / want).ln().abs()))?;
        let half = n / 2.0 * beat;
        // L'échange tombe sur une phrase, avec assez de titre après pour finir.
        let mut swap = out;
        while swap + half > a.duration {
            swap -= 4.0 * ta.bar();
        }
        // Tu as avancé dans le titre : on recule d'autant de mesures qu'il faut, s'il en reste.
        while swap - half <= after {
            swap += ta.bar();
        }
        if swap + half <= a.duration {
            let b_in = blend_entry(b, half * rate);
            return Some(Plan { gesture: Gesture::Blend, start: swap - half, beat, drop: half, over: 2.0 * half, b_at: 0.0, b_in, rate, gain });
        }
    }
    let slams = [Gesture::Scratch, Gesture::Rise, Gesture::Spin, Gesture::Echo];
    let mut gesture = slams[(if together { turn / 2 } else { turn }) as usize % slams.len()];
    if gesture == Gesture::Scratch && !hb.steady() {
        gesture = Gesture::Rise;
    }
    let drop = beat * if gesture == Gesture::Rise { 16.0 } else { 8.0 };
    let mut out = out;
    while out - drop <= after {
        out += ta.bar();
    }
    if out > a.end + 0.1 {
        return None;
    }
    Some(Plan { gesture, start: out - drop, beat, drop, over: drop, b_at: drop - AHEAD_S, b_in: slam_entry(b), rate: 1.0, gain })
}

/// Où quitter le titre : à la fin d'une phrase, avant que le volume commence à baisser.
fn out_point(a: &Analysis) -> f64 {
    let z = &a.tail;
    // La fin du plein volume est connue à une seconde près.
    let t = (a.loud + 1.2).min(a.end + 0.3 * z.beat());
    let phrase = 4.0 * z.bar();
    z.phrase0 + ((t - z.phrase0) / phrase).floor() * phrase
}

/// Premier début de phrase où les basses sont là (le « drop », le couplet…).
fn first_drop(b: &Analysis) -> f64 {
    let z: &Zone = &b.head;
    let mut lows = z.low.clone();
    lows.sort_by(f32::total_cmp);
    let low = lows.get(lows.len() * 7 / 10).copied().unwrap_or(-99.0);
    let first = ((z.phrase0 - z.bars0) / z.bar()).round() as usize;
    (first..z.full.len())
        .step_by(4)
        .find(|k| z.low[*k] >= low - 4.0 && z.full[*k] as f64 >= b.level - 5.0)
        .map(|k| z.bars0 + k as f64 * z.bar())
        .unwrap_or(z.phrase0)
}

/// Entrée d'un titre qui tombe d'un coup : son drop, sans sauter plus de 16 s d'intro.
fn slam_entry(b: &Analysis) -> f64 {
    if !b.head.steady() {
        return b.start;
    }
    let d = first_drop(b);
    (if d - b.start <= 16.0 { d } else { b.head.bars0 } - AHEAD_S).max(0.0)
}

/// Entrée d'un titre mixé : son drop doit tomber sur l'échange des basses, `lead` secondes plus loin.
fn blend_entry(b: &Analysis, lead: f64) -> f64 {
    let z = &b.head;
    let mut t = first_drop(b) - lead;
    while t > b.start + 16.0 {
        t -= 4.0 * z.bar();
    }
    while t < z.bars0 - 0.01 {
        t += z.bar();
    }
    t
}

/* ---------- Fabrication du son ---------- */

/// Filtre à variable d'état (12 dB/octave), stable même quand la fréquence bouge vite.
#[derive(Clone, Copy, Default)]
struct Svf {
    s1: f64,
    s2: f64,
}

#[derive(Clone, Copy)]
struct Tune {
    a1: f64,
    a2: f64,
    a3: f64,
    k: f64,
}

fn tune(hz: f64, k: f64) -> Tune {
    let g = (PI * hz.clamp(10.0, 18_000.0) / SR).tan();
    let a1 = 1.0 / (1.0 + g * (g + k));
    Tune { a1, a2: g * a1, a3: g * g * a1, k }
}

impl Svf {
    /// (passe-haut, passe-bande)
    fn run(&mut self, x: f64, t: Tune) -> (f64, f64) {
        let v3 = x - self.s2;
        let v1 = t.a1 * self.s1 + t.a2 * v3;
        let v2 = self.s2 + t.a2 * self.s1 + t.a3 * v3;
        self.s1 = 2.0 * v1 - self.s1;
        self.s2 = 2.0 * v2 - self.s2;
        (x - t.k * v1 - v2, v1)
    }
}

/// Réglages d'une voie de la table de mixage.
#[derive(Clone, Copy)]
struct Knobs {
    gain: f64,
    /// Basses coupées (0 à 1).
    kill: f64,
    /// Filtre passe-haut, en Hz (0 = ouvert).
    hp: f64,
    /// Envoi vers l'écho.
    send: f64,
}

const OPEN: Knobs = Knobs { gain: 1.0, kill: 0.0, hp: 0.0, send: 0.0 };

/// Une voie stéréo : deux passe-haut pour couper les basses, un pour le filtre.
struct Channel {
    now: Knobs,
    f: [[Svf; 3]; 2],
    low: Tune,
    swept: Tune,
}

impl Channel {
    fn new(k: Knobs) -> Self {
        Channel { now: k, f: Default::default(), low: tune(190.0, 1.3), swept: tune(k.hp, 1.1) }
    }
    /// Une fois toutes les 16 trames.
    fn retune(&mut self, k: Knobs) {
        self.now.hp = k.hp;
        self.swept = tune(k.hp, 1.1);
    }
    fn run(&mut self, x: [f64; 2], k: Knobs) -> [f64; 2] {
        // Boutons rejoints en 1 ms environ : net, mais sans clic.
        self.now.gain += (k.gain - self.now.gain) * 0.02;
        self.now.kill += (k.kill - self.now.kill) * 0.02;
        self.now.send += (k.send - self.now.send) * 0.02;
        let wet = ((self.now.hp - 10.0) / 30.0).clamp(0.0, 1.0);
        let mut y = x;
        for (c, v) in y.iter_mut().enumerate() {
            let cut = self.f[c][0].run(*v, self.low).0;
            let cut = self.f[c][1].run(cut, self.low).0;
            *v += self.now.kill * (cut - *v);
            let hp = self.f[c][2].run(*v, self.swept).0;
            *v += wet * (hp - *v);
            *v *= self.now.gain;
        }
        y
    }
}

fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Balayage de fréquence régulier à l'oreille.
fn sweep(lo: f64, hi: f64, x: f64) -> f64 {
    lo * (hi / lo).powf(x.clamp(0.0, 1.0))
}

/// Tête de lecture du titre sortant, en temps depuis le début du mix, et son niveau.
fn head(g: Gesture, b: f64, drop: f64, frames: f64) -> (f64, f64) {
    // Boucle : `len` temps répétés à partir de `from`, bords adoucis sur 2 ms.
    let turn = |from: f64, len: f64| -> (f64, f64) {
        let p = (b - from).rem_euclid(len);
        let edge = (p.min(len - p) * frames / 96.0).min(1.0);
        (from + p, edge)
    };
    match g {
        Gesture::Blend if b >= drop - 2.0 && b < drop => turn(drop - 2.0, 0.5),
        Gesture::Echo if b >= drop - 1.0 && b < drop => turn(drop - 1.0, 0.5),
        Gesture::Scratch if b >= drop - 4.0 && b < drop => turn(drop - 4.0, 1.0),
        Gesture::Rise if b >= drop - 8.0 && b < drop => {
            let from = drop - 8.0;
            match drop - b {
                x if x > 4.0 => turn(from, 1.0),
                x if x > 2.0 => turn(from, 0.5),
                x if x > 1.0 => turn(from, 0.25),
                x if x > 0.5 => turn(from, 0.125),
                _ => (b, 0.0),
            }
        }
        Gesture::Spin if b >= drop - 2.0 && b < drop => {
            // Le plateau part en arrière d'un coup, puis ralentit jusqu'à l'arrêt.
            let u = (b - drop + 2.0) / 1.75;
            if u >= 1.0 { (b, 0.0) } else { (drop - 2.0 - 4.0 * 1.75 * (1.0 - (1.0 - u).powi(3)) / 3.0, 1.0 - 0.4 * u) }
        }
        _ => (b, 1.0),
    }
}

/// Boutons des deux voies au temps `b`.
fn knobs(p: &Plan, b: f64) -> (Knobs, Knobs) {
    let (drop, over) = (p.drop / p.beat, p.over / p.beat);
    let (mut a, mut n) = (OPEN, OPEN);
    if p.gesture == Gesture::Fade {
        let x = (b / over).clamp(0.0, 1.0) * PI / 2.0;
        a.gain = x.cos();
        n.gain = x.sin();
        return (a, n);
    }
    match p.gesture {
        Gesture::Blend => {
            // Un peu de marge pendant que les deux titres s'additionnent.
            let room = 1.0 - 0.08 * smooth(0.0, drop / 2.0, b) * (1.0 - smooth(over - 2.0, over + 8.0, b));
            // Le suivant s'ouvre peu à peu, sans basses.
            n.gain = room * smooth(0.0, drop / 2.0, b);
            n.kill = if b < drop - AHEAD_S / p.beat { 1.0 } else { 0.0 };
            n.hp = if b < drop - 1.0 { sweep(1200.0, 40.0, b / (drop - 2.0)) } else { 0.0 };
            // Un temps de vide dans les basses, puis elles changent de titre.
            a.gain = room * (1.0 - 0.25 * smooth(drop - 0.1, drop, b)) * (1.0 - smooth(over - drop / 2.0, over, b));
            a.kill = if b >= drop - 1.0 { 1.0 } else { 0.0 };
            a.hp = if b >= drop { sweep(150.0, 4000.0, (b - drop) / (over - drop)) } else { 0.0 };
            a.send = 0.5 * smooth(over - 6.0, over - 2.0, b);
        }
        Gesture::Echo => {
            let x = (b - drop + 4.0) / 4.0;
            a.hp = if x > 0.0 { sweep(30.0, 900.0, x) } else { 0.0 };
            a.send = 0.75 * smooth(drop - 4.0, drop - 0.5, b);
        }
        Gesture::Rise => {
            a.hp = sweep(10.0, 1800.0, b / drop);
            a.send = 0.4 * smooth(drop - 3.0, drop - 0.6, b);
        }
        Gesture::Spin => {
            a.kill = 0.6 * smooth(drop - 2.0, drop - 1.5, b);
            a.send = 0.35 * smooth(drop - 1.5, drop - 0.5, b);
        }
        Gesture::Scratch => {
            let on = b >= drop - 4.0;
            a.kill = if on { 1.0 } else { 0.0 };
            a.gain = if on { 0.5 } else { 1.0 };
            a.send = if b >= drop - 1.0 { 0.3 } else { 0.0 };
        }
        Gesture::Fade => {}
    }
    if b >= over {
        a.gain = 0.0;
        a.send = 0.0;
    }
    (a, n)
}

/// Main du DJ : décalage du disque (s) et niveau du scratch, `s` temps après son début (4 temps).
fn hand(s: f64) -> (f64, f64) {
    if !(0.0..3.75).contains(&s) {
        return (0.0, 0.0);
    }
    let per_beat = [1.0, 2.0, 2.0, 4.0][s as usize];
    let f = (s * per_beat).fract();
    // Pousse vite, ramène ; le retour est à moitié caché par le fader.
    let depth = if per_beat > 3.0 { 0.10 } else { 0.17 };
    let cut = if f < 0.5 { 1.0 } else { 0.55 };
    let edge = (f.min(1.0 - f) * 40.0).min(1.0);
    (depth * 0.5 * (1.0 - (2.0 * PI * f).cos()), cut * edge)
}

/// Niveau du scratch à l'instant `at` du mix (s), pour l'animation.
pub fn scratch_level(p: &Plan, at: f64) -> f64 {
    hand((at - p.drop) / p.beat + 4.0).1
}

fn frame(pcm: &[i16], pos: f64) -> [f64; 2] {
    if pos < 0.0 {
        return [0.0; 2];
    }
    let i = pos as usize;
    if (i + 1) * 2 + 1 >= pcm.len() {
        return [0.0; 2];
    }
    let t = pos - i as f64;
    std::array::from_fn(|c| (pcm[i * 2 + c] as f64 * (1.0 - t) + pcm[i * 2 + 2 + c] as f64 * t) / 32_768.0)
}

/// Étire un titre sans changer sa hauteur (WSOLA) : `rate(i)` = vitesse à la trame de sortie i.
/// Tant que la vitesse vaut exactement 1, le son est recopié tel quel.
/// Renvoie le son et la position (trames) lue à chaque bloc de `BLOCK` trames.
const BLOCK: usize = 1024;
fn stretch(pcm: &[i16], from: f64, len: usize, rate: impl Fn(usize) -> f64) -> (Vec<[f32; 2]>, Vec<i64>) {
    let mut out = vec![[0f32; 2]; len];
    let window: Vec<f64> = (0..BLOCK * 2).map(|j| 0.5 - 0.5 * (PI * j as f64 / BLOCK as f64).cos()).collect();
    let last = (pcm.len() / 2) as i64 - 1;
    let mono = |i: i64| -> f64 { if i < 0 || i > last { 0.0 } else { pcm[i as usize * 2] as f64 + pcm[i as usize * 2 + 1] as f64 } };
    let mut add = |at: i64, seg: i64| {
        for (j, w) in window.iter().enumerate() {
            let (o, i) = (at + j as i64, seg + j as i64);
            if o >= 0 && (o as usize) < len && i >= 0 && i <= last {
                for c in 0..2 {
                    out[o as usize][c] += (w * pcm[i as usize * 2 + c] as f64 / 32_768.0) as f32;
                }
            }
        }
    };
    let mut seg = from.round() as i64 - BLOCK as i64;
    add(-(BLOCK as i64), seg);
    let mut want = from;
    let mut segs = Vec::with_capacity(len / BLOCK + 1);
    for n in 0..len.div_ceil(BLOCK) {
        let natural = seg + BLOCK as i64;
        let r = rate(n * BLOCK);
        seg = if r == 1.0 {
            natural
        } else {
            // Le morceau le plus ressemblant à la suite naturelle, à 8 ms près de la bonne place.
            let center = want.round() as i64;
            let score = |d: i64, step: usize| -> f64 {
                let (mut dot, mut e) = (0.0, 1.0);
                for j in (0..BLOCK as i64).step_by(step) {
                    let (x, y) = (mono(natural + j), mono(center + d + j));
                    dot += x * y;
                    e += y * y;
                }
                dot / e.sqrt()
            };
            let pick = |range: std::ops::RangeInclusive<i64>, by: usize, step: usize| -> i64 {
                range.step_by(by).map(|d| (d, score(d, step))).max_by(|x, y| x.1.total_cmp(&y.1)).map_or(0, |x| x.0)
            };
            let d = pick(-384..=384, 8, 4);
            center + pick(d - 7..=d + 7, 1, 2)
        };
        add((n * BLOCK) as i64, seg);
        segs.push(seg);
        want += r * BLOCK as f64;
    }
    (out, segs)
}

/// Fabrique le son du mix. `a` commence à la trame `a_from` du titre en cours ; `b` au début du suivant.
pub fn render(p: &Plan, a: &[i16], a_from: usize, b: &[i16]) -> Mix {
    let len = (p.total() * SR) as usize;
    let beat = p.beat * SR;
    let (drop, over) = (p.drop / p.beat, p.over / p.beat);
    let start = p.start * SR - a_from as f64;
    let b_at = (p.b_at * SR).round() as usize;
    let glide = (p.over * SR, GLIDE_S * SR);
    let back = |i: usize| smooth(glide.0, glide.0 + glide.1, i as f64);
    let (next, segs) = stretch(b, p.b_in * SR, len - b_at, |i| {
        let x = back(i + b_at);
        if x >= 1.0 { 1.0 } else { p.rate + (1.0 - p.rate) * x }
    });
    let place = |i: usize| -> f64 {
        let i = i.saturating_sub(b_at);
        let n = (i / BLOCK).min(segs.len() - 1);
        (segs[n] + (i - n * BLOCK) as i64) as f64 / SR
    };

    let (k0a, k0n) = knobs(p, 0.0);
    let (mut ca, mut cn) = (Channel::new(k0a), Channel::new(k0n));
    let (mut ka, mut kn) = (k0a, k0n);
    // Écho à trois quarts de temps, qui rebondit d'une oreille à l'autre.
    let delay = ((beat * 0.75) as usize).max(1);
    let mut echo = vec![[0f64; 2]; delay];
    let mut thin = [Svf::default(); 2];
    let thin_t = tune(300.0, 1.4);
    let ring = over + 10.0;
    // Souffle de la montée.
    let mut noise = 0x9E37_79B9u32;
    let mut air = [Svf::default(); 2];
    let mut air_t = tune(500.0, 0.7);
    let mut grain = Svf::default();
    let grain_t = tune(140.0, 1.2);
    let mut boom = 0f64;

    let mut pcm = Vec::with_capacity(len * 2);
    for i in 0..len {
        let t = i as f64 / beat;
        if i % 16 == 0 {
            (ka, kn) = knobs(p, t);
            ca.retune(ka);
            cn.retune(kn);
            if p.gesture == Gesture::Rise {
                air_t = tune(sweep(400.0, 7000.0, t / drop), 0.7);
            }
        }
        let mut x = [0f64; 2];
        if t < over + 1.0 {
            let (pos, level) = head(p.gesture, t, drop, beat);
            let s = frame(a, start + pos * beat);
            x = ca.run([s[0] * level, s[1] * level], ka);
        }
        let mut y = [0f64; 2];
        if i >= b_at {
            let g = p.gain + (1.0 - p.gain) * back(i);
            let s = next[i - b_at];
            y = cn.run([s[0] as f64 * g, s[1] as f64 * g], kn);
        }
        // Écho
        let e = echo[i % delay];
        if t < ring {
            let fade = 1.0 - smooth(ring - 2.0, ring, t);
            let send = ca.now.send;
            for c in 0..2 {
                let fed = thin[c].run(x[c] * send + e[1 - c] * 0.58, thin_t).0;
                echo[i % delay][c] = fed;
                x[c] += e[c] * fade;
            }
        }
        // Scratch du titre suivant
        if p.gesture == Gesture::Scratch && t < drop {
            let (off, level) = hand(t - (drop - 4.0));
            if level > 0.0 {
                let s = frame(b, (p.b_in + AHEAD_S + off) * SR);
                // La même main sur les deux oreilles, sans les grosses basses.
                let m = grain.run((s[0] + s[1]) * 0.5 * p.gain, grain_t).0 * level;
                y[0] += m;
                y[1] += m;
            }
        }
        // Souffle qui monte, puis coup grave quand le titre tombe
        if p.gesture == Gesture::Rise {
            if t < drop {
                let level = 0.16 * smooth(0.0, drop - 0.5, t).powi(2) * (1.0 - smooth(drop - 0.5, drop - 0.3, t));
                for (c, f) in air.iter_mut().enumerate() {
                    noise ^= noise << 13;
                    noise ^= noise >> 17;
                    noise ^= noise << 5;
                    y[c] += f.run(noise as f64 / u32::MAX as f64 * 2.0 - 1.0, air_t).1 * level;
                }
            } else if t < drop + 4.0 {
                let s = (t - drop) * p.beat;
                boom += 2.0 * PI * (42.0 + 60.0 * (-s * 14.0).exp()) / SR;
                let v = boom.sin() * 0.28 * (-s * 5.0).exp();
                y[0] += v;
                y[1] += v;
            }
        }
        for c in 0..2 {
            pcm.push((soft_clip(x[c] + y[c]) * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16);
        }
    }
    Mix { pcm, b_drop: place((p.drop * SR) as usize), b_end: place(len) }
}

/// Limiteur doux : linéaire jusqu'à 0,9, puis courbe qui tend vers 1 sans jamais le dépasser.
fn soft_clip(x: f64) -> f64 {
    let a = x.abs();
    if a <= 0.9 {
        x
    } else {
        let over = (a - 0.9) / 0.1;
        (0.9 + 0.1 * over / (1.0 + over)).copysign(x)
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::beats::analyze;
    use super::*;

    /// Faux morceau : 4 mesures d'intro sans grosse caisse, `bars` mesures pleines, 4 de fin calme.
    pub fn song(bpm: f64, root: i32, minor: bool, lead: f64, bars: usize) -> Vec<i16> {
        let beat = 60.0 / bpm;
        let total = bars + 8;
        let n = ((lead + total as f64 * 4.0 * beat) * SR) as usize;
        let third = if minor { 3 } else { 4 };
        // I - IV - V - I
        let chords: [i32; 4] = [0, 5, 7, 0];
        let hz = |note: i32| 440.0 * 2f64.powf((note - 69) as f64 / 12.0);
        let mut noise = 1u32;
        let mut pcm = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f64 / SR - lead;
            let mut v = 0.0;
            if t >= 0.0 {
                let bar = (t / (4.0 * beat)) as usize;
                let b = t / beat;
                let since = b.fract() * beat;
                let full = (4..4 + bars).contains(&bar);
                let r = root + chords[bar % 4];
                let q = if minor || bar % 4 == 1 && minor { third } else { 4 };
                for k in [0, q, 7] {
                    v += 0.05 * (2.0 * PI * hz(60 + r % 12 + k) * t).sin();
                }
                if full {
                    v += 0.5 * (2.0 * PI * 55.0 * since).sin() * (-since * 18.0).exp();
                    v += 0.12 * (2.0 * PI * hz(36 + r % 12) * t).sin();
                }
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let half = ((b + 0.5).fract()) * beat;
                let hat = noise as f64 / u32::MAX as f64 - 0.5;
                v += 0.12 * hat * (-half * 60.0).exp();
                if b as usize % 2 == 1 && full {
                    v += 0.3 * hat * (-since * 25.0).exp();
                }
            }
            let s = (v * 26_000.0) as i16;
            pcm.push(s);
            pcm.push(s);
        }
        pcm
    }

    fn level(pcm: &[i16], from: f64, secs: f64) -> f64 {
        let i = (from * SR) as usize * 2;
        let j = (i + (secs * SR) as usize * 2).min(pcm.len());
        (pcm[i..j].iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / (j - i) as f64).sqrt()
    }

    #[test]
    fn every_gesture_joins_without_a_click() {
        let (a, b) = (song(124.0, 0, false, 0.3, 40), song(119.0, 7, false, 0.1, 40));
        let (aa, ab) = (analyze(&a).unwrap(), analyze(&b).unwrap());
        let mut seen = Vec::new();
        for turn in 0..8 {
            let p = plan(&aa, &ab, true, 16.0, turn, 0.0).unwrap();
            let from = (p.start * SR) as usize;
            let m = render(&p, &a[from * 2..], from, &b);
            println!("{:?} départ {:.2} chute {:.2} entrée {:.2} vitesse {:.3}", p.gesture, p.start, p.drop, p.b_in, p.rate);
            // Début : le titre en cours, tel quel.
            for i in 0..200 {
                assert!((m.pcm[i] - a[(from + i / 2) * 2 + i % 2]).abs() < 900, "{:?} début {i}", p.gesture);
            }
            // Fin : le titre suivant, tel quel, à la position annoncée.
            let end = (m.b_end * SR).round() as usize;
            let n = m.pcm.len() / 2;
            for k in 1..2000 {
                let (x, y) = (m.pcm[(n - k) * 2], b[(end - k) * 2]);
                assert!((x as i32 - y as i32).abs() <= 2, "{:?} fin -{k} : {x} / {y}", p.gesture);
            }
            // Le titre suivant est bien là, plein pot, dès qu'il tombe.
            assert!(level(&m.pcm, p.drop, 1.0) > 0.6 * level(&b, m.b_drop, 1.0), "{:?}", p.gesture);
            if !seen.contains(&p.gesture) {
                seen.push(p.gesture);
            }
        }
        assert_eq!(seen.len(), 5, "{seen:?}");
    }

    #[test]
    fn beats_stay_together_during_a_blend() {
        for (x, y) in [(124.0, 124.0), (124.0, 119.0), (124.0, 131.0), (88.0, 172.0)] {
            let (a, b) = (song(x, 0, false, 0.3, 40), song(y, 0, false, 0.1, if y > 150.0 { 80 } else { 40 }));
            let p = plan(&analyze(&a).unwrap(), &analyze(&b).unwrap(), true, 16.0, 0, 0.0).unwrap();
            assert_eq!(p.gesture, Gesture::Blend, "{x}/{y}");
            // Chaque titre seul dans le mix, puis comparaison de leurs temps juste après l'échange.
            let quiet = vec![0i16; a.len()];
            let only_b = render(&p, &quiet, 0, &b);
            // Une grosse caisse connue du titre en cours, cherchée dans le mix à ±40 ms.
            let beat = 60.0 / x;
            let known = ((0.3 + 41.0 * beat) * SR) as usize;
            let low = |pcm: &[i16], i: usize| (0..16).map(|k| pcm[(i + k) * 2] as f64).sum::<f64>();
            let find = |pcm: &[i16], at: f64| -> f64 {
                let at = (at * SR) as i64;
                let score = |d: i64| (0..2400).step_by(8).map(|k| low(&a, known + k) * low(pcm, (at + d) as usize + k)).sum::<f64>();
                (-1920..1920).step_by(16).max_by(|p, q| score(*p).total_cmp(&score(*q))).unwrap() as f64 / SR
            };
            for n in [0.0, 2.0, 5.0, 9.0, 12.0, 15.0] {
                let at = p.start + p.drop + n * p.beat;
                let expected = 0.3 + ((at - 0.3) / beat).round() * beat - p.start;
                let off = find(&only_b.pcm, expected) * 1000.0;
                println!("{x}/{y} temps {n} : écart {off:.1} ms");
                assert!(off.abs() < 12.0, "temps {n} décalé de {off:.1} ms");
            }
        }
    }

    /// Titre qui finit en baissant : le suivant doit être tombé avant la baisse.
    #[test]
    fn mixes_leave_before_a_fade_out() {
        let b = song(119.0, 7, false, 0.1, 40);
        let ab = analyze(&b).unwrap();
        for (secs, slope) in [(8.0, 1.0), (16.0, 1.0), (30.0, 1.0), (16.0, 2.0)] {
            let mut a = song(124.0, 0, false, 0.3, 60);
            // Sans la fin calme : seule la baisse compte.
            a.truncate(((0.3 + 64.0 * 4.0 * 60.0 / 124.0) * SR) as usize * 2);
            let n = a.len() / 2;
            let from = n - (secs * SR) as usize;
            for i in from..n {
                let g = (1.0 - (i - from) as f64 / (n - from) as f64).powf(slope);
                a[i * 2] = (a[i * 2] as f64 * g) as i16;
                a[i * 2 + 1] = a[i * 2];
            }
            let (aa, fade) = (analyze(&a).unwrap(), from as f64 / SR);
            println!("baisse de {secs} s à {fade:.1} : plein volume jusqu'à {:.1}, fin {:.1}", aa.loud, aa.end);
            assert!(aa.loud > fade - 6.0 && aa.loud < fade + 0.12 * secs + 2.0);
            for turn in 0..8 {
                let p = plan(&aa, &ab, true, 16.0, turn, 0.0).unwrap();
                let out = p.start + p.drop;
                assert!(p.gesture != Gesture::Fade && out < fade + 0.12 * secs + 2.5 && out > fade - 15.0, "{secs} s : {p:?}, baisse à {fade}");
            }
            // Titres sans rythme : un écho, avant la baisse lui aussi.
            let calm = |x: &Analysis| Analysis { head: Zone::default(), tail: Zone::default(), ..x.clone() };
            let p = plan(&calm(&aa), &calm(&ab), true, 16.0, 0, 0.0).unwrap();
            assert!(p.gesture == Gesture::Echo && p.start + p.drop <= aa.loud, "{p:?}");
        }
    }

    #[test]
    fn plain_fade_and_short_tracks() {
        let (a, b) = (song(124.0, 0, false, 0.0, 30), song(90.0, 6, false, 0.0, 30));
        let (aa, ab) = (analyze(&a).unwrap(), analyze(&b).unwrap());
        let p = plan(&aa, &ab, false, 8.0, 3, 0.0).unwrap();
        assert_eq!((p.gesture, p.over), (Gesture::Fade, 8.0));
        assert!(p.start + p.over <= aa.duration);
        // Tempos et tonalités étrangers : jamais de superposition.
        for turn in 0..8 {
            assert_ne!(plan(&aa, &ab, true, 16.0, turn, 0.0).unwrap().gesture, Gesture::Blend);
        }
        // Avancé près de la fin : la transition se décale au lieu de disparaître.
        for turn in 0..8 {
            let late = plan(&aa, &ab, true, 16.0, turn, aa.end - 12.0).unwrap();
            assert!(late.start > aa.end - 12.0 && late.start + late.drop <= aa.end + 0.2, "{late:?}");
        }
        let short = Analysis { duration: 11.0, end: 11.0, ..Default::default() };
        assert!(plan(&aa, &short, true, 16.0, 0, 0.0).is_none());
    }
}
