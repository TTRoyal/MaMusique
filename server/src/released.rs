//! Dates de sortie des titres, communes aux appareils d'un compte. Les apps les cherchent (Deezer) ;
//! la première trouvée est gardée pour de bon, et n'est donc plus jamais redemandée.

use crate::{auth::User, error::Error, Shared};
use axum::{extract::State, http::StatusCode, Json};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const MAX: usize = 1500;

#[derive(Deserialize)]
pub struct Request {
    /// Titres dont l'app veut la date.
    #[serde(default)]
    ask: Vec<String>,
    /// Dates que l'app vient de trouver : « 2014-02-03 » par titre.
    #[serde(default)]
    found: HashMap<String, String>,
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 200 && !s.contains('\0')
}

pub async fn released(State(app): State<Shared>, user: User, Json(req): Json<Request>) -> Result<Json<Value>, Error> {
    let day = |d: &str| d.len() == 10 && chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok();
    let valid = req.ask.len() <= MAX && req.found.len() <= MAX && req.ask.iter().chain(req.found.keys()).all(|id| is_id(id)) && req.found.values().all(|d| day(d));
    if !valid {
        return Err(Error(StatusCode::BAD_REQUEST, "Dates invalides"));
    }
    let db = app.pool.get().await?;
    if !req.found.is_empty() {
        let (ids, days): (Vec<&String>, Vec<&String>) = req.found.iter().unzip();
        let sql = "INSERT INTO released (user_id, track_id, day) SELECT $1, * FROM unnest($2::text[], $3::text[]) ON CONFLICT DO NOTHING";
        db.execute(sql, &[&user.id, &ids, &days]).await?;
    }
    let mut dates = Map::new();
    if !req.ask.is_empty() {
        for r in db.query("SELECT track_id, day FROM released WHERE user_id = $1 AND track_id = ANY($2)", &[&user.id, &req.ask]).await? {
            dates.insert(r.get(0), Value::String(r.get(1)));
        }
    }
    Ok(Json(json!({ "dates": dates })))
}
