//! Synchronisation en un seul appel : l'app envoie ses nouveaux événements et reçoit ceux
//! arrivés depuis son curseur. Un renvoi est sans effet, donc réessayer est toujours sûr.

use crate::{auth::User, error::Error, Shared};
use axum::{extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

const MAX_PUSH: usize = 500;
const PAGE: usize = 1000;
const MAX_EVENT_BYTES: usize = 8 * 1024;

#[derive(Deserialize)]
pub struct Request {
    #[serde(default)]
    cursor: i64,
    #[serde(default)]
    events: Vec<Value>,
}

#[derive(Serialize)]
pub struct Response {
    cursor: i64,
    /// Il reste des événements : rappeler tout de suite avec le nouveau curseur.
    more: bool,
    events: Vec<Value>,
    /// Événements invalides de l'envoi : l'app ne doit pas les renvoyer.
    rejected: Vec<Rejected>,
}

#[derive(Serialize)]
struct Rejected {
    index: usize,
    reason: &'static str,
}

pub async fn sync(State(app): State<Shared>, user: User, Json(req): Json<Request>) -> Result<Json<Response>, Error> {
    if req.events.len() > MAX_PUSH {
        return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "500 événements au maximum par appel"));
    }
    let mut rejected = Vec::new();
    let mut db = app.pool.get().await?;
    let tx = db.transaction().await?;
    // Une synchro à la fois par compte : sinon un `seq` plus petit pourrait être validé après
    // qu'un autre appareil a déjà avancé son curseur, et il ne le verrait jamais.
    tx.execute("SELECT pg_advisory_xact_lock($1)", &[&user.id]).await?;

    let insert = tx
        .prepare_cached("INSERT INTO events (user_id, uid, data) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
        .await?;
    for (index, event) in req.events.iter().enumerate() {
        match uid(event) {
            Ok(uid) => {
                tx.execute(&insert, &[&user.id, &uid, event]).await?;
            }
            Err(reason) => rejected.push(Rejected { index, reason }),
        }
    }

    let mut rows = tx
        .query(
            "SELECT seq, data FROM events WHERE user_id = $1 AND seq > $2 ORDER BY seq LIMIT $3",
            &[&user.id, &req.cursor, &(PAGE as i64 + 1)],
        )
        .await?;
    tx.commit().await?;

    if req.events.iter().any(|e| e["type"] == "listen") {
        app.heard.notify_one();
    }

    let more = rows.len() > PAGE;
    rows.truncate(PAGE);
    Ok(Json(Response {
        cursor: rows.last().map_or(req.cursor, |r| r.get(0)),
        more,
        events: rows.iter().map(|r| r.get(1)).collect(),
        rejected,
    }))
}

/// Vérifie l'événement et rend son `uid`. Les autres champs sont gardés sans être lus.
fn uid(event: &Value) -> Result<Uuid, &'static str> {
    let uid = event.get("uid").and_then(Value::as_str).and_then(|s| s.parse().ok()).ok_or("uid manquant ou invalide")?;
    if event.to_string().len() > MAX_EVENT_BYTES {
        return Err("événement trop gros");
    }
    if has_nul(event) {
        return Err("caractère nul interdit"); // refusé par PostgreSQL
    }
    Ok(uid)
}

pub fn has_nul(v: &Value) -> bool {
    match v {
        Value::String(s) => s.contains('\0'),
        Value::Array(a) => a.iter().any(has_nul),
        Value::Object(o) => o.iter().any(|(k, v)| k.contains('\0') || has_nul(v)),
        _ => false,
    }
}
