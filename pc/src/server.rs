//! Serveur MaMusique (dossier server/) : adresse et connexion de cet appareil.

use crate::api::Api;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;

pub const BASE: &str = "https://mamusique.dev.tweastly.com";
/// Le site : le lien des invités d'une soirée y mène (il relaie leurs demandes au serveur).
pub const SITE: &str = "https://mamusique-web.dev.tweastly.com";
/// Le même que la synchro (reco/sync.rs) : le serveur n'en garde qu'un par appareil, une nouvelle
/// connexion annule le précédent.
pub const TOKEN: &str = "server";

/// Requête JSON. Une réponse d'erreur donne (statut, message) ; statut 0 = pas de réseau.
pub fn send(api: &Api, method: reqwest::Method, path: &str, token: Option<&str>, body: Option<&Value>, timeout: Duration) -> Result<Value, (u16, String)> {
    let mut r = api.http.request(method, format!("{BASE}{path}")).timeout(timeout);
    if let Some(t) = token {
        r = r.bearer_auth(t);
    }
    if let Some(b) = body {
        r = r.json(b);
    }
    let res = r.send().map_err(|_| {
        crate::outage::report();
        (0, "Serveur MaMusique injoignable. Vérifie ta connexion.".to_string())
    })?;
    let status = res.status();
    crate::outage::seen(status.as_u16());
    let v: Value = res.json().unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(v);
    }
    let msg = v["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("Le serveur MaMusique a répondu {}.", status.as_u16()));
    Err((status.as_u16(), msg))
}

/// Une seule connexion à la fois : chacune annule le jeton de la précédente.
static LOGIN: Mutex<()> = Mutex::new(());

/// Appel au nom de cet appareil : le connecte au serveur la première fois, ou s'il a été oublié.
pub fn call(api: &Api, method: reqwest::Method, path: &str, body: Option<&Value>, secs: u64) -> Result<Value, (u16, String)> {
    let timeout = Duration::from_secs(secs);
    with_token(api, |t| send(api, method.clone(), path, Some(t), body, timeout))
}

fn with_token<T>(api: &Api, run: impl Fn(&str) -> Result<T, (u16, String)>) -> Result<T, (u16, String)> {
    let old = crate::store::secret_get(TOKEN);
    if let Some(t) = &old {
        match run(t) {
            Err((401, _)) => {}
            r => return r,
        }
    }
    run(&renew(old, || login(api))?)
}

/// Photo d'une playlist : la lire (GET), la remplacer (PUT, JPEG) ou l'enlever (DELETE).
pub fn cover(api: &Api, method: reqwest::Method, playlist: &str, jpeg: Option<Vec<u8>>) -> Result<Vec<u8>, (u16, String)> {
    let url = format!("{BASE}/v1/playlists/{}/cover", urlencoding::encode(playlist));
    with_token(api, |t| {
        let mut r = api.http.request(method.clone(), &url).timeout(Duration::from_secs(30)).bearer_auth(t);
        if let Some(b) = &jpeg {
            r = r.header(reqwest::header::CONTENT_TYPE, "image/jpeg").body(b.clone());
        }
        let res = r.send().map_err(|_| (0, "Serveur MaMusique injoignable.".to_string()))?;
        let status = res.status();
        if !status.is_success() {
            return Err((status.as_u16(), format!("Le serveur MaMusique a répondu {}.", status.as_u16())));
        }
        res.bytes().map(|b| b.to_vec()).map_err(|_| (0, "Réponse coupée.".to_string()))
    })
}

/// La carte à partager du bilan, en PNG.
pub fn image(api: &Api, path: &str) -> Result<Vec<u8>, (u16, String)> {
    with_token(api, |t| {
        let lost = |_| (0, "Serveur MaMusique injoignable. Vérifie ta connexion.".to_string());
        let res = api.http.get(format!("{BASE}{path}")).timeout(Duration::from_secs(30)).bearer_auth(t).send().map_err(lost)?;
        let status = res.status();
        if !status.is_success() {
            return Err((status.as_u16(), format!("Le serveur MaMusique a répondu {}.", status.as_u16())));
        }
        res.bytes().map(|b| b.to_vec()).map_err(lost)
    })
}

/// Remplace le jeton refusé `old`, sauf si un autre appel vient de le faire.
pub fn renew<E>(old: Option<String>, login: impl FnOnce() -> Result<String, E>) -> Result<String, E> {
    let _one = LOGIN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = crate::store::secret_get(TOKEN).filter(|t| Some(t) != old.as_ref()) {
        return Ok(t);
    }
    let t = login()?;
    crate::store::secret_put(TOKEN, Some(&t));
    Ok(t)
}

fn login(api: &Api) -> Result<String, (u16, String)> {
    let attempt = |sb: &str| {
        let body = json!({ "sb_access_token": sb, "device": { "id": crate::reco::log::device_id(), "name": device_name(), "kind": "pc" } });
        send(api, reqwest::Method::POST, "/v1/session", None, Some(&body), Duration::from_secs(20))
    };
    let sb = api.auth.access_token().ok_or((401, "Connecte-toi d'abord à SB'Music.".to_string()))?;
    let r = match attempt(&sb) {
        Err((401, m)) => match api.auth.refresh(&sb) {
            Some(fresh) => attempt(&fresh),
            None => Err((401, m)),
        },
        r => r,
    };
    r?["token"].as_str().map(str::to_string).ok_or((0, "Réponse inattendue du serveur MaMusique.".into()))
}

/// À la déconnexion : un autre compte pourrait se connecter ensuite.
pub fn forget() {
    crate::store::secret_put(TOKEN, None);
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}
