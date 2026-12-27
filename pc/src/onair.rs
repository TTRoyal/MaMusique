//! Radios en direct et podcasts, comme onair/OnAir.kt sur Android. SB'Music n'en a pas : les radios
//! viennent de l'annuaire public Radio Browser, les podcasts de celui d'Apple. Une station ou un
//! épisode circule comme un titre (`Track`) dont l'id a un préfixe et qui porte l'adresse du son.

use crate::api::models::Track;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const RADIO: &str = "radio:";
const PODCAST: &str = "podcast:";
/// Préfixe de l'« album » d'un épisode : son podcast.
const SHOW: &str = "show:";
const COUNTRY: &str = "FR";

/// Genres de radios : nom affiché, étiquette de l'annuaire.
pub const RADIO_GENRES: [(&str, &str); 9] = [
    ("Tout", ""),
    ("Pop", "pop"),
    ("Rock", "rock"),
    ("Rap", "hip hop"),
    ("Électro", "electro"),
    ("Jazz", "jazz"),
    ("Classique", "classical"),
    ("Infos", "news"),
    ("Années 80", "80s"),
];

/// Catégories de podcasts : nom affiché, numéro chez Apple.
pub const PODCAST_GENRES: [(&str, u32); 9] = [
    ("Tout", 0),
    ("Humour", 1303),
    ("Infos", 1489),
    ("Société", 1324),
    ("Histoire", 1487),
    ("True crime", 1488),
    ("Sport", 1545),
    ("Science", 1533),
    ("Tech", 1318),
];

impl Track {
    pub fn is_radio(&self) -> bool {
        self.id.starts_with(RADIO)
    }
    pub fn is_podcast(&self) -> bool {
        self.id.starts_with(PODCAST)
    }
    /// Pas un titre SB'Music : ni recommandations, ni transitions, ni playlists.
    pub fn is_on_air(&self) -> bool {
        self.is_radio() || self.is_podcast()
    }
    /// Le podcast d'un épisode.
    pub fn show_id(&self) -> Option<&str> {
        self.album_id.as_deref()?.strip_prefix(SHOW)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub image: Option<String>,
    /// Style ou pays, sous le nom.
    #[serde(default)]
    pub about: String,
}

impl Station {
    pub fn track(&self) -> Track {
        Track {
            id: format!("{RADIO}{}", self.id),
            title: self.name.clone(),
            artist: self.about.clone(),
            // `artist` laisse la place au titre qui passe à l'antenne ; celui-ci reste.
            album: Some(self.about.clone()),
            thumbnail: self.logo(),
            url: Some(self.url.clone()),
            ..Default::default()
        }
    }

    /// Grand logo connu de cette radio, sinon l'image de l'annuaire.
    pub fn logo(&self) -> Option<String> {
        logo(&self.name, self.image.as_deref())
    }

