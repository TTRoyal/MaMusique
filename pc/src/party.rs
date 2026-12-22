//! Mode party, côté hôte : publie l'état du lecteur sur le serveur MaMusique et exécute les
//! commandes des invités (page web ouverte par QR code). Même fonctionnement que PartyHost.kt.

use crate::api::Api;
use crate::api::models::Track;
use crate::player::Player;
use crate::server;
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Titres en attente par invité, pour que chacun ait sa place.
const PER_GUEST: usize = 10;
/// Titres ajoutés par « Remplir ».
const FILL: usize = 20;
const MAX_HOURS: u64 = 12;

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Vrai pendant une soirée : les écoutes ne comptent alors pas dans tes goûts.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

#[derive(Clone, PartialEq)]
pub enum Phase {
    Off,
    Starting,
    On,
}

/// Une soirée ouverte sur le serveur.
#[derive(Clone)]
struct Session {
    code: String,
    token: String,
}

/// Un invité, tel que l'hôte le voit.
#[derive(Clone, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// Peut mettre en pause et changer de titre.
    pub control: bool,
    /// Retiré de la soirée.
    pub blocked: bool,
    /// Titres qu'il a en attente.
    pub waiting: usize,
}

struct Inner {
    phase: Phase,
    session: Option<Session>,
    url: String,
    host: String,
    guests: u64,
    people: Vec<Person>,
    /// Recherche de suggestions en cours (bouton « Remplir »).
    filling: bool,
    /// Les nouveaux invités peuvent mettre en pause et changer de titre (sinon : ajouts seulement).
    /// Le serveur applique ensuite le droit de chacun.
    control: bool,
    since: Instant,
    /// Pas de nouvelles du serveur depuis la dernière requête.
    offline: bool,
    error: Option<String>,
    /// Titres trouvés par les invités : ils n'envoient que l'id.
    found: HashMap<String, Track>,
    /// Titres ajoutés, encore à jouer ou en cours : id → (invité, prénom).
    added: HashMap<String, (String, String)>,
}

pub struct Party {
    api: Arc<Api>,
    player: Arc<Player>,
    ctx: egui::Context,
    inner: Mutex<Inner>,
}

/// Ce que l'interface affiche.
pub struct View {
    pub phase: Phase,
    pub url: String,
    pub host: String,
    pub since: Instant,
    pub guests: u64,
    pub people: Vec<Person>,
    pub filling: bool,
    pub control: bool,
    pub offline: bool,
    pub error: Option<String>,
}

fn person(v: &Value) -> Person {
    let name = v["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Invité");
    Person { id: v["id"].as_str().unwrap_or("").into(), name: name.into(), control: v["control"] != false, blocked: v["blocked"] == true, waiting: 0 }
}

fn track_json(t: &Track) -> Value {
    json!({ "id": t.id, "title": t.title, "artist": t.artist, "duration": t.duration, "cover": t.thumbnail })
}

