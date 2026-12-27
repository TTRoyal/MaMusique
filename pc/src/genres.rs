//! Page de recherche avant la frappe : les styles à parcourir, ce que leur page propose, et les
//! recherches récentes. SB'Music ne connaît pas les styles : les playlists publiques de Deezer disent
//! quels artistes en jouer. Mêmes styles et mêmes règles que web/public/js/genres.js et api/Genres.kt :
//! les modifier ensemble.

use crate::api::Api;
use crate::api::models::{Artist, Track};
use crate::api::search::{fold, matches};
use crate::api::split_artists;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub struct Genre {
    pub id: &'static str,
    pub name: &'static str,
    /// « #RRGGBB »
    pub color: &'static str,
    pub motif: &'static str,
    /// Ce qu'on cherche sur Deezer.
    pub query: &'static str,
    /// Joués quand Deezer ne répond pas.
    pub usual: &'static [&'static str],
}

const fn g(id: &'static str, name: &'static str, color: &'static str, motif: &'static str, query: &'static str, usual: &'static [&'static str]) -> Genre {
    Genre { id, name, color, motif, query, usual }
}

pub const GENRES: [Genre; 12] = [
    g("hard-techno", "Hard techno", "#3D78C2", "barres", "hard techno", &["Sara Landry", "Nico Moreno", "Klangkuenstler", "Kobosil", "I Hate Models", "999999999", "Trym", "Charlie Sparks"]),
    g("techno", "Techno", "#2E7D6B", "disque", "techno", &["Charlotte de Witte", "Adam Beyer", "Amelie Lens", "Enrico Sangiuliano", "Carl Cox", "Jeff Mills", "Ben Klock", "Nina Kraviz"]),
    g("house", "House", "#B5562B", "vagues", "house", &["Fisher", "Chris Lake", "MK", "Purple Disco Machine", "Kerri Chandler", "Frankie Knuckles", "Gorgon City", "Dom Dolla"]),
    g("trance", "Trance", "#3F5F9E", "bandes", "trance", &["Armin van Buuren", "Above & Beyond", "Paul van Dyk", "Ferry Corsten", "ATB", "Aly & Fila", "Cosmic Gate", "Gareth Emery"]),
    g("rap", "Rap", "#983A3A", "damier", "rap français", &["Ninho", "PNL", "Nekfeu", "Damso", "SCH", "Booba", "Vald", "Orelsan"]),
    g("hardstyle", "Hardstyle", "#8A6420", "sommets", "hardstyle", &["Headhunterz", "Brennan Heart", "Wildstylez", "Sub Zero Project", "Coone", "Da Tweekaz", "Sound Rush", "Noisecontrollers"]),
    g("synth-pop", "Synth-pop", "#35708F", "disque", "synthpop", &["Depeche Mode", "New Order", "Pet Shop Boys", "CHVRCHES", "M83", "The Human League", "Eurythmics", "a-ha"]),
    g("variete-francaise", "Variété française", "#4A628F", "vagues", "variété française", &["Jean-Jacques Goldman", "Francis Cabrel", "Céline Dion", "Michel Sardou", "Zaz", "Vianney", "Indochine", "Mylène Farmer"]),
    g("drum-and-bass", "Drum and bass", "#7A4A2C", "bandes", "drum and bass", &["Pendulum", "Chase & Status", "Sub Focus", "Netsky", "Noisia", "Andy C", "Wilkinson", "Dimension"]),
    g("disco", "Disco", "#2F6B4F", "damier", "disco", &["Chic", "Donna Summer", "Boney M.", "Gloria Gaynor", "Sister Sledge", "Village People", "Cerrone", "Bee Gees"]),
    g("afro", "Afro", "#9A5B1E", "sommets", "afro", &["Burna Boy", "Wizkid", "Davido", "Rema", "Tems", "Asake", "Black Coffee", "Ayra Starr"]),
    g("rock", "Rock", "#4B566B", "barres", "rock", &["Queen", "AC/DC", "Foo Fighters", "Arctic Monkeys", "Nirvana", "Red Hot Chili Peppers", "The Rolling Stones", "Muse"]),
];

pub fn genre(id: &str) -> Option<&'static Genre> {
    GENRES.iter().find(|g| g.id == id)
}

