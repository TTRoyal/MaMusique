//! Recommandations : va chercher les candidats (SB'Music, artistes proches, likes, tops, écoutes)
//! puis laisse `algo::compose` choisir. Sert au mix du jour, aux playlists de la semaine
//! et à la suite automatique de la file.
//! Même fonctionnement que app/…/reco/Recommender.kt.

pub mod algo;
pub mod cuts;
pub mod log;
pub mod pause;
pub mod sync;

use crate::api::models::{Artist, Track};
use crate::api::{Api, dedup_by, disliked};
use algo::{Near, Profile, Rules, Tastes, Weekly, candidates, compose, main_artist, noise, weekly};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone)]
struct Library {
    liked: Vec<Track>,
    top: Vec<Track>,
    artists: Vec<Artist>,
    recent: Vec<Track>,
}

static LIBRARY: Mutex<Option<(Instant, Library)>> = Mutex::new(None);
static MIX_LOCK: Mutex<()> = Mutex::new(());

/// Mix du jour gardé jusqu'au lendemain, et titres proposés ces derniers jours.
#[derive(Serialize, Deserialize)]
struct SavedMix {
    day: i64,
    from_api: bool,
    tracks: Vec<Track>,
    proposed: HashMap<String, i64>,
    /// C'est le mix enregistré sur le serveur, le même sur tous tes appareils.
    #[serde(default)]
    shared: bool,
}

type Mix = (Vec<Track>, bool);

pub fn today() -> i64 {
    (chrono::Local::now().date_naive() - NaiveDate::default()).num_days()
}

/// À la déconnexion : le compte suivant ne doit pas hériter de ces listes.
pub fn forget_account() {
    *LIBRARY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    sync::forget();
    crate::genres::forget_account();
    let _ = std::fs::remove_file(crate::store::data_dir().join("mix.json"));
    let _ = std::fs::remove_file(crate::store::data_dir().join("week.json"));
}

/// Likes, tops et écoutes récentes, relus au plus toutes les 30 min (limite de 40 requêtes / 30 s).
fn library(api: &Api, history: &[Track]) -> Library {
    let mut slot = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, l)) = slot.as_ref() {
        if at.elapsed() < Duration::from_secs(30 * 60) {
            return l.clone();
        }
    }
    let (liked, top, artists, recent) = std::thread::scope(|s| {
        let a = s.spawn(|| api.liked_tracks().ok());
        let b = s.spawn(|| api.top_tracks().ok());
        let c = s.spawn(|| api.top_artists().unwrap_or_default());
        let d = s.spawn(|| api.recently_played(history.to_vec()));
        (a.join().ok().flatten(), b.join().ok().flatten(), c.join().unwrap_or_default(), d.join().unwrap_or_default())
    });
    let complete = liked.is_some() && top.is_some();
    let l = Library { liked: liked.unwrap_or_default(), top: top.unwrap_or_default(), artists, recent };
    if complete {
        *slot = Some((Instant::now(), l.clone()));
    }
    l
}

fn profile(lib: &Library) -> Profile {
    let mut log = log::read();
    let no = disliked();
    log.disliked.retain(|t| no.contains(&t.id));
    Profile::new(Tastes {
        listens: &log.listens,
        disliked: no,
        disliked_tracks: &log.disliked,
        liked: &lib.liked,
        top: &lib.top,
        top_artists: &lib.artists,
        recent: &lib.recent,
        now: log::now_ms(),
    })
}

/// Part de découvertes choisie dans les réglages, en pour cent.
pub fn discovery_percent() -> f64 {
    crate::store::settings().get_f64("discovery_share").unwrap_or(algo::DISCOVERY_SHARE * 100.0).clamp(0.0, 100.0)
}

/// Demande au serveur ce que tes écoutes disent des artistes de `tracks`, par style et par moment (`now`,
/// `today` ou `any`). Sans réponse, on choisit sans.
fn learn(api: &Api, p: &mut Profile, artists: impl Iterator<Item = String>, when: &str) {
    let mut artists: Vec<String> = artists.chain(p.known.iter().map(main_artist)).collect();
    dedup_by(&mut artists, |a| a.clone());
    artists.truncate(1500);
    let body = json!({ "artists": artists, "when": when, "tz": iana_time_zone::get_timezone().unwrap_or_default() });
    if let Ok(v) = crate::server::call(api, reqwest::Method::POST, "/v1/tastes", Some(&body), 10) {
        let pair = |v: &Value| Some([v[0].as_f64()?, v[1].as_f64()?]);
        p.fits = v["artists"].as_object().into_iter().flatten().filter_map(|(a, v)| Some((a.clone(), pair(v)?))).collect();
    }
}

