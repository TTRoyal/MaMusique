//! La file pendant une soirée (mode party) : vide au début, remplie par l'hôte et ses invités.
//! La file d'avant est mise de côté sur le disque et rendue à la fin, même après un plantage.
//! Comme GuestQueue.kt sur Android.

use super::{Player, Queue, Status};
use crate::api::models::Track;
use crate::reco::algo::End;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

const FILE: &str = "party_queue.json";

/// La file mise de côté.
#[derive(Serialize, Deserialize)]
pub(super) struct Aside {
    pub queue: Queue,
    pub position: f64,
}

/// File mise de côté par une soirée qui n'a pas été terminée (app fermée, plantage).
pub(super) fn take_aside() -> Option<Aside> {
    let saved: Option<Aside> = crate::store::read_json(FILE);
    crate::store::delete(FILE);
    saved.filter(|a| a.queue.current().is_some())
}

impl Queue {
    /// Place `t` après les titres placés par les invités (`guests`) ou par l'hôte, mais avant la
    /// suite automatique ; s'il était déjà à venir plus loin, il avance. `committed` : le titre
    /// suivant est déjà engagé dans une transition, on ne passe pas devant. Renvoie sa place à
    /// venir (1 = le prochain).
    pub(super) fn insert_guest(&mut self, t: Track, guests: &HashSet<String>, committed: bool) -> usize {
        let from = self.first_free(committed);
        if from == self.pos + 2 && self.tracks[self.order[self.pos + 1]].id == t.id {
            return 1;
        }
        let (tracks, mut n) = (&self.tracks, 0);
        self.order.retain(|i| {
            n += 1;
            n <= from || tracks.get(*i).is_none_or(|x| x.id != t.id)
        });
        let placed = |i: &usize| self.tracks.get(*i).is_some_and(|x| guests.contains(&x.id) || self.placed.contains(&x.id));
        let last = self.order[from..].iter().rposition(placed).map_or(0, |p| p + 1);
        let at = (from + last).min(self.before_auto()).max(from);
        self.auto.remove(&t.id);
        self.order.insert(at, self.tracks.len());
        self.tracks.push(t);
        at - self.pos
    }

    /// `tracks[index]` devient le titre en cours ; les titres choisis restent, et la suite de
    /// `tracks` remplace les suggestions.
    fn play_over(&mut self, mut tracks: Vec<Track>, index: usize) {
        let rest = tracks.split_off(index + 1);
        let Some(chosen) = tracks.pop() else { return };
        let at = if self.current().is_some() { self.pos + 1 } else { 0 };
        let mut known = HashSet::from([chosen.id.clone()]);
        let next = self.order.split_off(at.min(self.order.len()));
        self.auto.remove(&chosen.id);
        self.order.push(self.tracks.len());
        self.tracks.push(chosen);
        for i in next {
            if self.tracks.get(i).is_some_and(|t| !self.auto.contains(&t.id) && known.insert(t.id.clone())) {
                self.order.push(i);
            }
        }
        for t in rest.into_iter().take(100) {
            if known.insert(t.id.clone()) {
                self.auto.insert(t.id.clone());
                self.order.push(self.tracks.len());
                self.tracks.push(t);
            }
        }
        self.pos = at;
    }

    /// Première position de `order` qu'on peut encore changer.
    fn first_free(&self, committed: bool) -> usize {
        (self.pos + 1 + usize::from(committed && self.pos + 1 < self.order.len())).min(self.order.len())
    }

    /// Déplace le titre `id`, en position `from`, vers la position `to` (toutes deux dans `order`).
    pub fn shift(&mut self, from: usize, to: usize, id: &str, committed: bool) -> bool {
        let first = self.first_free(committed);
        let here = self.order.get(from).and_then(|i| self.tracks.get(*i)).is_some_and(|t| t.id == id);
        if !here || from < first || from == to {
            return false;
        }
        let i = self.order.remove(from);
        self.order.insert(to.clamp(first, self.order.len()), i);
        // Choisi par l'hôte : il garde sa place devant les prochains ajouts et la suite automatique,
        // sauf une suggestion seulement changée de place parmi les autres.
        let at = to.clamp(first, self.order.len() - 1);
        let after_auto = at > first && self.tracks.get(self.order[at - 1]).is_some_and(|t| self.auto.contains(&t.id));
        if !(after_auto && self.auto.contains(id)) {
            self.auto.remove(id);
            self.placed.insert(id.to_string());
        }
        true
    }

    /// Rend la file mise de côté `old` sans couper le titre en cours : elle reprend juste après.
    fn resume_after_current(&mut self, mut old: Queue) {
        if let Some(cur) = self.current().cloned() {
            if old.current().is_none_or(|t| t.id != cur.id) {
                old.order.insert(old.pos.min(old.order.len()), old.tracks.len());
                old.tracks.push(cur);
            }
        }
        *self = old;
    }
}

impl Player {
    /// Titre `id` déplacé par toi dans la file ; faux s'il ne peut plus bouger.
    pub fn move_in_queue(self: &Arc<Self>, from: usize, to: usize, id: &str) -> bool {
        let committed = self.next_committed();
        let moved = self.queue.lock().unwrap().shift(from, to, id, committed);
        if moved {
            self.save(true);
            self.prefetch_next();
        }
        moved
    }

