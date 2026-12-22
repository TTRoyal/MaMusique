//! Mix du jour commun aux appareils d'un compte. Les apps le calculent ; le premier envoi de la
//! journée est gardé et rendu tel quel aux autres.

use crate::{auth::User, error::Error, sync::has_nul, Shared};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde_json::Value;

const MAX_BYTES: usize = 64 * 1024;
const KEEP_DAYS: i64 = 30;

const NONE: Error = Error(StatusCode::NOT_FOUND, "Pas encore de mix pour ce jour");

pub async fn read(State(app): State<Shared>, user: User, Path(day): Path<i64>) -> Result<Json<Value>, Error> {
    let db = app.pool.get().await?;
    let row = db.query_opt("SELECT data FROM mixes WHERE user_id = $1 AND day = $2", &[&user.id, &day]).await?;
    row.map(|r| Json(r.get(0))).ok_or(NONE)
}

pub async fn publish(
    State(app): State<Shared>,
    user: User,
    Path(day): Path<i64>,
    Json(mix): Json<Value>,
) -> Result<Json<Value>, Error> {
    if !mix.is_object() || has_nul(&mix) {
        return Err(Error(StatusCode::BAD_REQUEST, "Mix invalide"));
    }
    if mix.to_string().len() > MAX_BYTES {
        return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "64 Ko au maximum"));
    }
    // Un jour absurde ne doit ni rester pour toujours, ni faire effacer les vrais mix.
    let db = app.pool.get().await?;
    let today: i64 = db.query_one("SELECT (current_date - DATE '1970-01-01')::bigint", &[]).await?.get(0);
    if !(today - 1..=today + 1).contains(&day) {
        return Err(Error(StatusCode::BAD_REQUEST, "Ce jour n'est pas aujourd'hui"));
    }
    db.execute("DELETE FROM mixes WHERE user_id = $1 AND day < $2", &[&user.id, &(today - KEEP_DAYS)]).await?;
    db.execute("INSERT INTO mixes (user_id, day, data) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING", &[&user.id, &day, &mix])
        .await?;
    let row = db.query_opt("SELECT data FROM mixes WHERE user_id = $1 AND day = $2", &[&user.id, &day]).await?;
    row.map(|r| Json(r.get(0))).ok_or(NONE)
}
