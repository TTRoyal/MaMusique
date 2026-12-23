//! Lecture partagée entre tes appareils : chacun a son lecteur, et plusieurs peuvent jouer en même
//! temps. L'interface montre et contrôle celui qu'on a choisi (`Choice`, deck.rs). Publie ce qui joue
//! ici, suit ce qui joue ailleurs et exécute les commandes reçues. Routes : « Lecture partagée » dans
//! server/README.md. Même fonctionnement que devices/Devices.kt. Sans serveur, la lecture d'ici ne
//! change pas.

use crate::api::Api;
use crate::api::models::Track;
use crate::party::Party;
use crate::player::{Player, Queue, Repeat, Status, now_ms};
use crate::reco::log::{track_from, track_json};
use crate::server;
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Titres publiés autour du titre en cours, et taille maximale de l'état (le serveur refuse 64 Ko).
const AROUND: usize = 200;
const MAX_BYTES: usize = 60_000;
/// Tant qu'on n'a rien choisi, un appareil en pause depuis plus longtemps n'est plus contrôlé.
const RECENT_MS: u64 = 10 * 60_000;
/// Une commande met un moment à se voir : d'ici là, l'effet attendu reste affiché.
const HOLD: Duration = Duration::from_secs(4);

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
    /// D'où vient la file (« Depuis … »).
    label: String,
    /// Playlist d'où vient la file (pour ses réglages).
    playlist: Option<String>,
    /// Voir `Player::used`.
    used: u64,
}

/// Un appareil où rien n'a encore joué.
impl Default for Playback {
    fn default() -> Self {
        Playback { used: 0, ..Playback::of(Queue::default(), false, 0.0, 1.0) }
    }
}

impl Playback {
    pub fn of(q: Queue, playing: bool, position: f64, volume: f32) -> Self {
        let queue: Vec<Track> = q.order.iter().filter_map(|i| q.tracks.get(*i)).cloned().collect();
        Playback {
            playing,
            position,
            at: Instant::now(),
            volume,
            shuffle: q.shuffle,
            repeat: q.repeat,
            track: queue.get(q.pos).cloned(),
            queue,
            index: q.pos,
            auto: q.auto,
            label: q.label,
            playlist: q.playlist,
            used: now_ms(),
        }
    }

    pub fn as_queue(&self) -> Queue {
        Queue {
            tracks: self.queue.clone(),
            order: (0..self.queue.len()).collect(),
            pos: self.index,
            shuffle: self.shuffle,
            repeat: self.repeat,
            label: self.label.clone(),
            playlist: self.playlist.clone(),
            auto: self.auto.clone(),
            ..Default::default()
        }
    }

    pub fn json(&self) -> Value {
        self.json_with(None)
    }

    fn json_with(&self, party: Option<Value>) -> Value {
        let line = |t: &Track| {
            let mut v = track_json(t);
            if self.auto.contains(&t.id) {
                v["auto"] = json!(true);
            }
            v
        };
        let from = self.index.saturating_sub(50);
        let mut lines: Vec<Value> = self.queue.iter().skip(from).take(AROUND).map(line).collect();
        let mut index = self.index - from;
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
            "playing": self.playing, "position": self.position(), "volume": self.volume,
            "shuffle": self.shuffle, "repeat": repeat_name(self.repeat), "source": self.label, "playlist": self.playlist, "used": self.used,
            // Une app d'avant ne le dit pas : le serveur la laisse alors seule à jouer.
            "multi": true,
            "track": self.track.as_ref().map(track_json), "queue": lines, "index": index, "party": party,
        })
    }

    /// Passe tout de suite au titre `index`, comme l'autre appareil va le faire.
    fn go(&mut self, index: usize) {
        if let Some(t) = self.queue.get(index) {
            self.track = Some(t.clone());
            self.index = index;
            self.playing = true;
            self.move_to(0.0);
        }
    }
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
            label: v["source"].as_str().unwrap_or("").to_string(),
            playlist: v["playlist"].as_str().map(str::to_string),
            used: v["used"].as_u64().unwrap_or(0),
        })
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
    /// « pc », « android » ou « web ».
    pub kind: String,
    pub online: bool,
    pub state: Option<Arc<Playback>>,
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

    /// Il joue, vient de s'arrêter, ou tient la soirée.
    fn recent(&self) -> bool {
        self.online && self.state.as_ref().is_some_and(|s| s.playing || self.party.is_some() || now_ms().saturating_sub(s.used) < RECENT_MS)
    }
}