    /// Retire le titre `id` de la file ; faux s'il est déjà en train d'arriver (transition).
    pub fn remove_from_queue(self: &Arc<Self>, at: usize, id: &str) -> bool {
        let committed = self.next_committed();
        {
            let mut q = self.queue.lock().unwrap();
            let here = q.order.get(at).and_then(|i| q.tracks.get(*i)).is_some_and(|t| t.id == id);
            if !here || at < q.first_free(committed) {
                return false;
            }
            q.order.remove(at);
        }
        self.save(true);
        self.prefetch_next();
        true
    }

    /// Retire tous ces titres à venir (invité retiré de la soirée).
    pub fn remove_upcoming(self: &Arc<Self>, ids: &HashSet<String>) {
        let committed = self.next_committed();
        {
            let mut q = self.queue.lock().unwrap();
            let first = q.first_free(committed);
            let Queue { order, tracks, .. } = &mut *q;
            let mut n = 0;
            order.retain(|i| {
                n += 1;
                n <= first || tracks.get(*i).is_none_or(|t| !ids.contains(&t.id))
            });
        }
        self.save(true);
        self.prefetch_next();
    }

    /// Plus rien ne joue parce que la file est finie.
    pub(super) fn ended(&self) -> bool {
        !self.is_playing() && self.engine.decoded().1 && self.position() >= self.duration() - 0.05
    }

    /// Début de soirée : la file est mise de côté et vidée. Le titre en cours finit s'il joue.
    pub fn begin_party(self: &Arc<Self>) {
        self.end_listen(End::Stop);
        self.cancel_mix();
        let playing = self.wants_play();
        {
            let mut q = self.queue.lock().unwrap();
            if q.current().is_some() {
                crate::store::write_json(FILE, &Aside { queue: q.clone(), position: self.position() });
            }
            let cur = q.current().cloned().filter(|_| playing);
            // Ni aléatoire ni répétition : les titres passent dans l'ordre que voient les invités.
            *q = Queue { order: (0..cur.iter().len()).collect(), tracks: cur.into_iter().collect(), ..Default::default() };
        }
        if !playing {
            self.load_gen.fetch_add(1, Ordering::SeqCst);
            self.engine.stop();
            *self.status.lock().unwrap() = Status::Idle;
        }
        self.save(true);
    }

    /// Fin de soirée : la file d'avant revient, après le titre en cours s'il joue, sinon en pause.
    pub fn end_party(self: &Arc<Self>) {
        let Some(aside) = take_aside() else { return };
        self.end_listen(End::Stop);
        self.cancel_mix();
        if self.wants_play() {
            self.queue.lock().unwrap().resume_after_current(aside.queue);
            self.save(true);
            self.prefetch_next();
        } else {
            *self.queue.lock().unwrap() = aside.queue;
            self.load_current(aside.position, false);
        }
    }

    /// Lecture lancée depuis une page pendant une soirée : tout de suite, sans perdre les titres des invités.
    pub fn play_in_party(self: &Arc<Self>, tracks: Vec<Track>, index: usize) {
        if index >= tracks.len() {
            return;
        }
        self.end_listen(End::Stop);
        self.queue.lock().unwrap().play_over(tracks, index);
        self.load_current(0.0, true);
    }

    /// Reprend la soirée d'un autre de tes appareils, après `begin_party` ; `tracks` est dans l'ordre de lecture.
    pub fn join_party(self: &Arc<Self>, tracks: Vec<Track>, index: usize, position: f64, playing: bool, auto: HashSet<String>) {
        {
            let mut q = self.queue.lock().unwrap();
            let n = tracks.len();
            // Ce qui n'est pas une suggestion a été choisi : les prochains ajouts passent après.
            let placed = tracks.iter().skip(index + 1).filter(|t| !auto.contains(&t.id)).map(|t| t.id.clone()).collect();
            *q = Queue { tracks, order: (0..n).collect(), pos: index.min(n.saturating_sub(1)), auto, placed, ..Default::default() };
        }
        self.load_current(position, playing);
    }

    /// La soirée continue sur un autre de tes appareils : silence ici, et la file d'avant revient.
    pub fn leave_party(self: &Arc<Self>) {
        self.cancel_mix();
        self.load_gen.fetch_add(1, Ordering::SeqCst);
        self.engine.stop();
        self.autoplay.store(false, Ordering::Relaxed);
        *self.status.lock().unwrap() = Status::Idle;
        match take_aside() {
            Some(a) => {
                *self.queue.lock().unwrap() = a.queue;
                self.load_current(a.position, false);
            }
            None => {
                *self.queue.lock().unwrap() = Queue::default();
                self.save(true);
            }
        }
    }

