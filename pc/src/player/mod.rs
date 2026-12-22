//! File de lecture : ordre, aléatoire, répétition, préchargement, reprise au redémarrage.

pub mod audio;
pub mod beats;
pub mod cache;
pub mod mixer;
mod smart;

use crate::api::Api;
use crate::api::models::Track;
use crate::reco::algo::End;
use audio::Engine;
use cache::StreamCache;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Queue {
    pub tracks: Vec<Track>,
    /// Ordre de lecture (indices dans `tracks`).
    pub order: Vec<usize>,
    /// Position dans `order`.
    pub pos: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub label: String,
    /// Titres ajoutés par la suite automatique (pas choisis par toi).
    #[serde(default)]
    pub auto: HashSet<String>,
    /// Playlist d'où vient la file : ses réglages s'appliquent (transition, couleur, suite).
    #[serde(default)]
    pub playlist: Option<String>,
}

impl Queue {
    /// La playlist dont on joue un titre ; plus aucune une fois dans la suite automatique.
    pub fn playing_playlist(&self) -> Option<&str> {
        let t = self.current()?;
        self.playlist.as_deref().filter(|_| !self.auto.contains(&t.id))
    }
    pub fn current(&self) -> Option<&Track> {
        self.order.get(self.pos).and_then(|i| self.tracks.get(*i))
    }
    pub fn up_next(&self) -> Vec<(usize, &Track)> {
        self.order.iter().enumerate().skip(self.pos + 1).filter_map(|(p, i)| self.tracks.get(*i).map(|t| (p, t))).collect()
    }
    /// Où placer dans `order` un titre choisi par toi : à la fin, mais avant la suite automatique.
    pub fn before_auto(&self) -> usize {
        let n = self.order.len();
        (self.pos + 1..n).find(|p| self.tracks.get(self.order[*p]).is_some_and(|t| self.auto.contains(&t.id))).unwrap_or(n)
    }
    /// Place `t` après le titre en cours et les titres d'invités qui le suivent ; s'il était déjà
    /// à venir plus loin, il avance. `committed` : le titre suivant est déjà engagé dans une
    /// transition, on ne passe pas devant. Renvoie sa place à venir (1 = le prochain).
    fn insert_guest(&mut self, t: Track, guests: &HashSet<String>, committed: bool) -> usize {
        let skip = usize::from(committed && self.pos + 1 < self.order.len());
        let from = self.pos + 1 + skip;
        if skip == 1 && self.tracks[self.order[self.pos + 1]].id == t.id {
            return 1;
        }
        let (tracks, mut n) = (&self.tracks, 0);
        self.order.retain(|i| {
            n += 1;
            n <= from || tracks.get(*i).is_none_or(|x| x.id != t.id)
        });
        let ahead = self.order[from..].iter().take_while(|i| self.tracks.get(**i).is_some_and(|x| guests.contains(&x.id))).count();
        self.auto.remove(&t.id);
        self.order.insert(from + ahead, self.tracks.len());
        self.tracks.push(t);
        skip + ahead + 1
    }
    /// Ajoute une suite automatique. `replace` : à la place de celle qui restait à jouer.
    fn append_auto(&mut self, tracks: Vec<Track>, replace: bool) {
        if replace {
            let (tracks, auto, from) = (&self.tracks, &self.auto, self.pos + 1);
            let mut at = 0;
            self.order.retain(|i| {
                at += 1;
                at <= from || !tracks.get(*i).is_some_and(|t| auto.contains(&t.id))
            });
        }
        for t in tracks {
            self.auto.insert(t.id.clone());
            self.order.push(self.tracks.len());
            self.tracks.push(t);
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    queue: Queue,
    position: f64,
    volume: f32,
}

#[derive(Clone, PartialEq)]
pub enum Status {
    Idle,
    Loading,
    Ready,
    Error(String),
}

pub struct Player {
    pub api: Arc<Api>,
    engine: Arc<Engine>,
    cache: Arc<StreamCache>,
    pub queue: Mutex<Queue>,
    pub status: Mutex<Status>,
    volume: Mutex<f32>,
    load_gen: AtomicU64,
    /// Le titre en cours de chargement démarrera tout seul.
    autoplay: AtomicBool,
    last_save: Mutex<Instant>,
    history: Mutex<Vec<Track>>,
    beats: Arc<beats::Beats>,
    mix: Mutex<mixer::MixState>,
    smart: Mutex<smart::Smart>,
}

fn shuffled_order(n: usize, first: usize) -> Vec<usize> {
    let mut rest: Vec<usize> = (0..n).filter(|i| *i != first).collect();
    let mut seed = crate::auth::now() ^ 0x9E37_79B9_7F4A_7C15;
    for i in (1..rest.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        rest.swap(i, (seed % (i as u64 + 1)) as usize);
    }
    let mut o = vec![first];
    o.extend(rest);
    o
}

impl Player {
    pub fn new(api: Arc<Api>, resume_playing: bool) -> Arc<Self> {
        let saved: Option<Saved> = crate::store::read_json("playback.json");
        let volume = saved.as_ref().map(|s| s.volume).unwrap_or(0.8);
        let p = Arc::new(Player {
            api,
            engine: Engine::new(volume),
            cache: Arc::new(StreamCache::new()),
            queue: Mutex::new(Queue::default()),
            status: Mutex::new(Status::Idle),
            volume: Mutex::new(volume),
            load_gen: AtomicU64::new(0),
            autoplay: AtomicBool::new(false),
            last_save: Mutex::new(Instant::now()),
            history: Mutex::new(crate::store::read_json("history.json").unwrap_or_default()),
            beats: beats::Beats::new(),
            mix: Mutex::new(mixer::MixState::default()),
            smart: Mutex::new(smart::Smart::default()),
        });
        // Reprend le dernier titre (en pause) là où il en était.
        if let Some(s) = saved {
            if s.queue.current().is_some() {
                *p.queue.lock().unwrap() = s.queue;
                p.load_current(s.position, resume_playing);
            }
        }
        p
    }

    pub fn current(&self) -> Option<Track> {
        self.queue.lock().unwrap().current().cloned()
    }

    pub fn is_playing(&self) -> bool {
        self.engine.is_playing()
    }

    /// Joue, ou va jouer dès que le titre est chargé.
    pub fn wants_play(&self) -> bool {
        self.is_playing() || (self.autoplay.load(Ordering::Relaxed) && *self.status.lock().unwrap() == Status::Loading)
    }

    pub fn position(&self) -> f64 {
        self.engine.position()
    }

    /// Durée : celle de l'API, sinon celle du décodage terminé.
    pub fn duration(&self) -> f64 {
        let (dec, done) = self.engine.decoded();
        if done && dec > 1.0 && self.engine.source_error().is_none() {
            return dec;
        }
        self.current().and_then(|t| t.duration).unwrap_or(dec).max(dec)
    }

    /// Qualité du titre en cours (codec, fréquence, débit), une fois connue.
    pub fn audio_info(&self) -> Option<String> {
        self.engine.source_info()
    }

    /// Vrai si la file en cours vient de cette liste (même titres) : son bouton lecture
    /// devient alors lecture/pause au lieu de relancer la liste.
    pub fn is_source(&self, tracks: &[Track]) -> bool {
        let q = self.queue.lock().unwrap();
        // Sans compter ce que la suite automatique a ajouté.
        !tracks.is_empty() && q.tracks.iter().filter(|t| !q.auto.contains(&t.id)).map(|t| &t.id).eq(tracks.iter().map(|t| &t.id))
    }

    /// Réglages de la playlist en cours de lecture, si elle en a.
    pub fn playlist_style(&self) -> Option<(String, crate::playlists::Style)> {
        let id = self.queue.lock().unwrap().playing_playlist()?.to_string();
        crate::playlists::get(&id).map(|s| (id, s))
    }

    pub fn volume(&self) -> f32 {
        *self.volume.lock().unwrap()
    }

    pub fn set_volume(&self, v: f32) {
        *self.volume.lock().unwrap() = v.clamp(0.0, 1.0);
        self.engine.set_volume(v);
    }

    pub fn history(&self) -> Vec<Track> {
        self.history.lock().unwrap().clone()
    }

    pub fn play_queue(self: &Arc<Self>, tracks: Vec<Track>, index: usize, label: &str) {
        self.play_from(tracks, index, label, None);
    }

    /// Comme `play_queue`, en disant de quelle playlist viennent les titres.
    pub fn play_from(self: &Arc<Self>, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<&str>) {
        if tracks.is_empty() {
            return;
        }
        self.end_listen(End::Stop);
        let index = index.min(tracks.len() - 1);
        {
            let mut q = self.queue.lock().unwrap();
            let n = tracks.len();
            q.order = if q.shuffle { shuffled_order(n, index) } else { (0..n).collect() };
            q.pos = if q.shuffle { 0 } else { index };
            q.tracks = tracks;
            q.auto.clear();
            q.label = label.to_string();
            q.playlist = playlist.map(str::to_string);
        }
        self.load_current(0.0, true);
    }

    /// Reprend la lecture d'un autre de tes appareils ; `tracks` est déjà dans l'ordre de lecture.
    pub fn take(self: &Arc<Self>, tracks: Vec<Track>, index: usize, position: f64, shuffle: bool, repeat: Repeat, auto: HashSet<String>, playlist: Option<String>) {
        self.end_listen(End::Stop);
        {
            let mut q = self.queue.lock().unwrap();
            let n = tracks.len();
            *q = Queue { tracks, order: (0..n).collect(), pos: index.min(n.saturating_sub(1)), shuffle, repeat, label: String::new(), auto, playlist };
        }
        self.load_current(position, true);
    }

    /// Joue un titre seul, ou l'ajoute après le titre en cours.
    pub fn play_next(self: &Arc<Self>, t: Track) {
        let mut q = self.queue.lock().unwrap();
        if q.current().is_none() {
            drop(q);
            self.play_queue(vec![t], 0, "");
            return;
        }
        q.tracks.push(t);
        let idx = q.tracks.len() - 1;
        let at = q.pos + 1;
        q.order.insert(at, idx);
        drop(q);
        self.save(true);
    }

    pub fn enqueue(self: &Arc<Self>, t: Track) {
        let mut q = self.queue.lock().unwrap();
        if q.current().is_none() {
            drop(q);
            self.play_queue(vec![t], 0, "");
            return;
        }
        q.tracks.push(t);
        let idx = q.tracks.len() - 1;
        let at = q.before_auto();
        q.order.insert(at, idx);
        drop(q);
        self.save(true);
    }

    /// Titre ajouté par un invité (mode party) : passe avant la suite de ta file, mais après les
    /// titres déjà ajoutés par les invités (`guests`). Renvoie sa place, 0 = joué tout de suite.
    pub fn add_from_guest(self: &Arc<Self>, t: Track, guests: &HashSet<String>) -> usize {
        // Plus rien ne joue parce que la file est finie : le titre démarre tout de suite.
        let ended = !self.engine.is_playing() && self.engine.decoded().1 && self.position() >= self.duration() - 0.05;
        let committed = self.next_committed();
        let mut q = self.queue.lock().unwrap();
        if q.current().is_none() {
            drop(q);
            self.play_queue(vec![t], 0, "");
            return 0;
        }
        let place = q.insert_guest(t, guests, committed);
        let start = ended && place == 1;
        drop(q);
        if start {
            self.advance(true);
            return 0;
        }
        self.save(true);
        self.prefetch_next();
        place
    }

    pub fn jump_to(self: &Arc<Self>, order_pos: usize) {
        self.end_listen(End::Stop);
        {
            let mut q = self.queue.lock().unwrap();
            if order_pos >= q.order.len() {
                return;
            }
            q.pos = order_pos;
        }
        self.load_current(0.0, true);
    }

    pub fn remove_from_queue(&self, order_pos: usize) {
        let mut q = self.queue.lock().unwrap();
        if order_pos > q.pos && order_pos < q.order.len() {
            q.order.remove(order_pos);
        }
    }

    pub fn toggle(self: &Arc<Self>) {
        if self.current().is_none() {
            return;
        }
        if matches!(*self.status.lock().unwrap(), Status::Error(_)) {
            let pos = self.position();
            self.load_current(pos, true);
            return;
        }
        let on = !self.engine.is_playing();
        if on && self.engine.decoded().1 && self.position() >= self.duration() - 0.05 {
            self.engine.seek(0.0);
        }
        self.engine.set_playing(on);
        self.save(true);
    }

    pub fn seek(&self, secs: f64) {
        self.mix_reset();
        self.engine.seek(secs);
    }

    pub fn next(self: &Arc<Self>) {
        self.advance(true);
    }

    pub fn previous(self: &Arc<Self>) {
        if self.position() > 3.0 {
            self.engine.seek(0.0);
            return;
        }
        self.end_listen(End::Stop);
        {
            let mut q = self.queue.lock().unwrap();
            if q.pos == 0 {
                drop(q);
                self.engine.seek(0.0);
                return;
            }
            q.pos -= 1;
        }
        self.load_current(0.0, true);
    }

    fn advance(self: &Arc<Self>, manual: bool) {
        self.end_listen(if manual { End::Skip } else { End::Done });
        {
            let mut q = self.queue.lock().unwrap();
            if q.order.is_empty() {
                return;
            }
            if !manual && q.repeat == Repeat::One {
                drop(q);
                self.engine.seek(0.0);
                self.engine.set_playing(true);
                return;
            }
            if q.pos + 1 < q.order.len() {
                q.pos += 1;
            } else if q.repeat == Repeat::All || manual {
                if q.repeat != Repeat::All && manual {
                    // Fin de la file : on s'arrête sur le dernier titre.
                    drop(q);
                    self.engine.seek(0.0);
                    self.engine.set_playing(false);
                    return;
                }
                if q.shuffle {
                    let n = q.tracks.len();
                    q.order = shuffled_order(n, (crate::auth::now() as usize) % n.max(1));
                }
                q.pos = 0;
            } else {
                drop(q);
                self.engine.set_playing(false);
                self.save(true);
                return;
            }
        }
        self.load_current(0.0, true);
    }

    pub fn toggle_shuffle(&self) {
        let mut q = self.queue.lock().unwrap();
        q.shuffle = !q.shuffle;
        let n = q.tracks.len();
        if n == 0 {
            return;
        }
        let cur = q.order.get(q.pos).copied().unwrap_or(0);
        if q.shuffle {
            q.order = shuffled_order(n, cur);
            q.pos = 0;
        } else {
            q.order = (0..n).collect();
            q.pos = cur;
        }
    }

    pub fn cycle_repeat(&self) {
        let mut q = self.queue.lock().unwrap();
        q.repeat = match q.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    fn load_current(self: &Arc<Self>, start: f64, autoplay: bool) {
        let Some(track) = self.current() else { return };
        let generation = self.load_gen.fetch_add(1, Ordering::SeqCst) + 1;
        self.mix_reset();
        self.autoplay.store(autoplay, Ordering::Relaxed);
        *self.status.lock().unwrap() = Status::Loading;
        self.engine.stop();
        if autoplay {
            self.push_history(&track);
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let res = me.cache.get(&me.api, &track.id);
            if me.load_gen.load(Ordering::SeqCst) != generation {
                return;
            }
            match res {
                Ok(file) => {
                    me.engine.load(file, start, autoplay);
                    *me.status.lock().unwrap() = Status::Ready;
                    me.save(true);
                    me.prefetch_next();
                }
                Err(e) => *me.status.lock().unwrap() = Status::Error(e),
            }
        });
    }

    fn prefetch_next(self: &Arc<Self>) {
        let next = {
            let q = self.queue.lock().unwrap();
            q.order.get(q.pos + 1).and_then(|i| q.tracks.get(*i)).cloned()
        };
        if let Some(t) = next {
            if self.cache.cached(&t.id).is_none() {
                let me = self.clone();
                std::thread::spawn(move || {
                    let _ = me.cache.get(&me.api, &t.id);
                });
            }
        }
    }

    fn push_history(&self, t: &Track) {
        // L'historique nourrit les recommandations : on n'y met pas les titres d'une soirée.
        if crate::party::active() {
            return;
        }
        let mut h = self.history.lock().unwrap();
        h.retain(|x| x.id != t.id);
        h.insert(0, t.clone());
        h.truncate(100);
        crate::store::write_json("history.json", &*h);
    }

    /// À appeler à chaque image : enchaîne les titres, signale les erreurs, sauvegarde.
    pub fn tick(self: &Arc<Self>) {
        self.mix_step();
        if self.engine.take_ended() {
            self.advance(false);
        }
        if let Some(e) = self.engine.source_error() {
            let mut s = self.status.lock().unwrap();
            if *s == Status::Ready {
                *s = Status::Error(format!("Fichier audio illisible : {e}"));
                // On jette le fichier en cache : il sera retéléchargé au prochain essai.
                if let Some(t) = self.current() {
                    StreamCache::forget(&t.id);
                }
            }
        }
        self.smart_step();
        self.save(false);
    }

    pub fn save(&self, force: bool) {
        {
            let mut last = self.last_save.lock().unwrap();
            if !force && last.elapsed().as_secs() < 5 {
                return;
            }
            *last = Instant::now();
        }
        let s = Saved { queue: self.queue.lock().unwrap().clone(), position: self.position(), volume: self.volume() };
        crate::store::write_json("playback.json", &s);
    }

    pub fn shutdown(&self) {
        self.end_listen(End::Stop);
        self.save(true);
        self.engine.set_playing(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guests_play_in_turn_before_the_rest() {
        let t = |id: &str| Track { id: id.into(), ..Default::default() };
        let mut q = Queue { tracks: vec![t("a"), t("b"), t("c")], order: vec![0, 1, 2], ..Default::default() };
        let mut guests = HashSet::new();
        // « c » était déjà plus loin dans la file : il avance, sans doublon.
        for (id, place) in [("x", 1), ("c", 2), ("y", 3)] {
            assert_eq!(q.insert_guest(t(id), &guests, false), place);
            guests.insert(id.to_string());
        }
        let next: Vec<&str> = q.up_next().iter().map(|(_, t)| t.id.as_str()).collect();
        assert_eq!(next, ["x", "c", "y", "b"]);
        assert_eq!(q.current().unwrap().id, "a");
        // Transition déjà lancée vers « x » : rien ne passe devant lui.
        assert_eq!(q.insert_guest(t("z"), &HashSet::new(), true), 2);
        assert_eq!(q.insert_guest(t("x"), &guests, true), 1);
        let next: Vec<&str> = q.up_next().iter().map(|(_, t)| t.id.as_str()).collect();
        assert_eq!(next, ["x", "z", "c", "y", "b"]);
    }
}
