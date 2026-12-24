//! Mode party de bout en bout : un hôte, des invités, et la fin de la soirée.

use axum::{routing::get, Json, Router};
use mamusique_server::{router, styles::Sources, Config};
use reqwest::Method;
use serde_json::{json, Value};
use uuid::Uuid;

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    url
}

#[derive(Clone)]
struct Party {
    url: String,
    code: String,
    token: String,
    /// Jeton de l'appareil qui a ouvert la soirée.
    device: String,
    http: reqwest::Client,
}

impl Party {
    async fn start() -> Party {
        let sb = serve(Router::new().route("/me", get(|| async { Json(json!({ "id": "matheo" })) }))).await;
        let admin = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL");
        let name = format!("t_{}", Uuid::new_v4().simple());
        let (db, conn) = tokio_postgres::connect(&admin, tokio_postgres::NoTls).await.unwrap();
        tokio::spawn(conn);
        db.batch_execute(&format!("CREATE DATABASE {name}")).await.unwrap();
        let base = admin.rsplit_once('/').unwrap().0;
        let cfg = Config { database_url: format!("{base}/{name}"), sb_api: sb, max_users: 1, styles: Sources { musicbrainz: "http://127.0.0.1:1".into(), apple: "http://127.0.0.1:1".into(), pause: Default::default() } };
        let mut p = Party { url: serve(router(cfg).await.unwrap()).await, code: String::new(), token: String::new(), device: String::new(), http: reqwest::Client::new() };

        assert_eq!(p.call(Method::POST, "/party", "faux", json!({})).await.0, 401);
        p.device = p.login().await;
        let (status, made) = p.call(Method::POST, "/party", &p.device, json!({})).await;
        assert_eq!(status, 200, "{made}");
        p.code = made["code"].as_str().unwrap().into();
        p.token = made["token"].as_str().unwrap().into();
        assert_eq!(p.host(Method::POST, "/state", json!({ "playing": true, "control": true })).await.0, 204);
        p
    }

    /// Connecte un nouvel appareil du même compte.
    async fn login(&self) -> String {
        let device = json!({ "sb_access_token": "x", "device": { "id": Uuid::new_v4(), "name": "PC", "kind": "pc" } });
        self.call(Method::POST, "/v1/session", "", device).await.1["token"].as_str().unwrap().into()
    }

    async fn call(&self, m: Method, path: &str, token: &str, body: Value) -> (u16, Value) {
        let mut r = self.http.request(m.clone(), format!("{}{path}", self.url)).bearer_auth(token);
        if m != Method::GET {
            r = r.json(&body);
        }
        let r = r.send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn host(&self, m: Method, path: &str, body: Value) -> (u16, Value) {
        self.call(m, &format!("/party/{}{path}", self.code), &self.token, body).await
    }

    async fn guest(&self, guest: &str, action: &str, extra: Value) -> (u16, Value) {
        let mut body = json!({ "guest": guest, "name": "Léa", "action": action });
        body.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
        self.call(Method::POST, &format!("/party/{}/cmd", self.code), "", body).await
    }

    /// Répond `result` à toutes les commandes, comme l'app de l'hôte.
    fn answer(&self, result: Value) -> tokio::task::JoinHandle<Vec<Value>> {
        let p = self.clone();
        tokio::spawn(async move {
            let mut seen = vec![];
            loop {
                let after = seen.last().map_or(0, |c: &Value| c["seq"].as_u64().unwrap());
                let (status, r) = p.host(Method::GET, &format!("/commands?after={after}"), json!({})).await;
                if status != 200 {
                    return seen;
                }
                for c in r["commands"].as_array().unwrap() {
                    p.host(Method::POST, "/reply", json!({ "seq": c["seq"], "result": result })).await;
                    seen.push(c.clone());
                }
            }
        })
    }
}

#[tokio::test]
async fn soiree_complete() {
    let p = Party::start().await;
    let host = p.answer(json!({ "ok": true }));

    let page = p.http.get(format!("{}/p/{}", p.url, p.code)).send().await.unwrap();
    assert_eq!(page.status(), 200);
    let state = format!("/party/{}/state?guest=invite01&name=L%C3%A9a", p.code);
    let (_, s) = p.call(Method::GET, &format!("{state}&rev=0"), "", json!({})).await;
    assert_eq!((&s["state"]["playing"], &s["guests"], &s["online"]), (&json!(true), &json!(1), &json!(true)));

    // L'invité qui attend est réveillé par un nouvel état.
    let waiting = { let (p, u) = (p.clone(), format!("{state}&rev={}", s["rev"])); tokio::spawn(async move { p.call(Method::GET, &u, "", json!({})).await }) };
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!waiting.is_finished());
    p.host(Method::POST, "/state", json!({ "playing": false, "control": false })).await;
    assert_eq!(waiting.await.unwrap().1["state"]["playing"], false);

