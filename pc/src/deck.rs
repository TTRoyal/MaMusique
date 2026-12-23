//! Le lecteur que montre l'interface : celui d'ici (`Player`), ou celui de l'appareil choisi derrière
//! le bouton « Appareils » (`Devices::shown`). Ses boutons, sa file et les titres lancés n'agissent
//! que sur lui ; les autres appareils continuent. Comme player/PlayerConnection.kt sur Android.

use crate::api::models::Track;
use crate::devices::{Device, Devices, Playback};
use crate::player::{Player, Queue, Repeat, Status};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

pub struct Deck {
    here: Arc<Player>,
    devices: Arc<Devices>,
}

impl Deck {
    pub fn new(here: Arc<Player>, devices: Arc<Devices>) -> Arc<Self> {
        Arc::new(Deck { here, devices })
    }

    /// L'autre appareil contrôlé, et son lecteur.
    fn there(&self) -> Option<(Device, Arc<Playback>)> {
        let d = self.devices.shown()?;
        let s = d.state.clone().unwrap_or_default();
        Some((d, s))
    }

    /// Le lecteur d'ici, sur le point de changer.
    fn local(&self) -> &Arc<Player> {
        self.here.touch();
        self.devices.settle_here();
        &self.here
    }

    /* ---------- Ce qui joue ---------- */

    pub fn current(&self) -> Option<Track> {
        match self.there() {
            Some((_, s)) => s.track.clone(),
            None => self.here.current(),
        }
    }

    pub fn is_playing(&self) -> bool {
        match self.there() {
            Some((_, s)) => s.playing,
            None => self.here.is_playing(),
        }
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
            None => self.here.status.lock().unwrap().clone(),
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

    /// Envoie `cmd` à l'appareil contrôlé ; faux si c'est ici qu'il faut agir.
    fn send(&self, cmd: Value) -> bool {
        match self.there() {
            Some((d, _)) => {
                self.devices.send(&d.id, cmd);
                true
            }
            None => false,
        }
    }

    /// Change la file de l'appareil contrôlé ; faux si c'est ici qu'il faut le faire.
    fn edit(&self, f: impl FnOnce(&mut Queue)) -> bool {
        let Some((d, s)) = self.there() else { return false };
        let mut q = s.as_queue();
        f(&mut q);
        let state = Playback::of(q, s.playing, s.position(), s.volume);
        self.devices.send(&d.id, json!({ "action": "queue", "state": state.json() }));
        true
    }

    /// Fait jouer la file `q` à l'appareil `d`.
    fn start_there(&self, d: &Device, s: &Playback, q: Queue) {
        self.devices.send(&d.id, json!({ "action": "take", "state": Playback::of(q, true, 0.0, s.volume).json() }));
    }

    /// `playlist` : celle d'où viennent les titres, pour ses réglages.
    pub fn play_from(&self, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<&str>) {
        if tracks.is_empty() {
            return;
        }
        if let Some((d, s)) = self.there() {
            let mut q = Queue { shuffle: s.shuffle, repeat: s.repeat, ..Default::default() };
            q.start(tracks, index, label, playlist);
            return self.start_there(&d, &s, q);
        }
        self.local().play_from(tracks, index, label, playlist);
    }

    pub fn play_in_party(&self, tracks: Vec<Track>, index: usize) {
        self.here.play_in_party(tracks, index);
    }

    /// Sans titre en cours là-bas, il n'y a pas de file à compléter : `t` démarre.
    fn starts_there(&self, t: &Track) -> bool {
        match self.there() {
            Some((d, s)) if s.track.is_none() => {
                let mut q = Queue { shuffle: s.shuffle, repeat: s.repeat, ..Default::default() };
                q.start(vec![t.clone()], 0, "", None);
                self.start_there(&d, &s, q);
                true
            }
            _ => false,
        }
    }

    pub fn play_next(&self, t: Track) {
        if !self.starts_there(&t) && !self.edit(|q| q.put_next(t.clone())) {
            self.local().play_next(t);
        }
    }

    pub fn enqueue(&self, t: Track) {
        if !self.starts_there(&t) && !self.edit(|q| q.put_last(t.clone())) {
            self.local().enqueue(t);
        }
    }

    /// Titre `id` déplacé par toi dans la file ; faux s'il ne peut plus bouger.
    pub fn move_in_queue(&self, from: usize, to: usize, id: &str) -> bool {
        let mut moved = false;
        if self.edit(|q| moved = q.shift(from, to, id, false)) { moved } else { self.local().move_in_queue(from, to, id) }
    }

    /// Retire le titre `id` de la file ; faux s'il est déjà en train d'arriver.
    pub fn remove_from_queue(&self, at: usize, id: &str) -> bool {
        self.edit(|q| q.remove(at, id)) || self.local().remove_from_queue(at, id)
    }

    pub fn jump_to(&self, at: usize) {
        let Some((d, s)) = self.there() else { return self.local().jump_to(at) };
        let mut q = s.as_queue();
        if at < q.order.len() {
            q.pos = at;
            self.start_there(&d, &s, q);
        }
    }

    pub fn toggle(&self) {
        if !self.send(json!({ "action": if self.is_playing() { "pause" } else { "play" } })) {
            self.local().toggle();
        }
    }

    pub fn seek(&self, secs: f64) {
        if !self.send(json!({ "action": "seek", "position": secs })) {
            self.local().seek(secs);
        }
    }

    pub fn next(&self) {
        if !self.send(json!({ "action": "next" })) {
            self.local().next();
        }
    }

    pub fn previous(&self) {
        if !self.send(json!({ "action": "previous" })) {
            self.local().previous();
        }
    }

    pub fn toggle_shuffle(&self) {
        if !self.send(json!({ "action": "shuffle", "value": !self.shuffle() })) {
            self.local().toggle_shuffle();
        }
    }

    pub fn cycle_repeat(&self) {
        let next = match self.with_queue(|q| q.repeat) {
            Repeat::Off => "all",
            Repeat::All => "one",
            Repeat::One => "off",
        };
        if !self.send(json!({ "action": "repeat", "value": next })) {
            self.local().cycle_repeat();
        }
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