fn usable(id: &str) -> bool {
    !id.is_empty() && !id.starts_with("name:")
}

fn by_noise(v: &mut [Artist], seed: &str) {
    v.sort_by(|a, b| noise(seed, &a.id).total_cmp(&noise(seed, &b.id)));
}

/// Titres phares de deux artistes proches de chacun de `ids`.
fn near_artists(api: &Api, ids: &[String], seed: &str) -> Vec<Track> {
    let mut near: Vec<Artist> = vec![];
    std::thread::scope(|s| {
        let related: Vec<_> = ids.iter().map(|id| s.spawn(|| api.related_artists(id).unwrap_or_default())).collect();
        for r in related {
            let mut l = r.join().unwrap_or_default();
            l.retain(|a| usable(&a.id));
            by_noise(&mut l, seed);
            near.extend(l.into_iter().take(2));
        }
    });
    dedup_by(&mut near, |a| a.id.clone());
    top_tracks(api, &near)
}
fn top_tracks(api: &Api, artists: &[Artist]) -> Vec<Track> {
    std::thread::scope(|s| {
        let tops: Vec<_> = artists.iter().map(|a| s.spawn(|| api.artist_top_tracks(&a.id).unwrap_or_default())).collect();
        tops.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    })
}

fn ids(tracks: &[Track]) -> Vec<String> {
    tracks.iter().map(|t| t.id.clone()).collect()
}

/// Mix d'un jour sur le serveur. Ok(None) : personne n'en a encore envoyé. Err : serveur injoignable.
fn remote_mix(api: &Api, method: reqwest::Method, day: i64, body: Option<&Value>) -> Result<Option<Mix>, ()> {
    match crate::server::call(api, method, &format!("/v1/mix/{day}"), body, 5) {
        Ok(v) => {
            let tracks: Vec<Track> = v["tracks"].as_array().ok_or(())?.iter().filter_map(log::track_from).collect();
            Ok(Some((tracks, v["fromApi"].as_bool() == Some(true))).filter(|m| !m.0.is_empty()))
        }
        Err((404, _)) => Ok(None),
        Err(_) => Err(()),
    }
}

/// Propose ce mix au serveur, qui rend celui du jour : le premier arrivé, peut-être celui du téléphone.
fn share(api: &Api, day: i64, m: &Mix) -> Option<Mix> {
    static RETRY: Mutex<Option<Instant>> = Mutex::new(None);
    let mut failed = RETRY.lock().unwrap_or_else(|e| e.into_inner());
    if failed.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return None;
    }
    let body = json!({ "day": day, "fromApi": m.1, "tracks": m.0.iter().map(log::track_json).collect::<Vec<_>>() });
    let r = remote_mix(api, reqwest::Method::PUT, day, Some(&body)).ok().flatten();
    *failed = if r.is_none() { Some(Instant::now()) } else { None };
    r
}

/// Le mix du jour : le même toute la journée et sur tous tes appareils, un nouveau le lendemain.
/// Le booléen dit s'il contient des recommandations de SB'Music.
pub fn mix(api: &Api, history: &[Track]) -> Mix {
    let _g = MIX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let day = today();
    let saved: Option<SavedMix> = crate::store::read_json("mix.json");
    let mut before = saved.as_ref().map(|s| s.proposed.clone()).unwrap_or_default();
    before.retain(|_, d| *d != day && day - *d < algo::DISCOVERY_REST_DAYS);
    let without_disliked = |m: Mix| {
        let no = disliked();
        (m.0.into_iter().filter(|t| !no.contains(&t.id)).collect(), m.1)
    };
    let keep = |m: Mix, shared: bool| {
        let mut proposed = before.clone();
        proposed.extend(m.0.iter().map(|t| (t.id.clone(), day)));
        crate::store::write_json("mix.json", &SavedMix { day, from_api: m.1, tracks: m.0.clone(), proposed, shared });
        without_disliked(m)
    };
    if let Some(s) = saved.filter(|s| s.day == day) {
        let mine = (s.tracks, s.from_api);
        if !s.shared {
            if let Some(common) = share(api, day, &mine) {
                return keep(common, true);
            }
        }
        return without_disliked(mine);
    }
    let remote = remote_mix(api, reqwest::Method::GET, day, None);
    if let Ok(Some(m)) = remote {
        return keep(m, true);
    }
    let (mine, complete) = compute(api, history, day, &before);
    // SB'Music injoignable : on ne fige pas ce mix pour la journée.
    if !complete {
        return mine;
    }
    match remote.ok().and_then(|_| share(api, day, &mine)) {
        Some(common) => keep(common, true),
        None => keep(mine, false),
    }
}

