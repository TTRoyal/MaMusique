//! Recommandations : va chercher les candidats (SB'Music, artistes proches, likes, tops, écoutes)
//! puis laisse `algo::compose` choisir. Sert au mix du jour et à la suite automatique de la file.
//! Même fonctionnement que app/…/reco/Recommender.kt.

pub mod algo;
pub mod log;
pub mod sync;

use crate::api::models::{Artist, Track};
use crate::api::{Api, dedup_by, disliked};
use algo::{Profile, Rules, Tastes, candidates, compose, main_artist, noise};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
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
}

fn today() -> i64 {
    (chrono::Local::now().date_naive() - NaiveDate::default()).num_days()
}

/// À la déconnexion : le compte suivant ne doit pas hériter de ces listes.
pub fn forget_account() {
    *LIBRARY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    sync::forget();
    let _ = std::fs::remove_file(crate::store::data_dir().join("mix.json"));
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
    std::thread::scope(|s| {
        let tops: Vec<_> = near.iter().map(|a| s.spawn(|| api.artist_top_tracks(&a.id).unwrap_or_default())).collect();
        tops.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    })
}

fn ids(tracks: &[Track]) -> Vec<String> {
    tracks.iter().map(|t| t.id.clone()).collect()
}

/// Le mix du jour : le même toute la journée, un nouveau le lendemain.
/// Le booléen dit s'il contient des recommandations de SB'Music.
pub fn mix(api: &Api, history: &[Track]) -> (Vec<Track>, bool) {
    let _g = MIX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let day = today();
    let saved: Option<SavedMix> = crate::store::read_json("mix.json");
    let mut proposed = HashMap::new();
    if let Some(s) = saved {
        if s.day == day {
            let no = disliked();
            return (s.tracks.into_iter().filter(|t| !no.contains(&t.id)).collect(), s.from_api);
        }
        proposed = s.proposed;
    }
    let seed = format!("mix:{day}");
    let lib = library(api, history);
    let p = profile(&lib);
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
    let cands = candidates(&recs, 0.5).chain(candidates(&near, 0.35)).chain(candidates(&p.known, 0.0)).collect();
    let rules = Rules {
        size: algo::MIX_SIZE,
        share: algo::DISCOVERY_SHARE,
        proposed: proposed.iter().map(|(id, d)| (id.clone(), day - d)).collect(),
        ..Default::default()
    };
    let tracks = compose(&p, cands, &seed, &rules);
    let from_api = !recs.is_empty();
    // SB'Music injoignable : on ne fige pas ce mix pour la journée.
    if tracks.len() >= 10 && (from_api || !near.is_empty()) {
        proposed.retain(|_, d| day - *d < algo::DISCOVERY_REST_DAYS);
        proposed.extend(tracks.iter().map(|t| (t.id.clone(), day)));
        crate::store::write_json("mix.json", &SavedMix { day, from_api, tracks: tracks.clone(), proposed });
    }
    (tracks, from_api)
}

/// La suite d'une file qui se termine. `queue` : ce qui a été joué, le titre en cours en dernier.
/// `avoid` : artistes que tu viens de passer ; s'il y en a, on repart de tes goûts plutôt que de la file.
pub fn next(api: &Api, history: &[Track], queue: &[Track], exclude: HashSet<String>, avoid: HashSet<String>) -> Vec<Track> {
    let seed = format!("radio:{}", log::now_ms());
    let lib = library(api, history);
    let p = profile(&lib);
    let mut from: Vec<Track> = if avoid.is_empty() { queue.iter().rev().take(3).filter(|t| !p.rejected(t)).cloned().collect() } else { vec![] };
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
    let close: HashSet<String> = from.iter().chain(near.iter()).map(main_artist).collect();
    let (same, other): (Vec<Track>, Vec<Track>) = p.known.iter().cloned().partition(|t| close.contains(&main_artist(t)));
    let cands = candidates(&recs, 0.8).chain(candidates(&near, 0.6)).chain(candidates(&same, 0.8)).chain(candidates(&other, 0.0)).collect();
    let rules = Rules { size: algo::RADIO_SIZE, share: algo::DISCOVERY_SHARE, exclude, avoid_artists: avoid, previous: queue.last().map(main_artist), ..Default::default() };
    compose(&p, cands, &seed, &rules)
}
