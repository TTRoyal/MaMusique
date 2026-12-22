//! Lecture partagée entre tes appareils : publie ce qui joue ici, montre ce qui joue ailleurs, le
//! pilote et le reprend. Routes : « Lecture partagée » dans server/README.md. Même
//! fonctionnement que devices/Devices.kt. Sans serveur, la lecture d'ici ne change pas.

use crate::api::Api;
use crate::api::models::Track;
use crate::party::Party;
use crate::player::{Player, Repeat, Status};
use crate::reco::log::{track_from, track_json};
use crate::server;
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Titres publiés autour du titre en cours, et taille maximale de l'état (le serveur refuse 64 Ko).
const AROUND: usize = 200;
const MAX_BYTES: usize = 60_000;

/// Le lecteur d'un appareil, tel qu'il circule entre les apps.
#[derive(Clone)]
pub struct Playback {
    pub playing: bool,
    position: f64,
    /// Moment où `position` était vraie.
    at: Instant,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub track: Option<Track>,
    /// Dans l'ordre de lecture ; `index` y désigne le titre en cours.
    pub queue: Vec<Track>,
    pub index: usize,
    auto: HashSet<String>,
    /// Playlist d'où vient la file (pour ses réglages).
    playlist: Option<String>,
}

impl Playback {
    fn parse(v: &Value, age: Duration) -> Option<Self> {
        if !v.is_object() {
            return None;
        }
        let lines = v["queue"].as_array().map(Vec::as_slice).unwrap_or_default();
        let track = track_from(&v["track"]);
        let mut queue: Vec<Track> = lines.iter().filter_map(track_from).collect();
        let mut index = v["index"].as_u64().unwrap_or(0) as usize;
        // File absente ou décalée : au moins le titre en cours.
        if let Some(t) = &track {
            if queue.get(index).is_none_or(|q| q.id != t.id) {
                index = queue.iter().position(|q| q.id == t.id).unwrap_or_else(|| {
                    queue = vec![t.clone()];
                    0
                });
            }
        }
        let now = Instant::now();
        Some(Playback {
            playing: v["playing"] == true,
            position: v["position"].as_f64().unwrap_or(0.0).max(0.0),
            at: now.checked_sub(age).unwrap_or(now),
            volume: v["volume"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) as f32,
            shuffle: v["shuffle"] == true,
            repeat: parse_repeat(&v["repeat"]),
            track,
            queue,
            index,
            auto: lines.iter().filter(|l| l["auto"] == true).filter_map(|l| l["id"].as_str().map(str::to_string)).collect(),
            playlist: v["playlist"].as_str().map(str::to_string),
        })
    }

    /// La playlist dont un titre joue là-bas (pas la suite automatique).
    pub fn playing_playlist(&self) -> Option<&str> {
        let t = self.track.as_ref()?;
        self.playlist.as_deref().filter(|_| !self.auto.contains(&t.id))
    }

    pub fn duration(&self) -> f64 {
        self.track.as_ref().and_then(|t| t.duration).unwrap_or(0.0)
    }

    pub fn position(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration() > 0.0 { p.min(self.duration()) } else { p }
    }

    /// Reprend cette file ici, pendant une soirée.
    pub fn load_party(&self, player: &Arc<Player>) {
        if !self.queue.is_empty() {
            player.join_party(self.queue.clone(), self.index, self.position(), self.playing, self.auto.clone());
        }
    }

    /// Fait tout de suite ce que l'autre appareil fera de sa file.
    fn expect(&mut self, cmd: &Value) {
        let place = |q: &[Track], id: &Value| q.iter().enumerate().skip(self.index + 1).find(|(_, t)| *id == t.id.as_str()).map(|(i, _)| i);
        let Some(from) = place(&self.queue, &cmd["id"]) else { return };
        match cmd["action"].as_str() {
            Some("party_remove") => {
                self.queue.remove(from);
            }
            Some("party_move") => {
                let t = self.queue.remove(from);
                let to = place(&self.queue, &cmd["before"]).unwrap_or(self.queue.len());
                // Une suggestion remontée parmi les titres choisis en devient un.
                if to == self.index + 1 || !self.auto.contains(&self.queue[to - 1].id) {
                    self.auto.remove(&t.id);
                }
                self.queue.insert(to, t);
            }
            _ => {}
        }
    }

