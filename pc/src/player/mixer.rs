//! Transitions entre les titres, comme sur l'app Android (DjMixer.kt) : le geste est choisi et le
//! son du mix fabriqué à l'avance par `dj.rs`, puis le moteur audio le joue à l'échantillon près.
//! Ici on décide quand s'y prendre, et on fait avancer la file quand le titre suivant tombe.

use super::audio::{self, Source};
use super::dj::{self, Gesture};
use super::{Player, Repeat, Status};
use crate::api::models::Track;
use crate::reco::algo::End;
use std::sync::Arc;
use std::sync::atomic::Ordering;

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
        crate::shared::set("transition", match t {
            Transition::Dj => "dj",
            Transition::Fade => "fade",
            Transition::Off => "off",
        });
    }
    /// Durée choisie, en secondes (2 à 20). Par défaut 16 en DJ, 8 en Fondu.
    pub fn seconds() -> f64 {
        let usual = if Transition::get() == Transition::Dj { 16.0 } else { 8.0 };
        crate::store::settings().get_f64("transition_secs").unwrap_or(usual).clamp(2.0, 20.0)
    }
    /// `done` : le curseur est lâché, la durée peut partir vers les autres appareils.
    pub fn set_seconds(s: f64, done: bool) {
        let s = s.clamp(2.0, 20.0).round();
        if done {
            crate::shared::set("transition_secs", s);
        } else {
            crate::store::settings().set("transition_secs", s);
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Transition::Dj => "DJ",
            Transition::Fade => "Fondu",
            Transition::Off => "Aucune",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Transition::Dj => "Scratch, montée, écho… calés sur la musique.",
            Transition::Fade => "Le titre baisse pendant que le suivant monte.",
            Transition::Off => "Un titre finit, le suivant commence.",
        }
    }
}

/// On fabrique le mix cette durée avant qu'il commence.
const AHEAD: f64 = 14.0;
/// Temps qu'il faut pour le fabriquer, au pire.
const NEEDED: f64 = 3.0;

#[derive(Clone)]
struct Job {
    cur: Track,
    next: Track,
    /// Position dans `order` du titre suivant.
    next_pos: usize,
    plan: dj::Plan,
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    /// Le son du mix est en fabrication.
    Making,
    /// Prêt : le moteur le lancera tout seul.
    Armed(Job),
    /// Le titre suivant a pris le dessus, le mix se termine.
    Tail(Job),
}

#[derive(Default)]
pub(super) struct MixState {
    phase: Phase,
    /// Change à chaque abandon : un mix fabriqué pour rien est jeté.
    generation: u64,
    /// Dernier préchargement demandé : titre suivant, et quand.
    prefetched: Option<(String, std::time::Instant)>,
    /// Titre dont le mix n'a pas pu être fait.
    failed_for: String,
}

/// La transition telle qu'on l'entend, pour l'animation à l'écran.
#[derive(Clone)]
pub struct MixView {
    pub plan: dj::Plan,
    pub from: Track,
    pub to: Track,
    /// Où en est le mix (s).
    pub at: f64,
}

impl MixView {
    /// Fin de l'animation : le titre sortant est fini, et le suivant est tombé depuis une mesure.
    pub fn end(&self) -> f64 {
        self.plan.over.max(self.plan.drop + 4.0 * self.plan.beat)
    }
}

