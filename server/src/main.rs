use mamusique_server::{router, BoxError, Config};
use tokio::signal::unix::{signal, SignalKind};

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    tracing_subscriber::fmt().with_ansi(false).init();
    let max_users = match std::env::var("MAX_USERS") {
        Ok(v) => v.parse()?,
        Err(_) => 1,
    };
    let app = router(Config {
        database_url: std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL manquant")?,
        sb_api: std::env::var("SB_API_BASE").unwrap_or_else(|_| "https://sb-music.com/api/v1".into()),
        max_users,
        styles: Default::default(),
    })
    .await?;
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    tracing::info!("en écoute sur {}", listener.local_addr()?);
    let mut term = signal(SignalKind::terminate())?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            term.recv().await;
        })
        .await?;
    Ok(())
}