    pub fn is_auto(&self, id: &str) -> bool {
        self.auto.contains(id)
    }

    fn move_to(&mut self, position: f64) {
        self.position = position;
        self.at = Instant::now();
    }
}

fn parse_repeat(v: &Value) -> Repeat {
    match v.as_str() {
        Some("all") => Repeat::All,
        Some("one") => Repeat::One,
        _ => Repeat::Off,
    }
}

fn repeat_name(r: Repeat) -> &'static str {
    match r {
        Repeat::Off => "off",
        Repeat::All => "all",
        Repeat::One => "one",
    }
}

#[derive(Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub phone: bool,
    pub online: bool,
    pub state: Option<Playback>,
    /// La soirée qui joue sur cet appareil (`Party::share`).
    pub party: Option<Value>,
}

impl Device {
    pub fn track(&self) -> Option<&Track> {
        self.state.as_ref()?.track.as_ref()
    }

    pub fn playing(&self) -> bool {
        self.online && self.state.as_ref().is_some_and(|s| s.playing)
    }
}

#[derive(Default)]
struct Inner {
    list: Vec<Device>,
    /// Appareil montré dans la barre de lecture à la place de celui-ci.
    follow: Option<String>,
    /// « Cet appareil » choisi pendant que celui-là jouait : on ne le remontre pas tout seul.
    dismissed: Option<String>,
    offline: bool,
    error: Option<String>,
}

pub struct Devices {
    api: Arc<Api>,
    player: Arc<Player>,
    party: Arc<Party>,
    ctx: egui::Context,
    inner: Mutex<Inner>,
    /// Le serveur a pu perdre notre état : à republier même sans changement.
    republish: AtomicBool,
}

