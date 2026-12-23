//! Transitions entre les titres, comme sur l'app Android (DjMixer.kt) :
//! - DJ : le titre suivant démarre sur un temps du titre en cours, à son tempo (±8 %),
//!   basses coupées ; à mi-parcours on échange les basses, puis le titre sortant part dans un
//!   passe-haut. Les temps restent alignés (petites corrections de vitesse) et le tempo revient
//!   doucement à la normale après la bascule.
//! - Fondu : fondu enchaîné (durée réglable, 8 s par défaut) (aussi quand le tempo n'est pas connu).

use super::audio::FxSet;
use super::beats::BeatGrid;
use super::{Player, Repeat, Status};
use crate::api::models::Track;
use crate::reco::algo::End;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transition {
    Dj,
    Fade,
    Off,
}

impl Transition {
    pub fn get() -> Transition {
        match crate::store::settings().get_str("transition").as_deref() {
            Some("fade") => Transition::Fade,
            Some("off") => Transition::Off,
            _ => Transition::Dj,
        }
    }
    pub fn set(t: Transition) {
        crate::store::settings().set("transition", match t {
            Transition::Dj => "dj",
            Transition::Fade => "fade",
            Transition::Off => "off",
        });
    }
    /// Durée choisie pour les transitions DJ et Fondu, en secondes (2 à 20, 8 par défaut).
    pub fn seconds() -> f64 {
        crate::store::settings().get_f64("transition_secs").unwrap_or(8.0).clamp(2.0, 20.0)
    }
    pub fn set_seconds(s: f64) {
        crate::store::settings().set("transition_secs", s.clamp(2.0, 20.0).round());
    }
    pub fn label(self) -> &'static str {
        match self {
            Transition::Dj => "DJ",
            Transition::Fade => "Fondu",
            Transition::Off => "Aucune",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Phase {
    #[default]
    Idle,
    Prep,
    Mix,
    Ramp,
}

#[derive(Clone)]
pub(super) struct Plan {
    cur_id: String,
    next: Track,
    /// Position dans `order` du titre suivant.
    next_pos: usize,
    start: f64,
    length: f64,
    rate: f64,
    a: Option<BeatGrid>,
    b: Option<BeatGrid>,
}

impl Plan {
    fn dj(&self) -> bool {
        self.a.is_some() && self.b.is_some()
    }
}

#[derive(Default)]
pub(super) struct MixState {
    phase: Phase,
    plan: Option<Plan>,
    speed: f64,
    ramp_from: f64,
    ramp_start: Option<Instant>,
    /// Titre pour lequel il était trop tard pour préparer un mix.
    skip_id: String,
    /// Titre dont on a déjà demandé le préchargement du suivant.
    prefetched_for: String,
}

fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Player {
    /// Titre suivant (et sa position dans `order`), si l'enchaînement est automatique.
    fn upcoming(&self) -> Option<(usize, Track)> {
        let q = self.queue.lock().unwrap();
        if q.repeat == Repeat::One || q.order.is_empty() {
            return None;
        }
        let pos = if q.pos + 1 < q.order.len() {
            q.pos + 1
        } else if q.repeat == Repeat::All && !q.shuffle {
            0
        } else {
            return None;
        };
        q.order.get(pos).and_then(|i| q.tracks.get(*i)).cloned().map(|t| (pos, t))
    }

    /// Remet le mixeur à zéro (nouveau titre chargé, déplacement…).
    pub(super) fn mix_reset(&self) {
        let mut m = self.mix.lock().unwrap();
        m.phase = Phase::Idle;
        m.plan = None;
    }

    /// Une transition vers le titre suivant est prête ou en cours : il ne peut plus changer.
    pub(super) fn next_committed(&self) -> bool {
        matches!(self.mix.lock().unwrap().phase, Phase::Prep | Phase::Mix)
    }

    pub(super) fn mix_step(self: &Arc<Self>) {
        let phase = self.mix.lock().unwrap().phase;
        match phase {
            Phase::Idle => self.plan_if_needed(),
            Phase::Prep => self.prep(),
            Phase::Mix => self.mix(),
            Phase::Ramp => self.ramp(),
        }
    }

    pub(super) fn cancel_mix(&self) {
        self.engine.aux_cancel();
        self.engine.set_rate(1.0);
        self.mix_reset();
    }

    /// Transition et durée du moment : celles de la playlist en cours, sinon celles de l'app.
    fn transition(&self) -> (Transition, f64) {
        use crate::playlists::Fade;
        let style = self.playlist_style().map(|(_, s)| s).unwrap_or_default();
        match style.transition {
            Fade::App => (Transition::get(), Transition::seconds()),
            Fade::Dj => (Transition::Dj, style.secs()),
            Fade::Fade => (Transition::Fade, style.secs()),
            Fade::Off => (Transition::Off, style.secs()),
        }
    }

    fn plan_if_needed(self: &Arc<Self>) {
        let (mode, secs) = self.transition();
        if mode == Transition::Off || !self.engine.is_playing() || *self.status.lock().unwrap() != Status::Ready {
            return;
        }
        let Some(cur) = self.current() else { return };
        let Some((next_pos, next)) = self.upcoming() else { return };
        if cur.is_on_air() || next.is_on_air() {
            return;
        }
        let duration = self.engine.duration_decoded().unwrap_or(0.0);
        if duration < 30.0 {
            return;
        }
        let pos = self.engine.position();
        // Analyse (tempo et niveau sonore) en DJ comme en Fondu.
        if let Some(pcm) = self.engine.current_pcm() {
            self.beats.request_pcm(&cur.id, pcm);
        }
        let next_file = match self.cache.cached(&next.id) {
            Some(f) => f,
            None => {
                let mut m = self.mix.lock().unwrap();
                if duration - pos < 60.0 && m.prefetched_for != cur.id {
                    m.prefetched_for = cur.id.clone();
                    drop(m);
                    self.prefetch_next();
                }
                return;
            }
        };
        self.beats.request_file(&next.id, next_file.clone());
        // Fin vraiment audible : on rogne le fondu de sortie déjà présent dans le morceau.
        let duration = match self.beats.levels(&cur.id) {
            Some(lv) if lv.end() > 30.0 && lv.end() < duration - 0.5 => lv.end(),
            _ => duration,
        };
        // Le titre suivant entre après son silence du début.
        let next_start = self.beats.levels(&next.id).map(|lv| lv.start()).filter(|s| *s > 0.05 && *s < 15.0).unwrap_or(0.0);
        if duration - pos > secs + 17.0 || self.mix.lock().unwrap().skip_id == cur.id {
            return;
        }
        let (a, b) = if mode == Transition::Dj { (self.beats.get(&cur.id), self.beats.get(&next.id)) } else { (None, None) };
        let mut plan = match (a, b) {
            (Some(a), Some(b)) if (1.0 - a.bpm / b.bpm).abs() <= 0.08 => {
                // Mix d'un nombre de temps multiple de 4 proche de la durée choisie,
                // commencé sur un début de mesure.
                let beats = ((secs / a.period() / 4.0).round() * 4.0).max(4.0);
                let length = a.period() * beats;
                let latest = duration - length - 0.4;
                let mut k = ((latest - a.offset()) / a.period()).floor() as i64;
                k -= k.rem_euclid(4);
                let start = a.offset() + k as f64 * a.period();
                Plan { cur_id: cur.id.clone(), next: next.clone(), next_pos, start, length, rate: a.bpm / b.bpm, a: Some(a), b: Some(b) }
            }
            _ => Plan { cur_id: cur.id.clone(), next: next.clone(), next_pos, start: duration - secs - 0.4, length: secs, rate: 1.0, a: None, b: None },
        };
        if plan.start <= pos + 0.3 {
            self.mix.lock().unwrap().skip_id = cur.id.clone(); // trop tard pour ce titre
            return;
        }
        if plan.start - pos > 3.0 {
            return; // on préparera plus tard
        }
        // Entrée : premier temps après le silence du début (DJ), ou fin du silence (Fondu).
        let entry = match plan.b {
            Some(b) => b.offset() + ((next_start - b.offset()) / b.period()).ceil().max(0.0) * b.period(),
            None => next_start,
        };
        if !plan.dj() {
            plan.rate = 1.0;
        }
        self.engine.aux_prepare(next_file, entry);
        self.engine.set_fx(FxSet::NEUTRAL, Some(FxSet { gain: 0.0, bass_cut: if plan.dj() { 1.0 } else { 0.0 }, hp_hz: 0.0, rate: plan.rate }));
        let mut m = self.mix.lock().unwrap();
        m.speed = plan.rate;
        m.plan = Some(plan);
        m.phase = Phase::Prep;
    }

    fn prep(self: &Arc<Self>) {
        let Some(p) = self.mix.lock().unwrap().plan.clone() else { return self.cancel_mix() };
        if self.current().map(|t| t.id) != Some(p.cur_id.clone()) || !self.engine.aux_active() {
            return self.cancel_mix();
        }
        let pos = self.engine.position();
        // On arme le départ un peu avant : le rendu audio le déclenche à l'échantillon près.
        if pos >= p.start - 0.5 {
            if !self.engine.aux_ready() {
                if pos > p.start + 2.0 {
                    self.cancel_mix();
                }
                return;
            }
            self.engine.aux_start_at(p.start);
            if pos >= p.start {
                self.mix.lock().unwrap().phase = Phase::Mix;
            }
        }
    }

    fn mix(self: &Arc<Self>) {
        let Some(p) = self.mix.lock().unwrap().plan.clone() else { return self.cancel_mix() };
        if self.current().map(|t| t.id) != Some(p.cur_id.clone()) || !self.engine.aux_active() {
            return self.cancel_mix();
        }
        let pos = self.engine.position();
        let duration = self.engine.duration_decoded().unwrap_or(p.start + p.length);
        let x = ((pos - p.start) / p.length).clamp(0.0, 1.0);
        let speed = self.mix.lock().unwrap().speed;
        if p.dj() {
            let swapped = x >= 0.5;
            let main = FxSet {
                gain: (1.0 - smooth(0.6, 1.0, x)) as f32,
                bass_cut: if swapped { 1.0 } else { 0.0 },
                hp_hz: if x > 0.55 { (40.0 + 900.0 * smooth(0.55, 1.0, x)) as f32 } else { 0.0 },
                rate: 1.0,
            };
            let rate = self.sync_beats(&p, speed);
            let aux = FxSet { gain: smooth(0.0, 0.3, x) as f32, bass_cut: if swapped { 0.0 } else { 1.0 }, hp_hz: 0.0, rate };
            self.engine.set_fx(main, Some(aux));
        } else {
            let a = x * std::f64::consts::FRAC_PI_2;
            self.engine.set_fx(FxSet { gain: a.cos() as f32, ..FxSet::NEUTRAL }, Some(FxSet { gain: a.sin() as f32, ..FxSet::NEUTRAL }));
        }
        if x >= 1.0 || duration - pos < 0.25 {
            self.handoff(&p);
        }
    }

    /// Garde les temps du titre suivant alignés sur ceux du titre en cours.
    fn sync_beats(&self, p: &Plan, speed: f64) -> f64 {
        let (main_pos, aux_pos) = self.engine.positions();
        let (Some(a), Some(b), Some(aux_pos)) = (p.a, p.b, aux_pos) else { return speed };
        let main_beat = (main_pos - a.offset()) / a.period();
        let aux_beat = (aux_pos - b.offset()) / b.period();
        let mut err = (aux_beat - aux_beat.floor()) - (main_beat - main_beat.floor());
        if err > 0.5 {
            err -= 1.0;
        }
        if err < -0.5 {
            err += 1.0;
        }
        // err > 0 : le titre suivant est en avance, on le ralentit un peu.
        // Correction douce et bornée (±1,5 %) : avant, la vitesse sautait par paliers jusqu'à ±4 %
        // et faisait « tanguer » le son ; près d'un demi-temps d'écart, on ne corrige pas (sens incertain).
        let err = if err.abs() > 0.4 { 0.0 } else { err };
        let target = (p.rate * (1.0 - 0.03 * err)).clamp(p.rate * 0.985, p.rate * 1.015);
        let mut m = self.mix.lock().unwrap();
        m.speed += (target - m.speed) * 0.15;
        m.speed
    }

    /// Fin du mix : le second lecteur devient le principal, la file avance sans recharger.
    fn handoff(self: &Arc<Self>, p: &Plan) {
        let rate = self.mix.lock().unwrap().speed;
        if !self.engine.promote_aux() {
            return self.cancel_mix();
        }
        self.engine.set_fx(FxSet { rate, ..FxSet::NEUTRAL }, None);
        self.load_gen.fetch_add(1, Ordering::SeqCst);
        self.end_listen(End::Done);
        {
            let mut q = self.queue.lock().unwrap();
            if p.next_pos < q.order.len() {
                q.pos = p.next_pos;
            }
        }
        *self.status.lock().unwrap() = Status::Ready;
        self.push_history(&p.next);
        self.save(true);
        self.prefetch_next();
        let mut m = self.mix.lock().unwrap();
        m.plan = None;
        if (rate - 1.0).abs() > 0.001 {
            m.ramp_from = rate;
            m.ramp_start = Some(Instant::now());
            m.phase = Phase::Ramp;
        } else {
            m.phase = Phase::Idle;
        }
    }

    /// Retour progressif au tempo d'origine (8 s).
    fn ramp(&self) {
        let (from, start) = {
            let m = self.mix.lock().unwrap();
            (m.ramp_from, m.ramp_start.unwrap_or_else(Instant::now))
        };
        let t = (start.elapsed().as_secs_f64() / 8.0).clamp(0.0, 1.0);
        self.engine.set_rate(from + (1.0 - from) * smooth(0.0, 1.0, t));
        if t >= 1.0 {
            self.mix.lock().unwrap().phase = Phase::Idle;
        }
    }
}