/// Calcule un mix ; le booléen dit s'il est assez bon pour toute la journée.
fn compute(api: &Api, history: &[Track], day: i64, before: &HashMap<String, i64>) -> (Mix, bool) {
    let seed = format!("mix:{day}");
    let lib = library(api, history);
    let mut p = profile(&lib);
    let seeds = ids(&p.seeds(6, &seed, &HashSet::new()));
    let mut artists: Vec<Artist> = lib.artists.iter().filter(|a| usable(&a.id)).cloned().collect();
    by_noise(&mut artists, &seed);
    let artists: Vec<String> = artists.into_iter().take(4).map(|a| a.id).collect();
    let part = |v: &[String], k: usize, n: usize| v.iter().skip(k * n).take(n).cloned().collect::<Vec<_>>();
    // Deux points de départ différents, renouvelés chaque jour.
    let (recs, near) = std::thread::scope(|s| {
        let calls: Vec<_> = (0..2).map(|k| (part(&seeds, k, 3), part(&artists, k, 2))).map(|(t, a)| s.spawn(move || api.recommendations(&t, &a, 30))).collect();
        let near = near_artists(api, &part(&artists, 0, 2), &seed);
        (calls.into_iter().flat_map(|c| c.join().unwrap_or_default()).collect::<Vec<Track>>(), near)
    });
    learn(api, &mut p, recs.iter().chain(&near).map(main_artist), "today");
    let cands = candidates(&recs, 0.5).chain(candidates(&near, 0.35)).chain(candidates(&p.known, 0.0)).collect();
    let rules = Rules {
        size: algo::MIX_SIZE,
        share: discovery_percent() / 100.0,
        proposed: before.iter().map(|(id, d)| (id.clone(), day - d)).collect(),
        ..Default::default()
    };
    let tracks = compose(&p, cands, &seed, &rules);
    let complete = tracks.len() >= 10 && (!recs.is_empty() || !near.is_empty());
    ((tracks, !recs.is_empty()), complete)
}

/* ---------- Playlists de la semaine ---------- */

#[derive(Serialize, Deserialize)]
struct SavedWeek {
    week: i64,
    list: Vec<Weekly>,
    /// Ce sont celles du serveur, les mêmes sur tous tes appareils.
    shared: bool,
    /// Heure (ms) du calcul d'une sélection incomplète.
    #[serde(default)]
    partial: Option<i64>,
}

/// Une sélection incomplète est gardée telle quelle ce temps-là, pour que ses playlists s'ouvrent, puis recalculée.
const PARTIAL_MS: i64 = 60 * 60_000;

/// Le lundi de cette semaine (le 1er janvier 1970 était un jeudi).
pub fn monday() -> i64 {
    let day = today();
    day - (day + 3) % 7
}

/// Comme `remote_mix`, pour les playlists de la semaine.
fn remote_week(api: &Api, method: reqwest::Method, week: i64, body: Option<&Value>) -> Result<Option<Vec<Weekly>>, ()> {
    let read = |x: &Value| {
        let text = |k: &str| x[k].as_str().map(str::to_string);
        let tracks: Vec<Track> = x["tracks"].as_array()?.iter().filter_map(log::track_from).collect();
        (!tracks.is_empty()).then_some(Weekly { id: text("id")?, name: text("name")?, about: text("about").unwrap_or_default(), image: text("image"), tracks })
    };
    match crate::server::call(api, method, &format!("/v1/week/{week}"), body, 5) {
        Ok(v) => Ok(Some(v["playlists"].as_array().ok_or(())?.iter().filter_map(read).collect::<Vec<_>>()).filter(|l| !l.is_empty())),
        Err((404, _)) => Ok(None),
        Err(_) => Err(()),
    }
}

