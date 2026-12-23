//! Connexion. L'app envoie une fois son jeton SB'Music : le serveur demande à SB'Music à qui il
//! appartient, l'oublie, et rend un jeton propre à l'appareil pour la suite.

use crate::{error::Error, App, Shared};
use axum::{
    extract::{FromRequestParts, State},
    http::{header::AUTHORIZATION, request::Parts, StatusCode},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use uuid::Uuid;

const LOGINS_PER_MINUTE: u32 = 20;

/// Frein sur les connexions, car chacune provoque un appel à SB'Music.
pub struct Limiter(Mutex<(Instant, u32)>);

impl Default for Limiter {
    fn default() -> Self {
        Limiter(Mutex::new((Instant::now(), 0)))
    }
}

impl Limiter {
    fn allow(&self) -> bool {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if w.0.elapsed() > Duration::from_secs(60) {
            *w = (Instant::now(), 0);
        }
        w.1 += 1;
        w.1 <= LOGINS_PER_MINUTE
    }
}

#[derive(Deserialize)]
pub struct Login {
    sb_access_token: String,
    device: Device,
}

#[derive(Deserialize)]
struct Device {
    id: Uuid,
    name: String,
    kind: String,
}

#[derive(Serialize)]
pub struct Session {
    token: String,
}

pub async fn login(State(app): State<Shared>, Json(req): Json<Login>) -> Result<Json<Session>, Error> {
    if !app.logins.allow() {
        return Err(Error(StatusCode::TOO_MANY_REQUESTS, "Trop de connexions, réessaie dans une minute"));
    }
    if !matches!(req.device.kind.as_str(), "pc" | "android" | "web") {
        return Err(Error(StatusCode::BAD_REQUEST, "device.kind doit valoir pc, android ou web"));
    }
    let name: String = req.device.name.chars().filter(|c| !c.is_control()).take(80).collect();
    let sb_id = sb_user(&app, &req.sb_access_token).await?;

    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|_| Error(StatusCode::INTERNAL_SERVER_ERROR, "Aléa indisponible"))?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();

    let mut db = app.pool.get().await?;
    let tx = db.transaction().await?;
    // Deux premières connexions simultanées ne doivent pas dépasser max_users.
    tx.batch_execute("LOCK TABLE users IN SHARE ROW EXCLUSIVE MODE").await?;
    let user_id: i64 = match tx.query_opt("SELECT id FROM users WHERE sb_id = $1", &[&sb_id]).await? {
        Some(row) => row.get(0),
        None => {
            let count: i64 = tx.query_one("SELECT count(*) FROM users", &[]).await?.get(0);
            if count >= app.max_users {
                return Err(Error(StatusCode::FORBIDDEN, "Ce serveur est réservé à un autre compte"));
            }
            tx.query_one("INSERT INTO users (sb_id) VALUES ($1) RETURNING id", &[&sb_id]).await?.get(0)
        }
    };
    tx.execute(
        "INSERT INTO devices (user_id, device_id, name, kind, token_hash) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (user_id, device_id) DO UPDATE
         SET name = excluded.name, kind = excluded.kind, token_hash = excluded.token_hash, last_seen_at = now()",
        &[&user_id, &req.device.id, &name, &req.device.kind, &hash(&token)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(Session { token }))
}

pub async fn logout(State(app): State<Shared>, user: User) -> Result<StatusCode, Error> {
    app.pool.get().await?.execute("DELETE FROM devices WHERE token_hash = $1", &[&user.token_hash]).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Identifiant du compte à qui appartient ce jeton, demandé à SB'Music.
async fn sb_user(app: &App, token: &str) -> Result<String, Error> {
    const DOWN: Error = Error(StatusCode::BAD_GATEWAY, "SB'Music ne répond pas, réessaie plus tard");
    let refused = || Error(StatusCode::UNAUTHORIZED, "Jeton SB'Music refusé");
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_graphic()) {
        return Err(refused());
    }
    let res = app.http.get(format!("{}/me", app.sb_api)).bearer_auth(token).send().await.map_err(|e| {
        tracing::warn!("SB'Music : {e}");
        DOWN
    })?;
    match res.status().as_u16() {
        200 => {}
        401 | 403 => return Err(refused()),
        s => {
            tracing::warn!("SB'Music : statut {s}");
            return Err(DOWN);
        }
    }
    let body: Value = res.json().await.map_err(|_| DOWN)?;
    user_id(&body).ok_or_else(|| {
        tracing::error!("SB'Music : pas d'identifiant dans la réponse de /me");
        DOWN
    })
}

/// La réponse de /me n'est pas documentée : on accepte `{id}` ou `{user: {id}}`, comme les apps.
fn user_id(body: &Value) -> Option<String> {
    let user = body.get("user").filter(|u| u.is_object()).unwrap_or(body);
    ["id", "_id"].iter().find_map(|k| match user.get(k)? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Appareil authentifié par `Authorization: Bearer <jeton>`.
pub struct User {
    pub id: i64,
    pub device_id: Uuid,
    pub name: String,
    pub kind: String,
    token_hash: Vec<u8>,
}

impl FromRequestParts<Shared> for User {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, Error> {
        const DENIED: Error = Error(StatusCode::UNAUTHORIZED, "Appareil non connecté");
        let header = parts.headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()).ok_or(DENIED)?;
        let token_hash = hash(header.strip_prefix("Bearer ").ok_or(DENIED)?);
        let db = app.pool.get().await?;
        let row = db
            .query_opt(
                "UPDATE devices SET last_seen_at = now() WHERE token_hash = $1 RETURNING user_id, device_id, name, kind",
                &[&token_hash],
            )
            .await?
            .ok_or(DENIED)?;
        Ok(User { id: row.get(0), device_id: row.get(1), name: row.get(2), kind: row.get(3), token_hash })
    }
}
