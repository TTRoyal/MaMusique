//! File de lecture : ordre, aléatoire, répétition, préchargement, reprise au redémarrage.

pub mod audio;
pub mod beats;
pub mod cache;
pub mod dj;
pub mod feed;
pub mod history;
pub mod mixer;
mod output;
mod party_queue;
pub mod sleep;
mod smart;
mod stream;

use crate::api::Api;
use crate::api::models::Track;
use crate::reco::algo::End;
use audio::Engine;
use cache::StreamCache;
use crate::reco::cuts::Cuts;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    /// Titres déplacés par toi : les ajouts des invités ne passent pas devant.
    #[serde(default)]
    pub placed: HashSet<String>,
    /// Titres lancés exprès pendant que leur style est coupé : ils passent quand même.
    #[serde(default)]
    pub chosen: HashSet<String>,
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
    /// Remplace tout par cette liste, à partir de `index` ; aléatoire et répétition ne changent pas.
    pub fn start(&mut self, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<&str>) {
        let n = tracks.len();
        let index = index.min(n.saturating_sub(1));
        self.order = if self.shuffle && n > 0 { shuffled_order(n, index) } else { (0..n).collect() };
        self.pos = if self.shuffle { 0 } else { index };
        self.tracks = tracks;
        self.auto.clear();
        self.placed.clear();
        self.chosen.clear();
        // Un titre seul est toujours lancé exprès.
        if self.tracks.len() == 1 {
            self.choose_current();
        }
        self.label = label.to_string();
        self.playlist = playlist.map(str::to_string);
    }
    pub fn choose_current(&mut self) {
        self.chosen.extend(self.current().map(|t| t.id.clone()));
    }
    pub fn choose(&mut self, t: Track) -> Track {
        self.chosen.insert(t.id.clone());
        t
    }
    /// Le style coupé qui fera sauter le titre en position `at`.
    pub fn cut_by(&self, at: usize, cuts: &Cuts) -> Option<String> {
        self.order.get(at).and_then(|i| self.tracks.get(*i)).filter(|t| !self.chosen.contains(&t.id)).and_then(|t| cuts.why(t))
    }
    /// Retire les titres coupés à partir de `at`, jusqu'au premier qui passe. `keep_last` : pas le tout
    /// dernier, `cut_step` décide alors de la suite. Vrai si la file a changé.
    fn drop_cut(&mut self, at: usize, keep_last: bool, cuts: &Cuts) -> bool {
        let n = self.order.len();
        while at + usize::from(keep_last) < self.order.len() && self.cut_by(at, cuts).is_some() {
            self.order.remove(at);
        }
        self.order.len() != n
    }
    pub fn put_next(&mut self, t: Track) {
        self.order.insert((self.pos + 1).min(self.order.len()), self.tracks.len());
        self.tracks.push(t);
    }
    pub fn put_last(&mut self, t: Track) {
        let at = self.before_auto().min(self.order.len());
        self.order.insert(at, self.tracks.len());
        self.tracks.push(t);
    }
    pub fn remove(&mut self, at: usize, id: &str) {
        if at > self.pos && self.order.get(at).and_then(|i| self.tracks.get(*i)).is_some_and(|t| t.id == id) {
            self.order.remove(at);
        }
    }
    /// Où placer dans `order` un titre choisi par toi : à la fin, mais avant la suite automatique.
    pub fn before_auto(&self) -> usize {
        let n = self.order.len();
        (self.pos + 1..n).find(|p| self.tracks.get(self.order[*p]).is_some_and(|t| self.auto.contains(&t.id))).unwrap_or(n)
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
    #[serde(default)]
    used: u64,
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
    /// Dernière fois que la lecture a été lancée ici (ms depuis 1970) : le son sort du plus récent de tes appareils.
    used: AtomicU64,
    load_gen: AtomicU64,
    /// Le titre en cours de chargement démarrera tout seul.
    autoplay: AtomicBool,
    last_save: Mutex<Instant>,
    history: history::History,
    beats: Arc<beats::Beats>,
    mix: Mutex<mixer::MixState>,
    smart: Mutex<smart::Smart>,
    /// Minuteur de sommeil.
    sleep: Mutex<Option<sleep::Sleep>>,
    /// La lecture était lancée la dernière fois qu'on a regardé le minuteur.
    sleep_heard: AtomicBool,
}

/// Tout ce qui suit est d'un style coupé.
const ALL_CUT: &str = "La suite est d'un style que tu as coupé. Appuie sur lecture pour l'écouter quand même.";