/// Les styles du plus au moins écouté (`names`, donnés par le serveur), puis les autres dans l'ordre habituel.
pub fn by_taste(names: &[String]) -> Vec<&'static Genre> {
    let mut all: Vec<_> = GENRES.iter().collect();
    all.sort_by_key(|g| names.iter().position(|n| n == g.name).unwrap_or(names.len())); // tri stable
    all
}

const HEARD: &str = "heard_styles";
const EVERY: &str = "all_styles";
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

/// Les styles du plus au moins écouté, selon la dernière réponse du serveur.
pub fn heard() -> Vec<String> {
    names(HEARD)
}

/// Tous les styles connus, les plus écoutés devant.
pub fn all() -> Vec<String> {
    names(EVERY)
}

fn names(key: &str) -> Vec<String> {
    let s = crate::store::settings();
    s.get(key).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| Some(v.as_str()?.to_string())).collect()
}

/// Les redemande, au plus toutes les dix minutes : l'ordre sert à la prochaine ouverture de la page.
pub fn ask_heard(api: Arc<Api>) {
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if asked.is_some_and(|t| t.elapsed() < Duration::from_secs(600)) {
        return;
    }
    *asked = Some(Instant::now());
    std::thread::spawn(move || match crate::server::call(&api, reqwest::Method::GET, "/v1/styles", None, 20) {
        Ok(v) if v["styles"].is_array() => {
            crate::store::settings().set(HEARD, v["styles"].clone());
            if v["all"].is_array() {
                crate::store::settings().set(EVERY, v["all"].clone());
            }
        }
        _ => *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None,
    });
}

/// Page d'un style : ses artistes du jour et leurs titres.
#[derive(Clone, Debug, Default)]
pub struct GenrePage {
    pub artists: Vec<Artist>,
    pub tracks: Vec<Track>,
}

const LISTS: usize = 3;
const MIN_TITLES: u64 = 20;
const ARTISTS: usize = 8;
/// Une page d'environ 32 titres : moins il y a d'artistes, plus chacun en a.
const TITLES: usize = 32;
const MIN_ARTISTS: usize = 3;
/// Les artistes changent d'un jour à l'autre et reviennent tous les trois jours.
const TURNS: i64 = 3;

/// Réponse Deezer → les playlists à lire : celles qui portent le nom du style, sinon les premières.
pub fn lists_for(v: &Value, query: &str) -> Vec<u64> {
    let all: Vec<(u64, &str)> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["nb_tracks"].as_u64().unwrap_or(0) >= MIN_TITLES)
        .filter_map(|p| Some((p["id"].as_u64()?, p["title"].as_str().unwrap_or(""))))
        .collect();
    let named: Vec<u64> = all.iter().filter(|p| matches(p.1, query)).map(|p| p.0).take(LISTS).collect();
    if named.is_empty() { all.iter().map(|p| p.0).take(LISTS).collect() } else { named }
}

/// Autant d'artistes que de recherches possibles sans attendre (`free`), de 3 à 8.
pub fn artists_now(mut names: Vec<String>, free: usize) -> Vec<String> {
    names.truncate(free.clamp(MIN_ARTISTS, ARTISTS));
    names
}

/// Titres d'une playlist Deezer : (titre, artiste).
pub fn songs_in(v: &Value) -> Vec<(String, String)> {
    let one = |t: &Value| Some((t["title"].as_str()?.to_string(), t["artist"]["name"].as_str()?.to_string()));
    v["data"].as_array().into_iter().flatten().filter_map(one).filter(|(t, a)| !t.is_empty() && !a.is_empty()).collect()
}

