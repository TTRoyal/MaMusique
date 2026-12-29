//! Rangées de l'accueil : ce qu'on peut reprendre, les sorties de tes artistes et le top du moment.
//! Mêmes règles que web/public/js/homerows.js et api/HomeRows.kt : les modifier ensemble.

use crate::api::models::{Album, Playlist, SearchResults, Track};
use crate::api::search::{fold, plays, song_key};
use crate::onair::Show;
use crate::reco::algo::Listen;
use chrono::{Datelike, NaiveDate, Weekday};
use serde_json::Value;
use std::collections::HashSet;

/* ---------- Raccourcis ---------- */

/// Identifiants des playlists écoutées, la dernière d'abord.
pub fn heard_playlists(listens: &[Listen]) -> Vec<String> {
    let mut heard: Vec<(i64, &String)> = listens.iter().filter(|l| l.played >= HEARD).filter_map(|l| Some((l.at, l.playlist.as_ref()?))).collect();
    heard.sort_by_key(|h| std::cmp::Reverse(h.0));
    let mut seen = HashSet::new();
    heard.into_iter().filter(|h| seen.insert(h.1)).map(|h| h.1.clone()).collect()
}

/// Les playlists écoutées passent devant (`playing`, qui joue, la première), les autres gardent leur ordre.
pub fn heard_first(mut playlists: Vec<Playlist>, heard: &[String], playing: Option<&str>) -> Vec<Playlist> {
    playlists.sort_by_key(|p| if playing == Some(p.id.as_str()) { 0 } else { 1 + heard.iter().position(|id| *id == p.id).unwrap_or(heard.len()) });
    playlists
}

/* ---------- Podcasts ---------- */

/// Réglage partagé : la rangée « Podcasts », éteinte par défaut.
pub const PODCASTS: &str = "home_podcasts";
const SHOWS: usize = 12;

pub fn podcasts_shown() -> bool {
    crate::store::settings().get_bool(PODCASTS).unwrap_or(false)
}

/// Tes podcasts d'abord, puis les plus écoutés que tu ne suis pas.
pub fn home_shows(mine: Vec<Show>, top: &[Show]) -> Vec<Show> {
    let more: Vec<Show> = top.iter().filter(|s| !mine.iter().any(|m| m.id == s.id)).cloned().collect();
    mine.into_iter().chain(more).take(SHOWS).collect()
}

/* ---------- Reprendre ---------- */

pub const RESUME: usize = 3;
const ALBUM_MS: i64 = 7 * 86_400_000;
/// En dessous, un titre passé trop vite ne compte pas (secondes).
const HEARD: f64 = 30.0;
const MIN_ALBUM: usize = 3;

/// Le dernier titre écouté d'un album suivi : deux titres différents du même album, l'un après l'autre.
pub fn last_of_album(listens: &[Listen], now: i64) -> Option<Track> {
    let mut heard: Vec<&Listen> = listens.iter().filter(|l| l.played >= HEARD && now - l.at < ALBUM_MS).collect();
    heard.sort_by_key(|l| l.at);
    let follows = |a: &Track, b: &Track| b.album_id.as_deref().is_some_and(|id| !id.is_empty()) && a.album_id == b.album_id && a.id != b.id;
    heard.windows(2).rev().find(|w| follows(&w[0].track, &w[1].track)).map(|w| w[1].track.clone())
}

/// Place du titre à jouer après `last`, sauf si l'album est fini, trop court ou n'a pas ce titre.
pub fn next_in(tracks: &[Track], last: &str) -> Option<usize> {
    let i = tracks.iter().position(|t| t.id == last)? + 1;
    (i < tracks.len() && tracks.len() >= MIN_ALBUM).then_some(i)
}

/// Un de chaque d'abord (épisode, album, radio), puis d'autres épisodes, puis d'autres radios.
pub fn resume_order<T>(episodes: Vec<T>, album: Option<T>, stations: Vec<T>) -> Vec<T> {
    let (mut episodes, mut stations) = (episodes.into_iter(), stations.into_iter());
    let first = [episodes.next(), album, stations.next()];
    first.into_iter().flatten().chain(episodes).chain(stations).take(RESUME).collect()
}

/* ---------- Nouveautés de tes artistes ---------- */

const ARTISTS: usize = 10;
const RELEASES: usize = 12;
const RELEASE_DAYS: i64 = 60;
/// Un artiste qui sort un album par semaine ne remplit pas la rangée.
const PER_ARTIST: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub title: String,
    pub artist: String,
    pub image: Option<String>,
    /// Jours depuis le 1er janvier 1970.
    pub day: i64,
}

