//! Accès à l'API SB'Music v1 (appels bloquants, lancés depuis des threads).

pub mod lyrics;
pub mod models;
pub mod normalize;
pub mod quota;
pub mod released;
pub mod search;

use crate::auth::Auth;
use crate::config;
use models::*;
use normalize as n;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

pub type R<T> = Result<T, ApiError>;

fn enc(s: &str) -> String {
    urlencoding::encode(s).into_owned()
}

fn is_format_error(e: &ApiError) -> bool {
    matches!(e.status, 400 | 404 | 405 | 415 | 422)
}

pub struct Api {
    pub http: reqwest::blocking::Client,
    pub auth: Auth,
    pub quota: quota::Quota,
    add_variant: AtomicIsize,
    pub last_recommendation_error: Mutex<Option<String>>,
    /// La forme de `search::FORMS` qui a donné des titres, -1 tant qu'on ne sait pas.
    form: AtomicIsize,
    learning: Mutex<()>,
    /// Titres reçus de SB'Music depuis le lancement : dit si un échec vient d'une réponse vide.
    pub received: AtomicUsize,
}

impl Api {
    pub fn new(http: reqwest::blocking::Client, auth: Auth) -> Self {
        Api { http, auth, quota: Default::default(), add_variant: AtomicIsize::new(-1), last_recommendation_error: Mutex::new(None), form: AtomicIsize::new(-1), learning: Mutex::new(()), received: AtomicUsize::new(0) }
    }

    /// Appel authentifié. 401 : rafraîchit puis réessaie ; 429 : attend Retry-After puis réessaie.
    pub fn call(&self, path: &str, method: &str, body: Option<&Value>) -> R<Value> {
        self.call_inner(path, method, body, true, method != "GET")
    }