/// Artistes du jour : d'abord ceux que plusieurs playlists partagent, puis ceux qui y ont le plus de titres.
pub fn artists_of(lists: &[Vec<(String, String)>], day: i64) -> Vec<String> {
    struct Found {
        key: String,
        name: String,
        lists: HashSet<usize>,
        count: usize,
    }
    let mut found: Vec<Found> = vec![];
    for (i, songs) in lists.iter().enumerate() {
        for (_, artist) in songs {
            let key = fold(artist);
            if key.is_empty() || key == "various artists" {
                continue;
            }
            let at = found.iter().position(|f| f.key == key).unwrap_or_else(|| {
                found.push(Found { key, name: artist.clone(), lists: HashSet::new(), count: 0 });
                found.len() - 1
            });
            found[at].lists.insert(i);
            found[at].count += 1;
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse((f.lists.len(), f.count))); // tri stable
    let (today, later): (Vec<_>, Vec<_>) = found.into_iter().enumerate().partition(|(i, _)| *i as i64 % TURNS == day.rem_euclid(TURNS));
    today.into_iter().chain(later).map(|(_, f)| f.name).take(ARTISTS).collect()
}

/// Un titre de chaque artiste, puis un deuxième… sans doublon.
pub fn mix_of(by_artist: Vec<Vec<Track>>) -> Vec<Track> {
    let (mut ids, mut names) = (HashSet::new(), HashSet::new());
    let each = TITLES.div_ceil(by_artist.len().max(1));
    let lists: Vec<Vec<Track>> = by_artist
        .into_iter()
        .map(|l| {
            let mut l: Vec<Track> = l
                .into_iter()
                .filter(|t| {
                    let key = (fold(&t.title), fold(&t.artist));
                    !ids.contains(&t.id) && !names.contains(&key) && ids.insert(t.id.clone()) && names.insert(key)
                })
                .collect();
            l.truncate(each);
            l
        })
        .collect();
    (0..each).flat_map(|i| lists.iter().filter_map(move |l| l.get(i).cloned())).collect()
}

/// Titres trouvés avec le seul nom du style, rangés par artiste principal.
pub fn groups_of(tracks: Vec<Track>) -> Vec<(String, Vec<Track>)> {
    let mut groups: Vec<(String, Vec<Track>)> = vec![];
    for t in tracks {
        let name = split_artists(&t.artist).into_iter().next().unwrap_or_default();
        let key = fold(&name);
        if t.id.is_empty() || key.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|g| fold(&g.0) == key) {
            Some(g) => g.1.push(t),
            None => groups.push((name, vec![t])),
        }
    }
    groups.truncate(ARTISTS);
    groups
}

/* ---------- Recherches récentes ---------- */

const MAX_RECENT: usize = 10;
/// Événement qui efface toutes les recherches d'avant lui.
pub const ALL: &str = "all";

/// Un résultat de recherche ouvert ou lancé.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Artist(Artist),
    Album { id: String, title: String, artist: Option<String>, image: Option<String> },
    Playlist { id: String, name: String, image: Option<String> },
    Track(Track),
}

impl Found {
    /// Son identifiant dans le journal, tous types confondus.
    pub fn key(&self) -> String {
        match self {
            Found::Artist(a) => format!("artist:{}", a.id),
            Found::Album { id, .. } => format!("album:{id}"),
            Found::Playlist { id, .. } => format!("playlist:{id}"),
            Found::Track(t) => format!("track:{}", t.id),
        }
    }

    fn json(&self) -> Value {
        let (kind, title, by, image) = match self {
            Found::Artist(a) => ("artist", &a.name, None, &a.image),
            Found::Album { title, artist, image, .. } => ("album", title, artist.as_ref(), image),
            Found::Playlist { name, image, .. } => ("playlist", name, None, image),
            Found::Track(t) => ("track", &t.title, Some(&t.artist), &t.thumbnail),
        };
        let mut o = json!({ "id": self.key(), "kind": kind, "title": title });
        if let Some(by) = by {
            o["by"] = json!(by);
        }
        if let Some(image) = image {
            o["image"] = json!(image);
        }
        if let Found::Track(t) = self {
            o["track"] = crate::reco::log::track_json(t);
        }
        o
    }