impl Party {
    pub fn new(ctx: &egui::Context, api: Arc<Api>, player: Arc<Player>) -> Arc<Self> {
        let control = crate::store::settings().get_bool("party_control").unwrap_or(true);
        Arc::new(Party {
            api,
            player,
            ctx: ctx.clone(),
            inner: Mutex::new(Inner {
                phase: Phase::Off,
                session: None,
                url: String::new(),
                host: String::new(),
                guests: 0,
                people: vec![],
                filling: false,
                control,
                since: Instant::now(),
                offline: false,
                error: None,
                found: HashMap::new(),
                added: HashMap::new(),
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn view(&self) -> View {
        let i = self.lock();
        let current = self.player.current().map(|t| t.id);
        let waiting = |p: &Person| i.added.iter().filter(|(id, (guest, _))| *guest == p.id && Some(*id) != current.as_ref()).count();
        let people = i.people.iter().map(|p| Person { waiting: waiting(p), ..p.clone() }).collect();
        View { phase: i.phase.clone(), url: i.url.clone(), host: i.host.clone(), since: i.since, guests: i.guests, people, filling: i.filling, control: i.control, offline: i.offline, error: i.error.clone() }
    }

    /// Nombre d'invités pendant une soirée.
    pub fn badge(&self) -> Option<u64> {
        let i = self.lock();
        (i.phase == Phase::On).then_some(i.guests)
    }

    pub fn set_control(&self, on: bool) {
        crate::store::settings().set("party_control", on);
        self.lock().control = on;
    }

    pub fn start(self: &Arc<Self>, host: String) {
        {
            let mut i = self.lock();
            if i.phase != Phase::Off {
                return;
            }
            i.phase = Phase::Starting;
            i.error = None;
            i.offline = false;
            i.guests = 0;
            i.people.clear();
            i.host = host;
            i.found.clear();
            i.added.clear();
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let made = server::call(&me.api, Method::POST, "/party", Some(&json!({})), 20).map_err(|e| e.1);
            let opened = made.and_then(|v| match (v["code"].as_str(), v["token"].as_str(), v["path"].as_str()) {
                (Some(c), Some(t), Some(p)) => Ok((Session { code: c.into(), token: t.into() }, format!("{}{p}", server::BASE))),
                _ => Err("Réponse inattendue du serveur MaMusique.".to_string()),
            });
            match opened {
                Err(e) => {
                    let mut i = me.lock();
                    i.phase = Phase::Off;
                    i.error = Some(e);
                }
                Ok((s, url)) => {
                    me.player.begin_party();
                    ACTIVE.store(true, Ordering::Relaxed);
                    {
                        let mut i = me.lock();
                        i.session = Some(s.clone());
                        i.url = url;
                        i.since = Instant::now();
                        i.phase = Phase::On;
                    }
                    let (a, sa) = (me.clone(), s.clone());
                    std::thread::spawn(move || a.publish(sa));
                    let b = me.clone();
                    std::thread::spawn(move || b.listen(s));
                }
            }
            me.ctx.request_repaint();
        });
    }

    /// Termine la soirée : le lien des invités cesse de marcher.
    pub fn stop(self: &Arc<Self>) {
        let Some(s) = self.close(None, true) else { return };
        let me = self.clone();
        std::thread::spawn(move || {
            for _ in 0..3 {
                match me.request(&s, Method::DELETE, "", None, 10) {
                    Err((0, _)) => std::thread::sleep(Duration::from_secs(2)),
                    _ => break,
                }
            }
        });
    }

    /// À la fermeture de l'app, sans la faire attendre longtemps. La file d'avant
    /// sera rendue au prochain démarrage.
    pub fn shutdown(&self) {
        if let Some(s) = self.close(None, false) {
            let _ = self.request(&s, Method::DELETE, "", None, 3);
        }
    }

    /// `restore` : rend la file d'avant la soirée.
    fn close(&self, error: Option<String>, restore: bool) -> Option<Session> {
        let mut i = self.lock();
        let s = i.session.take()?;
        i.phase = Phase::Off;
        i.error = error;
        drop(i);
        if restore {
            self.player.end_party();
        }
        ACTIVE.store(false, Ordering::Relaxed);
        self.ctx.request_repaint();
        Some(s)
    }

    fn is_current(&self, s: &Session) -> bool {
        self.lock().session.as_ref().is_some_and(|c| c.code == s.code)
    }

    fn request(&self, s: &Session, m: Method, path: &str, body: Option<&Value>, secs: u64) -> Result<Value, (u16, String)> {
        server::send(&self.api, m, &format!("/party/{}{path}", s.code), Some(&s.token), body, Duration::from_secs(secs))
    }

    /// Suites d'une réponse : note l'état du réseau, ferme si la soirée n'existe plus.
    fn check<T>(&self, s: &Session, r: Result<T, (u16, String)>) -> Option<T> {
        match r {
            Ok(v) => {
                self.lock().offline = false;
                Some(v)
            }
            Err((code, _)) => {
                if self.is_current(s) {
                    if matches!(code, 401 | 410) {
                        self.close(Some("La soirée s'est terminée côté serveur. Tu peux en relancer une.".into()), true);
                    } else {
                        self.lock().offline = true;
                        self.ctx.request_repaint();
                    }
                }
                None
            }
        }
    }

    /* ---------- L'hôte gère ses invités et la file ---------- */

    /// Qui a choisi les titres de la file : id du titre → (invité, prénom).
    pub fn added_by(&self) -> HashMap<String, (String, String)> {
        self.lock().added.clone()
    }

    /// Change les droits d'un invité, le retire de la soirée (avec ses titres en attente) ou le reprend.
    pub fn set_guest(self: &Arc<Self>, id: &str, control: Option<bool>, blocked: Option<bool>) {
        let (s, theirs) = {
            let mut i = self.lock();
            let Some(s) = i.session.clone() else { return };
            if let Some(p) = i.people.iter_mut().find(|p| p.id == id) {
                p.control = control.unwrap_or(p.control);
                p.blocked = blocked.unwrap_or(p.blocked);
            }
            let theirs: HashSet<String> = if blocked == Some(true) { i.added.iter().filter(|(_, (g, _))| g == id).map(|(t, _)| t.clone()).collect() } else { HashSet::new() };
            (s, theirs)
        };
        if !theirs.is_empty() {
            self.player.remove_upcoming(&theirs);
        }
        let mut body = json!({ "guest": id });
        if let Some(c) = control {
            body["control"] = json!(c);
        }
        if let Some(b) = blocked {
            body["blocked"] = json!(b);
        }
        let me = self.clone();
        std::thread::spawn(move || {
            if let Err((_, e)) = me.request(&s, Method::POST, "/guest", Some(&body), 15) {
                me.lock().error = Some(format!("Le changement n'est pas passé : {e}"));
                me.ctx.request_repaint();
            }
        });
    }

    /// « Remplir » : ajoute des suggestions de ton compte en fin de file.
    pub fn fill(self: &Arc<Self>) {
        let Some(s) = ({
            let mut i = self.lock();
            let s = i.session.clone().filter(|_| !i.filling);
            i.filling |= s.is_some();
            i.error = None;
            s
        }) else {
            return;
        };
        let me = self.clone();
        std::thread::spawn(move || {
            let tracks = me.suggestions();
            let on = me.is_current(&s);
            let none = tracks.is_empty();
            if on && !none {
                me.player.fill(tracks);
            }
            let mut i = me.lock();
            i.filling = false;
            if on && none {
                i.error = Some("Pas de suggestions pour l'instant, réessaie dans un moment.".into());
            }
            drop(i);
            me.ctx.request_repaint();
        });
    }

    /// Les titres du mix du jour pas encore passés dans la soirée, puis d'autres dans le même esprit.
    fn suggestions(&self) -> Vec<Track> {
        let known = || self.player.queue.lock().unwrap().tracks.clone();
        let history = self.player.history();
        let mut out = crate::reco::mix(&self.api, &history).0;
        let queue = known();
        let mut seen: HashSet<String> = queue.iter().map(|t| t.id.clone()).collect();
        out.retain(|t| seen.insert(t.id.clone()));
        if out.len() < FILL {
            let after: Vec<Track> = queue.iter().chain(&out).cloned().collect();
            out.extend(crate::reco::next(&self.api, &history, &after, seen, HashSet::new()));
        }
        out.truncate(FILL);
        // Un invité a pu ajouter un de ces titres entre-temps.
        let now: HashSet<String> = known().into_iter().map(|t| t.id).collect();
        out.retain(|t| !now.contains(&t.id));
        out
    }

    /* ---------- État envoyé aux invités ---------- */

    /// État du lecteur sans la position (qui avance toute seule chez les invités).
    fn snapshot(&self) -> Value {
        let playing = self.player.is_playing();
        let mut i = self.lock();
        let (track, next): (Option<Track>, Vec<Track>) = {
            let q = self.player.queue.lock().unwrap();
            (q.current().cloned(), q.up_next().into_iter().map(|(_, t)| t.clone()).collect())
        };
        // Les titres d'invités déjà passés libèrent leur place.
        let alive: HashSet<&str> = track.iter().chain(&next).map(|t| t.id.as_str()).collect();
        i.added.retain(|id, _| alive.contains(id.as_str()));
        let line = |t: &Track| {
            let mut v = track_json(t);
            if let Some((guest, name)) = i.added.get(&t.id) {
                v["by"] = json!(name);
                v["guest"] = json!(guest);
            }
            v
        };
        json!({
            "host": i.host, "control": true, "join_control": i.control, "playing": playing,
            "track": track.as_ref().map(line),
            "queue": next.iter().take(30).map(line).collect::<Vec<_>>(),
        })
    }

    fn publish(self: Arc<Self>, s: Session) {
        let started = Instant::now();
        let mut sent: Option<(Value, f64, Instant)> = None;
        while self.is_current(&s) {
            if started.elapsed() > Duration::from_secs(MAX_HOURS * 3600) {
                return self.stop();
            }
            let state = self.snapshot();
            let position = self.player.position();
            let fresh = sent.as_ref().is_some_and(|(last, pos, at)| {
                let expected = pos + if state["playing"] == true { at.elapsed().as_secs_f64() } else { 0.0 };
                *last == state && (position - expected).abs() < 1.5 && at.elapsed() < Duration::from_secs(20)
            });
            if !fresh {
                let mut body = state.clone();
                body["position"] = json!(position);
                if self.check(&s, self.request(&s, Method::POST, "/state", Some(&body), 15)).is_some() {
                    sent = Some((state, position, Instant::now()));
                } else {
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    /* ---------- Commandes des invités ---------- */

    fn listen(self: Arc<Self>, s: Session) {
        let (mut after, mut people_rev) = (0, 0);
        while self.is_current(&s) {
            let Some(r) = self.check(&s, self.request(&s, Method::GET, &format!("/commands?after={after}&people={people_rev}"), None, 40)) else {
                std::thread::sleep(Duration::from_secs(3));
                continue;
            };
            people_rev = r["people_rev"].as_u64().unwrap_or(0);
            {
                let mut i = self.lock();
                i.guests = r["guests"].as_u64().unwrap_or(0);
                i.people = r["people"].as_array().into_iter().flatten().map(person).collect();
            }
            self.ctx.request_repaint();
            for c in r["commands"].as_array().into_iter().flatten() {
                let seq = c["seq"].as_u64().unwrap_or(0);
                if seq <= after {
                    continue;
                }
                after = seq;
                if !self.is_current(&s) {
                    return;
                }
                // Une recherche peut être lente : elle ne doit pas retarder un « pause ».
                if c["action"] == "search" {
                    let (me, s, c) = (self.clone(), s.clone(), c.clone());
                    std::thread::spawn(move || me.reply(&s, seq, me.search(c["q"].as_str().unwrap_or(""))));
                } else {
                    let result = self.run(c);
                    let (me, s) = (self.clone(), s.clone());
                    std::thread::spawn(move || me.reply(&s, seq, result));
                    self.ctx.request_repaint();
                }
            }
        }
    }

    fn reply(&self, s: &Session, seq: u64, result: Result<Value, String>) {
        let result = result.unwrap_or_else(|e| json!({ "error": e }));
        let _ = self.request(s, Method::POST, "/reply", Some(&json!({ "seq": seq, "result": result })), 10);
    }

    fn search(&self, q: &str) -> Result<Value, String> {
        let r = self.api.search(q, 20).map_err(|_| "SB'Music ne répond pas, réessaie dans un instant.".to_string())?;
        let tracks: Vec<Track> = r.tracks.into_iter().take(20).collect();
        let list: Vec<Value> = tracks.iter().map(track_json).collect();
        let mut i = self.lock();
        if i.found.len() > 2000 {
            i.found.clear();
        }
        i.found.extend(tracks.into_iter().map(|t| (t.id.clone(), t)));
        Ok(json!({ "tracks": list }))
    }

    fn run(&self, c: &Value) -> Result<Value, String> {
        let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
        let action = s("action");
        if action == "add" {
            return self.add(&s("id"), s("guest"), s("name"));
        }
        match action.as_str() {
            "play" if !self.player.is_playing() => self.player.toggle(),
            "pause" if self.player.is_playing() => self.player.toggle(),
            "play" | "pause" => {}
            "next" => {
                let last = {
                    let q = self.player.queue.lock().unwrap();
                    q.pos + 1 >= q.order.len() && q.repeat != crate::player::Repeat::All
                };
                if last {
                    return Err("Il n'y a pas de titre après celui-ci.".into());
                }
                self.player.next();
            }
            "previous" => self.player.previous(),
            _ => return Err("Commande inconnue.".into()),
        }
        Ok(json!({ "ok": true }))
    }

    fn add(&self, id: &str, guest: String, name: String) -> Result<Value, String> {
        let mut i = self.lock();
        let track = i.found.get(id).cloned().ok_or("Titre introuvable, refais ta recherche.")?;
        if i.people.iter().any(|p| p.id == guest && p.blocked) {
            return Err("L'hôte t'a retiré de la soirée.".into());
        }
        if i.added.contains_key(id) {
            return Err("Ce titre est déjà dans la file.".into());
        }
        if i.added.values().filter(|(g, _)| *g == guest).count() >= PER_GUEST {
            return Err(format!("Tu as déjà {PER_GUEST} titres en attente. Laisse passer les premiers !"));
        }
        let mut guests: HashSet<String> = i.added.keys().cloned().collect();
        // Le titre en cours ne compte pas comme « à venir ».
        if let Some(cur) = self.player.current() {
            guests.remove(&cur.id);
        }
        let name = if name.is_empty() { "un invité".to_string() } else { name };
        // Noté avant l'ajout, sous le même verrou que l'état envoyé aux invités.
        i.added.insert(id.to_string(), (guest, name));
        let ahead = self.player.add_from_guest(track, &guests);
        Ok(json!({ "message": match ahead {
            0 => "C'est parti !".to_string(),
            1 => "Ajouté, c'est le prochain titre".to_string(),
            n => format!("Ajouté, passe dans {n} titres"),
        } }))
    }
}