fn share_week(api: &Api, week: i64, list: &[Weekly]) -> Option<Vec<Weekly>> {
    let playlists: Vec<Value> = list
        .iter()
        .map(|w| json!({ "id": w.id, "name": w.name, "about": w.about, "image": w.image, "tracks": w.tracks.iter().map(log::track_json).collect::<Vec<_>>() }))
        .collect();
    remote_week(api, reqwest::Method::PUT, week, Some(&json!({ "week": week, "playlists": playlists }))).ok().flatten()
}

/// Playlists proposées, les mêmes toute la semaine et sur tous tes appareils ; de nouvelles chaque lundi.
pub fn week(api: &Api, history: &[Track]) -> Vec<Weekly> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let week = monday();
    let keep = |list: Vec<Weekly>, shared: bool| {
        let s = SavedWeek { week, list, shared, partial: None };
        crate::store::write_json("week.json", &s);
        s.list
    };
    let saved: Option<SavedWeek> = crate::store::read_json("week.json");
    let mut before = HashSet::new();
    let mut partial = vec![];
    match saved {
        Some(s) if s.week == week && s.partial.is_some() => {
            if s.partial.is_some_and(|at| log::now_ms() - at < PARTIAL_MS) {
                return s.list;
            }
            partial = s.list;
        }
        Some(s) if s.week == week => {
            return match if s.shared { None } else { share_week(api, week, &s.list) } {
                Some(common) => keep(common, true),
                None => s.list,
            };
        }
        Some(s) => before.extend(s.list.iter().filter(|w| w.id == "decouvertes").flat_map(|w| ids(&w.tracks))),
        None => {}
    }
    let remote = remote_week(api, reqwest::Method::GET, week, None);
    if let Ok(Some(list)) = remote {
        return keep(list, true);
    }
    let (mine, complete) = compute_week(api, history, week, before);
    // SB'Music injoignable : on ne fige pas ces playlists pour la semaine.
    if !complete {
        partial.retain(|w| !mine.iter().any(|m| m.id == w.id));
        let list = [mine, partial].concat();
        let s = SavedWeek { week, list, shared: false, partial: Some(log::now_ms()) };
        if !s.list.is_empty() {
            crate::store::write_json("week.json", &s);
        }
        return s.list;
    }
    match remote.ok().and_then(|_| share_week(api, week, &mine)) {
        Some(common) => keep(common, true),
        None => keep(mine, false),
    }
}

