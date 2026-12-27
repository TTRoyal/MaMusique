//! Pannes de SB'Music ou du serveur MaMusique. Les appels qui échouent les signalent, mais c'est une
//! vérification qui décide, deux fois de suite : une coupure d'une seconde n'affiche rien.
//! Mêmes règles que outage.js (site) et Outage.kt (Android).

use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const AGAIN: Duration = Duration::from_secs(30);
const CONFIRM: Duration = Duration::from_secs(3);
/// Écart minimum entre deux vérifications demandées par des appels qui échouent.
const CALM: Duration = Duration::from_secs(10);

/// Ce qui répond. Sans connexion, rien ne dit que les serveurs sont en panne.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    pub net: bool,
    pub sb: bool,
    pub ma: bool,
    /// SB'Music fermé au public : son message.
    pub closed: Option<String>,
}

const FINE: State = State { net: true, sb: true, ma: true, closed: None };

impl State {
    fn any_down(&self) -> bool {
        !self.sb || !self.ma
    }
}

#[derive(Clone)]
pub struct View {
    pub state: State,
    pub trying: bool,
    /// L'essai d'avant n'a rien donné non plus.
    pub failed: bool,
    /// Bandeau fermé, jusqu'à la prochaine panne.
    pub hidden: bool,
    /// Prochaine vérification.
    due: Option<Instant>,
    checked: Option<Instant>,
    /// Change chaque fois que SB'Music remarche : les pages sont à relire.
    pub returns: u32,
}

impl View {
    /// Secondes avant le prochain essai.
    pub fn left(&self) -> u64 {
        self.due.map_or(0, |t| t.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u64)
    }
}

static NOW: Mutex<View> = Mutex::new(View { state: FINE, trying: false, failed: false, hidden: false, due: None, checked: None, returns: 0 });
static WAKE: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, View> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn view() -> View {
    lock().clone()
}

pub fn hide() {
    lock().hidden = true;
}

/// Réponse d'un serveur qui n'arrive pas à répondre (0 = rien reçu). Une erreur 500 isolée n'est pas une panne.
pub fn is_outage(status: u16) -> bool {
    matches!(status, 0 | 502 | 503 | 504 | 520..=524)
}

/// Un appel a répondu `status` : à vérifier si ça ressemble à une panne.
pub fn seen(status: u16) {
    if is_outage(status) {
        report();
    }
}

/// À vérifier, un peu plus tard si on vient de le faire. En panne, un essai est déjà prévu.
pub fn report() {
    let mut v = lock();
    if v.trying || v.due.is_some() {
        return;
    }
    let now = Instant::now();
    v.due = Some(v.checked.map_or(now, |t| now.max(t + CALM)));
    WAKE.notify_all();
}

/// « Réessayer ».
pub fn retry() {
    lock().due = Some(Instant::now());
    WAKE.notify_all();
}

/// Regarde, et confirme une nouvelle panne avant d'y croire.
fn settle(before: &State, mut look: impl FnMut() -> State, wait: impl FnOnce()) -> State {
    // Rien ne répond du tout : c'est la connexion.
    let mut look = || Some(look()).filter(|s| s.net).unwrap_or(State { net: false, ..FINE });
    let s = look();
    if (before.sb && !s.sb) || (before.ma && !s.ma) {
        wait();
        return look();
    }
    s
}

/// Le message de SB'Music quand il est fermé au public (`{"closed":true,"message":…}`).
fn closed_message(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    if v["closed"] != true {
        return None;
    }
    let message: String = v["message"].as_str().unwrap_or_default().trim().chars().take(300).collect();
    Some(if message.is_empty() { "SB'Music est fermé au public.".into() } else { message })
}

/// SB'Music répond-il, et sinon son message de fermeture. Fermé au public, il reste ouvert aux comptes débloqués par un code.
fn look_sb(get: impl Fn(Option<&str>) -> (u16, String), token: impl FnOnce() -> Option<String>) -> (u16, Option<String>) {
    // Sans jeton, SB'Music en état de marche répond « non connecté ».
    let (mut status, mut text) = get(None);
    if is_outage(status) && closed_message(&text).is_some() {
        if let Some(t) = token() {
            (status, text) = get(Some(&t));
        }
    }
    (status, if is_outage(status) { closed_message(&text) } else { None })
}

