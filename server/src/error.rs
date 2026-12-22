use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};

/// Erreur renvoyée à l'app : `{"error": "…"}`. Le détail interne ne va que dans les logs.
#[derive(Debug)]
pub struct Error(pub StatusCode, pub &'static str);

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

fn unavailable(e: impl std::fmt::Display) -> Error {
    tracing::error!("base de données : {e}");
    Error(StatusCode::SERVICE_UNAVAILABLE, "Base de données indisponible")
}

impl From<tokio_postgres::Error> for Error {
    fn from(e: tokio_postgres::Error) -> Self {
        unavailable(e)
    }
}

impl From<deadpool_postgres::PoolError> for Error {
    fn from(e: deadpool_postgres::PoolError) -> Self {
        unavailable(e)
    }
}