/// Titres des artistes proches de `id` qui te vont le mieux.
fn close_tracks(api: &Api, p: &mut Profile, id: &str, seed: &str) -> Vec<Track> {
    let mut related = api.related_artists(id).unwrap_or_default();
    related.retain(|a| usable(&a.id));
    dedup_by(&mut related, |a| a.id.clone());
    if related.is_empty() {
        return vec![];
    }
    learn(api, p, related.iter().map(|a| a.name.to_lowercase()), "any");
    top_tracks(api, &p.closest(related, seed))
}
fn compute_week(api: &Api, history: &[Track], week: i64, before: HashSet<String>) -> (Vec<Weekly>, bool) {
    let seed = format!("week:{week}");
    let lib = library(api, history);
    let mut p = profile(&lib);
    let seeds = ids(&p.seeds(6, &seed, &HashSet::new()));
    let recs: Vec<Track> = std::thread::scope(|s| {
        let calls: Vec<_> = seeds.chunks(3).map(|c| s.spawn(|| api.recommendations(c, &[], 30))).collect();
        calls.into_iter().flat_map(|c| c.join().unwrap_or_default()).collect()
    });
    let mut artists: Vec<Artist> = p.best_artists(lib.artists.iter().filter(|a| usable(&a.id)).cloned().collect(), 10);
    by_noise(&mut artists, &seed);
    // Un artiste à la fois : le reste de l'app garde des requêtes disponibles.
    let near: Vec<Near> = artists
        .into_iter()
        .take(3)
        .map(|artist| {
            let me = artist.name.to_lowercase();
            let id: Vec<String> = Some(artist.id.clone()).filter(|id| usable(id)).into_iter().collect();
            // Sans identifiant, ses titres viennent de la recherche.
            let own = match id.first() {
                Some(id) => api.artist_top_tracks(id).unwrap_or_default(),
                None => api.search(&artist.name, 30).map(|r| r.tracks).unwrap_or_default().into_iter().filter(|t| main_artist(t) == me).collect(),
            };
            let from: Vec<Track> = p.known.iter().filter(|t| main_artist(t) == me && !p.rejected(t)).chain(&own).take(3).cloned().collect();
            let (recs, close) = std::thread::scope(|s| {
                let r = s.spawn(|| api.recommendations(&ids(&from), &id, 30));
                let close = id.first().map(|id| close_tracks(api, &mut p, id, &seed)).unwrap_or_default();
                (r.join().unwrap_or_default(), close)
            });
            Near { artist, own, close, recs }
        })
        .collect();
    let found = !recs.is_empty() || near.iter().any(|n| !n.close.is_empty() || !n.recs.is_empty());
    learn(api, &mut p, recs.iter().chain(near.iter().flat_map(|n| n.close.iter().chain(&n.recs).chain(&n.own))).map(main_artist), "any");
    let list = weekly(&p, &near, &recs, &lib.recent, before, discovery_percent() / 100.0, &seed);
    let complete = list.len() >= 3 && list[0].id == "decouvertes" && found;
    (list, complete)
}

/// La suite d'une file qui se termine. `queue` : ce qui a été joué, le titre en cours en dernier.
/// `avoid` : artistes que tu viens de passer ; s'il y en a, on repart de tes goûts plutôt que de la file.
pub fn next(api: &Api, history: &[Track], queue: &[Track], exclude: HashSet<String>, avoid: HashSet<String>) -> Vec<Track> {
    let seed = format!("radio:{}", log::now_ms());
    let lib = library(api, history);
    let mut p = profile(&lib);
    let cut = cuts::Cuts::now();
    let mut from: Vec<Track> = if avoid.is_empty() { queue.iter().rev().take(3).filter(|t| !p.rejected(t) && cut.why(t).is_none()).cloned().collect() } else { vec![] };
    if from.is_empty() {
        from = p.seeds(3, &seed, &avoid);
    }
    let mut artists: Vec<String> = from
        .iter()
        .filter_map(|t| {
            t.artist_id.clone().filter(|id| usable(id)).or_else(|| {
                let name = main_artist(t);
                lib.artists.iter().find(|a| a.name.to_lowercase() == name && usable(&a.id)).map(|a| a.id.clone())
            })
        })
        .collect();
    dedup_by(&mut artists, |a| a.clone());
    let (recs, near) = std::thread::scope(|s| {
        let r = s.spawn(|| api.recommendations(&ids(&from), &artists, 30));
        let near = near_artists(api, &artists[..artists.len().min(1)], &seed);
        (r.join().unwrap_or_default(), near)
    });
    learn(api, &mut p, recs.iter().chain(&near).map(main_artist), "now");
    let close: HashSet<String> = from.iter().chain(near.iter()).map(main_artist).collect();
    let (same, other): (Vec<Track>, Vec<Track>) = p.known.iter().cloned().partition(|t| close.contains(&main_artist(t)));
    let cands = candidates(&recs, 0.8).chain(candidates(&near, 0.6)).chain(candidates(&same, 0.8)).chain(candidates(&other, 0.0)).collect();
    // Des styles coupés : on en choisit plus, pour qu'il en reste assez.
    let size = algo::RADIO_SIZE * if cut.is_empty() { 1 } else { 4 };
    let rules = Rules { size, share: discovery_percent() / 100.0, exclude, avoid_artists: avoid, previous: queue.last().map(main_artist), ..Default::default() };
    let mut tracks = compose(&p, cands, &seed, &rules);
    if !cut.is_empty() {
        cuts::learn(api, &tracks);
        tracks.retain(|t| cut.why(t).is_none());
        tracks.truncate(algo::RADIO_SIZE);
    }
    tracks
}
