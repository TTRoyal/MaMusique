//! Note chaque écoute (finie, passée, arrêtée) et continue la musique : quand le dernier titre de
//! la file commence, on ajoute des titres proches à la suite. Deux titres ajoutés passés
//! d'affilée : on remplace la suite par une autre direction. Comme SmartQueue.kt sur Android.

use super::{Player, Repeat};
use crate::api::models::Track;
use crate::reco;
use crate::reco::algo::{End, Listen, main_artist};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Smart {
    /// Titre en cours d'écoute, temps réellement écouté et durée (s).
    listening: Option<(Track, f64, f64)>,
    /// Radio ou épisode en cours, et le temps écouté pas encore noté (s) : il compte dans le bilan.
    air: Option<(Track, f64)>,
    /// Recommandations en pause pendant ce titre, même un moment : il ne sera pas noté.
    paused: bool,
    last_tick: Option<Instant>,
    /// Artistes des titres ajoutés par l'app et passés d'affilée.
    skipped: Vec<String>,
    busy: bool,
    tried: Option<(String, Instant)>,
}

impl Player {
    /// L'écoute en cours est terminée : à appeler avant de changer de titre.
    pub(super) fn end_listen(&self, end: End) {
        self.note_episode(true);
        self.end_air();
        let mut s = self.smart.lock().unwrap();
        let Some((track, played, duration)) = s.listening.take() else { return };
        let paused = std::mem::take(&mut s.paused) || reco::pause::on();
        if played < 0.5 {
            return;
        }
        // Une transition DJ ou « suivant » tout à la fin : c'est une écoute complète.
        let end = if end == End::Skip && duration > 0.0 && played >= duration * 0.8 { End::Done } else { end };
        let playlist = {
            let q = self.queue.lock().unwrap();
            q.playlist.clone().filter(|_| !q.auto.contains(&track.id))
        };
        let l = Listen { track, at: reco::log::now_ms(), played, duration, end, playlist };
        if l.early_skip() && self.queue.lock().unwrap().auto.contains(&l.track.id) {
            s.skipped.push(main_artist(&l.track));
        } else if l.weight() > 0.0 {
            s.skipped.clear();
        }
        drop(s);
        if paused {
            return self.history.remove(&l.track.id);
        }
        // Pendant une soirée, ce sont aussi les goûts des invités.
        if !crate::party::active() {
            reco::log::listen(&l);
        }
    }

    /// Note le temps passé sur la radio ou l'épisode en cours. Il compte dans le bilan, jamais dans
    /// les recommandations : c'est un événement à part (`onair`), pas une écoute.
    fn end_air(&self) {
        let Some((track, played)) = self.smart.lock().unwrap().air.take() else { return };
        if played >= 1.0 && !crate::party::active() && !reco::pause::on() {
            reco::log::air(&track, played);
        }
    }

    /// Le temps de radio ou de podcast s'ajoute tant que ça joue. Noté par tranches de dix minutes
    /// au plus : une radio n'a pas de fin, et rien ne doit se perdre si l'app est fermée d'un coup.
    fn air_step(&self, cur: &Track, elapsed: f64) {
        let full = {
            let mut s = self.smart.lock().unwrap();
            match &mut s.air {
                Some(a) if a.0.id == cur.id => {
                    a.1 += elapsed;
                    a.1 >= 600.0
                }
                Some(_) => true,
                None => false,
            }
        };
        if full {
            self.end_air();
        }
        self.smart.lock().unwrap().air.get_or_insert_with(|| (cur.clone(), 0.0));
    }