/// Les noms à suivre : un artiste suivi, un artiste préféré, et ainsi de suite.
pub fn artists_to_watch(followed: &[String], top: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    (0..followed.len().max(top.len()))
        .flat_map(|i| [followed.get(i), top.get(i)])
        .flatten()
        .filter(|n| !fold(n).is_empty() && seen.insert(fold(n)))
        .take(ARTISTS)
        .cloned()
        .collect()
}

/// « 2026-12-18 » → numéro du jour.
fn day_of(date: &str) -> Option<i64> {
    Some(NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?.signed_duration_since(NaiveDate::default()).num_days())
}

/// Pochette d'un album Deezer.
fn cover(a: &Value) -> Option<String> {
    [&a["cover_xl"], &a["cover_big"]].into_iter().find_map(|v| v.as_str().filter(|s| !s.is_empty())).map(str::to_string)
}

/// `lists` : pour chaque artiste, ses albums tels que Deezer les donne. Les plus récents d'abord.
pub fn releases_of(lists: &[(String, Value)], day: i64) -> Vec<Release> {
    fn newest(mut l: Vec<Release>, max: usize) -> Vec<Release> {
        let mut seen = HashSet::new();
        l.sort_by_key(|r| std::cmp::Reverse(r.day)); // tri stable
        l.retain(|r| seen.insert(fold(&r.title)));
        l.truncate(max);
        l
    }
    let of = |(artist, v): &(String, Value)| {
        let one = |a: &Value| {
            let title = a["title"].as_str().filter(|s| !s.is_empty())?.to_string();
            let d = day_of(a["release_date"].as_str()?)?;
            (d <= day && d > day - RELEASE_DAYS).then(|| Release { title, artist: artist.clone(), image: cover(a), day: d })
        };
        newest(v["data"].as_array().into_iter().flatten().filter_map(one).collect(), PER_ARTIST)
    };
    newest(lists.iter().flat_map(of).collect(), RELEASES)
}

/// « aujourd’hui », « hier », « mardi », « 18 déc. »
pub fn when(day: i64, today: i64) -> String {
    const MONTHS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    let d = NaiveDate::default() + chrono::Duration::days(day);
    let weekday = match d.weekday() {
        Weekday::Mon => "lundi",
        Weekday::Tue => "mardi",
        Weekday::Wed => "mercredi",
        Weekday::Thu => "jeudi",
        Weekday::Fri => "vendredi",
        Weekday::Sat => "samedi",
        Weekday::Sun => "dimanche",
    };
    match today - day {
        0 => "aujourd’hui".into(),
        1 => "hier".into(),
        2..=6 => weekday.into(),
        _ => format!("{} {}", d.day(), MONTHS[d.month0() as usize]),
    }
}

/* SB'Music ne connaît pas les albums de Deezer : la page d'une sortie s'ouvre par son artiste et son titre. */
const FIND: &str = "find:";
pub fn release_id(r: &Release) -> String {
    format!("{FIND}{}\t{}", r.artist, r.title)
}

/// (artiste, titre) d'un identifiant fait par `release_id`.
pub fn release_of(id: &str) -> Option<(&str, &str)> {
    let id = id.strip_prefix(FIND)?;
    Some(id.split_once('\t').unwrap_or((id, "")))
}

#[derive(Debug, PartialEq)]
pub enum FoundRelease {
    Album(Album),
    /// Un de ses titres.
    Track(Track),
}

/// Cette sortie dans une recherche SB'Music.
pub fn find_release(artist: &str, title: &str, r: &SearchResults) -> Option<FoundRelease> {
    let key = song_key(title);
    if let Some(a) = r.albums.iter().find(|a| !a.id.is_empty() && song_key(&a.title) == key && plays(a.artist.as_deref().unwrap_or(""), artist)) {
        return Some(FoundRelease::Album(a.clone()));
    }
    let mine = || r.tracks.iter().filter(|t| !t.id.is_empty() && plays(&t.artist, artist));
    // Un single peut être rangé dans un album d'un autre nom.
    let track = mine().find(|t| t.album.as_deref().is_some_and(|a| song_key(a) == key)).or_else(|| mine().find(|t| song_key(&t.title) == key));
    track.cloned().map(FoundRelease::Track)
}

/* ---------- Le top du moment ---------- */

/// Playlist « Top France » de Deezer.
pub const TOP_LIST: u64 = 1109890291;
pub const TOP_ALL: usize = 30;
/// Titres cherchés d'un coup sur SB'Music : celui qu'on touche et les suivants.
const TOP_QUEUE: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub short: String,
    pub artist: String,
    pub image: Option<String>,
}

impl Song {
    pub fn key(&self) -> String {
        format!("{}|{}", self.title, self.artist)
    }
}

