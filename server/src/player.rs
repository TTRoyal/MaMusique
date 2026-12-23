//! Lecture partagée : chaque appareil d'un compte publie son lecteur, voit ceux des autres et leur
//! envoie des commandes. Plusieurs peuvent jouer en même temps. Tout est en mémoire : après un redémarrage du
//! serveur, les apps republient leur état.

use crate::{auth::User, error::Error, Shared};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;
use uuid::Uuid;

/// Durée d'une attente longue.
const WAIT: Duration = Duration::from_secs(25);
/// Un appareil attend en permanence : au-delà, son app est fermée ou hors ligne.
const ONLINE: Duration = Duration::from_secs(40);
/// Une commande arrivée trop tard surprendrait plus qu'elle n'aiderait.
const COMMAND_TTL: Duration = Duration::from_secs(15);
/// Un appareil éteint reste proposé un moment, pour reprendre où il s'était arrêté.
const FORGET: Duration = Duration::from_secs(24 * 3600);
const MAX_DEVICES: usize = 10;
const MAX_COMMANDS: usize = 20;
const MAX_BYTES: usize = 64 * 1024;

struct Command {
    seq: u64,
    at: Instant,
    body: Value,
}

struct Device {
    name: String,
    kind: String,
    seen: Instant,
    state: Value,
    state_at: Instant,
    commands: VecDeque<Command>,
}

impl Device {
    fn online(&self) -> bool {
        self.seen.elapsed() < ONLINE
    }
    /// Il joue avec une app d'avant la lecture à plusieurs, faite pour qu'un seul appareil joue.
    fn plays_alone(&self) -> bool {
        self.state["playing"] == json!(true) && self.state["multi"] != json!(true)
    }
}

struct Account {
    devices: HashMap<Uuid, Device>,
    /// Numéro du dernier changement, commun aux états et aux commandes. Il part de l'heure pour ne
    /// jamais revenir en arrière après un redémarrage.
    rev: watch::Sender<u64>,
}

impl Account {
    fn new() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
        Account { devices: HashMap::new(), rev: watch::channel(now).0 }
    }

    fn bump(&self) -> u64 {
        self.rev.send_modify(|r| *r += 1);
        *self.rev.borrow()
    }

    /// Note que l'appareil est là ; son arrivée est un changement pour les autres.
    fn seen(&mut self, user: &User) {
        self.devices.retain(|id, d| *id == user.device_id || d.seen.elapsed() < FORGET);
        if !self.devices.contains_key(&user.device_id) && self.devices.len() >= MAX_DEVICES {
            if let Some(oldest) = self.devices.iter().min_by_key(|(_, d)| d.seen).map(|(id, _)| *id) {
                self.devices.remove(&oldest);
            }
        }
        let now = Instant::now();
        let mut arrived = false;
        let d = self.devices.entry(user.device_id).or_insert_with(|| {
            arrived = true;
            Device {
                name: String::new(),
                kind: String::new(),
                seen: now,
                state: Value::Null,
                state_at: now,
                commands: VecDeque::new(),
            }
        });
        arrived |= !d.online();
        d.seen = now;
        d.name.clone_from(&user.name);
        d.kind.clone_from(&user.kind);
        if arrived {
            self.bump();
        }
    }

    fn send(&mut self, to: Uuid, body: Value) {
        let seq = self.bump();
        if let Some(d) = self.devices.get_mut(&to) {
            if d.commands.len() >= MAX_COMMANDS {
                d.commands.pop_front();
            }
            d.commands.push_back(Command { seq, at: Instant::now(), body });
        }
    }
}

#[derive(Default)]
pub struct Players(Mutex<HashMap<i64, Account>>);

impl Players {
    fn lock(&self) -> MutexGuard<'_, HashMap<i64, Account>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn check(body: &Value) -> Result<(), Error> {
    if !body.is_object() {
        return Err(Error(StatusCode::BAD_REQUEST, "Objet attendu"));
    }
    if body.to_string().len() > MAX_BYTES {
        return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "64 Ko au maximum"));
    }
    Ok(())
}

pub async fn publish(State(app): State<Shared>, user: User, Json(state): Json<Value>) -> Result<StatusCode, Error> {
    check(&state)?;
    let mut all = app.players.lock();
    let account = all.entry(user.id).or_insert_with(Account::new);
    account.seen(&user);
    let Some(me) = account.devices.get_mut(&user.device_id) else { return Ok(StatusCode::NO_CONTENT) };
    let was_playing = me.plays_alone();
    me.state = state;
    me.state_at = Instant::now();
    let starts = me.plays_alone() && !was_playing;
    account.bump();
    if starts {
        // Entre ces anciennes apps, le dernier lancé gagne : les autres se mettent en pause.
        let others: Vec<Uuid> =
            account.devices.iter().filter(|(id, d)| **id != user.device_id && d.plays_alone()).map(|(id, _)| *id).collect();
        for id in others {
            account.send(id, json!({ "action": "pause", "from": user.device_id }));
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Poll {
    #[serde(default)]
    rev: u64,
}

pub async fn poll(State(app): State<Shared>, user: User, Query(q): Query<Poll>) -> Json<Value> {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let mut rx = {
            let mut all = app.players.lock();
            let account = all.entry(user.id).or_insert_with(Account::new);
            account.seen(&user);
            let rx = account.rev.subscribe();
            let rev = *rx.borrow();
            if rev != q.rev || tokio::time::Instant::now() >= deadline {
                let mut commands = Vec::new();
                if let Some(me) = account.devices.get_mut(&user.device_id) {
                    // Celles d'avant `rev` ont été reçues ; les autres sont redonnées si une réponse s'est perdue.
                    me.commands.retain(|c| c.seq > q.rev && c.at.elapsed() < COMMAND_TTL);
                    commands.extend(me.commands.iter().map(|c| json!({ "seq": c.seq, "cmd": c.body })));
                }
                let devices: Vec<Value> = account
                    .devices
                    .iter()
                    .filter(|(id, _)| **id != user.device_id)
                    .map(|(id, d)| {
                        json!({
                            "id": id, "name": d.name, "kind": d.kind, "online": d.online(),
                            // Âge de l'état : la position s'en déduit sans comparer les horloges.
                            "age_ms": d.state_at.elapsed().as_millis() as u64,
                            "state": d.state,
                        })
                    })
                    .collect();
                return Json(json!({ "rev": rev, "devices": devices, "commands": commands }));
            }
            rx
        };
        let _ = tokio::time::timeout_at(deadline, rx.changed()).await;
    }
}

#[derive(Deserialize)]
pub struct Send {
    to: Uuid,
    cmd: Value,
}

pub async fn command(State(app): State<Shared>, user: User, Json(mut req): Json<Send>) -> Result<StatusCode, Error> {
    check(&req.cmd)?;
    let mut all = app.players.lock();
    let account = all.entry(user.id).or_insert_with(Account::new);
    if !account.devices.get(&req.to).is_some_and(Device::online) {
        return Err(Error(StatusCode::NOT_FOUND, "Cet appareil n'est pas en ligne"));
    }
    req.cmd["from"] = json!(user.device_id);
    account.send(req.to, req.cmd);
    Ok(StatusCode::NO_CONTENT)
}
