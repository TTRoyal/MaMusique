//! OAuth 2.0 PKCE : tokens chiffrés sur disque, rafraîchis automatiquement.
//! La page SB'Music s'ouvre dans une fenêtre intégrée (sous-processus `--login`, voir login_window.rs).

use crate::config;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Expiration (secondes UNIX).
    pub expires_at: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn random_string(n: usize) -> String {
    let mut buf = vec![0u8; n];
    let _ = getrandom::fill(&mut buf);
    b64(&buf)
}

pub fn code_challenge(verifier: &str) -> String {
    b64(&Sha256::digest(verifier.as_bytes()))
}

pub fn authorize_url(verifier: &str, state: &str) -> String {
    let scopes = config::SCOPES.join(" ");
    let params = [
        ("response_type", "code"),
        ("client_id", &config::client_id()),
        ("redirect_uri", config::REDIRECT_URI),
        ("scope", &scopes),
        ("state", state),
        ("code_challenge", &code_challenge(verifier)),
        ("code_challenge_method", "S256"),
    ];
    let q = params.iter().map(|(k, v)| format!("{k}={}", urlencoding::encode(v))).collect::<Vec<_>>().join("&");
    format!("{}?{q}", config::AUTHORIZE_URL)
}

/// Façons d'ouvrir la session SB'Music proposées sur l'écran de connexion.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoginProvider {
    Google,
    Discord,
    Email,
}

impl LoginProvider {
    pub fn url(self) -> String {
        let idp = match self {
            LoginProvider::Google => "?idp=google",
            LoginProvider::Discord => "?idp=discord",
            LoginProvider::Email => "",
        };
        format!("{}{idp}", config::PROVIDER_LOGIN_URL)
    }
}

pub fn query_params(url: &str) -> Vec<(String, String)> {
    let q = url.split_once('?').map(|(_, q)| q).unwrap_or("");
    let q = q.split('#').next().unwrap_or("");
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| {
            let dec = |s: &str| urlencoding::decode(&s.replace('+', " ")).map(|c| c.into_owned()).unwrap_or_else(|_| s.to_string());
            (dec(k), dec(v))
        })
        .collect()
}

pub enum TokenResult {
    Ok(Tokens),
    /// Le serveur a refusé (4xx) : session terminée.
    Rejected,
    /// Souci réseau / 5xx : on garde la session.
    Failed(String),
}

fn token_request(http: &reqwest::blocking::Client, form: &[(&str, &str)], previous_refresh: Option<&str>) -> TokenResult {
    let res = match http.post(config::TOKEN_URL).header("Accept", "application/json").form(form).send() {
        Ok(r) => r,
        Err(e) => {
            crate::outage::report();
            return TokenResult::Failed(e.to_string());
        }
    };
    let status = res.status().as_u16();
    crate::outage::seen(status);
    let text = res.text().unwrap_or_default();
    if (400..500).contains(&status) {
        return TokenResult::Rejected;
    }
    if !(200..300).contains(&status) {
        return TokenResult::Failed(format!("Erreur {status}"));
    }
    let v: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => return TokenResult::Failed(e.to_string()),
    };
    let Some(access) = v.get("access_token").and_then(|a| a.as_str()) else {
        return TokenResult::Failed("Réponse sans access_token".into());
    };
    let refresh = v.get("refresh_token").and_then(|a| a.as_str()).map(str::to_string).or(previous_refresh.map(str::to_string));
    let expires_in = v.get("expires_in").and_then(|e| e.as_u64().or_else(|| e.as_str().and_then(|s| s.parse().ok()))).unwrap_or(3600);
    TokenResult::Ok(Tokens { access_token: access.to_string(), refresh_token: refresh, expires_at: now() + expires_in })
}

/// Tokens partagés par toute l'app.
#[derive(Clone)]
pub struct Auth {
    inner: Arc<Mutex<Option<Tokens>>>,
    refresh_lock: Arc<Mutex<()>>,
    http: reqwest::blocking::Client,
}