/// Réponse Deezer → ses titres, `max` au plus.
pub fn songs_of(v: &Value, max: usize) -> Vec<Song> {
    let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let one = |t: &Value| {
        let title = text(&t["title"])?;
        Some(Song { short: text(&t["title_short"]).unwrap_or_else(|| title.clone()), title, artist: text(&t["artist"]["name"])?, image: cover(&t["album"]) })
    };
    v["data"].as_array().into_iter().flatten().filter_map(one).take(max).collect()
}

/// Combien en chercher, selon les requêtes libres : au moins le titre touché.
pub fn top_count(free: usize) -> usize {
    (free / TRIES).clamp(1, TOP_QUEUE)
}

/// Recherches à essayer l'une après l'autre jusqu'à trouver le titre : SB'Music peut ne pas le rendre
/// quand on tape le titre et l'artiste ensemble, alors qu'il le rend pour le titre seul.
const TRIES: usize = 3;
pub fn song_queries(s: &Song) -> [String; TRIES] {
    [format!("{} {}", s.short, s.artist), s.short.clone(), s.artist.clone()]
}

/// Ce titre parmi ceux trouvés sur SB'Music : jamais un autre titre du même artiste.
pub fn find_song(s: &Song, tracks: &[Track]) -> Option<Track> {
    let mine: Vec<(&Track, String)> = tracks.iter().filter(|t| !t.id.is_empty() && plays(&t.artist, &s.artist)).map(|t| (t, song_key(&t.title))).collect();
    let (long, short) = (song_key(&s.title), song_key(&s.short));
    let start = format!("{short} ");
    let exact = |k: &str| mine.iter().find(|t| t.1 == k);
    exact(&long).or_else(|| exact(&short)).or_else(|| mine.iter().find(|t| !short.is_empty() && t.1.starts_with(&start))).map(|t| t.0.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reco::algo::End;
    use serde_json::json;

    // Mêmes cas que web/test/homerows.test.mjs.
    fn t(id: &str, title: &str, artist: &str, album: &str) -> Track {
        Track { id: id.into(), title: title.into(), artist: artist.into(), album: Some(album.into()), ..Default::default() }
    }

    #[test]
    fn last_playlists_first() {
        let e = |at: i64, id: Option<&str>, played: f64| Listen { track: t("1", "1", "X", ""), at, played, duration: 200.0, end: End::Done, playlist: id.map(str::to_string) };
        let heard = heard_playlists(&[e(1, Some("a"), 200.0), e(4, Some("b"), 200.0), e(3, Some("a"), 200.0), e(5, Some("c"), 10.0), e(6, None, 200.0)]);
        assert_eq!(heard, ["b", "a"]);
        let order = |playing| heard_first(["x", "a", "y", "b"].map(|id| Playlist { id: id.into(), ..Default::default() }).to_vec(), &heard, playing).into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(order(None), ["b", "a", "x", "y"]);
        assert_eq!(order(Some("a")), ["a", "b", "x", "y"]);
    }

    #[test]
    fn my_podcasts_first() {
        let l = |ids: &[&str]| ids.iter().map(|id| Show { id: id.to_string(), ..Default::default() }).collect::<Vec<_>>();
        let ids = |l: Vec<Show>| l.into_iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(home_shows(l(&["b", "x"]), &l(&["a", "b", "c"]))), ["b", "x", "a", "c"]);
        assert_eq!(home_shows(vec![], &l(&["a"; 20])).len(), 12);
        assert!(home_shows(vec![], &[]).is_empty());
    }

    #[test]
    fn album_to_resume() {
        let now = 100 * 86_400_000;
        let e = |id: &str, album: &str, ago: i64, played: f64| Listen { track: Track { album_id: Some(album.into()), ..t(id, id, "X", "A") }, at: now - ago * 60_000, played, duration: 200.0, end: End::Done, playlist: None };
        let last = |l: &[Listen]| last_of_album(l, now).map(|t| t.id);
        assert_eq!(last(&[e("1", "a", 50, 200.0), e("2", "a", 40, 200.0), e("3", "b", 30, 200.0)]).as_deref(), Some("2"));
        assert_eq!(last(&[e("1", "a", 50, 200.0), e("1", "a", 40, 200.0), e("3", "b", 30, 200.0)]), None);
        assert_eq!(last(&[e("1", "a", 50, 200.0), e("9", "b", 45, 5.0), e("2", "a", 40, 200.0), e("3", "a", 30, 10.0)]).as_deref(), Some("2"));
        assert_eq!(last(&[e("1", "a", 11_000, 200.0), e("2", "a", 10_990, 200.0)]), None);
        assert_eq!(last(&[e("1", "", 50, 200.0), e("2", "", 40, 200.0)]), None);
        let l = ["1", "2", "3"].map(|id| t(id, id, "X", "A"));
        assert_eq!([next_in(&l, "2"), next_in(&l, "3"), next_in(&l, "9"), next_in(&l[..2], "1")], [Some(2), None, None, None]);
    }

    #[test]
    fn one_of_each_first() {
        assert_eq!(resume_order(vec!["e1", "e2", "e3"], Some("a"), vec!["r1", "r2"]), ["e1", "a", "r1"]);
        assert_eq!(resume_order(vec!["e1", "e2"], None, vec!["r1", "r2"]), ["e1", "r1", "e2"]);
        assert_eq!(resume_order(vec![], None, vec!["r1", "r2"]), ["r1", "r2"]);
    }

    #[test]
    fn recent_releases() {
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(artists_to_watch(&s(&["Ninho", "Tiësto"]), &s(&["tiesto", "PNL", ""])), ["Ninho", "tiesto", "PNL"]);
        assert_eq!(artists_to_watch(&"abcdefghijklm".chars().map(String::from).collect::<Vec<_>>(), &[]).len(), 10);
        let day = day_of("2026-12-25").unwrap();
        let a = |title: &str, date: &str| json!({ "title": title, "release_date": date });
        let lists = [
            ("X".to_string(), json!({ "data": [a("Vieux", "2026-10-01"), a("Un", "2026-12-01"), a("Deux", "2026-12-25"), a("Trois", "2026-12-18"), a("Demain", "2026-12-26"), a("Sans date", "0000-00-00")] })),
            ("Y".to_string(), json!({ "data": [a("deux", "2026-12-25"), a("Quatre", "2026-12-24")] })),
        ];
        let found: Vec<_> = releases_of(&lists, day).into_iter().map(|r| (r.title, r.artist, r.day - day)).collect();
        assert_eq!(found, [("Deux".into(), "X".into(), 0), ("Quatre".into(), "Y".into(), -1), ("Trois".to_string(), "X".to_string(), -7)]);
        assert_eq!([0, 1, 2, 6, 7].map(|n| when(day - n, day)), ["aujourd’hui", "hier", "mercredi", "samedi", "18 déc."]);
    }

    #[test]
    fn release_found_by_artist_and_title() {
        let title = "M.I.L.S 4 (feat. Z)";
        let r = Release { title: title.into(), artist: "Ninho".into(), image: None, day: 0 };
        assert_eq!(release_of(&release_id(&r)), Some(("Ninho", title)));
        assert_eq!(release_of("al4"), None);
        let album = |artist: &str| Album { id: "al".into(), title: "MILS 4".into(), artist: Some(artist.into()), ..Default::default() };
        let find = |albums: Vec<Album>, tracks: Vec<Track>| find_release("Ninho", title, &SearchResults { albums, tracks, ..Default::default() });
        assert_eq!(find(vec![album("Autre"), album("Ninho")], vec![]), Some(FoundRelease::Album(album("Ninho"))));
        let (in_album, single) = (t("1", "Intro", "Ninho, Z", "M.I.L.S 4"), t("2", "mils 4", "Ninho", "Autre"));
        assert_eq!(find(vec![], vec![single.clone(), in_album.clone()]), Some(FoundRelease::Track(in_album)));
        assert_eq!(find(vec![], vec![single.clone()]), Some(FoundRelease::Track(single)));
        assert_eq!(find(vec![], vec![t("3", "M.I.L.S 4", "Copie", "")]), None);
    }

    #[test]
    fn the_right_song_or_nothing() {
        let v = json!({ "data": [{ "title": "Come and Get Your Love (Single Version)", "title_short": "Come and Get Your Love", "artist": { "name": "Redbone" }, "album": { "cover_xl": "c" } }, { "title": "Sans artiste" }] });
        let l = songs_of(&v, TOP_ALL);
        let s = Song { title: "Come and Get Your Love (Single Version)".into(), short: "Come and Get Your Love".into(), artist: "Redbone".into(), image: Some("c".into()) };
        assert_eq!(l, std::slice::from_ref(&s));
        let (long, short, remaster) = (t("1", "Come And Get Your Love (Single Version)", "Redbone", ""), t("2", "Come and Get Your Love", "Redbone", ""), t("3", "Come and Get Your Love - Remastered", "Redbone", ""));
        let id = |l: &[&Track]| find_song(&s, &l.iter().map(|t| (*t).clone()).collect::<Vec<_>>()).map(|t| t.id);
        assert_eq!(id(&[&remaster, &short, &long]).as_deref(), Some("1"));
        assert_eq!(id(&[&remaster, &short]).as_deref(), Some("2"));
        assert_eq!(id(&[&remaster]).as_deref(), Some("3"));
        assert_eq!(id(&[&t("4", "Come and Get Your Love", "Reprise", ""), &t("5", "Autre", "Redbone", "")]), None);
        assert_eq!([0, 9, 32].map(top_count), [1, 3, 8]);
        assert_eq!(song_queries(&s), ["Come and Get Your Love Redbone", "Come and Get Your Love", "Redbone"]);
    }
}