    // Lecture réservée à l'hôte, ajouts toujours permis.
    assert_eq!(p.guest("invite01", "pause", json!({})).await.0, 403);
    assert_eq!(p.guest("invite01", "add", json!({ "id": "t1" })).await, (200, json!({ "ok": true })));

    // Fin de la soirée : plus rien ne marche, pour personne.
    assert_eq!(p.host(Method::DELETE, "", json!({})).await.0, 204);
    let seen = host.await.unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!((&seen[0]["id"], &seen[0]["name"]), (&json!("t1"), &json!("Léa")));
    assert_eq!(p.guest("invite01", "add", json!({ "id": "t1" })).await.0, 410);
    assert_eq!(p.call(Method::GET, &format!("{state}&rev=0"), "", json!({})).await.0, 410);
    assert_eq!(p.http.get(format!("{}/p/{}", p.url, p.code)).send().await.unwrap().status(), 404);
}

#[tokio::test]
async fn abus_refuses() {
    let mut p = Party::start().await;
    let _host = p.answer(json!({ "error": "Titre introuvable." }));
    assert_eq!(p.guest("invite01", "add", json!({ "id": "x" })).await.0, 422); // refus de l'hôte transmis
    assert_eq!(p.guest("invite01", "volume", json!({})).await.0, 400);
    assert_eq!(p.guest("a/b", "next", json!({})).await.0, 400);

    // Un seul changement de titre toutes les 3 s, même venant de deux invités.
    p.guest("invite02", "next", json!({})).await;
    assert_eq!(p.guest("invite03", "next", json!({})).await.0, 429);
    // Un invité trop pressé est freiné, pas les autres.
    let mut last = 0;
    for _ in 0..12 {
        last = p.guest("invite04", "add", json!({ "id": "x" })).await.0;
    }
    assert_eq!(last, 429);
    assert_eq!(p.guest("invite05", "add", json!({ "id": "x" })).await.0, 422);

    // Le code ne suffit pas pour se faire passer pour l'hôte.
    p.token = "faux".into();
    for (m, path) in [(Method::GET, "/commands"), (Method::POST, "/state"), (Method::DELETE, "")] {
        assert_eq!(p.host(m, path, json!({})).await.0, 401);
    }
}

#[tokio::test]
async fn hote_gere_les_invites() {
    let p = Party::start().await;
    let _host = p.answer(json!({ "ok": true }));
    let list = |after: Value| {
        let p = p.clone();
        async move { p.host(Method::GET, &format!("/commands?after=0&people={}", after["people_rev"]), json!({})).await.1 }
    };
    let first = list(json!({ "people_rev": 0 })).await;
    assert_eq!(first["people"], json!([]));

    // L'arrivée d'un invité réveille l'hôte, avec son prénom.
    let waiting = tokio::spawn(list(first));
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(p.guest("invite01", "add", json!({ "id": "t1" })).await.0, 200);
    let l = waiting.await.unwrap();
    assert_eq!(l["people"], json!([{ "id": "invite01", "name": "Léa", "control": true, "blocked": false }]));

    // Un invité sans la lecture : elle est cachée pour lui, pas pour les autres.
    assert_eq!(p.host(Method::POST, "/guest", json!({ "guest": "invite01", "control": false })).await.0, 204);
    assert_eq!(p.guest("invite01", "pause", json!({})).await.0, 403);
    assert_eq!(p.guest("invite02", "pause", json!({})).await.0, 200);
    let state = |g: &str| format!("/party/{}/state?guest={g}&name=L%C3%A9a&rev=0", p.code);
    assert_eq!(p.call(Method::GET, &state("invite01"), "", json!({})).await.1["state"]["control"], false);
    assert_eq!(p.call(Method::GET, &state("invite02"), "", json!({})).await.1["state"]["control"], true);

    // Retiré, puis repris.
    p.host(Method::POST, "/guest", json!({ "guest": "invite01", "blocked": true })).await;
    let (status, r) = p.guest("invite01", "add", json!({ "id": "t2" })).await;
    assert_eq!((status, &r["removed"]), (403, &json!(true)));
    assert_eq!(p.call(Method::GET, &state("invite01"), "", json!({})).await.0, 403);
    assert_eq!(p.call(Method::GET, &state("invite02"), "", json!({})).await.1["guests"], 1);
    p.host(Method::POST, "/guest", json!({ "guest": "invite01", "blocked": false })).await;
    assert_eq!(p.guest("invite01", "add", json!({ "id": "t2" })).await.0, 200);

    assert_eq!(p.host(Method::POST, "/guest", json!({ "guest": "inconnu1", "blocked": true })).await.0, 404);
    assert_eq!(p.call(Method::POST, &format!("/party/{}/guest", p.code), "faux", json!({ "guest": "invite02", "blocked": true })).await.0, 401);
}

