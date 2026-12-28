//! Tests de bout en bout sur un vrai PostgreSQL : TEST_DATABASE_URL doit pointer sur un serveur
//! où l'on peut créer des bases (une base neuve par test).

use axum::{http::HeaderMap, routing::get, Json, Router};
use mamusique_server::{router, styles::Sources, Config};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use uuid::Uuid;

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    url
}

/// Faux SB'Music : le jeton « jeton-X » appartient au compte X.
async fn fake_sb() -> String {
    serve(Router::new().route(
        "/me",
        get(|h: HeaderMap| async move {
            match h["authorization"].to_str().unwrap().strip_prefix("Bearer jeton-") {
                Some(id) => Ok(Json(json!({ "user": { "id": id } }))),
                None => Err(axum::http::StatusCode::UNAUTHORIZED),
            }
        }),
    ))
    .await
}

/// Faux MusicBrainz et faux Apple : le titre a une voix de trop peu, Apple tranche.
async fn fake_directories() -> Sources {
    let asked: &AtomicUsize = Box::leak(Box::default());
    let url = serve(
        Router::new()
            // Occupé aux deux premières demandes, comme le vrai.
            .route(
                "/recording",
                get(move || async move {
                    if asked.fetch_add(1, Ordering::Relaxed) < 2 {
                        return Err(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                    }
                    Ok(Json(json!({ "recordings": [{ "title": "Été", "tags": [{ "name": "rock", "count": 1 }] }] })))
                }),
            )
            .route("/artist", get(|| async { Json(json!({ "count": 2, "artists": [{ "name": "Nouveau", "tags": [{ "name": "techno", "count": 3 }] }, { "name": "Nouveau", "tags": [{ "name": "jazz", "count": 9 }] }] })) }))
            .route("/search", get(|| async { Json(json!({ "results": [{ "trackName": "ÉTÉ (Radio Edit)", "artistName": "A", "primaryGenreName": "Techno" }] })) })),
    )
    .await;
    Sources { musicbrainz: url.clone(), apple: url, pause: Default::default() }
}

struct Api {
    url: String,
    http: reqwest::Client,
}

impl Api {
    async fn start() -> Api {
        let admin = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL");
        let name = format!("t_{}", Uuid::new_v4().simple());
        let (db, conn) = tokio_postgres::connect(&admin, tokio_postgres::NoTls).await.unwrap();
        tokio::spawn(conn);
        db.batch_execute(&format!("CREATE DATABASE {name}")).await.unwrap();
        let base = admin.rsplit_once('/').unwrap().0;
        let cfg = || async { Config { database_url: format!("{base}/{name}"), sb_api: fake_sb().await, max_users: 1, styles: fake_directories().await } };
        let _ = router(cfg().await).await.unwrap(); // un second démarrage ne rejoue pas les migrations
        Api { url: serve(router(cfg().await).await.unwrap()).await, http: reqwest::Client::new() }
    }

    async fn login(&self, sb: &str, device: Uuid) -> (u16, Value) {
        let body = json!({ "sb_access_token": sb, "device": { "id": device, "name": "Test", "kind": "pc" } });
        let r = self.http.post(format!("{}/v1/session", self.url)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap())
    }

    async fn device(&self) -> String {
        let (status, body) = self.login("jeton-matheo", Uuid::new_v4()).await;
        assert_eq!(status, 200, "{body}");
        body["token"].as_str().unwrap().into()
    }

    async fn raw_sync(&self, token: &str, body: Value) -> (u16, Value) {
        let r = self.http.post(format!("{}/v1/sync", self.url)).bearer_auth(token).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap())
    }

    async fn sync(&self, token: &str, body: Value) -> Value {
        let (status, body) = self.raw_sync(token, body).await;
        assert_eq!(status, 200, "{body}");
        body
    }
}

fn listen(at: i64) -> Value {
    json!({
        "v": 1, "uid": Uuid::new_v4(), "device": "pc", "deviceId": Uuid::new_v4(), "type": "listen", "at": at,
        "track": { "id": "t1", "title": "Été", "artist": "A & B", "duration": 201.5 },
        "played": 187.4, "duration": 201.5, "end": "done"
    })
}

