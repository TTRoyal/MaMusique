//! Le lecteur que montre l'interface : ta musique, la même sur tous tes appareils. Le son sort d'ici
//! (`Player`) ou d'un autre appareil (`Devices::shown`). Ce qui lance la lecture amène le son ici ; le
//! reste agit à distance (`comes_here`). Comme player/PlayerConnection.kt et web/public/js/deck.js.

use crate::api::models::Track;
use crate::devices::{Device, Devices, Playback};
use crate::player::sleep::Sleep;
use crate::player::{Player, Queue, Repeat, Status};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

/// Ce que fait une action du lecteur.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    /// Lancer un titre, ou appuyer sur lecture.
    Start,
    /// Titre suivant ou précédent.
    Skip,
    /// Pause, déplacement dans le titre, file, aléatoire, répétition.
    Adjust,
}

/// LE choix de ce qui amène le son sur cet appareil quand la musique est sur un autre ; `playing` : elle
/// y joue. À garder identique dans PlayerConnection.kt et deck.js.
fn comes_here(act: Act, playing: bool) -> bool {
    match act {
        Act::Start => true,
        // En pause, changer de titre relance la lecture.
        Act::Skip => !playing,
        Act::Adjust => false,
    }
}

pub struct Deck {
    here: Arc<Player>,
    devices: Arc<Devices>,
}

impl Deck {
    pub fn new(here: Arc<Player>, devices: Arc<Devices>) -> Arc<Self> {
        Arc::new(Deck { here, devices })
    }

    /// L'autre appareil qui tient la musique, et son lecteur.
    fn there(&self) -> Option<(Device, Arc<Playback>)> {
        let d = self.devices.shown()?;
        let s = d.state.clone().unwrap_or_default();
        Some((d, s))
    }

    /// Agit sur le lecteur d'ici. Si la lecture y démarre, le son sort d'ici.
    fn local<R>(&self, f: impl FnOnce(&Arc<Player>) -> R) -> R {
        let before = self.here.wants_play();
        let r = f(&self.here);
        if !before && self.here.wants_play() {
            self.devices.sound_here();
        }
        r
    }

    /// L'appareil à qui envoyer cette action ; `None` : elle se fait ici.
    fn remote(&self, act: Act) -> Option<(Device, Arc<Playback>)> {
        // Une soirée reste chez son hôte. Un appareil éteint ne reçoit rien.
        self.there().filter(|(d, s)| d.online && (d.party.is_some() || !comes_here(act, s.playing)))
    }

    /// Amène ici la musique d'un autre appareil, avant d'y toucher.
    fn bring(&self) {
        if let Some((_, s)) = self.there() {
            self.devices.load(&s);
        }
    }

    /// Commande du lecteur : à distance, ou `local` ici.
    fn act(&self, act: Act, cmd: Value, local: impl FnOnce(&Arc<Player>)) {
        if let Some((d, _)) = self.remote(act) {
            self.devices.send(&d.id, cmd);
        } else if let Some((_, s)) = self.there() {
            let mut s = Playback::clone(&s);
            s.after(&cmd);
            self.devices.load(&s);
        } else {
            self.local(local);
        }
    }

    /* ---------- Ce qui joue ---------- */

    pub fn current(&self) -> Option<Track> {
        match self.there() {
            Some((_, s)) => s.track.clone(),
            None => self.here.current(),
        }
    }

    /// Ce que tu écoutes, d'où que sorte le son : titre, position et durée. Rien en pause.
    /// Rien non plus si le téléphone l'affiche déjà lui-même sur Discord.
    pub fn heard(&self) -> Option<(Track, f64, f64)> {
        match self.there() {
            Some((_, s)) if s.discord => None,
            Some((_, s)) if s.playing => Some((s.track.clone()?, s.position(), s.duration())),
            Some(_) => None,
            None if self.here.wants_play() => Some((self.here.current()?, self.here.position(), self.here.duration())),
            None => None,
        }
    }

    pub fn is_playing(&self) -> bool {
        match self.there() {
            Some((_, s)) => s.playing,
            None => self.here.is_playing(),
        }
    }

    /// La file vient-elle de cette page (style, artiste, mix…) ? Une playlist du même nom ne compte pas.
    pub fn plays_from(&self, label: &str) -> bool {
        self.with_queue(|q| q.current().is_some() && q.playlist.is_none() && q.label == label)
    }