    fn call_inner(&self, path: &str, method: &str, body: Option<&Value>, retry: bool, urgent: bool) -> R<Value> {
        let token = self.auth.access_token().ok_or(ApiError { status: 401, message: "Non connecté".into() })?;
        // Un appui (aimer, ajouter…) n'attend pas derrière les pages.
        self.quota.wait(urgent, &|| true);
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
        let mut req = self.http.request(m, format!("{}{}", config::API_BASE, path)).header("Accept", "application/json").bearer_auth(&token);
        if method != "GET" {
            req = match body {
                Some(b) => req.json(b),
                None => req.header("Content-Length", "0"),
            };
        }
        let res = req.send().map_err(|e| {
            crate::outage::report();
            ApiError { status: 0, message: format!("Erreur réseau : {e}") }
        })?;
        let code = res.status().as_u16();
        crate::outage::seen(code);
        let retry_after = res.headers().get("Retry-After").and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u64>().ok());
        let text = res.text().unwrap_or_default();
        if code == 401 && retry && self.auth.refresh(&token).is_some() {
            return self.call_inner(path, method, body, false, urgent);
        }
        if code == 429 && retry {
            self.quota.refused(retry_after);
            return self.call_inner(path, method, body, false, urgent);
        }
        let parsed: Value = if text.trim().is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::Null) };
        if !(200..300).contains(&code) {
            let field = |k: &str| parsed.get(k).and_then(|v| v.as_str()).map(str::to_string);
            let mut parts: Vec<String> = vec![];
            if let Some(e) = field("error") {
                parts.push(e);
            }
            if let Some(d) = field("error_description").or_else(|| field("message")).or_else(|| field("detail")) {
                if !parts.contains(&d) {
                    parts.push(d);
                }
            }
            let msg = if parts.is_empty() { text.chars().take(200).collect::<String>() } else { parts.join(" : ") };
            let msg = if msg.trim().is_empty() { format!("Erreur {code}") } else { msg };
            let short = path.split('?').next().unwrap_or(path);
            return Err(ApiError { status: code, message: format!("{msg}\n({method} {short} → HTTP {code})") });
        }
        Ok(parsed)
    }

    fn get(&self, path: &str) -> R<Value> {
        self.call(path, "GET", None)
    }

    /* ---------- Recherche & catalogue ---------- */

    pub fn search(&self, q: &str, limit: u32) -> R<SearchResults> {
        let base = format!("/search?q={}&limit={limit}", enc(q));
        let mut r = n::search_results(&self.get(&format!("{base}&type=track,artist,album"))?);
        if r.is_empty() {
            let mut all = SearchResults::default();
            for t in ["track", "artist", "album"] {
                if let Ok(v) = self.get(&format!("{base}&type={t}")) {
                    let s = n::search_results(&v);
                    all.tracks.extend(s.tracks);
                    all.artists.extend(s.artists);
                    all.albums.extend(s.albums);
                }
            }
            dedup_by(&mut all.tracks, |t| t.id.clone());
            dedup_by(&mut all.artists, |a| a.id.clone());
            dedup_by(&mut all.albums, |a| a.id.clone());
            r = all;
        }
        if r.is_empty() {
            if let Ok(v) = self.get(&base) {
                r = n::search_results(&v);
            }
        }
        Ok(r)
    }

    fn album_by_id(&self, id: &str) -> R<AlbumPage> {
        let e = enc(id);
        let (a, t) = std::thread::scope(|s| {
            let t = s.spawn(|| self.all_pages(&format!("/albums/{e}/tracks"), &["tracks"], None).ok().map(Value::Array));
            (self.get(&format!("/albums/{e}")), t.join().ok().flatten())
        });
        let a = a?;
        let inner = n::unwrap(&a, "album");
        let mut info = n::album(inner);
        if info.id.is_empty() {
            info.id = id.to_string();
        }
        let mut list = t.map(|t| n::items(&t, &["tracks"])).unwrap_or_default();
        if list.is_empty() {
            list = inner.get("tracks").map(|v| n::items(v, &["tracks"])).unwrap_or_default();
        }
        let list: Vec<Track> = list.iter().map(n::track).collect();
        if info.title == n::UNNAMED_ALBUM {
            if let Some(name) = list.iter().find_map(|t| t.album.clone()) {
                info.title = name;
            }
        }
        let tracks = list
            .into_iter()
            .map(|mut t| {
                t.album.get_or_insert_with(|| info.title.clone());
                t.album_id.get_or_insert_with(|| info.id.clone());
                if t.thumbnail.is_none() {
                    t.thumbnail = info.image.clone();
                }
                t
            })
            .collect();
        Ok(AlbumPage { album: info, tracks })
    }

    /// Page album ; si l'id est en fait un titre (404), ouvre son album ou le titre seul.
    pub fn album(&self, id: &str) -> R<AlbumPage> {
        if let Some((artist, title)) = crate::home_rows::release_of(id) {
            return self.release_album(artist, title);
        }
        match self.album_by_id(id) {
            Ok(p) => Ok(p),
            Err(e) if e.status == 404 => {
                let Ok(tj) = self.get(&format!("/tracks/{}", enc(id))) else { return Err(e) };
                let mut t = n::track(n::unwrap(&tj, "track"));
                if t.id.is_empty() {
                    t.id = id.to_string();
                }
                if let Some(aid) = t.album_id.clone().filter(|a| a != id) {
                    if let Ok(p) = self.album_by_id(&aid) {
                        return Ok(p);
                    }
                }
                // Titre sans id d'album : on rassemble les titres du même album par la recherche.
                let tracks = self.album_tracks_by_name(&t);
                let album = Album { id: id.into(), title: t.album.clone().unwrap_or_else(|| t.title.clone()), artist: Some(t.artist.clone()), image: t.thumbnail.clone(), ..Default::default() };
                Ok(AlbumPage { album, tracks })
            }
            Err(e) => Err(e),
        }
    }

    /// Page d'un artiste, titres du plus au moins populaire.
    pub fn artist(&self, id: &str) -> R<ArtistPage> {
        let mut page = self.artist_unsorted(id)?;
        page.top_tracks = search::by_popularity(page.top_tracks, &self.popular_titles(&page.artist.name));
        Ok(page)
    }

    fn artist_unsorted(&self, id: &str) -> R<ArtistPage> {
        if let Some(name) = id.strip_prefix("name:") {
            return self.artist_by_name(&clean_artist_name(name));
        }
        let e = enc(id);
        std::thread::scope(|s| {
            let top = s.spawn(|| self.get(&format!("/artists/{e}/top-tracks")).ok());
            let albums = s.spawn(|| self.get(&format!("/artists/{e}/albums")).ok());
            let related = s.spawn(|| self.related_artists(id).ok());
            let a = self.get(&format!("/artists/{e}"))?;
            let mut artist = n::artist(n::unwrap(&a, "artist"));
            if artist.id.is_empty() {
                artist.id = id.into();
            }
            Ok(ArtistPage {
                artist,
                top_tracks: top.join().ok().flatten().map(|v| n::items(&v, &["tracks"]).iter().map(n::track).collect()).unwrap_or_default(),
                albums: albums.join().ok().flatten().map(|v| n::items(&v, &["albums"]).iter().map(n::album).collect()).unwrap_or_default(),
                related: related.join().ok().flatten().unwrap_or_default().into_iter().filter(|a| !a.id.is_empty() && a.id != id).collect(),
            })
        })
    }

    pub fn new_releases(&self) -> R<Vec<Album>> {
        Ok(n::items(&self.get("/browse/new-releases")?, &["albums"]).iter().map(n::album).collect())
    }

    /* ---------- Bibliothèque ---------- */

    pub fn me(&self) -> R<User> {
        Ok(n::user(&self.get("/me")?))
    }

    /// Toutes les pages d'une liste (SB'Music renvoie 20 éléments par défaut).
    /// Suit `next` quand il est donné, sinon avance l'offset du nombre reçu (l'API peut plafonner
    /// `limit`) ; s'arrête sur `total`, une page vide ou une page sans rien de nouveau.
    /// `first` : première page déjà reçue (ex. titres inclus dans /playlists/:id).
    pub(super) fn all_pages(&self, path: &str, keys: &[&str], first: Option<Value>) -> R<Vec<Value>> {
        let sep = if path.contains('?') { '&' } else { '?' };
        let mut with_limit = true;
        let first = match first {
            Some(v) => v,
            None => match self.get(&format!("{path}{sep}limit=50")) {
                Ok(v) => v,
                Err(e) if matches!(e.status, 400 | 422) => {
                    with_limit = false;
                    self.get(path)?
                }
                Err(e) => return Err(e),
            },
        };
        let key_of = |v: &Value| -> String {
            let part = |k: &str| v.get(k).filter(|x| x.is_object());
            // Un titre peut contenir son album : c'est alors son propre id qui compte.
            let own = || v.get("id").filter(|x| !x.is_null()).map(|_| v);
            let inner = part("track").or_else(own).or_else(|| ["album", "artist", "playlist"].into_iter().find_map(part)).unwrap_or(v);
            match inner.get("id") {
                Some(Value::String(s)) => s.clone(),
                Some(x) => x.to_string(),
                None => v.to_string(),
            }
        };
        // (total, lien suivant, « next » présent mais vide = dernière page)
        let meta = |v: &Value| -> (Option<usize>, Option<String>, bool) {
            let holder = keys.iter().find_map(|k| v.get(*k).filter(|x| x.is_object())).unwrap_or(v);
            let total = holder.get("total").or_else(|| v.get("total")).and_then(|t| t.as_u64()).map(|t| t as usize);
            let raw = holder.get("next").or_else(|| v.get("next"));
            let next = raw.and_then(|t| t.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
            let last = raw.is_some() && next.is_none();
            (total, next, last)
        };
        let mut seen = std::collections::HashSet::new();
        let mut all: Vec<Value> = Vec::new();
        let mut page = first;
        for _ in 0..200 {
            let items = n::items(&page, keys);
            let got = items.len();
            let mut fresh = 0;
            for it in items {
                if seen.insert(key_of(&it)) {
                    all.push(it);
                    fresh += 1;
                }
            }
            let (total, next, last) = meta(&page);
            // Sans total ni lien, une page de moins de 20 éléments est la dernière (même règle qu'Android).
            let short = total.is_none() && next.is_none() && got < 20;
            if got == 0 || fresh == 0 || last || short || total.is_some_and(|t| all.len() >= t) {
                break;
            }
            let url = match next {
                Some(n) => n.strip_prefix(config::API_BASE).map(str::to_string).unwrap_or(n),
                None if with_limit => format!("{path}{sep}limit=50&offset={}", all.len()),
                None => format!("{path}{sep}offset={}", all.len()),
            };
            page = match self.get(&url) {
                Ok(v) => v,
                Err(_) => break, // on garde ce qu'on a déjà
            };
        }
        Ok(all)
    }

    pub fn liked_tracks(&self) -> R<Vec<Track>> {
        Ok(self.hydrate(self.all_pages("/me/tracks", &["tracks"], None)?.iter().map(n::track).collect()))
    }

    /// Complète les titres qui n'ont qu'un id (GET /tracks?ids=, puis /tracks/:id).
    pub fn hydrate(&self, list: Vec<Track>) -> Vec<Track> {
        let mut missing: Vec<String> =
            list.iter().filter(|t| !t.id.is_empty() && t.title == n::UNTITLED && t.artist.is_empty()).map(|t| t.id.clone()).collect();
        missing.dedup();
        if missing.is_empty() {
            return list;
        }
        let mut found = std::collections::HashMap::new();
        for chunk in missing.chunks(50) {
            let ids = chunk.iter().map(|i| enc(i)).collect::<Vec<_>>().join(",");
            if let Ok(v) = self.get(&format!("/tracks?ids={ids}")) {
                for t in n::items(&v, &["tracks"]).iter().map(n::track).filter(|t| t.title != n::UNTITLED) {
                    found.insert(t.id.clone(), t);
                }
            }
        }
        let rest: Vec<String> = missing.into_iter().filter(|i| !found.contains_key(i)).take(30).collect();
        let more: Vec<(String, Option<Track>)> = std::thread::scope(|s| {
            let hs: Vec<_> = rest
                .iter()
                .map(|id| {
                    let id = id.clone();
                    s.spawn(move || {
                        let t = self.get(&format!("/tracks/{}", enc(&id))).ok().map(|v| n::track(n::unwrap(&v, "track")));
                        (id, t)
                    })
                })
                .collect();
            hs.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        for (id, t) in more {
            if let Some(t) = t.filter(|t| t.title != n::UNTITLED) {
                found.insert(id, t);
            }
        }
        list.into_iter()
            .map(|t| match found.get(&t.id) {
                Some(f) => Track { id: t.id.clone(), ..f.clone() },
                None => t,
            })
            .collect()
    }

    /// Écoutes récentes : historique local complété par l'API.
    pub fn recently_played(&self, local: Vec<Track>) -> Vec<Track> {
        let remote = self
            .get("/me/player/recently-played?limit=50")
            .map(|v| n::items(&v, &["tracks"]).iter().map(n::track).filter(|t| !t.id.is_empty()).collect::<Vec<_>>())
            .unwrap_or_default();
        let mut all = local;
        all.extend(remote);
        dedup_by(&mut all, |t| t.id.clone());
        self.hydrate(all)
    }

    fn first_working(&self, variants: Vec<Box<dyn Fn() -> R<()> + '_>>) -> R<()> {
        let mut first: Option<ApiError> = None;
        for v in variants {
            match v() {
                Ok(()) => return Ok(()),
                Err(e) if is_format_error(&e) => {
                    first.get_or_insert(e);
                }
                Err(e) => return Err(e),
            }
        }
        Err(first.unwrap_or(ApiError { status: 400, message: "invalid_request".into() }))
    }

    pub fn set_liked(&self, ids: &[String], like: bool) -> R<()> {
        let m = if like { "PUT" } else { "DELETE" };
        let q = ids.iter().map(|i| enc(i)).collect::<Vec<_>>().join(",");
        let body = json!({ "ids": ids });
        self.first_working(vec![
            Box::new(|| self.call(&format!("/me/tracks?ids={q}"), m, Some(&body)).map(|_| ())),
            Box::new(|| self.call(&format!("/me/tracks?ids={q}"), m, None).map(|_| ())),
            Box::new(|| self.call("/me/tracks", m, Some(&body)).map(|_| ())),
            Box::new(|| {
                for id in ids {
                    self.call(&format!("/me/tracks/{}", enc(id)), m, None)?;
                }
                Ok(())
            }),
        ])
    }

    pub fn are_liked(&self, ids: &[String]) -> R<Vec<bool>> {
        let q = ids.iter().map(|i| enc(i)).collect::<Vec<_>>().join(",");
        Ok(n::booleans(&self.get(&format!("/me/tracks/contains?ids={q}"))?, ids))
    }

    pub fn saved_albums(&self) -> R<Vec<Album>> {
        Ok(self.all_pages("/me/albums", &["albums"], None)?.iter().map(|v| n::album(v.get("album").unwrap_or(v))).collect())
    }

    pub fn set_album_saved(&self, id: &str, save: bool) -> R<()> {
        let m = if save { "PUT" } else { "DELETE" };
        let e = enc(id);
        let body = json!({ "ids": [id] });
        self.first_working(vec![
            Box::new(|| self.call(&format!("/me/albums?ids={e}"), m, Some(&body)).map(|_| ())),
            Box::new(|| self.call(&format!("/me/albums?ids={e}"), m, None).map(|_| ())),
            Box::new(|| self.call("/me/albums", m, Some(&body)).map(|_| ())),
            Box::new(|| self.call(&format!("/me/albums/{e}"), m, None).map(|_| ())),
        ])
    }

    /// Artistes suivis : ceux de SB'Music, plus ceux suivis par leur nom (gardés dans l'app).
    pub fn followed_artists(&self) -> R<Vec<Artist>> {
        let mut list = followed_names();
        match self.all_pages("/me/following?type=artist", &["artists"], None) {
            Ok(v) => list.extend(v.iter().map(|v| n::artist(v.get("artist").unwrap_or(v)))),
            Err(e) if list.is_empty() => return Err(e),
            Err(_) => {}
        }
        Ok(list)
    }

    /// Photo d'un artiste que SB'Music ne connaît que par son nom : catalogue public Deezer
    /// (sans compte), seulement si le nom correspond exactement.
    pub fn artist_photo_by_name(&self, name: &str) -> Option<String> {
        let url = format!("https://api.deezer.com/search/artist?q={}&limit=5", enc(name));
        let v: Value = self.http.get(url).timeout(std::time::Duration::from_secs(6)).send().ok()?.json().ok()?;
        let me = name.trim().to_lowercase();
        v.get("data")?.as_array()?.iter()
            .find(|a| a.get("name").and_then(|x| x.as_str()).is_some_and(|x| x.trim().to_lowercase() == me))
            .and_then(|a| a.get("picture_xl").or_else(|| a.get("picture_big")))
            .and_then(|x| x.as_str())
            .filter(|u| !u.is_empty() && !u.contains("/artist//"))
            .map(str::to_string)
    }

    /// Suivre / ne plus suivre un artiste (scope user-follow-modify).
    pub fn set_following(&self, id: &str, on: bool) -> R<()> {
        if let Some(name) = id.strip_prefix("name:") {
            set_followed_name(name, None, on);
            crate::reco::log::follow(name, on);
            return Ok(());
        }
        let method = if on { "PUT" } else { "DELETE" };
        let e = enc(id);
        match self.call(&format!("/me/following?type=artist&ids={e}"), method, None) {
            Ok(_) => Ok(()),
            Err(x) if matches!(x.status, 400 | 404 | 405 | 415 | 422) => {
                self.call("/me/following?type=artist", method, Some(&serde_json::json!({ "ids": [id] }))).map(|_| ())
            }
            Err(x) => Err(x),
        }
    }

    /* ---------- Playlists ---------- */

    /// Toutes les playlists, page par page (50 à la fois) ; repli sans paramètres si refusé.
    pub fn my_playlists(&self) -> R<Vec<Playlist>> {
        let hidden = hidden_playlists();
        let mut all: Vec<Playlist> = self.all_pages("/me/playlists", &["playlists"], None)?.iter().map(n::playlist).collect();
        dedup_by(&mut all, |p| p.id.clone());
        all.retain(|p| !hidden.contains(&p.id));
        Ok(all)
    }

    /// Page d'un artiste connu seulement par son nom (SB'Music ne donne pas d'id d'artiste) :
    /// ses titres et albums trouvés par la recherche, les artistes avec qui il chante.
    pub fn artist_by_name(&self, name: &str) -> R<ArtistPage> {
        let norm = |s: &str| s.trim().to_lowercase();
        let me = norm(name);
        let r = self.search(name, 50)?;
        // Un vrai artiste du même nom : on prend sa page.
        if let Some(a) = r.artists.iter().find(|a| norm(&a.name) == me && !a.id.is_empty()) {
            if let Ok(p) = self.artist_unsorted(&a.id) {
                return Ok(p);
            }
        }
        let has_me = |artist: &str| split_artists(artist).iter().any(|n| norm(n) == me);
        let mut tracks: Vec<Track> = r.tracks.iter().filter(|t| has_me(&t.artist)).cloned().collect();
        dedup_by(&mut tracks, |t| t.id.clone());
        let mut albums: Vec<Album> = r.albums.iter().filter(|a| a.artist.as_deref().is_some_and(has_me)).cloned().collect();
        for t in &tracks {
            // Sans id d'album, l'id du titre suffit : `album` retrouve l'album à partir de lui.
            let aid = t.album_id.as_deref().filter(|s| !s.is_empty()).unwrap_or(&t.id);
            if let Some(title) = t.album.as_deref().filter(|s| !s.trim().is_empty()) {
                albums.push(Album { id: aid.to_string(), title: title.to_string(), artist: Some(name.to_string()), image: t.thumbnail.clone(), ..Default::default() });
            }
        }
        dedup_by(&mut albums, |a| a.id.clone());
        dedup_by(&mut albums, |a| search::fold(&a.title));
        let mut related: Vec<Artist> = Vec::new();
        for t in &tracks {
            for n in split_artists(&t.artist) {
                if norm(&n) != me && !related.iter().any(|a| norm(&a.name) == norm(&n)) {
                    related.push(Artist { id: format!("name:{n}"), name: n, image: None });
                }
            }
        }
        // Photo : un vrai artiste homonyme, sinon le catalogue public, sinon la pochette d'un de ses titres.
        let image = r.artists.iter().find(|a| norm(&a.name) == me).and_then(|a| a.image.clone())
            .or_else(|| self.artist_photo_by_name(name))
            .or_else(|| tracks.iter().filter(|t| norm(&t.artist) == me).find_map(|t| t.thumbnail.clone()))
            .or_else(|| tracks.iter().find_map(|t| t.thumbnail.clone()))
            .or_else(|| albums.iter().find_map(|a| a.image.clone()));
        if image.is_some() {
            set_followed_image(name, image.as_deref());
        }
        Ok(ArtistPage { artist: Artist { id: format!("name:{name}"), name: name.to_string(), image }, top_tracks: tracks, albums, related })
    }

    /// Retrouve l'artiste d'un titre qui n'a pas d'id d'artiste (même ordre que l'app Android) :
    /// 1) /tracks/:id puis /albums/:id ; 2) recherche (nom exact, ou un de ses titres) ;
    /// 3) /artists/<nom>. En cas d'échec, renvoie les réponses brutes (copiables).
    pub fn find_artist(&self, t: &Track) -> Result<Artist, String> {
        let log: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
        let norm = |s: &str| s.trim().to_lowercase();
        let artist_id_in = |v: &Value| -> Option<String> {
            let o = n::unwrap(v, "track");
            let o = if o.is_object() { o } else { v };
            let pick = |x: Option<&Value>| x.and_then(|x| match x {
                Value::String(s) if !s.is_empty() => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            });
            pick(o.get("artist").and_then(|a| a.get("id")))
                .or_else(|| pick(o.get("artist_id")))
                .or_else(|| pick(o.get("artistId")))
                .or_else(|| pick(o.get("artists").and_then(|a| a.get(0)).and_then(|a| a.get("id"))))
        };
        let raw = |path: &str| -> Option<Value> {
            match self.get(path) {
                Ok(v) => {
                    let txt = v.to_string();
                    log.borrow_mut().push(format!("GET {path}\n{}", &txt[..txt.len().min(1500)]));
                    Some(v)
                }
                Err(e) => {
                    log.borrow_mut().push(format!("GET {path}\nErreur {} : {}", e.status, e.message));
                    None
                }
            }
        };
        let found = |id: String| Artist { id, name: t.artist.clone(), image: None };
        // 1) Le titre lui-même, puis son album.
        if !t.id.is_empty() {
            if let Some(id) = raw(&format!("/tracks/{}", enc(&t.id))).as_ref().and_then(&artist_id_in) {
                return Ok(found(id));
            }
        }
        if let Some(al) = t.album_id.as_deref().filter(|s| !s.is_empty()) {
            if let Some(v) = raw(&format!("/albums/{}", enc(al))) {
                let o = n::unwrap(&v, "album");
                if let Some(id) = artist_id_in(o) {
                    return Ok(found(id));
                }
            }
        }
        // 2) Recherche : nom complet puis premier nom (avant « , », « & », « feat », « ft », « x »).
        let mut names = vec![t.artist.trim().to_string()];
        let lower = t.artist.to_lowercase();
        let mut first = lower.as_str();
        for sep in [",", "&", " feat.", " feat ", "(feat", " ft.", " ft ", " x "] {
            if let Some(i) = first.find(sep) {
                first = &first[..i];
            }
        }
        let first = first.trim();
        if !first.is_empty() && first != lower.trim() {
            names.push(first.to_string());
        }
        for q in &names {
            match self.search(q, 20) {
                Ok(r) => {
                    log.borrow_mut().push(format!("Recherche « {q} » : {} artistes, {} titres", r.artists.len(), r.tracks.len()));
                    if let Some(a) = r.artists.iter().find(|a| norm(&a.name) == norm(q) && !a.id.is_empty()) {
                        return Ok(a.clone());
                    }
                    let mine: Vec<&Track> = r.tracks.iter().filter(|x| norm(&x.artist).starts_with(&norm(q))).collect();
                    if let Some(x) = mine.iter().find(|x| x.artist_id.as_deref().is_some_and(|s| !s.is_empty())) {
                        return Ok(Artist { id: x.artist_id.clone().unwrap_or_default(), name: q.clone(), image: None });
                    }
                    for x in mine.iter().take(3) {
                        if let Some(id) = raw(&format!("/tracks/{}", enc(&x.id))).as_ref().and_then(&artist_id_in) {
                            return Ok(Artist { id, name: q.clone(), image: None });
                        }
                    }
                }
                Err(e) => log.borrow_mut().push(format!("Recherche « {q} » : erreur {} : {}", e.status, e.message)),
            }
        }
        // 3) Dernier recours : le nom comme identifiant.
        for q in &names {
            if let Some(v) = raw(&format!("/artists/{}", enc(q))) {
                let a = n::artist(n::unwrap(&v, "artist"));
                if !a.id.is_empty() {
                    return Ok(a);
                }
            }
        }
        Err(format!("Artiste introuvable : « {} » (titre {})\n\n{}", t.artist, t.id, log.borrow().join("\n\n")))
    }

    pub fn playlist(&self, id: &str) -> R<PlaylistPage> {
        let res = self.get(&format!("/playlists/{}", enc(id)))?;
        let p = n::unwrap(&res, "playlist");
        let mut list = p.get("tracks").map(|t| n::items(t, &["tracks"])).unwrap_or_default();
        if list.is_empty() {
            list = n::items(&res, &["tracks"]);
        }
        // Les titres inclus ne sont qu'une première page : on demande la suite à /playlists/:id/tracks.
        let embedded_total = p.get("tracks").and_then(|t| t.get("total")).or_else(|| p.get("total_tracks")).or_else(|| p.get("track_count")).and_then(|t| t.as_u64());
        if list.len() >= 20 && embedded_total.is_none_or(|t| (t as usize) > list.len()) {
            let path = format!("/playlists/{}/tracks", enc(id));
            let first = serde_json::json!({ "tracks": list.clone(), "total": embedded_total });
            if let Ok(more) = self.all_pages(&path, &["tracks"], Some(first)) {
                if more.len() > list.len() {
                    list = more;
                }
            }
        }
        let mut pl = n::playlist(p);
        if pl.id.is_empty() {
            pl.id = id.into();
        }
        Ok(PlaylistPage { playlist: pl, tracks: self.hydrate(list.iter().map(n::track).collect()) })
    }

    pub fn create_playlist(&self, name: &str) -> R<Playlist> {
        let res = self.call("/me/playlists", "POST", Some(&json!({ "name": name, "public": false })))?;
        let mut p = n::playlist(n::unwrap(&res, "playlist"));
        if p.name == "Playlist" {
            p.name = name.into();
        }
        Ok(p)
    }

    pub fn rename_playlist(&self, id: &str, name: &str) -> R<()> {
        self.call(&format!("/playlists/{}", enc(id)), "PUT", Some(&json!({ "name": name }))).map(|_| ())
    }

    /// Ajoute des titres (corps non documenté : on essaie plusieurs formats, on retient celui qui marche).
    pub fn add_to_playlist(&self, id: &str, track_ids: &[String]) -> R<()> {
        let path = format!("/playlists/{}/tracks", enc(id));
        let p = path.as_str();
        let each = |f: &dyn Fn(&str) -> R<Value>| -> R<()> {
            for t in track_ids {
                f(t)?;
            }
            Ok(())
        };
        let q = track_ids.iter().map(|i| enc(i)).collect::<Vec<_>>().join(",");
        let variants: Vec<Box<dyn Fn() -> R<()> + '_>> = vec![
            Box::new(|| self.call(p, "POST", Some(&json!({ "ids": track_ids }))).map(|_| ())),
            Box::new(|| each(&|t| self.call(p, "POST", Some(&json!({ "trackId": t }))))),
            Box::new(|| each(&|t| self.call(p, "POST", Some(&json!({ "track_id": t }))))),
            Box::new(|| self.call(p, "POST", Some(&json!({ "trackIds": track_ids }))).map(|_| ())),
            Box::new(|| self.call(p, "POST", Some(&json!({ "track_ids": track_ids }))).map(|_| ())),
            Box::new(|| self.call(p, "POST", Some(&json!({ "tracks": track_ids }))).map(|_| ())),
            Box::new(|| {
                let objs: Vec<Value> = track_ids.iter().map(|t| json!({ "id": t })).collect();
                self.call(p, "POST", Some(&json!({ "tracks": objs }))).map(|_| ())
            }),
            Box::new(|| each(&|t| self.call(p, "POST", Some(&json!({ "id": t }))))),
            Box::new(|| {
                let uris: Vec<String> = track_ids.iter().map(|t| format!("sbmusic:track:{t}")).collect();
                self.call(p, "POST", Some(&json!({ "uris": uris }))).map(|_| ())
            }),
            Box::new(|| self.call(&format!("{p}?ids={q}"), "POST", None).map(|_| ())),
            Box::new(|| each(&|t| self.call(&format!("{p}/{}", enc(t)), "POST", None))),
            Box::new(|| each(&|t| self.call(&format!("{p}/{}", enc(t)), "PUT", None))),
        ];
        let known = self.add_variant.load(Ordering::Relaxed);
        let mut order: Vec<usize> = (0..variants.len()).collect();
        if known >= 0 {
            order.retain(|i| *i as isize != known);
            order.insert(0, known as usize);
        }
        let mut first: Option<ApiError> = None;
        for i in order {
            match variants[i]() {
                Ok(()) => {
                    self.add_variant.store(i as isize, Ordering::Relaxed);
                    return Ok(());
                }
                Err(e) if is_format_error(&e) => {
                    first.get_or_insert(e);
                }
                Err(e) => return Err(e),
            }
        }
        Err(first.unwrap_or(ApiError { status: 400, message: "invalid_request".into() }))
    }

    /// Supprime une playlist. Aucune route n'est documentée : on essaie les plus probables.
    /// Renvoie `true` si SB'Music l'a supprimée, `false` si elle a seulement été vidée et
    /// masquée dans l'app.
    pub fn delete_playlist(&self, id: &str) -> R<bool> {
        let e = enc(id);
        let ids = serde_json::json!({ "ids": [id] });
        let tries: [(String, Option<&Value>); 5] = [
            (format!("/playlists/{e}"), None),
            (format!("/me/playlists/{e}"), None),
            (format!("/me/playlists?ids={e}"), None),
            ("/me/playlists".to_string(), Some(&ids)),
            (format!("/playlists/{e}/followers"), None),
        ];
        let mut deleted = false;
        for (route, body) in tries {
            match self.call(&route, "DELETE", body) {
                Ok(_) => {
                    deleted = true;
                    break;
                }
                Err(x) if x.status == 401 || x.status == 429 || (x.status >= 500 && x.status != 501) => return Err(x),
                Err(_) => {}
            }
        }
        if !deleted {
            let _ = self.call(&format!("/playlists/{e}/tracks"), "PUT", Some(&serde_json::json!({ "ids": [] })));
        }
        hide_playlist(id, true);
        crate::reco::log::hide(id);
        Ok(deleted)
    }

    pub fn remove_from_playlist(&self, id: &str, track_id: &str) -> R<()> {
        self.call(&format!("/playlists/{}/tracks/{}", enc(id), enc(track_id)), "DELETE", None).map(|_| ())
    }

    pub fn search_playlists(&self, q: &str, mine: &[Playlist]) -> Vec<Playlist> {
        let mut out: Vec<Playlist> = mine.iter().filter(|p| search::matches(&p.name, q)).cloned().collect();
        if let Ok(v) = self.get(&format!("/search?q={}&type=playlist&limit=20", enc(q))) {
            let hidden = hidden_playlists();
            out.extend(n::items(n::unwrap(&v, "playlists"), &["playlists"]).iter().map(n::playlist).filter(|p| !p.id.is_empty() && !hidden.contains(&p.id)));
        }
        dedup_by(&mut out, |p| p.id.clone());
        out
    }

    /* ---------- Découverte ---------- */

    pub fn top_tracks(&self) -> R<Vec<Track>> {
        Ok(self.hydrate(n::items(&self.get("/me/top/tracks")?, &["tracks"]).iter().map(n::track).collect()))
    }

    pub fn top_artists(&self) -> R<Vec<Artist>> {
        Ok(n::items(&self.get("/me/top/artists")?, &["artists"]).iter().map(n::artist).collect())
    }

    pub fn related_artists(&self, id: &str) -> R<Vec<Artist>> {
        Ok(n::items(&self.get(&format!("/artists/{}/related-artists", enc(id)))?, &["artists"]).iter().map(n::artist).collect())
    }

    pub fn artist_top_tracks(&self, id: &str) -> R<Vec<Track>> {
        let l = n::items(&self.get(&format!("/artists/{}/top-tracks", enc(id)))?, &["tracks"]).iter().map(n::track).collect();
        Ok(self.hydrate(l).into_iter().filter(|t| !t.id.is_empty()).collect())
    }

    pub fn recommendations(&self, seed_tracks: &[String], seed_artists: &[String], limit: u32) -> Vec<Track> {
        let mut params = vec![];
        if !seed_tracks.is_empty() {
            params.push(format!("seed_tracks={}", seed_tracks.iter().take(3).map(|s| enc(s)).collect::<Vec<_>>().join(",")));
        }
        if !seed_artists.is_empty() {
            params.push(format!("seed_artists={}", seed_artists.iter().take(2).map(|s| enc(s)).collect::<Vec<_>>().join(",")));
        }
        params.push(format!("limit={limit}"));
        let parse = |v: Value| {
            let no = disliked();
            let mut l: Vec<Track> = n::items(&v, &["tracks", "recommendations"]).iter().map(n::track).filter(|t| !t.id.is_empty() && !no.contains(&t.id)).collect();
            dedup_by(&mut l, |t| t.id.clone());
            l
        };
        let with = self.get(&format!("/recommendations?{}", params.join("&"))).map(parse);
        if let Ok(l) = &with {
            if !l.is_empty() {
                return self.hydrate(l.clone());
            }
        }
        let plain = self.get(&format!("/recommendations?limit={limit}")).map(parse);
        if let Ok(l) = &plain {
            if !l.is_empty() {
                return self.hydrate(l.clone());
            }
        }
        *self.last_recommendation_error.lock().unwrap() =
            Some(with.err().or(plain.err()).map(|e| e.message).unwrap_or_else(|| "réponse vide".into()));
        vec![]
    }

    pub fn stream_url(track_id: &str) -> String {
        format!("{}/streams/{}", config::API_BASE, enc(track_id))
    }
}

pub fn dedup_by<T, K: std::hash::Hash + Eq>(v: &mut Vec<T>, key: impl Fn(&T) -> K) {
    let mut seen = std::collections::HashSet::new();
    v.retain(|x| seen.insert(key(x)));
}

/// Playlists retirées de l'app quand SB'Music ne permet pas de les supprimer.
/// Titres « Je n'aime pas » (pas de route SB'Music connue : gardés en local).
/// Exclus du mix du jour et des recommandations, laissés dans les playlists et albums.
pub fn disliked() -> std::collections::HashSet<String> {
    crate::store::settings()
        .get("disliked")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

pub fn is_disliked(id: &str) -> bool {
    crate::store::settings()
        .get("disliked")
        .and_then(|v| v.as_array())
        .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(id)))
}