impl Auth {
    pub fn new(http: reqwest::blocking::Client) -> Self {
        let tokens = crate::store::secret_get("tokens").and_then(|s| serde_json::from_str(&s).ok());
        Auth { inner: Arc::new(Mutex::new(tokens)), refresh_lock: Arc::new(Mutex::new(())), http }
    }

    pub fn logged_in(&self) -> bool {
        self.inner.lock().unwrap().is_some()
    }

    fn save(&self, t: Option<Tokens>) {
        crate::store::secret_put("tokens", t.as_ref().and_then(|t| serde_json::to_string(t).ok()).as_deref());
        *self.inner.lock().unwrap() = t;
    }

    pub fn logout(&self) {
        self.save(None);
    }

    /// Déconnexion demandée : annule aussi l'accès de MaMusique chez SB'Music.
    /// Sans réseau, tant pis : les tokens sont déjà effacés d'ici.
    pub fn sign_out(&self) {
        let old = self.inner.lock().unwrap().clone();
        self.logout();
        let Some(old) = old else { return };
        let http = self.http.clone();
        std::thread::spawn(move || {
            let cid = config::client_id();
            for token in old.refresh_token.iter().chain([&old.access_token]) {
                let _ = http.post(config::REVOKE_URL).form(&[("token", token.as_str()), ("client_id", &cid)]).send();
            }
        });
    }

    /// Token valide (rafraîchi s'il expire dans moins d'une minute).
    pub fn access_token(&self) -> Option<String> {
        let t = self.inner.lock().unwrap().clone()?;
        if t.expires_at > now() + 60 {
            return Some(t.access_token);
        }
        self.refresh(&t.access_token).or(Some(t.access_token))
    }

    /// Rafraîchit le token (une seule fois si plusieurs appels arrivent en même temps).
    pub fn refresh(&self, stale: &str) -> Option<String> {
        let _g = self.refresh_lock.lock().unwrap();
        let cur = self.inner.lock().unwrap().clone()?;
        if cur.access_token != stale && cur.expires_at > now() + 60 {
            return Some(cur.access_token);
        }
        let rt = cur.refresh_token.clone()?;
        let cid = config::client_id();
        match token_request(&self.http, &[("grant_type", "refresh_token"), ("refresh_token", &rt), ("client_id", &cid)], Some(&rt)) {
            TokenResult::Ok(t) => {
                let a = t.access_token.clone();
                self.save(Some(t));
                Some(a)
            }
            TokenResult::Rejected => {
                self.save(None);
                None
            }
            TokenResult::Failed(_) => None,
        }
    }

    /// Échange le code reçu sur com.mamusique.app://callback.
    pub fn finish_login(&self, callback_url: &str, verifier: &str, state: &str) -> Result<(), String> {
        let p = query_params(callback_url);
        let get = |k: &str| p.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.clone());
        if let Some(e) = get("error") {
            return Err(get("error_description").unwrap_or_else(|| format!("Connexion refusée ({e})")));
        }
        let Some(code) = get("code") else { return Err("Réponse de connexion incomplète, réessaie.".into()) };
        if get("state").as_deref() != Some(state) {
            return Err("Réponse de connexion invalide, réessaie.".into());
        }
        let cid = config::client_id();
        match token_request(
            &self.http,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", config::REDIRECT_URI),
                ("client_id", &cid),
                ("code_verifier", verifier),
            ],
            None,
        ) {
            TokenResult::Ok(t) => {
                self.save(Some(t));
                crate::store::settings().set("sb_session", true);
                crate::store::settings().set("granted_scopes", config::SCOPES.join(" "));
                Ok(())
            }
            TokenResult::Rejected => Err("SB'Music a refusé la connexion.".into()),
            TokenResult::Failed(e) => Err(e),
        }
    }

    /// Déconnecte si les autorisations demandées ont changé depuis la connexion.
    pub fn require_current_scopes(&self) -> bool {
        if self.logged_in() && crate::store::settings().get_str("granted_scopes").as_deref() != Some(&config::SCOPES.join(" ")) {
            self.logout();
            return true;
        }
        false
    }
}
