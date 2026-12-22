//! Mode party : relais en mémoire entre l'app de l'hôte et les pages web des invités.
//!
//! Rien n'est écrit en base. L'hôte publie l'état de son lecteur et attend les commandes
//! (attente longue) ; un invité envoie une commande et reçoit la réponse de l'hôte. La recherche
//! est faite par l'app de l'hôte : aucun jeton SB'Music ne passe par ici.

use crate::{auth::User, Shared};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};
use uuid::Uuid;

/// Durée d'une attente longue (sous les délais habituels des proxys).
const WAIT: Duration = Duration::from_secs(25);
/// Temps laissé à l'app de l'hôte pour répondre à une commande.
const REPLY: Duration = Duration::from_secs(12);
/// Sans nouvelles de l'hôte : signalé aux invités, puis soirée fermée.
const HOST_QUIET: Duration = Duration::from_secs(45);
const HOST_GONE: Duration = Duration::from_secs(10 * 60);
const MAX_AGE: Duration = Duration::from_secs(12 * 3600);
const MAX_PARTIES: usize = 5;
const MAX_GUESTS: usize = 100;
const MAX_PENDING: usize = 40;
/// Un invité compte comme présent s'il a donné signe de vie depuis moins longtemps que ça.
const GUEST_SEEN: Duration = Duration::from_secs(60);

/// Seau à jetons : `rate` actions par seconde, `burst` d'affilée.
struct Bucket {
    left: f64,
    at: Instant,
}

impl Bucket {
    fn new(burst: f64) -> Self {
        Bucket { left: burst, at: Instant::now() }
    }
    fn take(&mut self, rate: f64, burst: f64) -> bool {
        self.left = (self.left + self.at.elapsed().as_secs_f64() * rate).min(burst);
        self.at = Instant::now();
        if self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        true
    }
}

struct Guest {
    seen: Instant,
    bucket: Bucket,
    name: String,
    /// Ordre d'arrivée.
    rank: u64,
    /// Choix de l'hôte : peut mettre en pause et changer de titre ; retiré de la soirée.
    control: bool,
    blocked: bool,
}

struct Party {
    /// Compte et appareil qui l'ont ouverte : une seule soirée par compte.
    account: i64,
    device: Uuid,
    token: String,
    created: Instant,
    host_seen: Instant,
    state: Value,
    state_at: Instant,
    state_rev: watch::Sender<u64>,
    commands: VecDeque<(u64, Value)>,
    command_seq: watch::Sender<u64>,
    replies: HashMap<u64, oneshot::Sender<Value>>,
    guests: HashMap<String, Guest>,
    /// Arrivées, prénoms et droits : réveille l'hôte.
    people_rev: watch::Sender<u64>,
    searches: Bucket,
    last_skip: Option<Instant>,
}

impl Party {
    fn expired(&self) -> bool {
        self.host_seen.elapsed() > HOST_GONE || self.created.elapsed() > MAX_AGE
    }
    fn present(&self) -> usize {
        self.guests.values().filter(|g| !g.blocked && g.seen.elapsed() < GUEST_SEEN).count()
    }
    /// Les invités montrés à l'hôte : présents, ou retirés (il peut les reprendre).
    fn people(&self) -> Vec<Value> {
        let mut list: Vec<_> = self.guests.iter().filter(|(_, g)| g.blocked || g.seen.elapsed() < GUEST_SEEN).collect();
        list.sort_by_key(|(_, g)| g.rank);
        list.iter().map(|(id, g)| json!({ "id": id, "name": g.name, "control": g.control, "blocked": g.blocked })).collect()
    }
    fn people_changed(&self) {
        self.people_rev.send_modify(|r| *r += 1);
    }
}

#[derive(Clone, Default)]
struct Parties(Arc<Mutex<HashMap<String, Party>>>);

type Map<'a> = MutexGuard<'a, HashMap<String, Party>>;

