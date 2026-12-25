//! Partage du journal avec l'app Android par le serveur MaMusique (server/README.md). Tout reste
//! utilisable sans lui : ce qui n'a pas pu partir attend dans outbox.jsonl.

use super::log;
use crate::auth::Auth;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::{Duration, Instant};

const SERVER: &str = "https://mamusique.dev.tweastly.com";
const BATCH: usize = 200;
/// Du nouveau à envoyer.
static DIRTY: AtomicBool = AtomicBool::new(true);
/// Des playlists masquées ou des artistes suivis sont arrivés de l'autre appareil.
pub static LISTS_CHANGED: AtomicBool = AtomicBool::new(false);

/// Dernière position du journal où cet appareil a envoyé quelque chose. Publiée avec le lecteur
/// (`journal`) : un appareil moins avancé se synchronise tout de suite, sans attendre 5 min.
pub static SENT: AtomicI64 = AtomicI64::new(0);

/// Un autre appareil a envoyé des événements jusqu'à `journal`.
pub fn catch_up(journal: i64) {
    if journal > crate::store::settings().get("sync_cursor").and_then(Value::as_i64).unwrap_or(0) {
        wake();
    }
}

pub fn wake() {
    DIRTY.store(true, Ordering::Relaxed);
}

#[derive(Debug)]
enum Fail {
    /// Appareil ou jeton SB'Music refusé : se reconnecter.
    Denied,
    /// Serveur réservé à un autre compte : inutile d'insister.
    Forbidden,
    Later,
}

fn post(http: &reqwest::blocking::Client, url: String, token: Option<&str>, body: &Value) -> Result<Value, Fail> {
    let mut req = http.post(url).timeout(Duration::from_secs(30)).json(body);
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    let res = req.send().map_err(|_| {
        crate::outage::report();
        Fail::Later
    })?;
    crate::outage::seen(res.status().as_u16());
    match res.status().as_u16() {
        200 => res.json().map_err(|_| Fail::Later),
        401 => Err(Fail::Denied),
        403 => Err(Fail::Forbidden),
        // Serveur arrêté : DevHub peut répondre 404 à sa place.
        404 => {
            crate::outage::report();
            Err(Fail::Later)
        }
        _ => Err(Fail::Later),
    }
}

fn session(http: &reqwest::blocking::Client, base: &str, sb_token: &str) -> Result<String, Fail> {
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
    let body = json!({ "sb_access_token": sb_token, "device": { "id": log::device_id(), "name": name, "kind": "pc" } });
    let v = post(http, format!("{base}/v1/session"), None, &body)?;
    v.get("token").and_then(Value::as_str).map(str::to_string).ok_or(Fail::Later)
}

/// Envoie ce qui attend et reçoit le reste, jusqu'à être à jour.
fn exchange(http: &reqwest::blocking::Client, base: &str, token: &str) -> Result<(), Fail> {
    loop {
        let cursor = crate::store::settings().get("sync_cursor").and_then(Value::as_i64).unwrap_or(0);
        let lines = log::pending(BATCH);
        // Une ligne abîmée part vide : le serveur la refuse et elle sort de la liste.
        let events: Vec<Value> = lines.iter().map(|l| serde_json::from_str(l).unwrap_or(Value::Null)).collect();
        let v = post(http, format!("{base}/v1/sync"), Some(token), &json!({ "cursor": cursor, "events": events }))?;
        let next = v.get("cursor").and_then(Value::as_i64).ok_or(Fail::Later)?;
        let received = v.get("events").and_then(Value::as_array).cloned().unwrap_or_default();
        log::apply(&log::commit(lines.len(), &received).map_err(|_| Fail::Later)?);
        // Seulement une fois les événements écrits.
        crate::store::settings().set("sync_cursor", next);
        if !lines.is_empty() {
            SENT.store(next, Ordering::Relaxed);
        }
        if v.get("more").and_then(Value::as_bool) != Some(true) && lines.len() < BATCH {
            return Ok(());
        }
    }
}

fn sync(http: &reqwest::blocking::Client, base: &str, sb_token: impl Fn() -> Option<String>) -> Result<(), Fail> {
    let old = crate::store::secret_get(crate::server::TOKEN);
    if let Some(t) = &old {
        match exchange(http, base, t) {
            Err(Fail::Denied) => {}
            r => return r,
        }
    }
    let t = crate::server::renew(old, || session(http, base, &sb_token().ok_or(Fail::Later)?))?;
    exchange(http, base, &t)
}

/// Synchronise au lancement, après chaque écoute, dès qu'un autre appareil a du
/// nouveau (`catch_up`), et toutes les 5 min par sécurité.
pub fn start(http: reqwest::blocking::Client, api: std::sync::Arc<crate::api::Api>) {
    let auth: Auth = api.auth.clone();
    std::thread::spawn(move || {
        let mut last: Option<Instant> = None;
        let mut failed = false;
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let waited = last.map(|t| t.elapsed());
            let due = waited.is_none_or(|w| w > Duration::from_secs(300) || (!failed && DIRTY.load(Ordering::Relaxed)));
            if !due || !auth.logged_in() {
                continue;
            }
            DIRTY.store(false, Ordering::Relaxed);
            crate::playlists::push_photos(&api);
            let r = sync(&http, SERVER, || auth.access_token());
            failed = r.is_err();
            last = Some(Instant::now());
            if let Err(e) = r {
                eprintln!("synchro : {e:?}");
                if matches!(e, Fail::Forbidden) {
                    return;
                }
            }
        }
    });
}

/// À la déconnexion : la prochaine connexion refera le lien avec le serveur.
pub fn forget() {
    crate::store::secret_put("server", None);
}

#[cfg(test)]
mod tests {
    /// Contre un serveur local : SYNC_URL, et XDG_DATA_HOME sur un dossier vide.
    #[test]
    #[ignore]
    fn round_trip() {
        let base = std::env::var("SYNC_URL").unwrap();
        crate::onair::init();
        // Choix à faire avant, par exemple SYNC_DO="follow:Ninho unfollow:Jul hide:p1 transition:fade".
        for c in std::env::var("SYNC_DO").unwrap_or_default().split_whitespace() {
            let (what, target) = c.split_once(':').unwrap();
            if what == "transition" {
                crate::shared::set(what, target);
            } else if what == "hide" {
                crate::api::hide_playlist(target, true);
                super::log::hide(target);
            } else {
                crate::api::set_followed_name(target, None, what == "follow");
                super::log::follow(target, what == "follow");
            }
        }
        super::sync(&reqwest::blocking::Client::new(), &base, || Some("jeton-matheo".into())).unwrap();
        let s = super::log::read();
        let mut no: Vec<String> = crate::api::disliked().into_iter().collect();
        no.sort();
        let mut follows: Vec<String> = crate::api::followed_names().into_iter().map(|a| a.name).collect();
        follows.sort();
        let mut hidden = crate::api::hidden_playlists();
        hidden.sort();
        let transition = crate::store::settings().get_str("transition");
        println!("ÉTAT listens={} disliked={no:?} follows={follows:?} hidden={hidden:?} transition={:?} pending={}", s.listens.len(), transition, super::log::pending(9999).len());
    }
}