    fn from(o: &Value) -> Option<Found> {
        let s = |k: &str| o[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let kind = o["kind"].as_str()?;
        let id = o["id"].as_str()?.strip_prefix(kind)?.strip_prefix(':')?.to_string();
        let (title, image) = (s("title").unwrap_or_default(), s("image"));
        Some(match kind {
            "artist" => Found::Artist(Artist { id, name: title, image }),
            "album" => Found::Album { id, title, artist: s("by"), image },
            "playlist" => Found::Playlist { id, name: title, image },
            "track" => Found::Track(crate::reco::log::track_from(&o["track"])?),
            _ => return None,
        })
    }
}

/// Les derniers événements `search` du journal, un par résultat.
type Searches = HashMap<String, Value>;
static SEARCHES: Mutex<Option<Searches>> = Mutex::new(None);

fn searches() -> MutexGuard<'static, Option<Searches>> {
    SEARCHES.lock().unwrap_or_else(|e| e.into_inner())
}

fn at(o: &Value) -> i64 {
    o["at"].as_i64().unwrap_or(0)
}

/// Événement du journal, noté ici ou sur un autre appareil.
pub fn receive(o: &Value) {
    let Some(id) = o["search"]["id"].as_str() else { return };
    // Pas encore lu : `recent` prendra tout le journal.
    if let Some(all) = searches().as_mut().filter(|all| all.get(id).is_none_or(|old| at(old) <= at(o))) {
        all.insert(id.to_string(), o.clone());
    }
}

/// La dernière d'abord ; `events` : un par résultat.
fn latest<'a>(events: impl Iterator<Item = &'a Value> + Clone) -> Vec<Found> {
    let wiped = events.clone().find(|o| o["search"]["id"] == ALL).map_or(0, at);
    let mut l: Vec<&Value> = events.filter(|o| o["on"] == true && at(o) > wiped).collect();
    l.sort_by_key(|o| std::cmp::Reverse(at(o)));
    l.into_iter().filter_map(|o| Found::from(&o["search"])).take(MAX_RECENT).collect()
}

/// Recherches récentes, tous appareils confondus.
pub fn recent() -> Vec<Found> {
    if searches().is_none() {
        // Lu sans tenir ce verrou : le journal a le sien.
        let read = crate::reco::log::search_events();
        searches().get_or_insert_with(|| read.into_iter().filter_map(|o| Some((o["search"]["id"].as_str()?.to_string(), o))).collect());
    }
    searches().as_ref().map(|m| latest(m.values())).unwrap_or_default()
}

pub fn remember(f: &Found) {
    crate::reco::log::search(f.json(), true);
}

/// Retire une recherche (`Found::key`), ou toutes (`ALL`).
pub fn forget(key: &str) {
    crate::reco::log::search(json!({ "id": key }), false);
}

