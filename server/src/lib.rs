//! Serveur de synchronisation MaMusique : il garde le journal des écoutes et des « Je n'aime
//! pas » d'un compte SB'Music et le redonne à ses autres appareils. Seuls le bilan d'écoute
//! et les goûts par style sont calculés ici : le choix des titres et la lecture restent dans les apps.

mod aurora;
mod auth;
mod bilan;
mod card;
mod cover;
mod error;
mod mix;
mod party;
mod player;
mod released;
pub mod styles;
mod sync;
mod taste;

use axum::{
    routing::{get, post},
    Router,
};
use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use error::Error;
use std::{sync::Arc, time::Duration};
use tokio_postgres::NoTls;

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_init.sql"),
    include_str!("../migrations/002_mixes.sql"),
    include_str!("../migrations/003_covers.sql"),
    include_str!("../migrations/004_styles.sql"),
    include_str!("../migrations/005_weeks.sql"),
    include_str!("../migrations/006_released.sql"),
];

pub struct Config {
    pub database_url: String,
    /// Base de l'API SB'Music, qui confirme l'identité à la connexion.
    pub sb_api: String,
    /// Nombre de comptes acceptés. Le premier compte connecté prend la première place.
    pub max_users: i64,
    /// Annuaires où chercher le style des titres.
    pub styles: styles::Sources,
}

pub struct App {
    pool: Pool,
    http: reqwest::Client,
    sb_api: String,
    max_users: i64,
    logins: auth::Limiter,
    players: player::Players,
    styles: styles::Sources,
    /// Prévient la recherche des styles qu'une écoute vient d'arriver.
    heard: tokio::sync::Notify,
    /// MusicBrainz n'accepte qu'une question à la fois.
    asking: tokio::sync::Mutex<()>,
}

type Shared = Arc<App>;
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

pub async fn router(cfg: Config) -> Result<Router, BoxError> {
    let manager = Manager::from_config(
        cfg.database_url.parse()?,
        NoTls, // la base n'est joignable que sur le réseau privé du projet
        ManagerConfig { recycling_method: RecyclingMethod::Fast },
    );
    let pool = Pool::builder(manager).max_size(5).build()?;
    migrate(&pool).await?;

    let app = Arc::new(App {
        pool,
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            // Une redirection ne doit jamais emmener le jeton SB'Music ailleurs.
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        sb_api: cfg.sb_api,
        max_users: cfg.max_users,
        logins: auth::Limiter::default(),
        players: player::Players::default(),
        styles: cfg.styles,
        heard: tokio::sync::Notify::new(),
        asking: Default::default(),
    });
    tokio::spawn(styles::run(app.clone()));
    Ok(Router::new()
        .route("/health", get(health))
        .route("/v1/session", post(auth::login).delete(auth::logout))
        .route("/v1/sync", post(sync::sync))
        .route("/v1/mix/{day}", get(mix::read).put(mix::publish))
        .route("/v1/week/{day}", get(mix::read_week).put(mix::publish_week))
        .route("/v1/bilan", get(bilan::show))
        .route("/v1/bilan/home", get(bilan::home))
        .route("/v1/bilan/card", get(bilan::card))
        .route("/v1/styles", get(bilan::styles).post(taste::styles_of))
        .route("/v1/released", post(released::released))
        .route("/v1/tastes", post(taste::tastes))
        .route("/v1/playlists/{id}/cover", get(cover::read).put(cover::publish).delete(cover::remove))
        .route("/v1/player", get(player::poll).post(player::publish))
        .route("/v1/player/cmd", post(player::command))
        .merge(party::router())
        .with_state(app))
}

async fn health(axum::extract::State(app): axum::extract::State<Shared>) -> Result<&'static str, Error> {
    app.pool.get().await?.simple_query("SELECT 1").await?;
    Ok("ok")
}

/// Applique les migrations manquantes, chacune dans sa transaction.
async fn migrate(pool: &Pool) -> Result<(), BoxError> {
    let mut db = pool.get().await?;
    db.batch_execute("CREATE TABLE IF NOT EXISTS schema_migrations (version int PRIMARY KEY)").await?;
    let done: i32 = db.query_one("SELECT coalesce(max(version), 0) FROM schema_migrations", &[]).await?.get(0);
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(done as usize) {
        let tx = db.transaction().await?;
        tx.batch_execute(sql).await?;
        tx.execute("INSERT INTO schema_migrations VALUES ($1)", &[&(i as i32 + 1)]).await?;
        tx.commit().await?;
    }
    Ok(())
}
