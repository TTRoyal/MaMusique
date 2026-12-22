//! Serveur MaMusique (dossier server/) : adresse et connexion de cet appareil.

use crate::api::Api;
use serde_json::{Value, json};
use std::time::Duration;

pub const BASE: &str = "https://mamusique.dev.tweastly.com";
/// Le même que la synchro (reco/sync.rs) : le serveur n'en garde qu'un par appareil, une nouvelle
/// connexion annule le précédent.
const TOKEN: &str = "server";

/// Requête JSON. Une réponse d'erreur donne (statut, message) ; statut 0 = pas de réseau.
pub fn send(api: &Api, method: reqwest::Method, path: &str, token: Option<&str>, body: Option<&Value>, timeout: Duration) -> Result<Value, (u16, String)> {
    let mut r = api.http.request(method, format!("{BASE}{path}")).timeout(timeout);
    if let Some(t) = token {
        r = r.bearer_auth(t);
    }
    if let Some(b) = body {
        r = r.json(b);
    }
    let res = r.send().map_err(|_| (0, "Serveur MaMusique injoignable. Vérifie ta connexion.".to_string()))?;
    let status = res.status();
    let v: Value = res.json().unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(v);
    }
    let msg = v["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("Le serveur MaMusique a répondu {}.", status.as_u16()));
    Err((status.as_u16(), msg))
}

/// Appel au nom de cet appareil : le connecte au serveur la première fois, ou s'il a été oublié.
pub fn call(api: &Api, method: reqwest::Method, path: &str, body: &Value) -> Result<Value, String> {
    const T: Duration = Duration::from_secs(20);
    if let Some(t) = crate::store::secret_get(TOKEN) {
        match send(api, method.clone(), path, Some(&t), Some(body), T) {
            Err((401, _)) => crate::store::secret_put(TOKEN, None),
            r => return r.map_err(|e| e.1),
        }
    }
    let t = login(api)?;
    send(api, method, path, Some(&t), Some(body), T).map_err(|e| e.1)
}

fn login(api: &Api) -> Result<String, String> {
    let attempt = |sb: &str| {
        let body = json!({ "sb_access_token": sb, "device": { "id": crate::reco::log::device_id(), "name": device_name(), "kind": "pc" } });
        send(api, reqwest::Method::POST, "/v1/session", None, Some(&body), Duration::from_secs(20))
    };
    let sb = api.auth.access_token().ok_or("Connecte-toi d'abord à SB'Music.")?;
    let r = match attempt(&sb) {
        Err((401, m)) => match api.auth.refresh(&sb) {
            Some(fresh) => attempt(&fresh),
            None => Err((401, m)),
        },
        r => r,
    };
    let v = r.map_err(|e| e.1)?;
    let t = v["token"].as_str().ok_or("Réponse inattendue du serveur MaMusique.")?.to_string();
    crate::store::secret_put(TOKEN, Some(&t));
    Ok(t)
}

/// À la déconnexion : un autre compte pourrait se connecter ensuite.
pub fn forget() {
    crate::store::secret_put(TOKEN, None);
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}