#[tokio::test]
async fn connexion() {
    let api = Api::start().await;
    assert_eq!(api.login("faux", Uuid::new_v4()).await.0, 401);
    let id = Uuid::new_v4();
    let old = api.login("jeton-matheo", id).await.1["token"].as_str().unwrap().to_string();
    assert_eq!(api.login("jeton-intrus", Uuid::new_v4()).await.0, 403);
    // Se reconnecter sur le même appareil remplace l'ancien jeton.
    let new = api.login("jeton-matheo", id).await.1["token"].as_str().unwrap().to_string();
    assert_eq!(api.raw_sync(&old, json!({})).await.0, 401);
    assert_eq!(api.raw_sync(&new, json!({})).await.0, 200);
    assert_eq!(api.raw_sync("", json!({})).await.0, 401);
    let r = api.http.delete(format!("{}/v1/session", api.url)).bearer_auth(&new).send().await.unwrap();
    assert_eq!(r.status(), 204);
    assert_eq!(api.raw_sync(&new, json!({})).await.0, 401);
}

#[tokio::test]
async fn evenements_partages_sans_doublon() {
    let api = Api::start().await;
    let (pc, tel) = (api.device().await, api.device().await);
    let e = listen(1000);
    let dislike = json!({ "v": 1, "uid": Uuid::new_v4(), "type": "dislike", "at": 5, "track": { "id": "t1" }, "on": true });
    let first = api.sync(&pc, json!({ "events": [e, dislike] })).await;
    // Renvoyer un événement déjà reçu ne crée rien.
    let retry = api.sync(&pc, json!({ "events": [e], "cursor": first["cursor"] })).await;
    assert_eq!(retry["events"], json!([]));
    let got = api.sync(&tel, json!({})).await;
    assert_eq!(got["events"], json!([e, dislike])); // rendus tels quels
    assert_eq!(got["more"], false);
    // Un événement ancien envoyé en retard arrive quand même aux autres.
    let late = listen(1);
    api.sync(&pc, json!({ "events": [late] })).await;
    let next = api.sync(&tel, json!({ "cursor": got["cursor"] })).await;
    assert_eq!(next["events"], json!([late]));
    let idle = api.sync(&tel, json!({ "cursor": next["cursor"] })).await;
    assert_eq!((&idle["events"], &idle["cursor"]), (&json!([]), &next["cursor"]));
}

#[tokio::test]
async fn elements_invalides_isoles() {
    let api = Api::start().await;
    let pc = api.device().await;
    let mut nul = listen(2);
    nul["end"] = "a\0b".into();
    let mut gros = listen(3);
    gros["end"] = "x".repeat(9000).into();
    let got = api.sync(&pc, json!({ "events": [listen(1), nul, gros, 5, { "uid": "non" }] })).await;
    assert_eq!(got["events"].as_array().unwrap().len(), 1);
    let idx: Vec<_> = got["rejected"].as_array().unwrap().iter().map(|r| r["index"].as_u64().unwrap()).collect();
    assert_eq!(idx, [1, 2, 3, 4]);
    let trop: Vec<_> = (0..501).map(listen).collect();
    assert_eq!(api.raw_sync(&pc, json!({ "events": trop })).await.0, 413);
}

#[tokio::test]
async fn synchros_simultanees_sans_perte() {
    let api = Api::start().await;
    let (pc, tel, lecteur) = (api.device().await, api.device().await, api.device().await);
    let push = |token: String| {
        let api = &api;
        async move {
            for _ in 0..30 {
                let batch: Vec<_> = (0..10).map(listen).collect();
                api.sync(&token, json!({ "events": batch })).await;
            }
        }
    };
    let read = async {
        let (mut cursor, mut total) = (json!(0), 0);
        while total < 600 {
            let got = api.sync(&lecteur, json!({ "cursor": cursor })).await;
            cursor = got["cursor"].clone();
            total += got["events"].as_array().unwrap().len();
        }
        total
    };
    let all = async { tokio::join!(push(pc), push(tel), read) };
    let ((), (), total) = tokio::time::timeout(std::time::Duration::from_secs(60), all).await.expect("événement perdu");
    assert_eq!(total, 600);
}