/// À la déconnexion, une fois le journal vidé.
pub fn forget_account() {
    *searches() = None;
    crate::store::settings().set(HEARD, serde_json::Value::Null);
    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mêmes cas que web/test/genres.test.mjs.
    #[test]
    fn playlists_named_after_the_style() {
        let p = |id: u64, title: &str, n: u64| json!({ "id": id, "title": title, "nb_tracks": n });
        let v = json!({ "data": [p(1, "Best of 2026", 80), p(2, "Techno Hard 2026", 50), p(3, "Hard Techno", 5), p(4, "HARD TECHNO rave", 60), p(5, "hard techno", 90), p(6, "Hard techno 4", 90)] });
        assert_eq!(lists_for(&v, "hard techno"), [2, 4, 5]);
        assert_eq!(lists_for(&v, "trance"), [1, 2, 4]);
        assert!(lists_for(&Value::Null, "trance").is_empty());
        let v = json!({ "data": [{ "title": "A", "artist": { "name": "X" } }, { "title": "B" }, { "artist": { "name": "Y" } }] });
        assert_eq!(songs_in(&v), [("A".to_string(), "X".to_string())]);
    }

    #[test]
    fn artists_shared_first_and_new_each_day() {
        let l = |names: &[&str]| names.iter().map(|a| ("t".to_string(), a.to_string())).collect::<Vec<_>>();
        let lists = [l(&["Solo", "Solo", "Solo", "Élan", "Various Artists"]), l(&["elan", "Deux", "Deux", "Un"])];
        assert_eq!(artists_of(&lists, 0), ["Élan", "Un", "Solo", "Deux"]);
        assert_eq!(artists_of(&lists, 1), ["Solo", "Élan", "Deux", "Un"]);
        assert_eq!(artists_of(&[l(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"])], 2).len(), 8);
    }

    #[test]
    fn songs_alternate_without_duplicates() {
        let t = |id: &str, title: &str, artist: &str| Track { id: id.into(), title: title.into(), artist: artist.into(), ..Default::default() };
        let a = vec![t("1", "A", "X"), t("2", "a", "x"), t("3", "B", "X & Y"), t("4", "C", "X"), t("5", "D", "X"), t("6", "E", "X")];
        let b = vec![t("3", "B", "X & Y"), t("7", "F", "Y")];
        assert_eq!(mix_of(vec![a, b]).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["1", "7", "3", "4", "5", "6"]);
    }

    #[test]
    fn fewer_artists_when_few_searches_are_left() {
        let now = |free| artists_now("abcdefghij".chars().map(String::from).collect(), free).len();
        assert_eq!([now(0), now(5), now(32)], [3, 5, 8]);
    }

    #[test]
    fn songs_of_the_style_name_grouped_by_artist() {
        let t = |id: &str, artist: &str| Track { id: id.into(), title: id.into(), artist: artist.into(), ..Default::default() };
        let found = groups_of(vec![t("1", "Élan"), t("2", "Deux & Élan"), t("3", "elan"), t("", "Sans id"), t("4", "")]);
        let ids: Vec<(&str, Vec<&str>)> = found.iter().map(|g| (g.0.as_str(), g.1.iter().map(|x| x.id.as_str()).collect())).collect();
        assert_eq!(ids, [("Élan", vec!["1", "3"]), ("Deux", vec!["2"])]);
        assert_eq!(groups_of("abcdefghijkl".chars().map(|c| t(&c.to_string(), &c.to_string())).collect()).len(), 8);
    }

    #[test]
    fn most_heard_styles_first() {
        let ids = |names: &[&str]| by_taste(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>()).iter().map(|g| g.id).collect::<Vec<_>>();
        assert_eq!(ids(&["Rap", "Dance", "Techno"])[..4], ["rap", "techno", "hard-techno", "house"]);
        assert_eq!(ids(&[]), GENRES.iter().map(|g| g.id).collect::<Vec<_>>());
    }

    #[test]
    fn recent_searches() {
        let e = |id: &str, at: i64, on: bool| json!({ "at": at, "on": on, "search": { "id": id, "kind": "artist", "title": id } });
        let l = [e("artist:a", 5, true), e("artist:b", 9, true), e("artist:c", 7, false), e("artist:d", 2, true), e("all", 3, false)];
        assert_eq!(latest(l.iter()).iter().map(Found::key).collect::<Vec<_>>(), ["artist:b", "artist:a"]);
        let many: Vec<Value> = (0..30).map(|i| e(&format!("artist:{i}"), i, true)).collect();
        assert_eq!(latest(many.iter()).len(), 10);
        for f in [
            Found::Artist(Artist { id: "name:X".into(), name: "X".into(), image: None }),
            Found::Album { id: "1".into(), title: "T".into(), artist: Some("A".into()), image: Some("i".into()) },
            Found::Track(Track { id: "2".into(), title: "T".into(), artist: "A".into(), ..Default::default() }),
        ] {
            assert_eq!(Found::from(&f.json()), Some(f));
        }
    }

    #[test]
    fn styles_have_a_cover() {
        for g in &GENRES {
            assert_eq!(g.usual.iter().collect::<HashSet<_>>().len(), 8, "{}", g.id);
            let base = crate::playlists::parse_hex(g.color).unwrap();
            let img = crate::playlists::draw(&format!("drawn:{}::{}", g.motif, g.color), 64).unwrap();
            assert!(img.pixels().iter().any(|p| *p == base) && img.pixels().iter().any(|p| *p != base), "{}", g.id);
        }
    }
}
