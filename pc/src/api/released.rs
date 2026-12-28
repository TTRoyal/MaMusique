//! Date de sortie d'un titre. SB'Music n'en donne pas : elle vient du catalogue public Deezer.
//! Mêmes règles que web/public/js/released.js et api/Released.kt : les modifier ensemble.

use super::lyrics::{clean_title, norm};
use super::models::Track;
use super::{enc, split_artists};
use chrono::{Datelike, NaiveDate};
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

/// Un titre ressort sur des compilations : on lit la date de quelques versions et on garde la première.
const VERSIONS: usize = 4;

/// « 2011-10-28 », ou rien si le titre est introuvable. Une erreur = réseau ou Deezer en panne.
pub fn fetch(http: &reqwest::blocking::Client, t: &Track) -> Result<Option<String>, String> {
    let lost = || "Deezer n’a pas répondu".to_string();
    let get = |path: String| http.get(format!("https://api.deezer.com{path}")).timeout(Duration::from_secs(6)).send().ok()?.json::<Value>().ok();
    let artist = split_artists(&t.artist).into_iter().next().unwrap_or_else(|| t.artist.clone());
    let found = get(format!("/search/track?q={}&limit=25", enc(&format!("{artist} {}", clean_title(&t.title))))).ok_or_else(lost)?;
    // Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data ».
    let list = found["data"].as_array().ok_or_else(lost)?;
    let mut dates = vec![];
    for id in versions(list, t) {
        let song = get(format!("/track/{id}")).filter(|s| s["id"].is_u64()).ok_or_else(lost)?;
        dates.extend(song["release_date"].as_str().map(str::to_string));
    }
    Ok(earliest(dates))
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