pub fn set_disliked(id: &str, on: bool) {
    let mut list: Vec<String> = crate::store::settings()
        .get("disliked")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    list.retain(|x| x != id);
    if on {
        list.push(id.to_string());
    }
    crate::store::settings().set("disliked", list);
}

pub fn hidden_playlists() -> Vec<String> {
    crate::store::settings()
        .get("hidden_playlists")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// Évite que la synchro et l'interface s'écrasent en modifiant ces listes au même moment.
static LISTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn hide_playlist(id: &str, on: bool) {
    let _g = LISTS.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = hidden_playlists();
    list.retain(|x| x != id);
    if on {
        list.push(id.to_string());
    }
    crate::store::settings().set("hidden_playlists", list);
}

/// Artistes suivis par leur nom (SB'Music n'a pas d'id pour eux) : [{name, image}].
pub fn followed_names() -> Vec<Artist> {
    crate::store::settings()
        .get("followed_names")
        .and_then(|v| v.as_array())
        .map(|a| {
            let mut seen = std::collections::HashSet::new();
            a.iter().filter_map(|x| {
                let name = clean_artist_name(x.get("name")?.as_str()?);
                if name.is_empty() || !seen.insert(name.to_lowercase()) {
                    return None;
                }
                let image = x.get("image").and_then(|i| i.as_str()).map(str::to_string);
                Some(Artist { id: format!("name:{name}"), name, image })
            }).collect()
        })
        .unwrap_or_default()
}

pub fn set_followed_name(name: &str, image: Option<&str>, on: bool) {
    let _g = LISTS.lock().unwrap_or_else(|e| e.into_inner());
    let name = &clean_artist_name(name);
    let mut list = followed_names();
    let key = name.trim().to_lowercase();
    let old_image = list.iter().find(|a| a.name.to_lowercase() == key).and_then(|a| a.image.clone());
    list.retain(|a| a.name.to_lowercase() != key);
    if on {
        list.insert(0, Artist { id: format!("name:{name}"), name: name.to_string(), image: image.map(str::to_string).or(old_image) });
    }
    let v: Vec<Value> = list.iter().map(|a| serde_json::json!({ "name": a.name, "image": a.image })).collect();
    crate::store::settings().set("followed_names", v);
}

/// Garde la photo d'un artiste suivi par son nom à jour (pour la bibliothèque).
fn set_followed_image(name: &str, image: Option<&str>) {
    let key = name.trim().to_lowercase();
    if followed_names().iter().any(|a| a.name.to_lowercase() == key && a.image.as_deref() != image) {
        set_followed_name(name, image, true);
    }
}

/// Sépare « A & B », « A, B », « A feat. B », « A ft B », « A x B » en noms d'artistes.
pub fn split_artists(s: &str) -> Vec<String> {
    let mut parts = vec![s.to_string()];
    for sep in [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " & ", ", ", " x ", " X ", " Feat. ", " Feat ", " Ft. ", " Ft ", "(feat. ", "(feat ", " avec "] {
        parts = parts.iter().flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>()).collect();
    }
    parts.into_iter().map(|p| clean_artist_name(&p)).filter(|p| !p.is_empty()).collect()
}

/// Retire les séparateurs et parenthèses laissés au début ou à la fin d'un nom
/// (« A, & B » donnait « A, »). Une virgule au milieu d'un vrai nom reste.
pub fn clean_artist_name(s: &str) -> String {
    s.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '&' | '+' | '/' | '(' | ')' | '·' | '-' | '–'))
        .to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn split() {
        assert_eq!(super::split_artists("Tiësto & Tate McRae"), vec!["Tiësto", "Tate McRae"]);
        assert_eq!(super::split_artists("Swedish House Mafia feat. John Martin"), vec!["Swedish House Mafia", "John Martin"]);
        assert_eq!(super::split_artists("Ninho"), vec!["Ninho"]);
        assert_eq!(super::split_artists("A, B & C"), vec!["A", "B", "C"]);
        assert_eq!(super::split_artists("Marlon Hoffstadt, & DJ Daddy Trance"), vec!["Marlon Hoffstadt", "DJ Daddy Trance"]);
        assert_eq!(super::split_artists("Marlon Hoffstadt,"), vec!["Marlon Hoffstadt"]);
        assert_eq!(super::clean_artist_name(" Tyler, The Creator "), "Tyler, The Creator");
    }
}