fn fail(code: StatusCode, message: &str) -> Response {
    (code, Json(json!({ "error": message }))).into_response()
}

fn ended() -> Response {
    fail(StatusCode::GONE, "Cette soirée est terminée.")
}

/// Identifiant aléatoire sans caractères ambigus (5 bits par caractère).
fn random_id(len: usize) -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghjkmnpqrstuvwxyz234567892";
    let mut raw = vec![0u8; len];
    getrandom::fill(&mut raw).expect("aléa du système");
    raw.iter().map(|b| ALPHABET[(b & 31) as usize] as char).collect()
}

impl Parties {
    fn lock(&self) -> Map<'_> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, p| !p.expired());
        m
    }

    /// Ouvre une soirée ; `None` si le compte en a déjà une sur un autre appareil. Au-delà du
    /// maximum, celle dont l'hôte est absent depuis le plus longtemps laisse sa place.
    fn create(&self, user: &User) -> Option<(String, String)> {
        let mut m = self.lock();
        if m.values().any(|p| p.account == user.id && p.device != user.device_id && p.host_seen.elapsed() < HOST_QUIET) {
            return None;
        }
        // Abandonnée par cet appareil (plantage) ou par un autre qui n'est plus là.
        m.retain(|_, p| p.account != user.id);
        if m.len() >= MAX_PARTIES {
            if let Some(oldest) = m.iter().min_by_key(|(_, p)| p.host_seen).map(|(c, _)| c.clone()) {
                m.remove(&oldest);
            }
        }
        let (code, token) = (random_id(12), random_id(40));
        let now = Instant::now();
        m.insert(
            code.clone(),
            Party {
                account: user.id,
                device: user.device_id,
                token: token.clone(),
                created: now,
                host_seen: now,
                state: json!({}),
                state_at: now,
                state_rev: watch::channel(1).0,
                commands: VecDeque::new(),
                command_seq: watch::channel(0).0,
                replies: HashMap::new(),
                guests: HashMap::new(),
                people_rev: watch::channel(1).0,
                searches: Bucket::new(10.0),
                last_skip: None,
            },
        );
        Some((code, token))
    }
}

/// Ouvrir une soirée demande un appareil connecté ; ensuite, l'hôte utilise le jeton de la soirée
/// et les invités son code.
pub fn router() -> Router<Shared> {
    let parties = Parties::default();
    let open = Router::new()
        .route("/p/{code}", get(page))
        .route("/party/{code}", get(peek).delete(end))
        .route("/party/{code}/state", get(guest_state).post(host_state))
        .route("/party/{code}/commands", get(host_commands))
        .route("/party/{code}/reply", post(host_reply))
        .route("/party/{code}/guest", post(host_guest))
        .route("/party/{code}/cmd", post(guest_cmd))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .with_state(parties.clone());
    Router::new().route("/party", post(create)).layer(Extension(parties)).merge(open)
}

async fn create(user: User, Extension(parties): Extension<Parties>) -> Response {
    match parties.create(&user) {
        Some((code, token)) => Json(json!({ "path": format!("/p/{code}"), "code": code, "token": token })).into_response(),
        None => fail(StatusCode::CONFLICT, "Une soirée est déjà en cours sur un autre de tes appareils."),
    }
}

/* ---------- Hôte ---------- */