/// Les styles coupés ; une soirée joue tout.
fn cuts_now() -> Cuts {
    if crate::party::active() { Cuts::default() } else { Cuts::now() }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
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
            used: AtomicU64::new(saved.as_ref().map_or(0, |s| s.used)),
            load_gen: AtomicU64::new(0),
            autoplay: AtomicBool::new(false),
            last_save: Mutex::new(Instant::now()),
            history: history::History::load(),
            beats: beats::Beats::new(),
            mix: Mutex::new(mixer::MixState::default()),
            smart: Mutex::new(smart::Smart::default()),
            sleep: Mutex::new(None),
            sleep_heard: AtomicBool::new(false),
        });
        // Soirée interrompue par la fermeture de l'app : on rend la file d'avant.
        let aside = party_queue::take_aside().map(|a| Saved { queue: a.queue, position: a.position, volume, used: 0 });
        // Reprend le dernier titre (en pause) là où il en était.
        if let Some(s) = aside.or(saved) {
            if s.queue.current().is_some() {
                *p.queue.lock().unwrap() = s.queue;
                p.load_current(s.position, resume_playing);
            }
        }
        p
    }

    pub fn current(&self) -> Option<Track> {
        let mut t = self.queue.lock().unwrap().current().cloned()?;
        // À la radio, le titre qui passe à l'antenne s'affiche à la place de l'artiste.
        if t.is_radio() {
            if let Some(now) = self.engine.on_air() {
                t.artist = now;
            }
        }
        Some(t)
    }

    pub fn is_playing(&self) -> bool {
        self.engine.is_playing()
    }

    pub fn used(&self) -> u64 {
        self.used.load(Ordering::Relaxed)
    }

    /// La lecture vient d'être lancée ici ; `least` : pour passer après les autres appareils.
    pub fn touch(&self, least: u64) {
        self.used.store(now_ms().max(least), Ordering::Relaxed);
    }

    /// Joue, ou va jouer dès que le titre est chargé.
    pub fn wants_play(&self) -> bool {
        self.is_playing() || (self.autoplay.load(Ordering::Relaxed) && *self.status.lock().unwrap() == Status::Loading)
    }

    /// Ce qu'on montre : une sortie audio absente se dit aussi, et la musique reprend dès qu'elle revient.
    pub fn shown_status(&self) -> Status {
        let s = self.status.lock().unwrap().clone();
        if s == Status::Ready && self.is_playing() && self.engine.output_lost() {
            return Status::Error("Aucune sortie audio ne répond. La musique reprend toute seule.".into());
        }
        s
    }

    pub fn position(&self) -> f64 {
        self.engine.position()
    }

    /// Durée : celle de l'API, sinon celle du décodage terminé ; 0 pour une radio.
    pub fn duration(&self) -> f64 {
        if self.current().is_some_and(|t| t.is_radio()) {
            return 0.0;
        }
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

    /// Titres écoutés récemment, ici et sur les autres appareils.
    pub fn history(&self) -> Vec<Track> {
        self.history.tracks()
    }

    pub fn play_queue(self: &Arc<Self>, tracks: Vec<Track>, index: usize, label: &str) {
        self.play_from(tracks, index, label, None, false);
    }

    /// Comme `play_queue`, en disant de quelle playlist viennent les titres. `chosen` : le premier est
    /// lancé exprès, il passe même si son style est coupé.
    pub fn play_from(self: &Arc<Self>, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<&str>, chosen: bool) {
        if tracks.is_empty() {
            return;
        }
        self.end_listen(End::Stop);
        {
            let mut q = self.queue.lock().unwrap();
            q.start(tracks, index, label, playlist);
            if chosen {
                q.choose_current();
            }
            let at = q.pos;
            q.drop_cut(at, true, &cuts_now());
        }
        self.load_current(0.0, true);
    }

    /// Reprend la lecture d'un autre de tes appareils.
    pub fn take(self: &Arc<Self>, queue: Queue, position: f64, playing: bool) {
        self.end_listen(End::Stop);
        // `position` est plus fraîche que celle du journal : `follow_episode` ne doit pas y revenir.
        if let Some(t) = queue.current() {
            crate::onair::take_moved(&t.id);
        }
        *self.queue.lock().unwrap() = queue;
        self.load_current(position, playing);
    }

    /// File changée depuis un autre appareil : le titre en cours continue.
    pub fn replace_queue(self: &Arc<Self>, mut new: Queue) {
        let committed = self.next_committed();
        {
            let mut q = self.queue.lock().unwrap();
            let Some(cur) = q.current().cloned() else { return };
            let find = |new: &Queue, id: &str| new.order.iter().position(|i| new.tracks.get(*i).is_some_and(|t| t.id == id));
            if new.current().is_none_or(|t| t.id != cur.id) {
                // Le titre a changé entre-temps.
                new.pos = find(&new, &cur.id).unwrap_or_else(|| {
                    let at = new.pos.min(new.order.len());
                    new.order.insert(at, new.tracks.len());
                    new.tracks.push(cur);
                    at
                });
            }
            // Une transition est lancée vers le titre suivant : il reste le suivant.
            if let Some((_, next)) = q.up_next().first().filter(|_| committed) {
                if new.up_next().first().is_none_or(|(_, t)| t.id != next.id) {
                    new.put_next((*next).clone());
                }
            }
            *q = new;
        }
        self.save(true);
        self.prefetch_next();
    }

    /// Joue un titre seul, ou l'ajoute après le titre en cours.
    pub fn play_next(self: &Arc<Self>, t: Track) {
        let mut q = self.queue.lock().unwrap();
        if q.current().is_none() {
            drop(q);
            self.play_queue(vec![t], 0, "");
            return;
        }
        let t = q.choose(t);
        q.put_next(t);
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
        let t = q.choose(t);
        q.put_last(t);
        drop(q);
        self.save(true);
    }

    /// Titre ajouté par un invité (mode party), après ceux des autres invités (`guests`). Renvoie sa place, 0 = joué tout de suite.
    pub fn add_from_guest(self: &Arc<Self>, t: Track, guests: &HashSet<String>) -> usize {
        // File finie : le titre démarre tout de suite.
        let ended = self.ended();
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
            q.choose_current();
        }
        self.load_current(0.0, true);
    }

    pub fn toggle(self: &Arc<Self>) {
        let Some(cur) = self.current() else { return };
        if cur.is_radio() {
            // Pas de pause en direct : on coupe, puis on rejoint ce qui passe.
            if self.wants_play() {
                self.load_current(0.0, false);
            } else {
                self.load_current(0.0, true);
            }
            return;
        }
        let error = match &*self.status.lock().unwrap() {
            Status::Error(e) => Some(e == ALL_CUT),
            _ => None,
        };
        if let Some(cut) = error {
            if cut {
                self.queue.lock().unwrap().choose_current();
            }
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

    /// Se tait, même si le titre se charge encore ou attend le réseau.
    pub fn pause(self: &Arc<Self>) {
        let waiting = !matches!(*self.status.lock().unwrap(), Status::Ready | Status::Idle);
        if self.is_playing() {
            self.toggle();
        } else if waiting && self.autoplay.load(Ordering::Relaxed) {
            self.load_current(self.position(), false);
        }
    }

    pub fn seek(&self, secs: f64) {
        self.mix_reset();
        match self.current().filter(|t| t.is_on_air()) {
            Some(t) if t.is_radio() => return,
            Some(t) if !self.engine.in_memory(secs) => self.open_stream(&t, secs, self.wants_play()),
            _ => self.engine.seek(secs),
        }
        if !self.wants_play() {
            self.note_episode(true);
        }
    }

    /// Reprend le titre au début, en douceur.
    fn restart(&self) {
        if self.current().is_some_and(|t| t.is_on_air()) {
            return self.seek(0.0);
        }
        self.mix_reset();
        self.engine.restart();
    }

    /// Lit une radio ou un épisode directement sur internet.
    fn open_stream(&self, t: &Track, start: f64, autoplay: bool) {
        let Some(url) = t.url.clone().filter(|u| u.starts_with("http")) else {
            *self.status.lock().unwrap() = Status::Error("Adresse du son inconnue.".into());
            return;
        };
        self.autoplay.store(autoplay, Ordering::Relaxed);
        *self.status.lock().unwrap() = Status::Loading;
        self.engine.load_stream(url, start, autoplay, t.is_radio());
    }

    pub fn next(self: &Arc<Self>) {
        self.advance(true);
    }

    pub fn previous(self: &Arc<Self>) {
        // À la radio, on change toujours de station.
        if self.position() > 3.0 && !self.current().is_some_and(|t| t.is_radio()) {
            self.restart();
            return;
        }
        self.end_listen(End::Stop);
        {
            let mut q = self.queue.lock().unwrap();
            if q.pos == 0 {
                drop(q);
                self.restart();
                return;
            }
            q.pos -= 1;
            // Des titres joués avant d'être coupés : on remonte au premier qui passe.
            let cuts = cuts_now();
            while q.pos > 0 && q.cut_by(q.pos, &cuts).is_some() {
                let at = q.pos;
                q.order.remove(at);
                q.pos -= 1;
            }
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
                self.seek(0.0);
                self.engine.set_playing(true);
                return;
            }
            if q.pos + 1 < q.order.len() {
                q.pos += 1;
            } else if q.repeat == Repeat::All || manual {
                if q.repeat != Repeat::All && manual {
                    // Fin de la file : on s'arrête sur le dernier titre. La dernière radio, elle, continue.
                    let radio = q.current().is_some_and(Track::is_radio);
                    drop(q);
                    if radio {
                        return;
                    }
                    self.seek(0.0);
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
            let at = q.pos;
            q.drop_cut(at, true, &cuts_now());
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
        if track.is_on_air() {
            if track.is_radio() && !autoplay {
                // En pause : inutile d'écouter le direct pour rien.
                *self.status.lock().unwrap() = Status::Ready;
            } else {
                let start = if track.is_podcast() && start < 1.0 { crate::onair::resume_at(&track.id) } else { start };
                self.open_stream(&track, start, autoplay);
            }
            self.save(true);
            self.prefetch_next();
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let wanted = || me.load_gen.load(Ordering::SeqCst) == generation;
            let mut tries = 0;
            let res = loop {
                let res = me.cache.get(&me.api, &track.id, &wanted);
                if !wanted() {
                    return;
                }
                match res {
                    // Erreur passagère : on réessaie tout seul, environ 4 minutes.
                    Err(e) if e.passing && autoplay && tries < 10 => {
                        *me.status.lock().unwrap() = Status::Error(format!("{}. La musique reprend toute seule.", e.message));
                        let until = Instant::now() + Duration::from_secs((2 << tries).min(30));
                        tries += 1;
                        while Instant::now() < until {
                            std::thread::sleep(Duration::from_millis(200));
                            if !wanted() {
                                return;
                            }
                        }
                        *me.status.lock().unwrap() = Status::Loading;
                    }
                    res => break res,
                }
            };
            match res {
                Ok(file) => {
                    me.engine.load(file, start, autoplay);
                    *me.status.lock().unwrap() = Status::Ready;
                    me.save(true);
                    me.prefetch_next();
                }
                Err(e) => *me.status.lock().unwrap() = Status::Error(e.message),
            }
        });
    }

    fn prefetch_next(self: &Arc<Self>) {
        let next = self.upcoming().map(|(_, t)| t);
        if let Some(t) = next.filter(|t| !t.is_on_air()) {
            if self.cache.cached(&t.id).is_none() {
                let me = self.clone();
                std::thread::spawn(move || {
                    let _ = me.cache.get(&me.api, &t.id, &|| true);
                });
            }
        }
    }

    fn push_history(&self, t: &Track) {
        // L'historique nourrit les recommandations : on n'y met pas les titres d'une soirée
        // ni ceux écoutés pendant une pause.
        if crate::party::active() || crate::reco::pause::on() || t.is_on_air() {
            return;
        }
        self.history.push(t);
    }

    /// À appeler à chaque image : enchaîne les titres, signale les erreurs, sauvegarde.
    pub fn tick(self: &Arc<Self>) {
        self.follow_episode();
        self.sleep_step();
        self.cut_step();
        self.mix_step();
        if self.current().is_some_and(|t| t.is_on_air()) {
            self.stream_step();
        } else if self.engine.take_ended() {
            self.title_over();
        } else if let Some(e) = self.engine.source_error() {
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

    /// Radio ou épisode : prêt dès qu'il a un peu d'avance. Coupé avant la fin, on le dit, une fois
    /// joué ce qui était déjà reçu, au lieu de passer au suivant.
    fn stream_step(self: &Arc<Self>) {
        if self.engine.stream_ready() {
            let mut s = self.status.lock().unwrap();
            if *s == Status::Loading {
                *s = Status::Ready;
            }
        }
        if !self.engine.take_ended() {
            return;
        }
        match self.engine.source_error() {
            Some(e) => *self.status.lock().unwrap() = Status::Error(e),
            None => self.title_over(),
        }
    }

    pub fn save(&self, force: bool) {
        {
            let mut last = self.last_save.lock().unwrap();
            if !force && last.elapsed().as_secs() < 5 {
                return;
            }
            *last = Instant::now();
        }
        self.note_episode(force);
        let s = Saved { queue: self.queue.lock().unwrap().clone(), position: self.position(), volume: self.volume(), used: self.used() };
        crate::store::write_json("playback.json", &s);
    }

    /// Un autre appareil a avancé dans l'épisode en pause ici : on se place au même endroit.
    fn follow_episode(&self) {
        let Some(t) = self.current().filter(|t| t.is_podcast()) else { return };
        if crate::onair::take_moved(&t.id) && !self.wants_play() {
            self.seek(crate::onair::resume_at(&t.id));
        }
    }

    /// Retient où tu en es dans l'épisode en cours. `settled` : à partager tout de suite.
    fn note_episode(&self, settled: bool) {
        if let Some(t) = self.current().filter(|t| t.is_podcast()) {
            crate::onair::note(&t, self.position(), self.duration(), settled);
        }
    }

    pub fn shutdown(&self) {
        self.end_listen(End::Stop);
        self.save(true);
        self.engine.set_playing(false);
    }
}