impl Player {
    /// Titre suivant (et sa position dans `order`), si l'enchaînement est automatique.
    pub(super) fn upcoming(&self) -> Option<(usize, Track)> {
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

    /// Oublie la transition prévue (nouveau titre chargé, déplacement…).
    pub(super) fn mix_reset(&self) {
        let mut m = self.mix.lock().unwrap();
        m.phase = Phase::Idle;
        m.generation += 1;
        m.failed_for.clear();
    }

    /// La transition vers le titre suivant a commencé (ou presque) : il ne peut plus changer.
    pub(super) fn next_committed(&self) -> bool {
        match &self.mix.lock().unwrap().phase {
            Phase::Armed(j) => self.engine.position() >= j.plan.start - 1.0,
            _ => false,
        }
    }

    pub(super) fn cancel_mix(&self) {
        self.mix_reset();
        self.engine.disarm();
    }

    /// Rien ne suivra le titre en cours : le mix prévu n'aura pas lieu. Si le suivant a déjà pris le
    /// dessus, c'est lui le dernier.
    pub(super) fn last_title(self: &Arc<Self>) {
        self.mix_step();
        let coming = matches!(self.mix.lock().unwrap().phase, Phase::Armed(_) | Phase::Making);
        if coming {
            self.cancel_mix();
        }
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

    /// Le geste de DJ qu'on entend en ce moment, s'il y en a un.
    pub fn mix_view(&self) -> Option<MixView> {
        let at = self.engine.mix_position()?;
        let m = self.mix.lock().unwrap();
        let (Phase::Armed(j) | Phase::Tail(j)) = &m.phase else { return None };
        let v = MixView { plan: j.plan.clone(), from: j.cur.clone(), to: j.next.clone(), at };
        (v.plan.gesture != Gesture::Fade && at < v.end()).then_some(v)
    }

    pub(super) fn mix_step(self: &Arc<Self>) {
        let mut m = self.mix.lock().unwrap();
        match &m.phase {
            Phase::Idle => {
                drop(m);
                self.prepare_mix();
            }
            Phase::Making => {}
            Phase::Armed(job) => {
                let job = job.clone();
                if self.engine.take_dropped() {
                    m.phase = Phase::Tail(job.clone());
                    drop(m);
                    self.hand_over(&job);
                    return;
                }
                drop(m);
                // La file ou le réglage a changé avant le départ : on refait.
                let same = self.current().is_some_and(|t| t.id == job.cur.id)
                    && (self.next_committed() || self.upcoming().is_some_and(|(_, t)| t.id == job.next.id) && self.transition().0 != Transition::Off);
                if !same {
                    self.cancel_mix();
                }
            }
            Phase::Tail(_) => {
                if self.engine.mix_finished() {
                    m.phase = Phase::Idle;
                }
            }
        }
    }

    fn prepare_mix(self: &Arc<Self>) {
        let (mode, secs) = self.transition();
        // Minuteur à la fin du titre : rien ne suit, il va jusqu'à sa vraie fin.
        if self.sleep() == Some(super::sleep::Sleep::End) {
            return;
        }
        if mode == Transition::Off || !self.engine.is_playing() || *self.status.lock().unwrap() != Status::Ready {
            return;
        }
        let Some(cur) = self.current() else { return };
        let Some((next_pos, next)) = self.upcoming() else { return };
        if cur.is_on_air() || next.is_on_air() {
            return;
        }
        let Some(source) = self.engine.current_pcm() else { return };
        let duration = self.engine.duration_decoded().unwrap_or(0.0);
        if duration < 30.0 {
            return;
        }
        let pos = self.engine.position();
        self.beats.request_pcm(&cur.id, source.clone());
        let Some(file) = self.cache.cached(&next.id) else {
            let mut m = self.mix.lock().unwrap();
            // Redemandé de temps en temps : un téléchargement raté ne prive pas de transition.
            let asked = m.prefetched.as_ref().is_some_and(|(id, at)| *id == next.id && at.elapsed().as_secs() < 20);
            if duration - pos < 120.0 && !asked {
                m.prefetched = Some((next.id.clone(), std::time::Instant::now()));
                drop(m);
                self.prefetch_next();
            }
            return;
        };
        self.beats.request_file(&next.id, file.clone());
        // Aucun mix ne commence plus de deux minutes avant la fin.
        if duration - pos > 120.0 {
            return;
        }
        let (Some(a), Some(b)) = (self.beats.get(&cur.id), self.beats.get(&next.id)) else { return };
        let Some(plan) = dj::plan(&a, &b, mode == Transition::Dj, secs, turn(), pos + NEEDED) else { return };
        if plan.start - pos > AHEAD {
            return;
        }
        let job = Job { cur, next, next_pos, plan };
        let generation = {
            let mut m = self.mix.lock().unwrap();
            if m.failed_for == job.cur.id {
                return;
            }
            m.phase = Phase::Making;
            m.generation
        };
        let me = self.clone();
        std::thread::spawn(move || {
            let armed = me.make_mix(&job, &source, &file, generation);
            let mut m = me.mix.lock().unwrap();
            if m.generation != generation {
                return;
            }
            if armed {
                m.phase = Phase::Armed(job);
            } else {
                m.failed_for = job.cur.id;
                m.phase = Phase::Idle;
            }
        });
    }

    fn make_mix(&self, job: &Job, source: &Arc<Source>, file: &std::path::PathBuf, generation: u64) -> bool {
        let Ok((next, info)) = audio::decode_file_pcm(file) else { return false };
        let mix = {
            let Ok(a) = source.pcm.read() else { return false };
            dj::render(&job.plan, &a, 0, &next)
        };
        // Vérifié et armé d'un bloc : un abandon entre les deux laisserait un mix orphelin.
        let m = self.mix.lock().unwrap();
        m.generation == generation && self.engine.arm(source, job.plan.start, job.plan.drop, mix, next, info)
    }

    /// Le titre suivant a pris le dessus : la file avance, sans rien recharger.
    fn hand_over(self: &Arc<Self>, job: &Job) {
        self.load_gen.fetch_add(1, Ordering::SeqCst);
        self.end_listen(End::Done);
        {
            let mut q = self.queue.lock().unwrap();
            let there = |p: usize, q: &super::Queue| q.order.get(p).and_then(|i| q.tracks.get(*i)).is_some_and(|t| t.id == job.next.id);
            if there(job.next_pos, &q) {
                q.pos = job.next_pos;
            } else if there(q.pos + 1, &q) {
                q.pos += 1;
            }
        }
        *self.status.lock().unwrap() = Status::Ready;
        if job.plan.gesture != Gesture::Fade {
            let next = turn() + 1;
            crate::store::settings().set("dj_turn", next as f64);
        }
        self.push_history(&job.next);
        self.save(true);
        self.prefetch_next();
    }
}

/// Numéro de la prochaine transition DJ : fait tourner les gestes, même après un redémarrage.
fn turn() -> u32 {
    crate::store::settings().get_f64("dj_turn").unwrap_or(0.0) as u32
}