/// Vérifie le jeton de la soirée et note que l'hôte est là.
fn host<'a>(m: &'a mut Map<'_>, code: &str, headers: &HeaderMap) -> Result<&'a mut Party, Response> {
    let p = m.get_mut(code).ok_or_else(ended)?;
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    let same = given.len() == p.token.len() && given.bytes().zip(p.token.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if !same {
        return Err(fail(StatusCode::UNAUTHORIZED, "Jeton de soirée refusé."));
    }
    p.host_seen = Instant::now();
    Ok(p)
}

async fn host_state(State(ps): State<Parties>, Path(code): Path<String>, headers: HeaderMap, Json(state): Json<Value>) -> Response {
    let mut m = ps.lock();
    let p = match host(&mut m, &code, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !state.is_object() {
        return fail(StatusCode::BAD_REQUEST, "État invalide.");
    }
    p.state = state;
    p.state_at = Instant::now();
    p.state_rev.send_modify(|r| *r += 1);
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct After {
    #[serde(default)]
    after: u64,
    /// Dernière liste d'invités reçue ; absent dans les premières apps.
    people: Option<u64>,
}

async fn host_commands(State(ps): State<Parties>, Path(code): Path<String>, Query(q): Query<After>, headers: HeaderMap) -> Response {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let (mut rx, mut people) = {
            let mut m = ps.lock();
            let p = match host(&mut m, &code, &headers) {
                Ok(p) => p,
                Err(r) => return r,
            };
            // Tout ce qui est avant `after` a été reçu.
            while p.commands.front().is_some_and(|(seq, _)| *seq <= q.after) {
                p.commands.pop_front();
            }
            let people = p.people_rev.subscribe();
            let rev = *people.borrow();
            if !p.commands.is_empty() || q.people.is_some_and(|r| r != rev) || tokio::time::Instant::now() >= deadline {
                let list: Vec<&Value> = p.commands.iter().map(|(_, c)| c).collect();
                return Json(json!({ "commands": list, "guests": p.present(), "people": p.people(), "people_rev": rev })).into_response();
            }
            (p.command_seq.subscribe(), people)
        };
        // Err = soirée supprimée : le tour suivant répond 410.
        tokio::select! {
            _ = rx.changed() => {}
            _ = people.changed() => {}
            _ = tokio::time::sleep_until(deadline) => {}
        }
    }
}

#[derive(Deserialize)]
struct Reply {
    seq: u64,
    result: Value,
}

async fn host_reply(State(ps): State<Parties>, Path(code): Path<String>, headers: HeaderMap, Json(r): Json<Reply>) -> Response {
    let mut m = ps.lock();
    let p = match host(&mut m, &code, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if let Some(tx) = p.replies.remove(&r.seq) {
        let _ = tx.send(r.result);
    }
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct Rights {
    guest: String,
    control: Option<bool>,
    blocked: Option<bool>,
}

/// L'hôte change les droits d'un invité, le retire ou le reprend.
async fn host_guest(State(ps): State<Parties>, Path(code): Path<String>, headers: HeaderMap, Json(r): Json<Rights>) -> Response {
    let mut m = ps.lock();
    let p = match host(&mut m, &code, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let Some(g) = p.guests.get_mut(&r.guest) else {
        return fail(StatusCode::NOT_FOUND, "Cet invité est parti.");
    };
    g.control = r.control.unwrap_or(g.control);
    g.blocked = r.blocked.unwrap_or(g.blocked);
    p.people_changed();
    // Réveille la page de l'invité.
    p.state_rev.send_modify(|r| *r += 1);
    StatusCode::NO_CONTENT.into_response()
}

async fn end(State(ps): State<Parties>, Path(code): Path<String>, headers: HeaderMap) -> Response {
    let mut m = ps.lock();
    if let Err(r) = host(&mut m, &code, &headers) {
        return r;
    }
    m.remove(&code);
    StatusCode::NO_CONTENT.into_response()
}

/* ---------- Invités ---------- */

#[derive(Deserialize)]
struct GuestPoll {
    #[serde(default)]
    guest: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    rev: u64,
}

fn valid_guest(id: &str) -> bool {
    (8..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn full() -> Response {
    fail(StatusCode::SERVICE_UNAVAILABLE, "La soirée est complète.")
}

/// Note la présence d'un invité ; refus si la soirée est pleine ou si l'hôte l'a retiré.
fn seen<'a>(p: &'a mut Party, id: &str, name: &str) -> Result<&'a mut Guest, Response> {
    let name = clean(name, 24);
    let back = p.guests.get(id).is_none_or(|g| g.seen.elapsed() >= GUEST_SEEN || g.name != name);
    if !p.guests.contains_key(id) {
        if p.guests.len() >= MAX_GUESTS {
            p.guests.retain(|_, g| g.blocked || g.seen.elapsed() < GUEST_SEEN);
        }
        if p.guests.len() >= MAX_GUESTS {
            return Err(full());
        }
        // Droit donné par l'hôte aux nouveaux invités ; il règle ensuite chacun d'eux.
        let control = p.state["join_control"] != json!(false);
        let rank = p.guests.values().map(|g| g.rank + 1).max().unwrap_or(0);
        p.guests.insert(id.to_string(), Guest { seen: Instant::now(), bucket: Bucket::new(8.0), name: name.clone(), rank, control, blocked: false });
    }
    if p.guests.get(id).is_some_and(|g| g.blocked) {
        return Err((StatusCode::FORBIDDEN, Json(json!({ "error": "L'hôte t'a retiré de la soirée.", "removed": true }))).into_response());
    }
    if back {
        p.people_changed();
    }
    let g = p.guests.get_mut(id).ok_or_else(full)?;
    g.seen = Instant::now();
    g.name = name;
    Ok(g)
}

/// Les titres portent l'identifiant de l'invité qui les a choisis (`guest`) : chacun ne voit que
/// `mine` sur les siens, jamais l'identifiant des autres.
fn mark_own(state: &mut Value, guest: &str) {
    let mark = |t: &mut Value| {
        if let Some(owner) = t.as_object_mut().and_then(|t| t.remove("guest")) {
            t["mine"] = json!(owner == guest);
        }
    };
    if let Some(t) = state.get_mut("track") {
        mark(t);
    }
    if let Some(q) = state.get_mut("queue").and_then(Value::as_array_mut) {
        q.iter_mut().for_each(mark);
    }
}

/// Ce que voit un invité avant de donner son prénom : chez qui il arrive et ce qui joue.
async fn peek(State(ps): State<Parties>, Path(code): Path<String>) -> Response {
    let m = ps.lock();
    let Some(p) = m.get(&code) else { return ended() };
    let t = &p.state["track"];
    let track = if t.is_object() { json!({ "title": t["title"], "artist": t["artist"], "cover": t["cover"] }) } else { Value::Null };
    Json(json!({ "host": p.state["host"], "track": track })).into_response()
}

async fn guest_state(State(ps): State<Parties>, Path(code): Path<String>, Query(q): Query<GuestPoll>) -> Response {
    if !valid_guest(&q.guest) {
        return fail(StatusCode::BAD_REQUEST, "Invité invalide.");
    }
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let mut rx = {
            let mut m = ps.lock();
            let Some(p) = m.get_mut(&code) else { return ended() };
            let control = match seen(p, &q.guest, &q.name) {
                Ok(g) => g.control,
                Err(r) => return r,
            };
            let rx = p.state_rev.subscribe();
            let rev = *rx.borrow();
            if rev != q.rev || tokio::time::Instant::now() >= deadline {
                let mut state = p.state.clone();
                mark_own(&mut state, &q.guest);
                if !control {
                    state["control"] = json!(false);
                }
                return Json(json!({
                    "rev": rev,
                    // Âge de l'état : la page en déduit la position sans comparer les horloges.
                    "age_ms": p.state_at.elapsed().as_millis() as u64,
                    "online": p.host_seen.elapsed() < HOST_QUIET,
                    "guests": p.present(),
                    "state": state,
                }))
                .into_response();
            }
            rx
        };
        let _ = tokio::time::timeout_at(deadline, rx.changed()).await;
    }
}

#[derive(Deserialize)]
struct Cmd {
    guest: String,
    #[serde(default)]
    name: String,
    action: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    id: String,
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

async fn guest_cmd(State(ps): State<Parties>, Path(code): Path<String>, Json(c): Json<Cmd>) -> Response {
    if !valid_guest(&c.guest) {
        return fail(StatusCode::BAD_REQUEST, "Invité invalide.");
    }
    let (q, id) = (clean(&c.q, 100), clean(&c.id, 100));
    let ok = match c.action.as_str() {
        "play" | "pause" | "next" | "previous" => true,
        "search" => !q.is_empty(),
        "add" => !id.is_empty(),
        _ => false,
    };
    if !ok {
        return fail(StatusCode::BAD_REQUEST, "Commande inconnue.");
    }
    let (seq, rx) = {
        let mut m = ps.lock();
        let Some(p) = m.get_mut(&code) else { return ended() };
        let g = match seen(p, &c.guest, &c.name) {
            Ok(g) => g,
            Err(r) => return r,
        };
        let control = g.control;
        if !g.bucket.take(1.5, 8.0) {
            return fail(StatusCode::TOO_MANY_REQUESTS, "Doucement, réessaie dans un instant.");
        }
        if p.host_seen.elapsed() >= HOST_QUIET {
            return fail(StatusCode::SERVICE_UNAVAILABLE, "L'appareil de l'hôte est hors ligne.");
        }
        // Réglage de l'hôte, pour tous ou pour cet invité : ajouts seulement.
        if matches!(c.action.as_str(), "play" | "pause" | "next" | "previous") && (!control || p.state["control"] == json!(false)) {
            return fail(StatusCode::FORBIDDEN, "L'hôte garde la main sur la lecture.");
        }
        // SB'Music limite l'hôte à 40 requêtes par 30 s : on lui en laisse pour écouter.
        if c.action == "search" && !p.searches.take(0.5, 10.0) {
            return fail(StatusCode::TOO_MANY_REQUESTS, "Beaucoup de recherches en cours, réessaie dans un instant.");
        }
        if matches!(c.action.as_str(), "next" | "previous") {
            // Deux invités qui passent le même titre en même temps ne doivent pas en sauter deux.
            if p.last_skip.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                return fail(StatusCode::TOO_MANY_REQUESTS, "Quelqu'un vient de changer de titre.");
            }
            p.last_skip = Some(Instant::now());
        }
        if p.replies.len() >= MAX_PENDING {
            return fail(StatusCode::TOO_MANY_REQUESTS, "Trop de demandes en cours, réessaie dans un instant.");
        }
        let seq = *p.command_seq.borrow() + 1;
        let cmd = json!({ "seq": seq, "guest": c.guest, "name": clean(&c.name, 24), "action": c.action, "q": q, "id": id });
        p.commands.push_back((seq, cmd));
        let (tx, rx) = oneshot::channel();
        p.replies.insert(seq, tx);
        p.command_seq.send_replace(seq);
        (seq, rx)
    };
    match tokio::time::timeout(REPLY, rx).await {
        Ok(Ok(v)) => {
            let code = if v.get("error").is_some() { StatusCode::UNPROCESSABLE_ENTITY } else { StatusCode::OK };
            (code, Json(v)).into_response()
        }
        // Soirée terminée pendant l'attente.
        Ok(Err(_)) => ended(),
        Err(_) => {
            // On retire la commande : elle ne doit pas s'exécuter plus tard, par surprise.
            if let Some(p) = ps.lock().get_mut(&code) {
                p.replies.remove(&seq);
                p.commands.retain(|(s, _)| *s != seq);
            }
            fail(StatusCode::GATEWAY_TIMEOUT, "L'appareil de l'hôte ne répond pas.")
        }
    }
}

async fn page(State(ps): State<Parties>, Path(code): Path<String>) -> Response {
    let known = ps.lock().contains_key(&code);
    let status = if known { StatusCode::OK } else { StatusCode::NOT_FOUND };
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline' https://fonts.googleapis.com; img-src https: data:; font-src https://fonts.gstatic.com; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            ),
        ],
        Html(include_str!("party.html")),
    )
        .into_response()
}