    /// D'où vient la file : le nom de la liste et sa playlist.
    pub fn origin(&self) -> (String, Option<String>) {
        self.with_queue(|q| (q.label.clone(), q.playlist.clone()))
    }

    /// La file vient-elle de cette playlist ?
    pub fn plays_playlist(&self, id: &str) -> bool {
        self.with_queue(|q| q.current().is_some() && q.playlist.as_deref() == Some(id))
    }

    pub fn position(&self) -> f64 {
        match self.there() {
            Some((_, s)) => s.position(),
            None => self.here.position(),
        }
    }

    pub fn duration(&self) -> f64 {
        match self.there() {
            Some((_, s)) => s.duration(),
            None => self.here.duration(),
        }
    }

    /// Celui de cet ordinateur : le volume des autres appareils se règle sur eux.
    pub fn volume(&self) -> f32 {
        self.here.volume()
    }

    pub fn status(&self) -> Status {
        match self.there() {
            Some(_) => Status::Ready,
            None => self.here.shown_status(),
        }
    }

    /// Le geste de DJ en cours, quand le son sort d'ici.
    pub fn mix_view(&self) -> Option<crate::player::mixer::MixView> {
        if self.devices.shown().is_some() { None } else { self.here.mix_view() }
    }

    pub fn audio_info(&self) -> Option<String> {
        if self.devices.shown().is_some() { None } else { self.here.audio_info() }
    }

    pub fn with_queue<R>(&self, f: impl FnOnce(&Queue) -> R) -> R {
        match self.there() {
            Some((_, s)) => f(&s.as_queue()),
            None => f(&self.here.queue.lock().unwrap()),
        }
    }

    pub fn shuffle(&self) -> bool {
        match self.there() {
            Some((_, s)) => s.shuffle,
            None => self.here.queue.lock().unwrap().shuffle,
        }
    }

    /// La file vient-elle de cette liste ? Son bouton lecture devient alors lecture/pause.
    pub fn is_source(&self, tracks: &[Track]) -> bool {
        let Some((_, s)) = self.there() else { return self.here.is_source(tracks) };
        // Une longue liste ne circule qu'en partie, et dans l'ordre de lecture.
        let chosen: HashSet<&str> = s.queue.iter().map(|t| t.id.as_str()).filter(|id| !s.is_auto(id)).collect();
        let list: HashSet<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
        !chosen.is_empty() && chosen.is_subset(&list) && chosen.len() >= list.len().min(50)
    }

    pub fn history(&self) -> Vec<Track> {
        self.here.history()
    }

    /* ---------- Agir ---------- */

    /// Change la file de l'appareil qui joue ; faux si c'est ici qu'il faut le faire.
    fn edit(&self, f: impl FnOnce(&mut Queue)) -> bool {
        let Some((d, s)) = self.remote(Act::Adjust) else {
            self.bring();
            return false;
        };
        let mut q = s.as_queue();
        f(&mut q);
        let state = s.with(q, s.playing, s.position());
        self.devices.send(&d.id, json!({ "action": "queue", "state": state.json() }));
        true
    }

    /// `playlist` : celle d'où viennent les titres, pour ses réglages.
    pub fn play_from(&self, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<&str>, chosen: bool) {
        if tracks.is_empty() {
            return;
        }
        let there = self.there();
        if let (Some((d, s)), Some((_, _))) = (&there, self.remote(Act::Start)) {
            let mut q = Queue { shuffle: s.shuffle, repeat: s.repeat, ..Default::default() };
            q.start(tracks, index, label, playlist);
            if chosen {
                q.choose_current();
            }
            return self.devices.send(&d.id, json!({ "action": "take", "state": s.with(q, true, 0.0).json() }));
        }
        if let Some((_, s)) = &there {
            // Aléatoire, répétition et minuteur suivent la musique.
            let mut q = self.here.queue.lock().unwrap();
            (q.shuffle, q.repeat) = (s.shuffle, s.repeat);
            drop(q);
            // Le même épisode, lancé d'ici : il continue où il en est là-bas.
            if let Some(t) = &s.track {
                crate::onair::live(t, s.position(), s.duration());
            }
        }
        self.local(|p| p.play_from(tracks, index, label, playlist, chosen));
        if let Some((_, s)) = there {
            self.here.set_sleep(s.sleep);
        }
    }