    pub fn of(t: &Track) -> Option<Station> {
        Some(Station {
            id: t.id.strip_prefix(RADIO)?.to_string(),
            name: t.title.clone(),
            url: t.url.clone()?,
            image: t.thumbnail.clone(),
            about: t.album.clone().unwrap_or_default(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Show {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub image: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Episode {
    pub track: Track,
    /// « 2026-12-23 »
    pub date: String,
    pub about: String,
}

#[derive(Clone, Debug, Default)]
pub struct ShowPage {
    pub show: Show,
    pub episodes: Vec<Episode>,
}

/* ---------- Annuaires ---------- */

/// Pour les annuaires et les flux : jamais le client de l'app, qui parle à SB'Music. Pas de durée
/// limite pour toute la réponse (une radio ne finit pas) : 20 s au plus sans rien recevoir.
pub fn http() -> &'static reqwest::blocking::Client {
    static C: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent("RadioPodcastPlayer/1.0")
            .build()
            .expect("client http")
    })
}

fn get(url: &str) -> Result<Value, String> {
    let r = http().get(url).timeout(Duration::from_secs(12)).send().map_err(|_| "Pas de réponse. Vérifie ta connexion.".to_string())?;
    if !r.status().is_success() {
        return Err(format!("L'annuaire a répondu une erreur ({}).", r.status().as_u16()));
    }
    r.json().map_err(|_| "Réponse illisible de l'annuaire.".to_string())
}

fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

fn some(s: String) -> Option<String> {
    Some(s).filter(|s| !s.is_empty())
}

fn enc(s: &str) -> String {
    urlencoding::encode(s).into_owned()
}

/// L'annuaire des radios a plusieurs serveurs : on passe au suivant quand l'un ne répond pas.
fn directory(query: &str) -> Result<Vec<Station>, String> {
    const HOSTS: [&str; 4] = ["all", "de1", "de2", "fi1"];
    static LAST: AtomicUsize = AtomicUsize::new(0);
    let first = LAST.load(Ordering::Relaxed);
    let mut error = String::new();
    for i in 0..HOSTS.len() {
        let n = (first + i) % HOSTS.len();
        match get(&format!("https://{}.api.radio-browser.info/json/stations/search?{query}&order=clickcount&reverse=true&hidebroken=true", HOSTS[n])) {
            Ok(v) => {
                LAST.store(n, Ordering::Relaxed);
                return Ok(stations_from(&v));
            }
            Err(e) => error = e,
        }
    }
    Err(error)
}

/// Stations lisibles par les deux apps, une seule par nom.
fn stations_from(v: &Value) -> Vec<Station> {
    let mut out: Vec<(String, bool, Station)> = vec![];
    for s in v.as_array().into_iter().flatten() {
        let url = some(text(s, "url_resolved")).unwrap_or_else(|| text(s, "url"));
        let codec = text(s, "codec").to_uppercase();
        let (id, name) = (text(s, "stationuuid"), text(s, "name"));
        // HLS : une liste de fichiers, pas un flux.
        if id.is_empty() || name.is_empty() || !url.starts_with("http") || s["hls"].as_i64() == Some(1) || !matches!(codec.as_str(), "MP3" | "AAC" | "AAC+") {
            continue;
        }
        // AAC+ : sur PC, seule la moitié grave du son est décodée. On préfère l'autre flux de la même radio.
        let good = codec != "AAC+";
        let mut about: Vec<String> = text(s, "tags").split(',').map(str::trim).filter(|t| !t.is_empty() && t.chars().count() < 20).take(2).map(capital).collect();
        if about.is_empty() {
            about.push(some(text(s, "country")).unwrap_or_else(|| "Radio".into()));
        }
        let station = Station { id, name, url, image: some(text(s, "favicon")).filter(|u| u.starts_with("http")), about: about.join(", ") };
        let key: String = station.name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        match out.iter_mut().find(|o| o.0 == key) {
            Some(o) if good && !o.1 => *o = (key, good, station),
            Some(_) => {}
            None => out.push((key, good, station)),
        }
    }
    out.into_iter().map(|o| o.2).collect()
}

/// L'annuaire n'a souvent qu'une petite icône : les grands logos des radios françaises, communs aux trois apps.
fn logo(name: &str, image: Option<&str>) -> Option<String> {
    static LOGOS: OnceLock<Vec<(&str, bool, &str)>> = OnceLock::new();
    // L'annuaire a parfois un logo propre à la webradio, assez grand.
    if image.is_some_and(|u| declared_size(u) >= 300) {
        return image.map(str::to_string);
    }
    let all = LOGOS.get_or_init(|| {
        let mut l = vec![];
        for line in include_str!("../../web/public/radios/logos.txt").lines().filter(|l| !l.starts_with('#')) {
            let mut names: Vec<&str> = line.split_whitespace().collect();
            let Some(url) = names.pop() else { continue };
            l.extend(names.iter().map(|n| (n.trim_start_matches('='), n.starts_with('='), url)));
        }
        l.sort_by_key(|x| std::cmp::Reverse(x.0.len()));
        l
    });
    let key = plain(name);
    let short = key.strip_prefix("radio").or_else(|| key.strip_prefix("le")).unwrap_or(&key);
    [key.as_str(), short].iter().find_map(|k| all.iter().find(|(n, exact, _)| if *exact { k == n } else { k.starts_with(n) })).map(|x| x.2.to_string()).or_else(|| image.map(str::to_string))
}

/// Sans accent, espace ni ponctuation.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// Première taille carrée écrite dans une adresse (« …/640x640/… »), 0 sinon.
fn declared_size(url: &str) -> u32 {
    url.match_indices('x')
        .find_map(|(i, _)| {
            let before = url[..i].rsplit(|c: char| !c.is_ascii_digit()).next()?;
            let after = url[i + 1..].split(|c: char| !c.is_ascii_digit()).next()?;
            (before == after && (2..=4).contains(&before.len())).then(|| before.parse().ok())?
        })
        .unwrap_or(0)
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Les radios les plus écoutées en France, d'un genre ou non ; complétées par celles d'ailleurs.
pub fn stations(tag: &str) -> Result<Vec<Station>, String> {
    let tagged = if tag.is_empty() { String::new() } else { format!("&tag={}", enc(tag)) };
    let mut list = directory(&format!("countrycode={COUNTRY}{tagged}&limit=150"))?;
    if list.len() < 12 {
        let more = directory(&format!("limit=60{tagged}")).unwrap_or_default();
        list.extend(more.into_iter().filter(|m| !list.iter().any(|s| s.id == m.id)).collect::<Vec<_>>());
    }
    Ok(list)
}

pub fn search_stations(q: &str) -> Result<Vec<Station>, String> {
    directory(&format!("name={}&limit=80", enc(q)))
}

fn show_from(v: &Value) -> Option<Show> {
    Some(Show {
        id: v["collectionId"].as_u64()?.to_string(),
        name: some(text(v, "collectionName"))?,
        author: text(v, "artistName"),
        image: some(text(v, "artworkUrl600")).or_else(|| some(text(v, "artworkUrl100"))),
    })
}

pub fn search_shows(q: &str) -> Result<Vec<Show>, String> {
    let v = get(&format!("https://itunes.apple.com/search?media=podcast&entity=podcast&country={COUNTRY}&limit=50&term={}", enc(q)))?;
    Ok(v["results"].as_array().into_iter().flatten().filter_map(show_from).collect())
}

/// Les podcasts les plus écoutés en France.
pub fn top_shows(genre: u32) -> Result<Vec<Show>, String> {
    let genre = if genre == 0 { String::new() } else { format!("/genre={genre}") };
    let v = get(&format!("https://itunes.apple.com/{}/rss/toppodcasts/limit=60{genre}/json", COUNTRY.to_lowercase()))?;
    Ok(top_from(&v))
}

fn top_from(v: &Value) -> Vec<Show> {
    let label = |v: &Value| v["label"].as_str().unwrap_or("").trim().to_string();
    let entries = match &v["feed"]["entry"] {
        Value::Array(a) => a.clone(),
        // Un seul résultat : pas de liste.
        o @ Value::Object(_) => vec![o.clone()],
        _ => vec![],
    };
    entries
        .iter()
        .filter_map(|e| {
            let image = e["im:image"].as_array().and_then(|a| a.last()).map(label).filter(|u| !u.is_empty());
            Some(Show {
                id: e["id"]["attributes"]["im:id"].as_str()?.to_string(),
                name: some(label(&e["im:name"]))?,
                author: label(&e["im:artist"]),
                image: image.map(|u| large(&u)),
            })
        })
        .collect()
}

/// Apple met la taille dans le nom de l'image : « …/170x170bb.png » → 600.
fn large(url: &str) -> String {
    match url.rsplit_once('/') {
        Some((dir, file)) if file.contains("bb.") => format!("{dir}/600x600bb.{}", file.rsplit('.').next().unwrap_or("jpg")),
        _ => url.to_string(),
    }
}

/// Un podcast et ses 200 derniers épisodes au plus.
pub fn show(id: &str) -> Result<ShowPage, String> {
    let v = get(&format!("https://itunes.apple.com/lookup?id={}&country={COUNTRY}&media=podcast&entity=podcastEpisode&limit=200", enc(id)))?;
    page_from(&v).ok_or_else(|| "Ce podcast n'est plus disponible.".to_string())
}

fn page_from(v: &Value) -> Option<ShowPage> {
    let results = v["results"].as_array()?;
    let show = results.iter().find(|r| r["kind"] == "podcast").or(results.first()).and_then(show_from)?;
    let mut episodes: Vec<Episode> = results
        .iter()
        .filter(|r| r["kind"] == "podcast-episode" && !r["episodeContentType"].as_str().is_some_and(|t| t != "audio"))
        .filter_map(|r| {
            Some(Episode {
                track: Track {
                    id: format!("{PODCAST}{}", r["trackId"].as_u64()?),
                    title: text(r, "trackName"),
                    artist: show.name.clone(),
                    album: Some(show.name.clone()),
                    album_id: Some(format!("{SHOW}{}", show.id)),
                    duration: r["trackTimeMillis"].as_f64().filter(|d| *d > 0.0).map(|d| d / 1000.0),
                    thumbnail: some(text(r, "artworkUrl600")).or_else(|| show.image.clone()),
                    url: Some(some(text(r, "episodeUrl"))?),
                    ..Default::default()
                },
                date: text(r, "releaseDate").chars().take(10).collect(),
                about: some(text(r, "shortDescription")).unwrap_or_else(|| text(r, "description")).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect(),
            })
        })
        .collect();
    episodes.sort_by(|a, b| b.date.cmp(&a.date));
    Some(ShowPage { show, episodes })
}

/// « 23 déc. 2026 »
pub fn nice_date(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    let p: Vec<usize> = iso.split('-').filter_map(|x| x.parse().ok()).collect();
    match p[..] {
        [y, m @ 1..=12, d] => format!("{d} {} {y}", MONTHS[m - 1]),
        _ => String::new(),
    }
}

/* ---------- Tes radios et podcasts, partagés entre tes appareils ---------- */

#[derive(Default, Serialize, Deserialize)]
struct Mine {
    #[serde(default)]
    stations: Vec<Station>,
    #[serde(default)]
    shows: Vec<Show>,
}

const FILE: &str = "onair.json";

fn mine() -> MutexGuard<'static, Mine> {
    static MINE: OnceLock<Mutex<Mine>> = OnceLock::new();
    MINE.get_or_init(|| Mutex::new(crate::store::read_json(FILE).unwrap_or_default())).lock().unwrap_or_else(|e| e.into_inner())
}

/// Au premier lancement avec les radios : ce que l'autre appareil a déjà envoyé est dans le journal.
pub fn init() {
    if crate::store::read_json::<Mine>(FILE).is_none() {
        crate::reco::log::apply(&crate::reco::log::on_air_events());
        crate::store::write_json(FILE, &*mine());
    }
    // Une fois : les épisodes envoyés par les autres appareils quand cette app ne les comprenait pas.
    const SHARED: &str = "episodes_shared";
    if crate::store::settings().get_bool(SHARED) != Some(true) {
        crate::reco::log::apply(&crate::reco::log::episode_events());
        crate::store::settings().set(SHARED, true);
    }
    // Ce qui n'est pas parti : épisodes d'avant le partage, ou app fermée brutalement.
    let ids: Vec<String> = progress().keys().cloned().collect();
    ids.iter().for_each(|id| share(id, 5.0));
}

pub fn my_stations() -> Vec<Station> {
    mine().stations.clone()
}

pub fn my_shows() -> Vec<Show> {
    mine().shows.clone()
}

/// Radio gardée, à partir de l'id du titre en lecture.
pub fn is_kept(track_id: &str) -> bool {
    track_id.strip_prefix(RADIO).is_some_and(|id| mine().stations.iter().any(|s| s.id == id))
}

pub fn is_followed(show_id: &str) -> bool {
    mine().shows.iter().any(|s| s.id == show_id)
}

pub fn keep(s: &Station, on: bool) {
    receive_station(s.clone(), on);
    crate::reco::log::on_air("station", serde_json::to_value(s).unwrap_or_default(), on);
}

pub fn follow(s: &Show, on: bool) {
    receive_show(s.clone(), on);
    crate::reco::log::on_air("show", serde_json::to_value(s).unwrap_or_default(), on);
}

pub fn receive_station(s: Station, on: bool) {
    let mut m = mine();
    m.stations.retain(|x| x.id != s.id);
    if on {
        m.stations.insert(0, s);
    }
    crate::store::write_json(FILE, &*m);
}

pub fn receive_show(s: Show, on: bool) {
    let mut m = mine();
    m.shows.retain(|x| x.id != s.id);
    if on {
        m.shows.insert(0, s);
    }
    crate::store::write_json(FILE, &*m);
}

/* ---------- Où tu en es dans chaque épisode, partagé entre tes appareils ---------- */

#[derive(Clone, Serialize, Deserialize)]
pub struct Progress {
    pub track: Track,
    pub position: f64,
    pub duration: f64,
    at: u64,
    /// Dernière position connue des autres appareils.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sent: Option<f64>,
}

impl Progress {
    /// Écouté jusqu'au générique.
    /// Part déjà écoutée, de 0 à 1.
    pub fn share(&self) -> f32 {
        if self.duration > 0.0 { (self.position / self.duration).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }
    pub fn done(&self) -> bool {
        self.duration > 0.0 && self.position >= self.duration - 30.0
    }
}

const PROGRESS: &str = "episodes.json";
const MAX_PROGRESS: usize = 300;
/// Pendant la lecture, les autres appareils sont prévenus à ce rythme (et à chaque pause).
const SHARE_EVERY: Duration = Duration::from_secs(120);
/// Épisodes avancés par un autre appareil, à rattraper par le lecteur s'il y est en pause.
static MOVED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn progress() -> MutexGuard<'static, HashMap<String, Progress>> {
    static P: OnceLock<Mutex<HashMap<String, Progress>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(crate::store::read_json(PROGRESS).unwrap_or_default())).lock().unwrap_or_else(|e| e.into_inner())
}

fn moved() -> MutexGuard<'static, Vec<String>> {
    MOVED.lock().unwrap_or_else(|e| e.into_inner())
}

fn store(p: &mut HashMap<String, Progress>, new: Progress) {
    p.insert(new.track.id.clone(), new);
    if p.len() > MAX_PROGRESS {
        if let Some(oldest) = p.values().min_by_key(|x| x.at).map(|x| x.track.id.clone()) {
            p.remove(&oldest);
        }
    }
    crate::store::write_json(PROGRESS, &*p);
}

/// L'épisode `t` en est à `position`. `settled` : pause ou changement, à partager tout de suite.
pub fn note(t: &Track, position: f64, duration: f64, settled: bool) {
    static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    if !t.is_podcast() || position < 5.0 || moved().contains(&t.id) {
        return;
    }
    {
        let mut p = progress();
        let old = p.get(&t.id);
        if old.is_none_or(|o| (o.position - position).abs() >= if settled { 0.5 } else { 3.0 }) {
            let sent = old.and_then(|o| o.sent);
            store(&mut p, Progress { track: t.clone(), position, duration, at: crate::player::now_ms(), sent });
        }
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if settled || last.as_ref().is_none_or(|(id, at)| *id != t.id || at.elapsed() >= SHARE_EVERY) {
        *last = Some((t.id.clone(), Instant::now()));
        share(&t.id, if settled { 0.5 } else { 5.0 });
    }
}

/// Un autre appareil joue l'épisode `t` et en est là maintenant : plus frais que le journal, qui ne le dit pas en continu.
pub fn live(t: &Track, position: f64, duration: f64) {
    if !t.is_podcast() || position <= 0.0 {
        return;
    }
    let mut p = progress();
    let sent = p.get(&t.id).and_then(|o| o.sent);
    store(&mut p, Progress { track: t.clone(), position, duration, at: crate::player::now_ms(), sent });
}

/// Envoie aux autres appareils où tu en es, s'ils ne le savent pas déjà à `least` secondes près.
fn share(id: &str, least: f64) {
    let p = {
        let mut all = progress();
        let Some(p) = all.get_mut(id).filter(|p| p.sent.is_none_or(|s| (s - p.position).abs() >= least)) else { return };
        p.sent = Some(p.position);
        let p = p.clone();
        crate::store::write_json(PROGRESS, &*all);
        p
    };
    crate::reco::log::episode(&p.track, p.position, p.duration, p.at as i64);
}

/// Position venue d'un autre appareil : la plus récente gagne.
pub fn receive_progress(track: Track, position: f64, duration: f64, at: u64) {
    if !track.is_podcast() {
        return;
    }
    let mut p = progress();
    if p.get(&track.id).is_some_and(|o| o.at >= at) {
        return;
    }
    moved().push(track.id.clone());
    store(&mut p, Progress { track, position, duration, at, sent: Some(position) });
}

/// Un autre appareil a avancé dans cet épisode depuis le dernier appel.
pub fn take_moved(id: &str) -> bool {
    let mut m = moved();
    let n = m.len();
    m.retain(|x| x != id);
    m.len() < n
}

pub fn progress_of(id: &str) -> Option<Progress> {
    progress().get(id).cloned()
}

/// Où reprendre un épisode : là où tu l'as laissé, ou au début s'il est fini.
pub fn resume_at(id: &str) -> f64 {
    progress_of(id).filter(|p| !p.done()).map_or(0.0, |p| p.position)
}

/// Épisodes commencés, le plus récent d'abord.
pub fn started() -> Vec<Progress> {
    let mut l: Vec<Progress> = progress().values().filter(|p| !p.done()).cloned().collect();
    l.sort_by_key(|p| std::cmp::Reverse(p.at));
    l.truncate(12);
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_one_playable_station_per_name() {
        let s = |id: &str, name: &str, codec: &str, hls: i64| json!({ "stationuuid": id, "name": name, "url_resolved": format!("https://x/{id}"), "codec": codec, "hls": hls, "tags": "pop,hits, dance", "favicon": "", "country": "France" });
        let l = stations_from(&json!([s("a", " FIP ", "AAC+", 0), s("b", "Radio du coin", "MP3", 0), s("c", "fip", "MP3", 0), s("d", "HLS", "AAC", 1), s("e", "?", "UNKNOWN", 0)]));
        assert_eq!(l.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["c", "b"]);
        assert_eq!((l[1].about.as_str(), &l[1].image), ("Pop, Hits", &None));
        let t = l[1].track();
        assert!(t.is_radio() && t.is_on_air() && !t.is_podcast());
        assert_eq!(Station::of(&t).as_ref(), Some(&l[1]));
    }

    #[test]
    fn finds_big_logos() {
        let l = |n: &str| logo(n, Some("https://x/favicon.ico")).unwrap();
        assert!(l("France Inter (128k)").contains("france-inter") && l("Le Mouv'").contains("mouv") && l("FIP Jazz").contains("fip"));
        assert!(l("Chérie FM").contains("4cd4ae07") && l("Radio Nostalgie France").contains("80875ba5"));
        assert_ne!(l("RTL"), l("RTL 2"));
        assert_ne!(l("BFM Business"), l("BFM Radio"));
        assert_eq!(l("RTL 102.5"), "https://x/favicon.ico");
        assert_eq!(logo("Inconnue", None), None);
        let own = "https://players.nrjaudio.fm/logos/640x640/NOSTA-WR--80-90.jpg";
        assert_eq!(logo("Nostalgie 80 90", Some(own)).as_deref(), Some(own));
        assert_ne!(logo("Nostalgie HQ", Some("https://img/80x80/640x640/a.png")).as_deref(), Some("https://img/80x80/640x640/a.png"));
    }

    #[test]
    fn reads_a_podcast() {
        let v = json!({ "results": [
            { "kind": "podcast", "collectionId": 42, "collectionName": "Histoires", "artistName": "Radio X", "artworkUrl600": "https://i/600.jpg" },
            { "kind": "podcast-episode", "trackId": 1, "trackName": "Un", "episodeUrl": "https://x/1.mp3", "trackTimeMillis": 60000, "releaseDate": "2026-12-01T05:00:00Z", "description": "a\n b", "episodeContentType": "audio" },
            { "kind": "podcast-episode", "trackId": 2, "trackName": "Deux", "episodeUrl": "https://x/2.mp3", "releaseDate": "2026-12-08T05:00:00Z" },
            { "kind": "podcast-episode", "trackId": 3, "trackName": "Vidéo", "episodeUrl": "https://x/3.mp4", "episodeContentType": "video", "releaseDate": "2026-12-09T05:00:00Z" },
        ] });
        let p = page_from(&v).unwrap();
        assert_eq!(p.episodes.iter().map(|e| e.track.title.as_str()).collect::<Vec<_>>(), ["Deux", "Un"]);
        let t = &p.episodes[1].track;
        assert_eq!((t.show_id(), t.duration, p.episodes[1].about.as_str()), (Some("42"), Some(60.0), "a b"));
        assert_eq!(nice_date(&p.episodes[1].date), "1 déc. 2026");
        assert!(page_from(&json!({ "results": [] })).is_none());
    }

    #[test]
    fn follows_the_latest_position() {
        let t = |id: &str| Track { id: format!("podcast:{id}"), ..Default::default() };
        let old = Progress { track: t("a"), position: 10.0, duration: 100.0, at: 50, sent: None };
        progress().insert("podcast:a".into(), old);
        receive_progress(t("a"), 5.0, 100.0, 49);
        assert_eq!(progress_of("podcast:a").unwrap().position, 10.0);
        assert!(!take_moved("podcast:a"));
        receive_progress(t("a"), 60.0, 100.0, 51);
        assert_eq!(resume_at("podcast:a"), 60.0);
        // Le lecteur, resté à 10 s, ne doit pas effacer ce qu'il n'a pas encore rattrapé.
        note(&t("a"), 10.0, 100.0, false);
        assert_eq!(progress_of("podcast:a").unwrap().position, 60.0);
        assert!(take_moved("podcast:a") && !take_moved("podcast:a"));
        live(&t("a"), 63.5, 100.0);
        assert_eq!(resume_at("podcast:a"), 63.5);
        progress().get_mut("podcast:a").unwrap().at = 51;
        receive_progress(t("a"), 80.0, 100.0, 52);
        assert!(started().is_empty() && resume_at("podcast:a") == 0.0);
        take_moved("podcast:a");
    }

    #[test]
    fn reads_the_top() {
        let e = json!({ "im:name": { "label": "A" }, "im:artist": { "label": "B" }, "id": { "attributes": { "im:id": "7" } }, "im:image": [{ "label": "https://i/a/55x55bb.png" }, { "label": "https://i/a/170x170bb.png" }] });
        let one = top_from(&json!({ "feed": { "entry": e } }));
        assert_eq!(one, top_from(&json!({ "feed": { "entry": [e] } })));
        assert_eq!((one[0].id.as_str(), one[0].image.as_deref()), ("7", Some("https://i/a/600x600bb.png")));
        assert!(top_from(&json!({ "feed": {} })).is_empty());
    }
}