    pub(super) fn smart_step(self: &Arc<Self>) {
        let elapsed = {
            let mut s = self.smart.lock().unwrap();
            s.last_tick.replace(Instant::now()).map(|t| t.elapsed()).unwrap_or_default().min(Duration::from_secs(1))
        };
        if !self.is_playing() {
            // En pause : le temps de radio ou de podcast déjà écouté est noté tout de suite.
            self.end_air();
            return;
        }
        // Les radios et les podcasts ne disent rien de tes goûts musicaux : leur temps est noté à part.
        let Some(cur) = self.current() else { return };
        if cur.is_on_air() {
            return self.air_step(&cur, elapsed.as_secs_f64());
        }
        let duration = self.duration();
        let changed = self.smart.lock().unwrap().listening.as_ref().is_some_and(|l| l.0.id != cur.id);
        if changed {
            self.end_listen(End::Stop);
        }
        {
            let paused = reco::pause::on();
            let mut s = self.smart.lock().unwrap();
            s.paused |= paused;
            let l = s.listening.get_or_insert_with(|| (cur.clone(), 0.0, 0.0));
            if l.0.id == cur.id {
                l.1 += elapsed.as_secs_f64();
                l.2 = duration;
            }
        }
        self.continue_if_needed(&cur);
    }

    fn continue_if_needed(self: &Arc<Self>, cur: &Track) {
        // En soirée, c'est l'hôte qui remplit la file.
        if crate::party::active() || self.playlist_style().is_some_and(|(_, s)| !s.go_on) {
            return;
        }
        // Pris avant la file : end_listen verrouille dans l'ordre inverse.
        let skips = self.smart.lock().unwrap().skipped.len();
        let (heard, in_queue, is_auto) = {
            let q = self.queue.lock().unwrap();
            if q.repeat != Repeat::Off {
                return;
            }
            let is_auto = q.auto.contains(&cur.id);
            let last = q.pos + 1 >= q.order.len();
            if !last && !(is_auto && skips >= 2) {
                return;
            }
            let heard: Vec<Track> = q.order.iter().take(q.pos + 1).filter_map(|i| q.tracks.get(*i)).filter(|t| !t.is_on_air()).cloned().collect();
            (heard, q.tracks.iter().map(|t| t.id.clone()).collect::<HashSet<_>>(), is_auto)
        };
        let avoid: HashSet<String> = {
            let mut s = self.smart.lock().unwrap();
            let turn = is_auto && s.skipped.len() >= 2;
            // Un seul essai par minute pour un même titre (hors ligne…).
            let tried = s.tried.as_ref().is_some_and(|(id, at)| *id == cur.id && at.elapsed() < Duration::from_secs(60));
            if s.busy || (tried && !turn) {
                return;
            }
            s.busy = true;
            s.tried = Some((cur.id.clone(), Instant::now()));
            if turn { s.skipped.drain(..).collect() } else { HashSet::new() }
        };
        let me = self.clone();
        let from = cur.id.clone();
        std::thread::spawn(move || {
            let turn = !avoid.is_empty();
            let tracks = reco::next(&me.api, &me.history(), &heard, in_queue, avoid);
            me.append_auto(tracks, turn, &from);
            me.smart.lock().unwrap().busy = false;
        });
    }

    fn append_auto(self: &Arc<Self>, tracks: Vec<Track>, turn: bool, from: &str) {
        if tracks.is_empty() {
            return;
        }
        {
            let mut q = self.queue.lock().unwrap();
            // Entre-temps tu as pu lancer autre chose.
            let Some(id) = q.current().map(|t| t.id.clone()) else { return };
            let valid = if turn { q.auto.contains(&id) } else { id == from && q.pos + 1 >= q.order.len() };
            if !valid {
                return;
            }
            q.append_auto(tracks, turn);
        }
        self.save(true);
        self.prefetch_next();
    }
}

#[cfg(test)]
mod tests {
    use super::super::Queue;
    use crate::api::models::Track;

    fn t(id: &str) -> Track {
        Track { id: id.into(), ..Default::default() }
    }

    #[test]
    fn replaces_only_what_the_app_added() {
        let mut q = Queue { tracks: vec![t("a")], order: vec![0], ..Default::default() };
        q.append_auto(vec![t("x"), t("y"), t("z")], false);
        q.pos = 1;
        // « b », choisi à la main, reste devant la nouvelle suite.
        q.tracks.push(t("b"));
        q.order.insert(2, 4);
        q.append_auto(vec![t("n")], true);
        let next: Vec<&str> = q.up_next().iter().map(|(_, t)| t.id.as_str()).collect();
        assert_eq!(next, ["b", "n"]);
        assert_eq!(q.current().unwrap().id, "x");
        assert_eq!(q.before_auto(), 3);
    }
}
