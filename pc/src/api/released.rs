//! Date de sortie d'un titre. SB'Music n'en donne pas : elle vient du catalogue public Deezer.
//! Mêmes règles que web/public/js/released.js et api/Released.kt : les modifier ensemble.

use super::lyrics::{clean_title, norm};
use super::models::Track;
use super::{Api, enc, split_artists};
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Un titre ressort sur des compilations : on lit la date de quelques versions et on garde la première.
const VERSIONS: usize = 4;

/// Dates gardées d'une ouverture à l'autre.
const FILE: &str = "released.json";
const KEPT: usize = 3000;
/// Deezer accepte 50 demandes toutes les 5 s : on part tout de suite, et on n'attend qu'au bout
/// de 40 (le reste sert aux photos).
const BURST: usize = 40;
const WINDOW: Duration = Duration::from_secs(5);
/// Titres cherchés en même temps, et attente après une panne.
const TOGETHER: usize = 8;
const AFTER_FAIL: Duration = Duration::from_secs(5);

/// Dates connues par titre ; "" = introuvable, redemandé à la prochaine ouverture (Deezer peut l'ajouter).
fn dates() -> MutexGuard<'static, HashMap<String, String>> {
    static D: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    D.get_or_init(|| Mutex::new(crate::store::read_json(FILE).unwrap_or_default())).lock().unwrap_or_else(|e| e.into_inner())
}

/// La date déjà trouvée pour ce titre ("" = introuvable), ou rien si elle n'a pas été demandée.
pub fn known(id: &str) -> Option<String> {
    dates().get(id).cloned()
}

fn keep(new: impl IntoIterator<Item = (String, String)>) {
    let mut all = dates();
    if all.len() >= KEPT {
        all.clear();
    }
    all.extend(new);
    let found: HashMap<&String, &String> = all.iter().filter(|(_, d)| !d.is_empty()).collect();
    crate::store::write_json(FILE, &found);
}

/// Attend que Deezer accepte une demande de plus.
fn turn() {
    static SENT: Mutex<VecDeque<Instant>> = Mutex::new(VecDeque::new());
    let mut sent = SENT.lock().unwrap_or_else(|e| e.into_inner());
    if sent.len() >= BURST {
        if let Some(first) = sent.pop_front() {
            std::thread::sleep((first + WINDOW).saturating_duration_since(Instant::now()));
        }
    }
    sent.push_back(Instant::now());
}

#[derive(Default)]
struct Work {
    /// Titres à l'écran dont la date manque, le prochain à la fin.
    wanted: Vec<Track>,
    /// Titres en train d'être cherchés, un par fil.
    busy: HashSet<String>,
    working: usize,
    /// Titres déjà demandés au serveur MaMusique, et demande en cours.
    asked: HashSet<String>,
    looking: bool,
    /// Dates trouvées ici, pas encore envoyées au serveur.
    fresh: HashMap<String, String>,
}

fn work() -> MutexGuard<'static, Work> {
    static W: OnceLock<Mutex<Work>> = OnceLock::new();
    W.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Dates des titres à l'écran (`visible`, sans date connue) : celles que le serveur connaît déjà, pour
/// toute la liste (`all`), puis Deezer. Un nouvel appel remplace la liste : ce qui n'est plus affiché
/// n'est plus demandé.
pub fn want(api: &Arc<Api>, ctx: &egui::Context, visible: Vec<Track>, all: &[Track]) {
    let mut w = work();
    w.wanted = visible;
    w.wanted.reverse(); // servis par la fin
    if w.wanted.is_empty() || w.looking {
        return;
    }
    let (api, ctx) = (api.clone(), ctx.clone());
    if w.wanted.iter().any(|t| !w.asked.contains(&t.id)) {
        let known = dates();
        let missing = all.iter().filter(|t| !t.is_on_air() && !known.contains_key(&t.id) && !w.asked.contains(&t.id));
        let mut ask: HashSet<String> = w.wanted.iter().map(|t| t.id.clone()).collect();
        ask.extend(missing.map(|t| t.id.clone()).take(1400));
        drop(known);
        w.asked.extend(ask.iter().cloned());
        w.looking = true;
        std::thread::spawn(move || {
            let r = share(&api, json!({ "ask": ask }));
            let found = r["dates"].as_object().into_iter().flatten().filter_map(|(id, d)| Some((id.clone(), d.as_str()?.to_string())));
            let found: Vec<_> = found.collect();
            if !found.is_empty() {
                keep(found);
            }
            work().looking = false;
            ctx.request_repaint(); // la liste redemande ce qui manque encore
        });
        return;
    }
    let waiting = w.wanted.iter().filter(|t| !w.busy.contains(&t.id)).count();
    for _ in 0..waiting.min(TOGETHER - w.working) {
        w.working += 1;
        let (api, ctx) = (api.clone(), ctx.clone());
        std::thread::spawn(move || search(&api, &ctx));
    }
}