#[tokio::test]
async fn mix_commun() {
    let api = Api::start().await;
    let (pc, tel) = (api.device().await, api.device().await);
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / 86400;
    let call = |m: reqwest::Method, day: u64, token: String, body: Value| {
        let r = api.http.request(m, format!("{}/v1/mix/{day}", api.url)).bearer_auth(token).json(&body);
        async move {
            let r = r.send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap())
        }
    };
    use reqwest::Method as M;
    assert_eq!(call(M::GET, today, tel.clone(), json!({})).await.0, 404);
    let (a, b) = (json!({ "day": today, "tracks": ["pc"] }), json!({ "day": today, "tracks": ["tel"] }));
    assert_eq!(call(M::PUT, today, pc.clone(), a.clone()).await, (200, a.clone()));
    assert_eq!(call(M::PUT, today, tel.clone(), b.clone()).await, (200, a.clone())); // le premier gagne
    assert_eq!(call(M::GET, today, tel, json!({})).await, (200, a));
    assert_eq!(call(M::PUT, today + 5, pc.clone(), b).await.0, 400);
    assert_eq!(call(M::PUT, today, pc, json!({ "x": "y".repeat(70_000) })).await.0, 413);
}

#[tokio::test]
async fn playlists_de_la_semaine() {
    let api = Api::start().await;
    let (pc, tel) = (api.device().await, api.device().await);
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / 86400;
    let call = |m: reqwest::Method, day: u64, token: &str, body: Value| {
        let r = api.http.request(m, format!("{}/v1/week/{day}", api.url)).bearer_auth(token).json(&body);
        async move {
            let r = r.send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap())
        }
    };
    use reqwest::Method as M;
    let monday = today - (today + 3) % 7;
    assert_eq!(call(M::GET, monday, &tel, json!({})).await.0, 404);
    // Plus lourd qu'un mix : six playlists de 25 titres.
    let (a, b) = (json!({ "playlists": ["x".repeat(100_000)] }), json!({ "playlists": ["tel"] }));
    assert_eq!(call(M::PUT, monday, &pc, a.clone()).await, (200, a.clone()));
    assert_eq!(call(M::PUT, monday, &tel, b.clone()).await, (200, a.clone())); // le premier gagne
    assert_eq!(call(M::GET, monday, &tel, json!({})).await, (200, a));
    assert_eq!(call(M::PUT, today - 8, &pc, b).await.0, 400);
    assert_eq!(call(M::PUT, monday, &pc, json!({ "x": "y".repeat(140_000) })).await.0, 413);
    // Le mix du jour est rangé à part.
    assert_eq!(api.http.get(format!("{}/v1/mix/{monday}", api.url)).bearer_auth(&pc).send().await.unwrap().status(), 404);
}

#[tokio::test]
async fn cover_de_playlist() {
    let api = Api::start().await;
    let (pc, tel) = (api.device().await, api.device().await);
    let url = format!("{}/v1/playlists/p-1/cover", api.url);
    let jpeg = |n: usize, b: u8| [vec![0xFF, 0xD8, 0xFF], vec![b; n]].concat();
    let put = |body: Vec<u8>| {
        let r = api.http.put(&url).bearer_auth(&pc).header("content-type", "image/jpeg").body(body);
        async move { r.send().await.unwrap().status().as_u16() }
    };
    let get = || api.http.get(&url).bearer_auth(&tel).send();
    assert_eq!(api.http.get(&url).send().await.unwrap().status(), 401);
    assert_eq!(get().await.unwrap().status(), 404);
    assert_eq!(put(jpeg(90_000, 1)).await, 204);
    assert_eq!(put(jpeg(50_000, 2)).await, 204); // remplace
    assert_eq!(put(jpeg(110_000, 3)).await, 413);
    assert_eq!(put(b"<svg>".to_vec()).await, 400);
    let r = get().await.unwrap();
    assert_eq!(r.headers()["content-type"], "image/jpeg");
    assert_eq!(r.bytes().await.unwrap(), jpeg(50_000, 2));
    assert_eq!(api.http.delete(&url).bearer_auth(&tel).send().await.unwrap().status(), 204);
    assert_eq!(get().await.unwrap().status(), 404);
}