    pub fn play_in_party(&self, tracks: Vec<Track>, index: usize) {
        self.local(|p| p.play_in_party(tracks, index));
    }

    pub fn play_next(&self, t: Track) {
        if !self.edit(|q| {
            let t = q.choose(t.clone());
            q.put_next(t);
        }) {
            self.local(|p| p.play_next(t));
        }
    }

    pub fn enqueue(&self, t: Track) {
        if !self.edit(|q| {
            let t = q.choose(t.clone());
            q.put_last(t);
        }) {
            self.local(|p| p.enqueue(t));
        }
    }

    /// Titre `id` déplacé par toi dans la file ; faux s'il ne peut plus bouger.
    pub fn move_in_queue(&self, from: usize, to: usize, id: &str) -> bool {
        let mut moved = false;
        if self.edit(|q| moved = q.shift(from, to, id, false)) { moved } else { self.here.move_in_queue(from, to, id) }
    }

    /// Retire le titre `id` de la file ; faux s'il est déjà en train d'arriver.
    pub fn remove_from_queue(&self, at: usize, id: &str) -> bool {
        self.edit(|q| q.remove(at, id)) || self.here.remove_from_queue(at, id)
    }

    pub fn jump_to(&self, at: usize) {
        let Some((d, s)) = self.there() else { return self.local(|p| p.jump_to(at)) };
        let mut q = s.as_queue();
        if at >= q.order.len() {
            return;
        }
        q.pos = at;
        q.choose_current();
        let s = s.with(q, true, 0.0);
        match self.remote(Act::Start) {
            Some(_) => self.devices.send(&d.id, json!({ "action": "take", "state": s.json() })),
            None => self.devices.load(&s),
        }
    }

    pub fn toggle(&self) {
        let (act, action) = if self.is_playing() { (Act::Adjust, "pause") } else { (Act::Start, "play") };
        self.act(act, json!({ "action": action }), |p| p.toggle());
    }

    pub fn seek(&self, secs: f64) {
        self.act(Act::Adjust, json!({ "action": "seek", "position": secs }), |p| p.seek(secs));
    }

    pub fn next(&self) {
        self.act(Act::Skip, json!({ "action": "next" }), |p| p.next());
    }

    pub fn previous(&self) {
        self.act(Act::Skip, json!({ "action": "previous" }), |p| p.previous());
    }

    pub fn toggle_shuffle(&self) {
        match self.remote(Act::Adjust) {
            Some((d, s)) => self.devices.send(&d.id, json!({ "action": "shuffle", "value": !s.shuffle })),
            None => {
                self.bring();
                self.here.toggle_shuffle();
            }
        }
    }

    pub fn cycle_repeat(&self) {
        let next = match self.with_queue(|q| q.repeat) {
            Repeat::Off => "all",
            Repeat::All => "one",
            Repeat::One => "off",
        };
        self.act(Act::Adjust, json!({ "action": "repeat", "value": next }), |p| p.cycle_repeat());
    }

    pub fn sleep(&self) -> Option<Sleep> {
        match self.there() {
            Some((_, s)) => s.sleep,
            None => self.here.sleep(),
        }
    }

    /// Minuteur de sommeil, ou `None` pour l'enlever : il arrête l'appareil d'où sort le son.
    pub fn set_sleep(&self, s: Option<Sleep>) {
        self.act(Act::Adjust, json!({ "action": "sleep", "value": Sleep::json(s) }), |p| p.set_sleep(s));
    }

    pub fn set_volume(&self, v: f32) {
        self.here.set_volume(v);
    }

    /// Fermeture de l'app : tes autres appareils doivent savoir où elle s'est arrêtée.
    pub fn shutdown(&self) {
        self.devices.closing();
        self.here.shutdown();
        self.devices.publish_last();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_starting_brings_the_sound_here() {
        assert!(comes_here(Act::Start, true) && comes_here(Act::Start, false));
        assert!(!comes_here(Act::Skip, true) && comes_here(Act::Skip, false));
        assert!(!comes_here(Act::Adjust, true) && !comes_here(Act::Adjust, false));
    }
}