/// Cherche les titres voulus, jusqu'au dernier.
fn search(api: &Api, ctx: &egui::Context) {
    loop {
        let mut w = work();
        let Some(t) = w.wanted.pop() else {
            w.working -= 1;
            let found = if w.working == 0 { std::mem::take(&mut w.fresh) } else { HashMap::new() };
            drop(w);
            if !found.is_empty() {
                share(api, json!({ "found": found }));
            }
            return;
        };
        if known(&t.id).is_some() || !w.busy.insert(t.id.clone()) {
            continue;
        }
        drop(w);
        if fetch(&api.http, &t).is_ok() {
            ctx.request_repaint();
        } else {
            work().wanted.clear();
            std::thread::sleep(AFTER_FAIL);
            ctx.request_repaint();
        }
        work().busy.remove(&t.id);
    }
}

/// Dates communes à tes appareils. Sans serveur, chacun cherche les siennes.
fn share(api: &Api, body: Value) -> Value {
    crate::server::call(api, reqwest::Method::POST, "/v1/released", Some(&body), 3).unwrap_or_default()
}

/// « 2011-10-28 », ou rien si le titre est introuvable. Une erreur = réseau ou Deezer en panne.
pub fn fetch(http: &reqwest::blocking::Client, t: &Track) -> Result<Option<String>, String> {
    let lost = || "Deezer n’a pas répondu".to_string();
    let get = |path: String| {
        turn();
        http.get(format!("https://api.deezer.com{path}")).timeout(Duration::from_secs(6)).send().ok()?.json::<Value>().ok()
    };
    let artist = split_artists(&t.artist).into_iter().next().unwrap_or_else(|| t.artist.clone());
    let found = get(format!("/search/track?q={}&limit=25", enc(&format!("{artist} {}", clean_title(&t.title))))).ok_or_else(lost)?;
    // Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data ».
    let list = found["data"].as_array().ok_or_else(lost)?;
    let songs: Vec<Option<Value>> = std::thread::scope(|s| {
        let asked: Vec<_> = versions(list, t).into_iter().map(|id| s.spawn(move || get(format!("/track/{id}")))).collect();
        asked.into_iter().map(|a| a.join().ok().flatten()).collect()
    });
    let mut dates = vec![];
    for song in songs {
        let song = song.filter(|s| s["id"].is_u64()).ok_or_else(lost)?;
        dates.extend(song["release_date"].as_str().map(str::to_string));
    }
    let date = earliest(dates);
    if let Some(d) = &date {
        work().fresh.insert(t.id.clone(), d.clone());
    }
    keep([(t.id.clone(), date.clone().unwrap_or_default())]);
    Ok(date)
}

/// Les numéros Deezer de ce titre : même titre, même artiste, un seul par album. Un remix n'est pas l'original.
fn versions(list: &[Value], t: &Track) -> Vec<u64> {
    let title = norm(&clean_title(&t.title));
    let artists: Vec<String> = split_artists(&t.artist).iter().map(|a| norm(a)).collect();
    let mut albums = HashSet::new();
    list.iter()
        .filter(|x| norm(&clean_title(x["title"].as_str().unwrap_or(""))) == title)
        .filter(|x| split_artists(x["artist"]["name"].as_str().unwrap_or("")).iter().any(|a| artists.contains(&norm(a))))
        .filter_map(|x| Some((x["id"].as_u64()?, x["album"]["id"].as_u64())))
        .filter(|x| albums.insert(x.1))
        .map(|x| x.0)
        .take(VERSIONS)
        .collect()
}

/// La plus ancienne des dates, sans celles que Deezer ne connaît pas (« 0000-00-00 »).
fn earliest(dates: Vec<String>) -> Option<String> {
    dates.into_iter().filter(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok_and(|d| d.year() >= 1900)).min()
}

/// « 2014 », ou « 12 déc. 2026 » s'il est sorti cette année (`year`).
pub fn out_text(date: &str, year: i32) -> String {
    match date.split('-').next().and_then(|y| y.parse::<i32>().ok()) {
        Some(y) if y < year => y.to_string(),
        _ => crate::onair::nice_date(date),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn same_song_once_per_album() {
        let song = |id: u64, title: &str, artist: &str, album: u64| json!({ "id": id, "title": title, "artist": { "name": artist }, "album": { "id": album } });
        let list = [
            song(1, "Été (Remix)", "A", 1), song(2, "Ete", "Z", 2), song(3, "Été (feat. B)", "A", 3), song(4, "Été", "A", 3),
            song(5, "ÉTÉ", "A", 4), song(6, "Été", "A", 5), song(7, "Été", "B", 6), song(8, "Été", "A", 7),
        ];
        let of = |title: &str, artist: &str| versions(&list, &Track { title: title.into(), artist: artist.into(), ..Default::default() });
        assert_eq!(of("Ete", "A & B"), [3, 5, 6, 7]);
        assert_eq!(of("Été (Remix)", "A"), [1]);
        assert!(of("Autre", "A").is_empty());
    }

    #[test]
    fn year_or_exact_date() {
        let all = ["2014-02-03", "2025-12-31", "2026-01-01", "2026-12-12"].map(|d| out_text(d, 2026));
        assert_eq!(all, ["2014", "2025", "1 janv. 2026", "12 déc. 2026"]);
    }

    #[test]
    fn first_release() {
        let of = |d: &[&str]| earliest(d.iter().map(|d| d.to_string()).collect());
        assert_eq!(of(&["2014-01-02", "0000-00-00", "2011-10-28"]).as_deref(), Some("2011-10-28"));
        assert_eq!(of(&["0000-00-00", ""]), None);
    }
}