/// L'appareil choisi derrière le bouton « Appareils ».
#[derive(Clone, PartialEq, Debug)]
enum Choice {
    /// Rien de choisi encore : celui qui joue.
    Auto,
    Here,
    Other(String),
}

impl Choice {
    const KEY: &str = "listen_on";

    fn saved() -> Self {
        match crate::store::settings().get_str(Self::KEY).as_deref() {
            None | Some("") => Choice::Auto,
            Some("here") => Choice::Here,
            Some(id) => Choice::Other(id.into()),
        }
    }

    /// L'autre appareil à contrôler, parmi `list` ; `None` : celui-ci. `playing` et `used` : le lecteur d'ici.
    fn pick<'a>(&self, list: &'a [Device], playing: bool, used: u64) -> Option<&'a Device> {
        let mut online = list.iter().filter(|d| d.online);
        match self {
            Choice::Here => None,
            // Éteint : on revient sur celui-ci, le temps qu'il réapparaisse.
            Choice::Other(id) => online.find(|d| d.id == *id),
            Choice::Auto if playing => None,
            Choice::Auto => {
                let last = |d: &Device| d.state.as_ref().map_or(0, |s| s.used);
                let d = online.filter(|d| d.track().is_some() && d.recent()).max_by_key(|d| (d.party.is_some(), d.playing(), last(d)))?;
                (d.party.is_some() || d.playing() || last(d) > used).then_some(d)
            }
        }
    }
}

#[derive(Default)]
struct Inner {
    list: Vec<Device>,
    /// Commandes envoyées il y a peu : l'état d'avant ne doit pas revenir à l'écran.
    hold: HashMap<String, Instant>,
    offline: bool,
    error: Option<String>,
}

pub struct Devices {
    api: Arc<Api>,
    player: Arc<Player>,
    party: Arc<Party>,
    ctx: egui::Context,
    inner: Mutex<Inner>,
    choice: Mutex<Choice>,
    /// Le serveur a pu perdre notre état : à republier même sans changement.
    republish: AtomicBool,
    /// L'app se ferme : seul `publish_last` publie encore.
    closing: AtomicBool,
    /// Commandes à envoyer, dans l'ordre.
    outbox: Sender<Value>,
}

