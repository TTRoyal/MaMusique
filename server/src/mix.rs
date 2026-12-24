//! Mix du jour et playlists de la semaine, communs aux appareils d'un compte. Les apps les calculent ;
//! le premier envoi de la période est gardé et rendu tel quel aux autres.

use crate::{auth::User, error::Error, sync::has_nul, Shared};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde_json::Value;

/// Où ranger, taille acceptée, et ancienneté du premier jour d'une période encore en cours.
struct Kind {
    table: &'static str,
    max_kb: usize,
    days_back: i64,
}

/// `day` : le jour du mix.
const MIX: Kind = Kind { table: "mixes", max_kb: 64, days_back: 1 };
/// `day` : le lundi de la semaine. Un appareil en retard d'un fuseau peut encore être dimanche.
const WEEK: Kind = Kind { table: "weeks", max_kb: 128, days_back: 7 };

const KEEP_DAYS: i64 = 30;

type Answer = Result<Json<Value>, Error>;

pub async fn read(state: State<Shared>, user: User, day: Path<i64>) -> Answer {
    MIX.read(state, user, day).await
}
pub async fn publish(state: State<Shared>, user: User, day: Path<i64>, data: Json<Value>) -> Answer {
    MIX.publish(state, user, day, data).await
}
pub async fn read_week(state: State<Shared>, user: User, day: Path<i64>) -> Answer {
    WEEK.read(state, user, day).await
}
pub async fn publish_week(state: State<Shared>, user: User, day: Path<i64>, data: Json<Value>) -> Answer {
    WEEK.publish(state, user, day, data).await
}

impl Kind {
    async fn read(&self, State(app): State<Shared>, user: User, Path(day): Path<i64>) -> Answer {
        let db = app.pool.get().await?;
        let sql = format!("SELECT data FROM {} WHERE user_id = $1 AND day = $2", self.table);
        let row = db.query_opt(&sql, &[&user.id, &day]).await?;
        row.map(|r| Json(r.get(0))).ok_or(Error(StatusCode::NOT_FOUND, "Rien pour cette date"))
    }

    async fn publish(&self, state: State<Shared>, user: User, Path(day): Path<i64>, Json(data): Json<Value>) -> Answer {
        if !data.is_object() || has_nul(&data) {
            return Err(Error(StatusCode::BAD_REQUEST, "Mix invalide"));
        }
        if data.to_string().len() > self.max_kb * 1024 {
            return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "Mix trop lourd"));
        }
        // Un jour absurde ne doit ni rester pour toujours, ni faire effacer les vrais mix.
        let db = state.pool.get().await?;
        let today: i64 = db.query_one("SELECT (current_date - DATE '1970-01-01')::bigint", &[]).await?.get(0);
        if !(today - self.days_back..=today + 1).contains(&day) {
            return Err(Error(StatusCode::BAD_REQUEST, "Cette date n'est pas en cours"));
        }
        let table = self.table;
        db.execute(&format!("DELETE FROM {table} WHERE user_id = $1 AND day < $2"), &[&user.id, &(today - KEEP_DAYS)]).await?;
        let sql = format!("INSERT INTO {table} (user_id, day, data) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING");
        db.execute(&sql, &[&user.id, &day, &data]).await?;
        drop(db);
        self.read(state, user, Path(day)).await
    }
}
