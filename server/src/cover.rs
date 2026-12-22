//! Photo de cover d'une playlist, commune aux appareils d'un compte. L'app la réduit avant l'envoi ;
//! les autres réglages de la playlist passent par le journal (événement `playlist`).

use crate::{auth::User, error::Error, Shared};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;

const MAX_BYTES: usize = 100 * 1024;
const MAX_COVERS: i64 = 300;

pub async fn read(State(app): State<Shared>, user: User, Path(id): Path<String>) -> Result<impl IntoResponse, Error> {
    let db = app.pool.get().await?;
    let row = db.query_opt("SELECT data FROM covers WHERE user_id = $1 AND playlist_id = $2", &[&user.id, &id]).await?;
    let data: Vec<u8> = row.ok_or(Error(StatusCode::NOT_FOUND, "Pas de cover pour cette playlist"))?.get(0);
    Ok(([(header::CONTENT_TYPE, "image/jpeg")], data))
}

pub async fn publish(
    State(app): State<Shared>,
    user: User,
    Path(id): Path<String>,
    image: Bytes,
) -> Result<StatusCode, Error> {
    if image.len() > MAX_BYTES {
        return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "100 Ko au maximum"));
    }
    if !image.starts_with(&[0xFF, 0xD8, 0xFF]) || id.len() > 200 || id.contains('\0') {
        return Err(Error(StatusCode::BAD_REQUEST, "Il faut une image JPEG"));
    }
    let db = app.pool.get().await?;
    let written = db
        .execute(
            "INSERT INTO covers (user_id, playlist_id, data) SELECT $1, $2, $3
             WHERE (SELECT count(*) FROM covers WHERE user_id = $1 AND playlist_id <> $2) < $4
             ON CONFLICT (user_id, playlist_id) DO UPDATE SET data = excluded.data",
            &[&user.id, &id, &image.as_ref(), &MAX_COVERS],
        )
        .await?;
    if written == 0 {
        return Err(Error(StatusCode::INSUFFICIENT_STORAGE, "Trop de covers"));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove(State(app): State<Shared>, user: User, Path(id): Path<String>) -> Result<StatusCode, Error> {
    let db = app.pool.get().await?;
    db.execute("DELETE FROM covers WHERE user_id = $1 AND playlist_id = $2", &[&user.id, &id]).await?;
    Ok(StatusCode::NO_CONTENT)
}
