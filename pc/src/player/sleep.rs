//! Minuteur de sommeil : règles communes aux trois apps. Mêmes règles que web/public/js/sleep.js et
//! player/Sleep.kt : les modifier ensemble. Il suit la musique (devices.rs) : réglé d'un
//! appareil, il arrête celui d'où sort le son.

use super::{Player, Repeat, Status};
use crate::reco::algo::End;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Durées proposées, en minutes.
pub const CHOICES: [u64; 3] = [15, 30, 60];
/// Le son baisse pendant les dernières secondes : avant l'heure prévue, et avant la fin du titre.
const FADE: f64 = 30.0;
const FADE_END: f64 = 10.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sleep {
    At(Instant),
    /// À la fin du titre.
    End,
}

impl Sleep {
    pub fn after(minutes: u64) -> Self {
        Sleep::At(Instant::now() + Duration::from_secs(minutes * 60))
    }

    fn left(at: Instant) -> f64 {
        at.saturating_duration_since(Instant::now()).as_secs_f64()
    }

    /// Tel qu'il circule entre les appareils : le temps qui reste, car leurs horloges diffèrent.
    pub fn json(s: Option<Self>) -> Value {
        match s {
            Some(Sleep::End) => json!({ "end": true }),
            Some(Sleep::At(t)) if Self::left(t) > 0.0 => json!({ "left": Self::left(t) }),
            _ => Value::Null,
        }
    }

    /// Reçu il y a `age` ; `None` s'il n'y en a pas, ou plus.
    pub fn parse(v: &Value, age: Duration) -> Option<Self> {
        if v["end"] == true {
            return Some(Sleep::End);
        }
        let left = Duration::try_from_secs_f64(v["left"].as_f64()?).ok()?.checked_sub(age)?;
        (!left.is_zero()).then(|| Instant::now().checked_add(left)).flatten().map(Sleep::At)
    }

    /// Volume à appliquer (0 à 1). `rest` : ce qu'il reste du titre (s), si on le sait.
    fn level(self, rest: Option<f64>) -> f32 {
        let x = match self {
            Sleep::At(t) => Self::left(t) / FADE,
            Sleep::End => rest.map_or(1.0, |r| r / FADE_END),
        };
        let x = x.clamp(0.0, 1.0) as f32;
        x * x
    }

    /// « 12 min », « Fin » : à côté de la lune.
    pub fn short(self) -> String {
        match self {
            Sleep::End => "Fin".into(),
            Sleep::At(t) => format!("{} min", (Self::left(t) / 60.0).ceil().max(1.0)),
        }
    }
}

impl Player {
    pub fn sleep(&self) -> Option<Sleep> {
        *self.sleep.lock().unwrap()
    }

    pub fn set_sleep(self: &Arc<Self>, s: Option<Sleep>) {
        // Une radio n'a pas de fin.
        let s = s.filter(|s| *s != Sleep::End || self.current().is_some_and(|t| !t.is_radio()));
        *self.sleep.lock().unwrap() = s;
        match s {
            Some(Sleep::End) => self.last_title(),
            Some(_) => {}
            None => self.engine.set_dim(1.0),
        }
    }

    /// À appeler souvent : baisse le son, puis arrête la musique à l'heure prévue.
    pub(super) fn sleep_step(self: &Arc<Self>) {
        let retrying = self.autoplay.load(Ordering::Relaxed) && matches!(*self.status.lock().unwrap(), Status::Error(_));
        let on = self.wants_play() || retrying;
        let before = self.sleep_heard.swap(on, Ordering::Relaxed);
        let Some(s) = self.sleep() else { return };
        let cur = self.current();
        match s {
            Sleep::End if cur.as_ref().is_none_or(|t| t.is_radio()) => return self.set_sleep(None),
            Sleep::At(t) if t <= Instant::now() => {
                // L'heure est passée pendant une pause : relancer la musique ne doit pas la couper aussitôt.
                if on && before {
                    self.pause();
                }
                return self.set_sleep(None);
            }
            _ => {}
        }
        let known = cur.and_then(|t| t.duration).is_some_and(|d| d > 0.0) || self.engine.decoded().1;
        self.engine.set_dim(s.level(known.then(|| self.duration() - self.position())));
    }

    /// Le titre est arrivé au bout : on enchaîne, ou le minuteur s'arrête là et le suivant attend, en pause.
    pub(super) fn title_over(self: &Arc<Self>) {
        if self.sleep() != Some(Sleep::End) {
            return self.advance(false);
        }
        self.end_listen(End::Done);
        let ready = {
            let mut q = self.queue.lock().unwrap();
            let next = match q.repeat {
                Repeat::One => Some(q.pos),
                _ if q.pos + 1 < q.order.len() => Some(q.pos + 1),
                Repeat::All => Some(0),
                Repeat::Off => None,
            };
            q.pos = next.unwrap_or(q.pos);
            next.is_some()
        };
        self.engine.set_playing(false);
        if ready {
            self.load_current(0.0, false);
        }
        self.set_sleep(None);
        self.save(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_over_the_last_seconds() {
        let at = |s: f64| Sleep::At(Instant::now() + Duration::from_secs_f64(s));
        assert_eq!(at(900.0).level(Some(2.0)), 1.0); // la fin du titre ne compte pas
        assert!((at(15.0).level(None) - 0.25).abs() < 0.01);
        assert_eq!([Some(60.0), Some(5.0), Some(0.0), None].map(|r| Sleep::End.level(r)), [1.0, 0.25, 0.0, 1.0]);
    }

    #[test]
    fn travels_between_devices() {
        let v = Sleep::json(Some(Sleep::after(30)));
        let Some(Sleep::At(t)) = Sleep::parse(&v, Duration::from_secs(60)) else { panic!() };
        assert!((Sleep::left(t) - 1740.0).abs() < 1.0);
        assert_eq!(Sleep::parse(&json!({ "left": 3 }), Duration::from_secs(5)), None); // déjà passé
        assert_eq!(Sleep::parse(&Sleep::json(Some(Sleep::End)), Duration::ZERO), Some(Sleep::End));
        for v in [Value::Null, json!({}), json!({ "left": -1 }), json!({ "left": 1e300 })] {
            assert_eq!(Sleep::parse(&v, Duration::ZERO), None);
        }
        assert_eq!((Sleep::End.short(), Sleep::after(15).short()), ("Fin".into(), "15 min".into()));
    }
}
