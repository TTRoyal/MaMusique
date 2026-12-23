//! Le lecteur que montre l'interface : un seul pour tous tes appareils. Si le son sort d'ici, c'est
//! `Player` ; sinon ses boutons et sa file agissent sur l'appareil qui joue. Comme
//! player/PlayerConnection.kt sur Android.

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

    /// L'autre appareil dont l'état fait foi, et cet état.
    fn there(&self) -> Option<(Device, Arc<Playback>)> {
        let d = self.devices.shown()?;
        let s = d.state.clone()?;
        Some((d, s))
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

    pub fn volume(&self) -> f32 {
        match self.there() {
            Some((d, s)) if d.reachable() => s.volume,
            _ => self.here.volume(),
        }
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

    /// Envoie `cmd` à l'appareil qui joue ; sinon la lecture continue ici, et rend faux.
    fn send(&self, cmd: Value) -> bool {
        match self.there() {
            Some((d, _)) if d.reachable() => {
                self.devices.send(&d.id, cmd);
                return true;
            }
            Some((d, _)) if d.party.is_some() => {
                self.devices.take(&d);
                return true;
            }
            // Éteint, ou en pause depuis longtemps : sa file vient ici.
            Some((_, s)) => self.devices.load(&s, s.position(), false),
            None => {}
        }
        self.here.touch();
        false
    }

    /// Change la file de l'appareil qui joue ; faux si c'est ici qu'il faut le faire.
    fn edit(&self, f: impl FnOnce(&mut Queue)) -> bool {
        match self.there() {
            Some((d, s)) if d.reachable() => {
                let mut q = s.as_queue();
                f(&mut q);
                let state = Playback::of(q, s.playing, s.position(), s.volume);
                self.devices.send(&d.id, json!({ "action": "queue", "state": state.json() }));
                true
            }
            _ => self.send(Value::Null),
        }
    }

    /// `playlist` : celle d'où viennent les titres, pour ses réglages.
    pub fn play_from(&self, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<&str>) {
        if tracks.is_empty() {
            return;
        }
        if let Some((d, s)) = self.there() {
            if d.reachable() {
                let mut q = Queue { shuffle: s.shuffle, repeat: s.repeat, ..Default::default() };
                q.start(tracks, index, label, playlist);
                self.devices.send(&d.id, json!({ "action": "take", "state": Playback::of(q, true, 0.0, s.volume).json() }));
                return;
            }
            let mut q = self.here.queue.lock().unwrap();
            (q.shuffle, q.repeat) = (s.shuffle, s.repeat);
        }
        self.here.touch();
        self.here.play_from(tracks, index, label, playlist);
    }

    pub fn play_in_party(&self, tracks: Vec<Track>, index: usize) {
        self.here.play_in_party(tracks, index);
    }

    pub fn play_next(&self, t: Track) {
        if !self.edit(|q| q.put_next(t.clone())) {
            self.here.play_next(t);
        }
    }

    pub fn enqueue(&self, t: Track) {
        if !self.edit(|q| q.put_last(t.clone())) {
            self.here.enqueue(t);
        }
    }

    /// Titre `id` déplacé par toi dans la file ; faux s'il ne peut plus bouger.
    pub fn move_in_queue(&self, from: usize, to: usize, id: &str) -> bool {
        let mut moved = true;
        self.edit(|q| moved = q.shift(from, to, id, false)) && moved || self.here_ready(|p| p.move_in_queue(from, to, id))
    }

    /// Retire le titre `id` de la file ; faux s'il est déjà en train d'arriver.
    pub fn remove_from_queue(&self, at: usize, id: &str) -> bool {
        self.edit(|q| q.remove(at, id)) || self.here_ready(|p| p.remove_from_queue(at, id))
    }

    fn here_ready(&self, f: impl FnOnce(&Arc<Player>) -> bool) -> bool {
        self.devices.shown().is_none() && f(&self.here)
    }

    pub fn jump_to(&self, at: usize) {
        if let Some((d, s)) = self.there().filter(|(d, _)| d.reachable()) {
            let mut q = s.as_queue();
            if at < q.order.len() {
                q.pos = at;
                self.devices.send(&d.id, json!({ "action": "take", "state": Playback::of(q, true, 0.0, s.volume).json() }));
            }
            return;
        }
        self.send(Value::Null);
        self.here.jump_to(at);
    }

    pub fn toggle(&self) {
        match self.there() {
            Some((d, _)) if !d.reachable() => self.devices.take(&d),
            Some((_, s)) => {
                self.send(json!({ "action": if s.playing { "pause" } else { "play" } }));
            }
            None => {
                self.here.touch();
                self.here.toggle();
            }
        }
    }

    pub fn seek(&self, secs: f64) {
        match self.there() {
            Some((d, s)) if !d.reachable() => {
                self.here.touch();
                self.devices.load(&s, secs, false);
            }
            _ => {
                if !self.send(json!({ "action": "seek", "position": secs })) {
                    self.here.seek(secs);
                }
            }
        }
    }

    pub fn next(&self) {
        if !self.send(json!({ "action": "next" })) {
            self.here.next();
        }
    }

    pub fn previous(&self) {
        if !self.send(json!({ "action": "previous" })) {
            self.here.previous();
        }
    }

    pub fn toggle_shuffle(&self) {
        if !self.send(json!({ "action": "shuffle", "value": !self.shuffle() })) {
            self.here.toggle_shuffle();
        }
    }

    pub fn cycle_repeat(&self) {
        let next = match self.with_queue(|q| q.repeat) {
            Repeat::Off => "all",
            Repeat::All => "one",
            Repeat::One => "off",
        };
        if !self.send(json!({ "action": "repeat", "value": next })) {
            self.here.cycle_repeat();
        }
    }

    /// Le volume de l'appareil d'où sort le son.
    pub fn set_volume(&self, v: f32) {
        match self.there() {
            Some((d, _)) if d.reachable() => self.devices.set_volume(&d.id, v.clamp(0.0, 1.0)),
            _ => self.here.set_volume(v),
        }
    }

    /// Fermeture de l'app : tes autres appareils doivent savoir où elle s'est arrêtée.
    pub fn shutdown(&self) {
        self.devices.closing();
        self.here.shutdown();
        self.devices.publish_last();
    }
}
