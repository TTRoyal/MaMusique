//! Lecture partagée entre deux appareils du même compte (voir tests/api.rs pour TEST_DATABASE_URL).

use axum::{routing::get, Json, Router};
use mamusique_server::{router, styles::Sources, Config};
use serde_json::{json, Value};
use uuid::Uuid;

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    url
}

struct Device {
    url: String,
    id: Uuid,
    token: String,
    http: reqwest::Client,
}

impl Device {
    async fn login(url: &str, kind: &str) -> Device {
        let (id, http) = (Uuid::new_v4(), reqwest::Client::new());
        let body = json!({ "sb_access_token": "x", "device": { "id": id, "name": kind, "kind": kind } });
        let r: Value = http.post(format!("{url}/v1/session")).json(&body).send().await.unwrap().json().await.unwrap();
        Device { url: url.into(), id, token: r["token"].as_str().unwrap().into(), http }
    }
    async fn post(&self, path: &str, body: Value) -> u16 {
        let r = self.http.post(format!("{}{path}", self.url)).bearer_auth(&self.token).json(&body).send().await.unwrap();
        r.status().as_u16()
    }
    async fn poll(&self, rev: &Value) -> Value {
        let r = self.http.get(format!("{}/v1/player?rev={rev}", self.url)).bearer_auth(&self.token).send().await.unwrap();
        r.json().await.unwrap()
    }
}

#[tokio::test]
async fn piloter_et_reprendre() {
    let admin = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL");
    let name = format!("t_{}", Uuid::new_v4().simple());
    let (db, conn) = tokio_postgres::connect(&admin, tokio_postgres::NoTls).await.unwrap();
    tokio::spawn(conn);
    db.batch_execute(&format!("CREATE DATABASE {name}")).await.unwrap();
    let sb_api = serve(Router::new().route("/me", get(|| async { Json(json!({ "id": 7 })) }))).await;
    let database_url = format!("{}/{name}", admin.rsplit_once('/').unwrap().0);
    let url = serve(router(Config { database_url, sb_api, max_users: 1, styles: Sources { musicbrainz: "http://127.0.0.1:1".into(), apple: "http://127.0.0.1:1".into(), pause: Default::default() } }).await.unwrap()).await;
    let (pc, tel) = (Device::login(&url, "pc").await, Device::login(&url, "android").await);

    // Le téléphone voit le PC jouer.
    let playing = json!({ "playing": true, "position": 12.5, "track": { "id": "t1" } });
    assert_eq!(pc.post("/v1/player", playing.clone()).await, 204);
    let seen = tel.poll(&json!(0)).await;
    assert_eq!(seen["devices"][0]["state"], playing);
    assert_eq!((&seen["devices"][0]["name"], &seen["devices"][0]["online"]), (&json!("pc"), &json!(true)));

    // Il le pilote : l'attente du PC se termine aussitôt, avec la commande.
    let rev = pc.poll(&json!(0)).await["rev"].clone();
    let send = async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        tel.post("/v1/player/cmd", json!({ "to": pc.id, "cmd": { "action": "next" } })).await
    };
    let t = std::time::Instant::now();
    let (got, status) = tokio::join!(pc.poll(&rev), send);
    assert_eq!(status, 204);
    assert!(t.elapsed().as_secs() < 5);
    assert_eq!(got["commands"][0]["cmd"], json!({ "action": "next", "from": tel.id }));

    // Réponse perdue : redonnée avec l'ancien rev, plus avec le nouveau.
    assert_eq!(pc.poll(&rev).await["commands"].as_array().unwrap().len(), 1);

    // Apps d'avant : quand le téléphone démarre, le PC reçoit une pause, le téléphone non.
    assert_eq!(tel.post("/v1/player", playing.clone()).await, 204);
    let got = pc.poll(&got["rev"]).await;
    assert_eq!(got["commands"].as_array().unwrap().len(), 1);
    assert_eq!(got["commands"][0]["cmd"]["action"], "pause");
    assert_eq!(tel.poll(&json!(0)).await["commands"], json!([]));
    // Republier pendant la lecture ne remet pas les autres en pause.
    tel.post("/v1/player", playing).await;
    assert_eq!(pc.poll(&got["rev"]).await["commands"], json!([]));

    // Une app à jour (`multi`) joue sans couper les autres, et n'est pas coupée non plus.
    let rev = tel.poll(&json!(0)).await["rev"].clone();
    let multi = json!({ "playing": true, "multi": true, "track": { "id": "t2" } });
    assert_eq!(pc.post("/v1/player", multi).await, 204);
    assert_eq!(tel.poll(&rev).await["commands"], json!([]));
    let rev = pc.poll(&json!(0)).await["rev"].clone();
    tel.post("/v1/player", json!({ "playing": false })).await;
    tel.post("/v1/player", json!({ "playing": true })).await;
    assert_eq!(pc.poll(&rev).await["commands"], json!([]));

    assert_eq!(tel.post("/v1/player/cmd", json!({ "to": Uuid::new_v4(), "cmd": {} })).await, 404);
    assert_eq!(tel.post("/v1/player", json!(3)).await, 400);
    assert_eq!(tel.post("/v1/player", json!({ "x": "y".repeat(70_000) })).await, 413);
}