#[tokio::test]
async fn droits_des_nouveaux_et_titres_a_soi() {
    let p = Party::start().await;
    let _host = p.answer(json!({ "ok": true }));
    assert_eq!(p.guest("invite01", "pause", json!({})).await.0, 200);
    let title = |guest: &str| json!({ "id": "t1", "title": "Néon", "artist": "Lomepal", "by": "Léa", "guest": guest });
    let state = json!({ "host": "Mathéo", "control": true, "join_control": false, "track": title("invite01"), "queue": [title("invite02"), { "id": "t2" }] });
    p.host(Method::POST, "/state", state).await;

    // Le réglage ne vaut que pour ceux qui arrivent ; l'hôte peut donner la main à l'un d'eux.
    assert_eq!(p.guest("invite01", "pause", json!({})).await.0, 200);
    assert_eq!(p.guest("invite02", "pause", json!({})).await.0, 403);
    p.host(Method::POST, "/guest", json!({ "guest": "invite02", "control": true })).await;
    assert_eq!(p.guest("invite02", "pause", json!({})).await.0, 200);

    // Chacun reconnaît ses titres, sans voir l'identifiant des autres.
    let s = p.call(Method::GET, &format!("/party/{}/state?guest=invite02&name=L%C3%A9a&rev=0", p.code), "", json!({})).await.1;
    assert_eq!((&s["state"]["track"]["mine"], &s["state"]["queue"][0]["mine"]), (&json!(false), &json!(true)));
    assert!(!s.to_string().contains("invite0"), "{s}");

    // Avant d'entrer : chez qui, et ce qui joue.
    let (status, peek) = p.call(Method::GET, &format!("/party/{}", p.code), "", json!({})).await;
    assert_eq!((status, peek), (200, json!({ "host": "Mathéo", "track": { "title": "Néon", "artist": "Lomepal", "cover": null } })));
    assert_eq!(p.call(Method::GET, "/party/inconnu", "", json!({})).await.0, 410);
}

#[tokio::test]
async fn une_seule_soiree_par_compte() {
    let p = Party::start().await;
    let phone = p.login().await;
    assert_eq!(p.call(Method::POST, "/party", &phone, json!({})).await.0, 409);
    assert_eq!(p.call(Method::GET, &format!("/party/{}", p.code), "", json!({})).await.0, 200);

    // Relancée par le même appareil (plantage) : elle remplace l'ancienne.
    let (status, again) = p.call(Method::POST, "/party", &p.device, json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(p.call(Method::GET, &format!("/party/{}", p.code), "", json!({})).await.0, 410);

    // Terminée : l'autre appareil peut en lancer une.
    let path = format!("/party/{}", again["code"].as_str().unwrap());
    assert_eq!(p.call(Method::DELETE, &path, again["token"].as_str().unwrap(), json!({})).await.0, 204);
    assert_eq!(p.call(Method::POST, "/party", &phone, json!({})).await.0, 200);
}