#[tokio::test]
async fn pagination_complete() {
    let api = Api::start().await;
    let (pc, tel) = (api.device().await, api.device().await);
    for _ in 0..5 {
        let batch: Vec<_> = (0..500).map(listen).collect();
        api.sync(&pc, json!({ "events": batch })).await;
    }
    let (mut cursor, mut total, mut calls) = (json!(0), 0, 0);
    loop {
        let got = api.sync(&tel, json!({ "cursor": cursor })).await;
        cursor = got["cursor"].clone();
        total += got["events"].as_array().unwrap().len();
        calls += 1;
        if got["more"] == false {
            break;
        }
    }
    assert_eq!((total, calls), (2500, 3));
}

#[tokio::test]
async fn bilan() {
    let api = Api::start().await;
    let pc = api.device().await;
    let get = |path: &str| api.http.get(format!("{}/v1/bilan{path}", api.url)).bearer_auth(&pc).send();
    let day = 86_400_000;
    // 1er décembre 2026 à 0 h 30, heure de Paris : encore en novembre pour l'heure universelle.
    let start = 1_796_081_400_000_i64;
    let events: Vec<_> = (0..20).map(|i| listen(start + i * 200_000)).collect();
    api.sync(&pc, json!({ "events": events })).await;
    // Un champ illisible n'empêche pas le reste.
    let mut bad = listen(start + day);
    bad["played"] = "beaucoup".into();
    api.sync(&pc, json!({ "events": [bad] })).await;

    let b: Value = get("?period=2026-12&tz=Europe/Paris").await.unwrap().json().await.unwrap();
    assert_eq!((&b["enough"], &b["label"], &b["stats"][0][0]), (&json!(true), &json!("Décembre 2026"), &json!("1\u{a0}h\u{a0}02")));
    assert_eq!((&b["artists"][0]["name"], &b["titles"][0]["plays"]), (&json!("A"), &json!("20\u{a0}écoutes")));
    assert_eq!(b["titles"][0]["track"], listen(1)["track"]);
    // Le style est cherché en fond, dès que l'écoute arrive.
    let mut style = Value::Null;
    for _ in 0..100 {
        let b: Value = get("?period=2026-12&tz=Europe/Paris").await.unwrap().json().await.unwrap();
        style = b["style"].clone();
        if !style.is_null() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!((&style["title"], &style["styles"][0]["text"]), (&json!("Techno"), &json!("A")));
    let ranked: Value = api.http.get(format!("{}/v1/styles", api.url)).bearer_auth(&pc).send().await.unwrap().json().await.unwrap();
    assert_eq!((&ranked["styles"], &ranked["all"][0], &ranked["all"][1]), (&json!(["Techno"]), &json!("Techno"), &json!("Hard techno")));
    let b: Value = get("?period=2026-11&tz=Europe/Paris").await.unwrap().json().await.unwrap();
    assert_eq!(b["enough"], false);
    // Une demi-heure de radio compte dans le temps du bilan, pas dans les titres ni dans les styles.
    let radio = json!({ "v": 1, "uid": Uuid::new_v4(), "device": "pc", "type": "onair", "at": start + 3 * day, "played": 1800, "track": { "id": "radio:fip", "title": "FIP", "artist": "En direct" } });
    api.sync(&pc, json!({ "events": [radio] })).await;
    let b: Value = get("?period=2026-12&tz=Europe/Paris").await.unwrap().json().await.unwrap();
    assert_eq!((&b["stats"][0][0], &b["stats"][1][0], &b["onair"]["rows"][0]["name"]), (&json!("1\u{a0}h\u{a0}32"), &json!("1"), &json!("FIP")));
    let ranked: Value = api.http.get(format!("{}/v1/styles", api.url)).bearer_auth(&pc).send().await.unwrap().json().await.unwrap();
    assert_eq!(ranked["styles"], json!(["Techno"]));
    let b: Value = get("?period=2026&name=Zo%C3%A9").await.unwrap().json().await.unwrap();
    assert_eq!(b["slides"][0]["title"], "Zoé, voilà ton empreinte 2026");
    assert_eq!(get("/home").await.unwrap().status(), 200);
    let png = get("/card?period=2026&format=square").await.unwrap();
    assert_eq!((png.status().as_u16(), png.headers()["content-type"].to_str().unwrap()), (200, "image/png"));
    assert_eq!(get("/card?period=2025").await.unwrap().status(), 404);
    assert_eq!(get("?period=hier").await.unwrap().status(), 400);
    assert_eq!(api.http.get(format!("{}/v1/bilan?period=2026", api.url)).send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn gouts_par_style() {
    let api = Api::start().await;
    let pc = api.device().await;
    let ask = async |body: Value| {
        let r = api.http.post(format!("{}/v1/tastes", api.url)).bearer_auth(&pc).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json::<Value>().await.unwrap())
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let mut in_car = listen(now);
    in_car["car"] = json!(true);
    api.sync(&pc, json!({ "events": [listen(now - 3_600_000), in_car] })).await;
    for _ in 0..100 {
        let n = ask(json!({ "artists": ["a", "nouveau", "absent \"entre guillemets\""], "when": "now", "car": true, "tz": "Europe/Paris" })).await.1["artists"].clone();
        if n.get("a").is_some() {
            // « Nouveau » n'a jamais été écouté : son style vient de ses étiquettes, celles du plus connu des deux.
            assert_eq!(n["nouveau"], n["a"]);
            assert!(n["a"][0].as_f64().unwrap() > 0.0);
            assert_eq!(n.as_object().unwrap().len(), 2);
            assert_eq!(ask(json!({ "artists": vec!["a"; 1501] })).await.0, 400);
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("le style de l'écoute n'a pas été trouvé");
}

#[tokio::test]
async fn styles_des_titres() {
    let api = Api::start().await;
    let pc = api.device().await;
    let ask = async |tracks: Value| api.http.post(format!("{}/v1/styles", api.url)).bearer_auth(&pc).json(&json!({ "tracks": tracks })).send().await.unwrap();
    let track = |id: &str, artist: &str| json!({ "id": id, "title": "Titre", "artist": artist });
    let got: Value = ask(json!([track("1", "Nouveau feat. Autre"), track("2", "Personne"), track("3", "")])).await.json().await.unwrap();
    assert_eq!(got, json!({ "tracks": { "1": ["Techno"], "2": [], "3": [] } }));
    assert_eq!(ask(json!(vec![track("1", "A"); 1501])).await.status(), 400);
    assert_eq!(api.http.post(format!("{}/v1/styles", api.url)).json(&json!({ "tracks": [] })).send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn dates_de_sortie() {
    let api = Api::start().await;
    let (pc, phone) = (api.device().await, api.device().await);
    let call = async |token: &str, body: Value| {
        let r = api.http.post(format!("{}/v1/released", api.url)).bearer_auth(token).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json::<Value>().await.unwrap())
    };
    assert_eq!(call(&pc, json!({ "ask": ["a"], "found": {} })).await, (200, json!({ "dates": {} })));
    assert_eq!(call(&pc, json!({ "found": { "a": "2014-02-03", "b": "2026-12-12" } })).await.0, 200);
    // La première trouvée reste, et l'autre appareil la reçoit.
    assert_eq!(call(&phone, json!({ "found": { "a": "2020-01-01" }, "ask": ["a", "b", "c"] })).await.1, json!({ "dates": { "a": "2014-02-03", "b": "2026-12-12" } }));
    for bad in [json!({ "found": { "a": "0000-00-00" } }), json!({ "found": { "": "2014-02-03" } }), json!({ "ask": vec!["a"; 1501] })] {
        assert_eq!(call(&pc, bad).await.0, 400);
    }
    assert_eq!(call("faux", json!({})).await.0, 401);
}