fn probe(http: &reqwest::blocking::Client, auth: &crate::auth::Auth) -> State {
    let get = |url: String, token: Option<&str>| {
        let mut r = http.get(url).timeout(Duration::from_secs(10));
        if let Some(t) = token {
            r = r.bearer_auth(t);
        }
        r.send().map_or((0, String::new()), |r| (r.status().as_u16(), r.text().unwrap_or_default()))
    };
    let ((sb, closed), ma) = std::thread::scope(|s| {
        let sb = s.spawn(|| look_sb(|t| get(format!("{}/me", crate::config::API_BASE), t), || auth.access_token()));
        let ma = get(format!("{}/health", crate::server::BASE), None);
        (sb.join().unwrap_or((0, None)), ma)
    });
    State { net: sb != 0 || ma.0 != 0, sb: !is_outage(sb), ma: ma.1.trim() == "ok", closed }
}

pub fn start(ctx: &egui::Context, http: reqwest::blocking::Client, auth: crate::auth::Auth) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        loop {
            let mut v = lock();
            loop {
                let Some(due) = v.due else {
                    v = WAKE.wait(v).unwrap_or_else(|e| e.into_inner());
                    continue;
                };
                let rest = due.saturating_duration_since(Instant::now());
                if rest.is_zero() {
                    break;
                }
                v = WAKE.wait_timeout(v, rest).unwrap_or_else(|e| e.into_inner()).0;
            }
            let before = v.state.clone();
            v.trying = true;
            drop(v);
            ctx.request_repaint();
            let s = settle(&before, || probe(&http, &auth), || std::thread::sleep(CONFIRM));
            let mut v = lock();
            let now = Instant::now();
            v.failed = (!before.sb && !s.sb) || (!before.ma && !s.ma);
            v.state = s.clone();
            v.trying = false;
            v.checked = Some(now);
            v.due = s.any_down().then(|| now + AGAIN);
            v.hidden &= s.any_down();
            if !before.sb && s.sb {
                v.returns += 1;
            }
            drop(v);
            ctx.request_repaint();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SB_DOWN: State = State { net: true, sb: false, ma: true, closed: None };

    /// Résultat, nombre de regards et d'attentes.
    fn run(before: State, answers: &[State]) -> (State, usize, usize) {
        let (mut n, mut waits) = (0, 0);
        let s = settle(&before, || { n += 1; answers[n - 1].clone() }, || waits += 1);
        (s, n, waits)
    }

    #[test]
    fn a_blip_shows_nothing() {
        assert_eq!(run(FINE, &[SB_DOWN, FINE]), (FINE, 2, 1));
    }

    #[test]
    fn a_real_outage_is_confirmed_once() {
        assert_eq!(run(FINE, &[SB_DOWN, SB_DOWN]), (SB_DOWN, 2, 1));
        assert_eq!(run(SB_DOWN, &[SB_DOWN]), (SB_DOWN, 1, 0));
        assert_eq!(run(SB_DOWN, &[FINE]), (FINE, 1, 0));
    }

    #[test]
    fn no_connection_blames_nobody() {
        let none = State { net: false, sb: false, ma: false, closed: None };
        assert_eq!(run(FINE, &[none]), (State { net: false, ..FINE }, 1, 0));
    }

    #[test]
    fn closed_to_the_public_but_not_to_an_unlocked_account() {
        let shut = || (503, r#"{"error":"closed","closed":true,"message":"Fermé."}"#.to_string());
        let token = || Some("x".to_string());
        assert_eq!(look_sb(|_| shut(), || None), (503, Some("Fermé.".into())));
        assert_eq!(look_sb(|_| shut(), token), (503, Some("Fermé.".into())));
        assert_eq!(look_sb(|t| if t.is_some() { (200, "{}".into()) } else { shut() }, token), (200, None));
        assert_eq!(look_sb(|_| (502, "bad".into()), token), (502, None));
        assert_eq!(closed_message(r#"{"closed":false,"message":"x"}"#), None);
    }

    #[test]
    fn an_api_error_is_not_an_outage() {
        assert!([200, 401, 404, 429, 500].iter().all(|s| !is_outage(*s)));
        assert!([0, 502, 503, 504, 522].iter().all(|s| is_outage(*s)));
    }
}
