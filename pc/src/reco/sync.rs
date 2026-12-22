//! Partage du journal avec l'app Android par le serveur MaMusique (server/README.md). Tout reste
//! utilisable sans lui : ce qui n'a pas pu partir attend dans outbox.jsonl.

use super::log;
use crate::auth::Auth;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const SERVER: &str = "https://mamusique.dev.tweastly.com";
const BATCH: usize = 200;
/// Du nouveau à envoyer.
static DIRTY: AtomicBool = AtomicBool::new(true);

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
    let res = req.send().map_err(|_| Fail::Later)?;
    match res.status().as_u16() {
        200 => res.json().map_err(|_| Fail::Later),
        401 => Err(Fail::Denied),
        403 => Err(Fail::Forbidden),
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
        for (id, on) in log::commit(lines.len(), &received).map_err(|_| Fail::Later)? {
            crate::api::set_disliked(&id, on);
        }
        // Seulement une fois les événements écrits.
        crate::store::settings().set("sync_cursor", next);
        if v.get("more").and_then(Value::as_bool) != Some(true) && lines.len() < BATCH {
            return Ok(());
        }
    }
}

fn sync(http: &reqwest::blocking::Client, base: &str, sb_token: impl Fn() -> Option<String>) -> Result<(), Fail> {
    if let Some(t) = crate::store::secret_get("server") {
        match exchange(http, base, &t) {
            Err(Fail::Denied) => crate::store::secret_put("server", None),
            r => return r,
        }
    }
    let t = session(http, base, &sb_token().ok_or(Fail::Later)?)?;
    crate::store::secret_put("server", Some(&t));
    exchange(http, base, &t)
}

/// Synchronise au lancement, après chaque écoute, et toutes les 5 min pour recevoir celles du téléphone.
pub fn start(http: reqwest::blocking::Client, auth: Auth) {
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
        super::sync(&reqwest::blocking::Client::new(), &base, || Some("jeton-matheo".into())).unwrap();
        let s = super::log::read();
        let mut no: Vec<String> = crate::api::disliked().into_iter().collect();
        no.sort();
        println!("ÉTAT listens={} disliked={no:?} pending={}", s.listens.len(), super::log::pending(9999).len());
    }
}