impl Devices {
    pub fn start(ctx: &egui::Context, api: Arc<Api>, player: Arc<Player>, party: Arc<Party>) -> Arc<Self> {
        let (outbox, inbox) = channel::<Value>();
        let me = Arc::new(Devices { api, player, party, ctx: ctx.clone(), inner: Mutex::default(), choice: Mutex::new(Choice::saved()), republish: AtomicBool::new(true), closing: AtomicBool::new(false), outbox });
        let (a, b, c) = (me.clone(), me.clone(), me.clone());
        std::thread::spawn(move || a.publish());
        std::thread::spawn(move || b.listen());
        std::thread::spawn(move || {
            for body in inbox {
                if server::call(&c.api, Method::POST, "/v1/player/cmd", Some(&body), 15).is_err() {
                    // L'effet montré n'a pas eu lieu : la prochaine réponse remettra le vrai état.
                    let mut i = c.lock();
                    i.hold.remove(body["to"].as_str().unwrap_or(""));
                    i.error = Some("L'appareil n'a pas répondu. Réessaie dans un instant.".into());
                    drop(i);
                    c.ctx.request_repaint();
                }
            }
        });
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

    /// L'autre appareil que montre et contrôle le lecteur ; `None` : c'est celui-ci.
    pub fn shown(&self) -> Option<Device> {
        // Une soirée d'ici se gère d'ici.
        if crate::party::active() {
            return None;
        }
        let choice = self.choice().clone();
        choice.pick(&self.lock().list, self.player.wants_play(), self.player.used()).cloned()
    }

    fn choice(&self) -> MutexGuard<'_, Choice> {
        self.choice.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn choose(&self, c: Choice) {
        let id = match &c {
            Choice::Other(id) => id.clone(),
            _ => "here".into(),
        };
        crate::store::settings().set(Choice::KEY, id);
        *self.choice() = c;
        self.ctx.request_repaint();
    }

    /// « Écouter ici, les autres continuent ».
    pub fn listen_here(&self) {
        self.choose(Choice::Here);
    }

    /// « Contrôler un autre appareil ».
    pub fn control(&self, d: &Device) {
        self.choose(Choice::Other(d.id.clone()));
    }

    /// On se sert du lecteur d'ici alors que l'appareil choisi est éteint : on y reste s'il revient.
    pub fn settle_here(&self) {
        let away = matches!(*self.choice(), Choice::Other(_));
        if away && !crate::party::active() {
            self.listen_here();
        }
    }

    /// Ce que joue cet ordinateur, même quand on en contrôle un autre.
    pub fn local(&self) -> (Option<Track>, bool) {
        (self.player.current(), self.player.is_playing())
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
        if let Some(s) = target.map(|d| Arc::make_mut(d.state.get_or_insert_default())) {
            s.used = now_ms();
            match cmd["action"].as_str().unwrap_or("") {
                a @ ("play" | "pause") => {
                    s.move_to(s.position());
                    s.playing = a == "play";
                }
                "seek" => s.move_to(cmd["position"].as_f64().unwrap_or(0.0)),
                "next" => s.go(s.index + 1),
                "previous" if s.position() > 3.0 || s.index == 0 => s.move_to(0.0),
                "previous" => s.go(s.index - 1),
                "take" | "queue" => {
                    if let Some(new) = Playback::parse(&cmd["state"], Duration::ZERO) {
                        *s = new;
                    }
                }
                "shuffle" => s.shuffle = cmd["value"] == true,
                "repeat" => s.repeat = parse_repeat(&cmd["value"]),
                _ => s.expect(&cmd),
            }
        }
        i.hold.insert(id.to_string(), Instant::now());
        drop(i);
        self.outbox.send(json!({ "to": id, "cmd": cmd })).ok();
        self.ctx.request_repaint();
    }

    /// « Écouter ici » pendant une soirée : elle continue sur cet ordinateur.
    pub fn take_party(&self, d: &Device) {
        if let (Some(p), Some(s)) = (&d.party, &d.state) {
            self.player.touch();
            self.party.adopt(p, s);
            self.listen_here();
        }
    }

    /// Joue ici ce qu'un autre appareil a lancé.
    fn load(&self, s: &Playback) {
        if !s.queue.is_empty() {
            self.player.touch();
            self.player.take(s.as_queue(), s.position(), s.playing);
        }
    }

    /* ---------- Publier ce qui joue ici ---------- */

    fn here(&self) -> Playback {
        let q = self.player.queue.lock().unwrap().clone();
        Playback { used: self.player.used(), track: self.player.current(), ..Playback::of(q, self.player.is_playing(), self.player.position(), self.player.volume()) }
    }

    fn snapshot(&self) -> Value {
        let mut state = self.here().json_with(self.party.share());
        state["journal"] = json!(crate::reco::sync::SENT.load(Ordering::Relaxed));
        state
    }

    pub fn closing(&self) {
        self.closing.store(true, Ordering::Relaxed);
    }

    /// À la fermeture, sans la retarder si le serveur ne répond pas.
    pub fn publish_last(&self) {
        if self.api.auth.logged_in() {
            let mut state = self.snapshot();
            state["gone"] = json!(true);
            let _ = server::call(&self.api, Method::POST, "/v1/player", Some(&state), 2);
        }
    }

    /// Ce dont un changement se publie, sauf la position, qui avance toute seule.
    fn signature(&self) -> (bool, u32, bool, &'static str, usize, Vec<String>, Option<Value>, Option<String>, i64) {
        let party = self.party.share();
        // Ce qui passe à la radio change sans changer de titre.
        let on_air = self.player.current().filter(|t| t.is_radio()).map(|t| t.artist);
        let q = self.player.queue.lock().unwrap();
        let ids = q.order.iter().filter_map(|i| q.tracks.get(*i)).map(|t| t.id.clone()).collect();
        (self.player.is_playing(), (self.player.volume() * 100.0).round() as u32, q.shuffle, repeat_name(q.repeat), q.pos, ids, party, on_air, crate::reco::sync::SENT.load(Ordering::Relaxed))
    }

    fn publish(self: Arc<Self>) {
        let mut sent = None;
        let mut position = (0.0, Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(300));
            // Pendant un chargement, la lecture paraît arrêtée un instant : on attend la suite.
            if self.closing.load(Ordering::Relaxed) || !self.api.auth.logged_in() || *self.player.status.lock().unwrap() == Status::Loading {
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
                self.closing.store(false, Ordering::Relaxed);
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
        let journal = r["devices"].as_array().into_iter().flatten().filter_map(|d| d["state"]["journal"].as_i64()).max();
        crate::reco::sync::catch_up(journal.unwrap_or(0));
        let list = r["devices"].as_array().into_iter().flatten().map(|d| {
            let (online, age) = (d["online"] == true && d["state"]["gone"] != true, Duration::from_millis(d["age_ms"].as_u64().unwrap_or(0)));
            // Un appareil éteint sans prévenir s'est arrêté : sa position n'avance plus.
            let state = Playback::parse(&d["state"], if online { age } else { Duration::ZERO });
            Device {
            id: d["id"].as_str().unwrap_or("").into(),
            name: d["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Appareil").into(),
            kind: d["kind"].as_str().unwrap_or("").into(),
            online,
            state: state.map(|s| Arc::new(Playback { playing: s.playing && online, ..s })),
            party: Some(&d["state"]["party"]).filter(|p| p.is_object() && (online || self.alive(p))).cloned(),
            }
        });
        let list: Vec<Device> = list.collect();
        for p in list.iter().filter(|d| d.online).filter_map(|d| d.party.as_ref()) {
            self.party.release_to(p["code"].as_str().unwrap_or(""), p["hop"].as_u64().unwrap_or(0));
        }
        let mut i = self.lock();
        let ages: HashMap<&str, Duration> = r["devices"].as_array().into_iter().flatten().filter_map(|d| Some((d["id"].as_str()?, Duration::from_millis(d["age_ms"].as_u64()?)))).collect();
        i.hold.retain(|id, at| at.elapsed() < HOLD && ages.get(id.as_str()).is_none_or(|age| *age > at.elapsed()));
        let Inner { list: old, hold, .. } = &mut *i;
        let list = list.into_iter().map(|d| match old.iter().find(|o| o.id == d.id && hold.contains_key(&d.id)) {
            Some(o) => Device { online: d.online, ..o.clone() },
            None => d,
        });
        i.list = list.collect();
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
        p.touch();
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
                if let Some(d) = from {
                    self.take_party(&d);
                }
            }
            a if a.starts_with("party_") => self.party.command(c),
            // La file d'une soirée ne se remplace pas par une autre.
            "take" if !crate::party::active() => {
                if let Some(s) = Playback::parse(&c["state"], Duration::ZERO) {
                    self.load(&s);
                }
            }
            "queue" if !crate::party::active() => {
                if let Some(s) = Playback::parse(&c["state"], Duration::ZERO) {
                    p.replace_queue(s.as_queue());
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

    #[test]
    fn the_choice_decides_which_player_is_shown() {
        let device = |id: &str, online: bool, playing: bool, used: u64| Device {
            id: id.into(),
            name: id.into(),
            kind: "android".into(),
            online,
            state: Some(Arc::new(Playback { playing, used, track: Some(Track::default()), ..Default::default() })),
            party: None,
        };
        let now = now_ms();
        let list = [device("tel", true, true, now), device("salon", true, false, now - 1000), device("off", false, false, now)];
        let pick = |c: Choice, playing| c.pick(&list, playing, 0).map(|d| d.id.clone());
        // Sans choix : celui qui joue, sauf si on écoute déjà ici.
        assert_eq!(pick(Choice::Auto, false).as_deref(), Some("tel"));
        assert_eq!(pick(Choice::Auto, true), None);
        // Un choix tient, quoi que fassent les autres.
        assert_eq!(pick(Choice::Here, false), None);
        assert_eq!(pick(Choice::Other("salon".into()), true).as_deref(), Some("salon"));
        // Éteint ou inconnu : retour ici.
        assert_eq!(pick(Choice::Other("off".into()), false), None);
        assert_eq!(pick(Choice::Other("?".into()), false), None);
        // En pause depuis longtemps : on ne le suit plus tout seul.
        assert!(Choice::Auto.pick(&[device("tel", true, false, now - RECENT_MS - 1)], false, 0).is_none());
        // Un appareil où rien n'a joué s'affiche vide.
        assert!(Playback::default().track.is_none() && Playback::default().queue.is_empty());
    }

    #[test]
    fn a_queue_survives_the_trip() {
        let t = |id: &str| Track { id: id.into(), title: id.into(), duration: Some(60.0), ..Default::default() };
        let mut q = Queue { repeat: Repeat::All, ..Default::default() };
        q.start(["a", "b", "c"].map(t).to_vec(), 1, "un album", Some("p1"));
        q.put_next(t("n"));
        let mut s = Playback::parse(&Playback::of(q, true, 5.0, 0.5).json(), Duration::ZERO).unwrap();
        let ids: Vec<&str> = s.queue.iter().map(|t| t.id.as_str()).collect();
        assert_eq!((ids, s.index, s.label.as_str(), s.playlist.as_deref()), (vec!["a", "b", "n", "c"], 1, "un album", Some("p1")));
        assert!(s.repeat == Repeat::All && s.used > 0);
        s.go(2);
        assert_eq!((s.track.as_ref().unwrap().id.as_str(), s.index), ("n", 2));
        assert!(s.position() < 1.0);
    }
}