    /// Ajoute des suggestions en fin de file (bouton « Remplir ») ; démarre s'il n'y avait rien.
    pub fn fill(self: &Arc<Self>, tracks: Vec<Track>) {
        let ended = self.ended();
        let empty = {
            let mut q = self.queue.lock().unwrap();
            let empty = q.current().is_none();
            q.append_auto(tracks, false);
            empty
        };
        if empty {
            self.load_current(0.0, true);
        } else if ended {
            self.advance(true);
        } else {
            self.save(true);
            self.prefetch_next();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str) -> Track {
        Track { id: id.into(), ..Default::default() }
    }

    fn queue(ids: &[&str]) -> Queue {
        Queue { tracks: ids.iter().map(|i| t(i)).collect(), order: (0..ids.len()).collect(), ..Default::default() }
    }

    fn next(q: &Queue) -> Vec<&str> {
        q.up_next().iter().map(|(_, t)| t.id.as_str()).collect()
    }

    #[test]
    fn guests_play_in_turn_before_the_rest() {
        let mut q = queue(&["a", "b", "c"]);
        let mut guests = HashSet::new();
        // « c » était déjà plus loin dans la file : il avance, sans doublon.
        for (id, place) in [("x", 1), ("c", 2), ("y", 3)] {
            assert_eq!(q.insert_guest(t(id), &guests, false), place);
            guests.insert(id.to_string());
        }
        assert_eq!(next(&q), ["x", "c", "y", "b"]);
        assert_eq!(q.current().unwrap().id, "a");
        // Transition déjà lancée vers « x » : rien ne passe devant lui.
        assert_eq!(q.insert_guest(t("z"), &HashSet::new(), true), 2);
        assert_eq!(q.insert_guest(t("x"), &guests, true), 1);
        assert_eq!(next(&q), ["x", "z", "c", "y", "b"]);
    }

    #[test]
    fn host_order_is_kept_when_guests_add() {
        let mut q = queue(&["a"]);
        q.append_auto(vec![t("s1"), t("s2"), t("s3")], false);
        let mut guests = HashSet::new();
        // Un titre d'invité passe devant les suggestions.
        assert_eq!(q.insert_guest(t("g1"), &guests, false), 1);
        guests.insert("g1".to_string());
        // L'hôte remonte une suggestion : les prochains ajouts ne passent pas devant elle.
        assert!(q.shift(3, 1, "s2", false));
        assert_eq!(q.insert_guest(t("g2"), &guests, false), 3);
        assert_eq!(next(&q), ["s2", "g1", "g2", "s1", "s3"]);
        // Mauvais titre, titre en cours, ou titre engagé dans une transition : refusé.
        assert!(!q.shift(2, 1, "s1", false));
        assert!(!q.shift(0, 2, "a", false));
        assert!(!q.shift(1, 2, "s2", true));
        // Rien ne passe devant un titre engagé.
        assert!(q.shift(5, 1, "s3", true));
        assert_eq!(next(&q), ["s2", "s3", "g1", "g2", "s1"]);
    }

    #[test]
    fn a_suggestion_moved_among_the_others_stays_one() {
        let mut q = queue(&["a", "g1"]);
        q.append_auto(vec![t("s1"), t("s2"), t("s3")], false);
        assert!(q.shift(2, 3, "s1", false));
        assert_eq!(q.insert_guest(t("g2"), &HashSet::from(["g1".to_string()]), false), 2);
        assert_eq!(next(&q), ["g1", "g2", "s2", "s1", "s3"]);
        // Remontée parmi les titres choisis, elle en devient un.
        assert!(q.shift(5, 2, "s3", false));
        assert!(!q.auto.contains("s3") && q.auto.contains("s1"));
    }

    #[test]
    fn playing_from_a_page_keeps_the_guests_titles() {
        let mut q = queue(&["a", "g1", "g2"]);
        q.append_auto(vec![t("s1")], false);
        q.play_over(vec![t("p1"), t("p2"), t("g2"), t("p3")], 1);
        assert_eq!((q.current().unwrap().id.as_str(), next(&q)), ("p2", vec!["g1", "g2", "p3"]));
        assert!(q.auto.contains("p3") && !q.auto.contains("g2"));
        // Un titre d'invité lancé tout de suite n'est pas rejoué ensuite.
        q.play_over(vec![t("g2")], 0);
        assert_eq!((q.current().unwrap().id.as_str(), next(&q)), ("g2", vec!["g1"]));
        let mut empty = Queue::default();
        empty.play_over(vec![t("a"), t("b")], 0);
        assert_eq!((empty.current().unwrap().id.as_str(), next(&empty)), ("a", vec!["b"]));
    }

    #[test]
    fn old_queue_comes_back_after_the_current_title() {
        let mut old = queue(&["a", "b", "c"]);
        old.pos = 1;
        let mut q = queue(&["g1", "g2"]);
        q.resume_after_current(old.clone());
        assert_eq!((q.current().unwrap().id.as_str(), next(&q)), ("g1", vec!["b", "c"]));
        // Le titre d'avant la soirée joue encore : la file revient telle quelle.
        let mut q = queue(&["b", "g2"]);
        q.resume_after_current(old);
        assert_eq!((q.current().unwrap().id.as_str(), next(&q)), ("b", vec!["c"]));
        assert_eq!(q.tracks.len(), 3);
    }
}