impl Devices {
    pub fn start(ctx: &egui::Context, api: Arc<Api>, player: Arc<Player>, party: Arc<Party>) -> Arc<Self> {
        let me = Arc::new(Devices { api, player, party, ctx: ctx.clone(), inner: Mutex::default(), republish: AtomicBool::new(true) });
        let (a, b) = (me.clone(), me.clone());
        std::thread::spawn(move || a.publish());
        std::thread::spawn(move || b.listen());
        me
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<Device> {
        self.lock().list.clone()
    }

    /// La soirée qui joue sur un autre appareil, s'il n'y en a pas ici.
    pub fn party(&self) -> Option<Device> {
        if crate::party::active() {
            return None;
        }
        let i = self.lock();
        // Le même code sur deux appareils : l'un vient de la reprendre à l'autre.
        i.list.iter().filter(|d| d.party.is_some()).max_by_key(|d| (d.online, d.party.as_ref().and_then(|p| p["hop"].as_u64()))).cloned()
    }

    /// Commande pour la soirée qui joue sur `d`.
    pub fn send_party(self: &Arc<Self>, d: &Device, mut cmd: Value) {
        cmd["code"] = d.party.as_ref().map_or(Value::Null, |p| p["code"].clone());
        self.send(&d.id, cmd);
    }

    /// Pourquoi les autres appareils n'apparaissent pas, s'il y a une raison.
    pub fn error(&self) -> Option<String> {
        self.lock().error.clone()
    }

    /// L'appareil à montrer dans la barre de lecture, quand rien ne joue ici.
    pub fn followed(&self) -> Option<Device> {
        let here = self.player.wants_play();
        let mut i = self.lock();
        if here {
            i.follow = None;
            i.dismissed = None;
            return None;
        }
        if let Some(d) = &i.dismissed {
            if !i.list.iter().any(|x| x.id == *d && x.playing()) {
                i.dismissed = None;
            }
        }
        let usable = |d: &&Device| d.online && d.state.as_ref().is_some_and(|s| s.track.is_some());
        // Celui qui joue passe devant celui qu'on suivait, s'il est en pause.
        let next = i
            .list
            .iter()
            .filter(usable)
            .find(|d| d.playing() && i.dismissed.as_ref() != Some(&d.id))
            .or_else(|| i.list.iter().filter(usable).find(|d| i.follow.as_ref() == Some(&d.id)))
            .cloned();
        i.follow = next.as_ref().map(|d| d.id.clone());
        next
    }

    /// Montre cet appareil-là dans la barre de lecture (`None` : celui-ci).
    pub fn follow(&self, id: Option<String>) {
        let mut i = self.lock();
        i.dismissed = if id.is_none() { i.follow.take() } else { None };
        i.follow = id;
    }

    /* ---------- Piloter les autres ---------- */

    /// Envoie une commande et montre tout de suite son effet attendu.
    pub fn send(self: &Arc<Self>, id: &str, cmd: Value) {
        let mut i = self.lock();
        let mut target = i.list.iter_mut().find(|d| d.id == id);
        if let Some(p) = target.as_mut().and_then(|d| d.party.as_mut()) {
            match cmd["action"].as_str().unwrap_or("") {
                "party_control" => p["control"] = cmd["value"].clone(),
                "party_fill" => p["filling"] = json!(true),
                "party_guest" => {
                    for g in p["people"].as_array_mut().into_iter().flatten().filter(|g| g["id"] == cmd["guest"]) {
                        for k in ["control", "blocked"] {
                            if !cmd[k].is_null() {
                                g[k] = cmd[k].clone();
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(s) = target.and_then(|d| d.state.as_mut()) {
            match cmd["action"].as_str().unwrap_or("") {
                a @ ("play" | "pause") => {
                    s.move_to(s.position());
                    s.playing = a == "play";
                }
                "seek" => s.move_to(cmd["position"].as_f64().unwrap_or(0.0)),
                "volume" => s.volume = cmd["value"].as_f64().unwrap_or(1.0) as f32,
                "shuffle" => s.shuffle = cmd["value"] == true,
                "repeat" => s.repeat = parse_repeat(&cmd["value"]),
                _ => s.expect(&cmd),
            }
        }
        drop(i);
        let (me, body) = (self.clone(), json!({ "to": id, "cmd": cmd }));
        std::thread::spawn(move || {
            if server::call(&me.api, Method::POST, "/v1/player/cmd", Some(&body), 15).is_err() {
                // L'effet montré n'a pas eu lieu : la prochaine réponse remettra le vrai état.
                me.lock().error = Some("L'appareil n'a pas répondu. Réessaie dans un instant.".into());
                me.ctx.request_repaint();
            }
        });
    }

    /// « Écouter ici » : reprend la lecture de l'autre appareil, que le serveur met alors en pause,
    /// et la soirée avec.
    pub fn take(&self, d: &Device) {
        match (&d.party, &d.state) {
            (Some(p), Some(s)) => self.party.adopt(p, s),
            (None, Some(s)) => self.load(s),
            _ => {}
        }
    }

    /// « Envoyer » : l'autre appareil reprend la lecture d'ici.
    pub fn give(self: &Arc<Self>, d: &Device) {
        if crate::party::active() {
            return self.send(&d.id, json!({ "action": "party_take" }));
        }
        let state = self.snapshot();
        self.send(&d.id, json!({ "action": "take", "state": state }));
    }

    fn load(&self, s: &Playback) {
        if s.queue.is_empty() {
            return;
        }
        self.player.take(s.queue.clone(), s.index, s.position(), s.shuffle, s.repeat, s.auto.clone(), s.playlist.clone());
    }

    /* ---------- Publier ce qui joue ici ---------- */

    fn snapshot(&self) -> Value {
        let (tracks, pos, shuffle, repeat, auto, playlist) = {
            let q = self.player.queue.lock().unwrap();
            let from = q.pos.saturating_sub(50);
            let tracks: Vec<Track> = q.order.iter().skip(from).take(AROUND).filter_map(|i| q.tracks.get(*i)).cloned().collect();
            (tracks, q.pos - from, q.shuffle, q.repeat, q.auto.clone(), q.playlist.clone())
        };
        let line = |t: &Track| {
            let mut v = track_json(t);
            if auto.contains(&t.id) {
                v["auto"] = json!(true);
            }
            v
        };
        let mut lines: Vec<Value> = tracks.iter().map(line).collect();
        let mut index = pos;
        let party = self.party.share();
        let max = MAX_BYTES - party.as_ref().map_or(0, |p| p.to_string().len()).min(MAX_BYTES / 2);
        let mut size: usize = lines.iter().map(|l| l.to_string().len() + 1).sum();
        // Trop long : on retire d'abord la fin, puis les titres déjà passés.
        while size > max && lines.len() > 1 {
            let gone = if lines.len() > index + 1 {
                lines.pop()
            } else {
                index -= 1;
                Some(lines.remove(0))
            };
            size -= gone.map_or(0, |l| l.to_string().len() + 1);
        }
        json!({
            "playing": self.player.is_playing(), "position": self.player.position(), "volume": self.player.volume(),
            "shuffle": shuffle, "repeat": repeat_name(repeat),
            "track": tracks.get(pos).map(track_json), "queue": lines, "index": index, "playlist": playlist, "party": party,
        })
    }

    /// Ce dont un changement se publie, sauf la position, qui avance toute seule.
    fn signature(&self) -> (bool, u32, bool, &'static str, usize, Vec<String>, Option<Value>) {
        let party = self.party.share();
        let q = self.player.queue.lock().unwrap();
        let ids = q.order.iter().filter_map(|i| q.tracks.get(*i)).map(|t| t.id.clone()).collect();
        (self.player.is_playing(), (self.player.volume() * 100.0).round() as u32, q.shuffle, repeat_name(q.repeat), q.pos, ids, party)
    }

    fn publish(self: Arc<Self>) {
        let mut sent = None;
        let mut position = (0.0, Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(300));
            // Pendant un chargement, la lecture paraît arrêtée un instant : on attend la suite.
            if !self.api.auth.logged_in() || *self.player.status.lock().unwrap() == Status::Loading {
                continue;
            }
            let sig = self.signature();
            let now = self.player.position();
            let expected = position.0 + if sig.0 { position.1.elapsed().as_secs_f64() } else { 0.0 };
            let again = self.republish.swap(false, Ordering::Relaxed);
            if !again && sent.as_ref() == Some(&sig) && (now - expected).abs() < 1.5 {
                continue;
            }
            match server::call(&self.api, Method::POST, "/v1/player", Some(&self.snapshot()), 15) {
                Ok(_) => {
                    sent = Some(sig);
                    position = (now, Instant::now());
                }
                Err((code, _)) => {
                    self.republish.store(true, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_secs(if code == 403 { 600 } else { 5 }));
                }
            }
        }
    }

    /* ---------- Écouter les autres ---------- */

    fn listen(self: Arc<Self>) {
        let (mut rev, mut seen, mut wait) = (0, 0, 3);
        loop {
            if !self.api.auth.logged_in() {
                *self.lock() = Inner::default();
                (rev, seen) = (0, 0);
                self.republish.store(true, Ordering::Relaxed);
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
            match server::call(&self.api, Method::GET, &format!("/v1/player?rev={rev}"), None, 35) {
                Ok(r) => {
                    wait = 3;
                    rev = r["rev"].as_u64().unwrap_or(0);
                    self.receive(&r);
                    for c in r["commands"].as_array().into_iter().flatten() {
                        let seq = c["seq"].as_u64().unwrap_or(0);
                        if seq > seen {
                            seen = seq;
                            self.run(&c["cmd"]);
                        }
                    }
                }
                Err((code, message)) => {
                    {
                        let mut i = self.lock();
                        i.offline = true;
                        i.error = Some(message);
                        i.list.iter_mut().for_each(|d| d.online = false);
                    }
                    self.ctx.request_repaint();
                    std::thread::sleep(Duration::from_secs(if code == 403 { 600 } else { wait }));
                    wait = (wait * 2).min(60);
                }
            }
        }
    }

    /// Une soirée laissée par un appareil éteint existe-t-elle encore ? Il n'a pas pu dire qu'elle est finie.
    fn alive(&self, party: &Value) -> bool {
        let path = format!("/party/{}", party["code"].as_str().unwrap_or(""));
        !matches!(server::send(&self.api, Method::GET, &path, None, None, Duration::from_secs(10)), Err((410, _)))
    }

    fn receive(&self, r: &Value) {
        let list = r["devices"].as_array().into_iter().flatten().map(|d| Device {
            id: d["id"].as_str().unwrap_or("").into(),
            name: d["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Appareil").into(),
            phone: d["kind"] == "android",
            online: d["online"] == true,
            state: Playback::parse(&d["state"], Duration::from_millis(d["age_ms"].as_u64().unwrap_or(0))),
            party: Some(&d["state"]["party"]).filter(|p| p.is_object() && (d["online"] == true || self.alive(p))).cloned(),
        });
        let list: Vec<Device> = list.collect();
        for p in list.iter().filter(|d| d.online).filter_map(|d| d.party.as_ref()) {
            self.party.release_to(p["code"].as_str().unwrap_or(""), p["hop"].as_u64().unwrap_or(0));
        }
        let mut i = self.lock();
        i.list = list;
        i.error = None;
        // Le serveur a pu redémarrer entre-temps, et oublier ce qui joue ici.
        if std::mem::take(&mut i.offline) {
            self.republish.store(true, Ordering::Relaxed);
        }
        drop(i);
        self.ctx.request_repaint();
    }

    fn run(&self, c: &Value) {
        let p = &self.player;
        match c["action"].as_str().unwrap_or("") {
            "play" if !p.is_playing() => p.toggle(),
            "pause" if p.is_playing() => p.toggle(),
            "next" => p.next(),
            "previous" => p.previous(),
            "seek" => {
                if let Some(s) = c["position"].as_f64() {
                    p.seek(s.max(0.0));
                }
            }
            "volume" => {
                if let Some(v) = c["value"].as_f64() {
                    p.set_volume(v as f32);
                }
            }
            "shuffle" => {
                let on = p.queue.lock().unwrap().shuffle;
                if c["value"].as_bool().is_some_and(|v| v != on) {
                    p.toggle_shuffle();
                }
            }
            "repeat" => p.queue.lock().unwrap().repeat = parse_repeat(&c["value"]),
            "party_take" => {
                let from = self.lock().list.iter().find(|d| c["from"] == d.id.as_str()).cloned();
                if let Some(d) = from.filter(|d| d.party.is_some()) {
                    self.take(&d);
                }
            }
            a if a.starts_with("party_") => self.party.command(c),
            // La file d'une soirée ne se remplace pas par une autre.
            "take" if !crate::party::active() => {
                if let Some(s) = Playback::parse(&c["state"], Duration::ZERO) {
                    self.load(&s);
                }
            }
            _ => {}
        }
        self.republish.store(true, Ordering::Relaxed);
        self.ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_other_device() {
        let v = json!({ "playing": true, "position": 10.0, "volume": 0.5, "repeat": "one", "index": 7,
            "track": { "id": "b", "title": "B", "artist": "x", "duration": 60.0 },
            "queue": [{ "id": "a", "title": "A", "artist": "x" }, { "id": "b", "title": "B", "artist": "x", "auto": true }] });
        let s = Playback::parse(&v, Duration::from_secs(5)).unwrap();
        assert!((s.position() - 15.0).abs() < 0.5);
        // Index faux : retrouvé par le titre en cours.
        assert_eq!((s.index, s.queue.len(), s.auto.contains("b")), (1, 2, true));
        assert!(s.repeat == Repeat::One);
        // Jamais au-delà de la fin du titre.
        assert_eq!(Playback::parse(&v, Duration::from_secs(500)).unwrap().position(), 60.0);
        assert!(Playback::parse(&Value::Null, Duration::ZERO).is_none());
    }
}
