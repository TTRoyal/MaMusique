//! Joue une liste de titres Deezer (playlists toutes prêtes, top du moment) : les premiers titres sont
//! cherchés sur SB'Music, puis les suivants par petits lots quand la file se termine, pour ne pas
//! dépasser la limite de requêtes. Comme web/public/js/ready-play.js et player/SongFeed.kt.

use crate::api::Api;
use crate::api::models::Track;
use crate::home_rows::{self, Song};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// Lots essayés d'affilée quand SB'Music n'a aucun titre d'un lot.
const DIGS: usize = 3;

/// Ce qui reste à jouer de la dernière liste lancée.
#[derive(Clone)]
struct Feed {
    source: String,
    songs: Arc<Vec<Song>>,
    at: usize,
}
static FEED: Mutex<Option<Feed>> = Mutex::new(None);

/// Titres déjà trouvés sur SB'Music. Un titre pas trouvé n'est pas retenu : il sera cherché de nouveau.
static FOUND: LazyLock<Mutex<HashMap<String, Track>>> = LazyLock::new(Default::default);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ce titre sur SB'Music, s'il a déjà été trouvé.
pub fn known(s: &Song) -> Option<Track> {
    lock(&FOUND).get(&s.key()).cloned()
}

/// Ce titre seul sur SB'Music, cherché s'il n'est pas déjà connu.
pub fn one(api: &Api, s: &Song) -> Result<Track, String> {
    if let Some(t) = known(s) {
        return Ok(t);
    }
    let t = api.find_song(s, true).map_err(|e| e.message)?.ok_or_else(|| missing(s))?;
    lock(&FOUND).insert(s.key(), t.clone());
    Ok(t)
}

fn missing(s: &Song) -> String {
    format!("SB’Music n’a pas « {} ».", s.title)
}

/// Les titres à partir de `at`, autant que les requêtes libres le permettent. Le premier passe devant les pages.
fn find(api: &Api, songs: &[Song], at: usize) -> Vec<Result<Option<Track>, String>> {
    let n = home_rows::top_count(api.quota.free());
    let one = |k: usize, s: &Song| {
        if let Some(t) = known(s) {
            return Ok(Some(t));
        }
        let t = api.find_song(s, k == 0).map_err(|e| e.message)?;
        if let Some(t) = &t {
            lock(&FOUND).insert(s.key(), t.clone());
        }
        Ok(t)
    };
    let one = &one;
    std::thread::scope(|s| {
        let jobs: Vec<_> = songs[at..].iter().take(n).enumerate().map(|(k, x)| s.spawn(move || one(k, x))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or(Ok(None))).collect()
    })
}

/// Le premier lot où SB'Music a des titres, et où reprendre ensuite. `skip` : déjà dans la file.
fn dig(api: &Api, songs: &[Song], mut at: usize, mut skip: HashSet<String>) -> Result<(Vec<Track>, usize), String> {
    skip.extend(crate::api::disliked());
    for _ in 0..DIGS {
        if at >= songs.len() {
            break;
        }
        let mut found = find(api, songs, at);
        at += found.len();
        // L'erreur du premier (hors ligne, accès refusé…) explique mieux que « pas trouvé ».
        if let Err(e) = &mut found[0] {
            return Err(std::mem::take(e));
        }
        let tracks: Vec<Track> = found.into_iter().filter_map(|r| r.ok().flatten()).filter(|t| skip.insert(t.id.clone())).collect();
        if !tracks.is_empty() {
            return Ok((tracks, at));
        }
    }
    Ok((vec![], at))
}

/// Les titres à lancer à partir de `i`. `touched` : ce titre-là précisément, sinon le premier trouvé.
pub fn start(api: &Api, source: &str, songs: Arc<Vec<Song>>, i: usize, touched: bool) -> Result<Vec<Track>, String> {
    let received = || api.received.load(Ordering::Relaxed);
    let before = received();
    let (tracks, at) = if touched {
        let mut found = find(api, &songs, i);
        let at = i + found.len();
        let first = found.remove(0)?.ok_or_else(|| missing(&songs[i]))?;
        let mut skip = crate::api::disliked();
        skip.insert(first.id.clone());
        let rest = found.into_iter().filter_map(|r| r.ok().flatten()).filter(|t| skip.insert(t.id.clone()));
        (std::iter::once(first).chain(rest).collect(), at)
    } else {
        dig(api, &songs, i, HashSet::new())?
    };
    if tracks.is_empty() {
        return Err(format!("SB’Music n’a trouvé aucun de ces titres. Réessaie plus tard. ({} résultats reçus)", received() - before));
    }
    *lock(&FEED) = Some(Feed { source: source.into(), songs, at });
    Ok(tracks)
}

/// Reste-t-il des titres de cette liste ?
pub fn has(source: &str) -> bool {
    lock(&FEED).as_ref().is_some_and(|f| f.source == source && f.at < f.songs.len())
}

/// Le lot suivant, vide quand la liste est finie. `skip` : identifiants déjà dans la file.
pub fn more(api: &Api, source: &str, skip: HashSet<String>) -> Vec<Track> {
    let Some(f) = lock(&FEED).clone().filter(|f| f.source == source) else { return vec![] };
    let Ok((tracks, at)) = dig(api, &f.songs, f.at, skip) else { return vec![] };
    if let Some(now) = lock(&FEED).as_mut().filter(|now| Arc::ptr_eq(&now.songs, &f.songs)) {
        now.at = at;
    }
    tracks
}
