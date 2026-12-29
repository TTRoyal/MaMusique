//! Journal des écoutes et des « Je n'aime pas » (events.jsonl) : un objet JSON par ligne, même
//! format que sur Android (app/…/reco/EventLog.kt). Chaque ligne a un `uid` unique et ne change
//! plus : deux journaux se fusionnent en gardant une ligne par `uid`.
//!
//!     {"v":1,"uid":"…","device":"pc","deviceId":"…","type":"listen","at":<ms>,"track":{…},"played":<s>,"duration":<s>,"end":"done|skip|stop"}
//!       et les circonstances de l'écoute (« Une écoute » dans server/README.md)
//!     {"v":1,"uid":"…","device":"pc","deviceId":"…","type":"dislike","at":<ms>,"track":{…},"on":true}
//!     {…,"type":"like","at":<ms>,"track":{…},"on":true}   (titre liké ou plus ; le compte SB'Music fait foi, ceci garde la date)
//!     {…,"type":"hide","at":<ms>,"playlist":{"id":"…"},"on":true}
//!     {…,"type":"follow","at":<ms>,"artist":{"name":"…","image":"…"},"on":true}
//!     {…,"type":"playlist","at":<ms>,"playlist":{"id":"…"},"settings":{…}}   (tous les réglages, voir playlists.rs)
//!     {…,"type":"setting","at":<ms>,"setting":{"id":"transition"},"value":"dj"}   (réglages communs, voir shared.rs)
//!     {…,"type":"search","at":<ms>,"search":{"id":"artist:…","kind":"artist|album|track|playlist","title":"…","by":"…","image":"…","track":{…}},"on":true}   (résultat de recherche ouvert, voir genres.rs)
//!     {…,"type":"onair","at":<ms>,"track":{…},"played":<s>}   (temps de radio ou de podcast, pour le bilan seulement ; jamais une écoute)
//!     {…,"type":"episode","at":<ms>,"track":{…},"position":<s>,"duration":<s>}   (où tu en es dans un épisode de podcast)

use super::algo::{End, Listen};
use crate::api::models::Track;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX: usize = 4000;
const KEEP: usize = 3000;
static LOCK: Mutex<()> = Mutex::new(());

fn file() -> PathBuf {
    crate::store::data_dir().join("events.jsonl")
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn uid() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// Identifiant de cette installation, créé une fois.
pub fn device_id() -> String {
    let mut s = crate::store::settings();
    s.get_str("device_id").unwrap_or_else(|| {
        let id = uid();
        s.set("device_id", id.clone());
        id
    })
}

pub fn track_json(t: &Track) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(t.id));
    m.insert("title".into(), json!(t.title));
    m.insert("artist".into(), json!(t.artist));
    for (k, v) in [("artistId", &t.artist_id), ("album", &t.album), ("albumId", &t.album_id), ("thumbnail", &t.thumbnail), ("url", &t.url)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    if let Some(d) = t.duration {
        m.insert("duration".into(), json!(d));
    }
    Value::Object(m)
}

pub fn track_from(v: &Value) -> Option<Track> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    Some(Track {
        id: s("id")?,
        title: s("title").unwrap_or_default(),
        artist: s("artist").unwrap_or_default(),
        artist_id: s("artistId"),
        album: s("album"),
        album_id: s("albumId"),
        duration: v.get("duration").and_then(Value::as_f64),
        thumbnail: s("thumbnail"),
        url: s("url"),
    })
}

/// Les circonstances d'une écoute, gardées pour plus tard (voir server/README.md).
#[derive(Clone, Default)]
pub struct How {
    /// Quand le son est parti (ms).
    pub start: i64,
    /// Où en était le titre au début et à la fin (s).
    pub from: f64,
    pub to: f64,
    pub volume: f32,
    /// Nom de la liste lancée.
    pub source: String,
    /// Ajouté par la suite automatique.
    pub auto: bool,
    pub shuffle: bool,
    /// « one » ou « all ».
    pub repeat: Option<&'static str>,
}

/// Décalage avec l'heure universelle, en minutes : l'heure qu'il était là où tu étais.
fn zone() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

fn listen_json(l: &Listen, h: &How) -> Value {
    let r = |x: f64| (x * 10.0).round() / 10.0;
    let end = match l.end {
        End::Done => "done",
        End::Skip => "skip",
        End::Stop => "stop",
    };
    let mut o = json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "listen", "at": l.at, "track": track_json(&l.track),
        "played": r(l.played), "duration": r(l.duration), "end": end, "start": h.start, "from": r(h.from), "to": r(h.to),
        "volume": (h.volume as f64 * 100.0).round() / 100.0, "tz": zone(), "app": crate::config::build_number() });
    if !h.source.is_empty() {
        o["source"] = json!(h.source);
    }
    for (k, on) in [("auto", h.auto), ("shuffle", h.shuffle)] {
        if on {
            o[k] = json!(true);
        }
    }
    if let Some(v) = h.repeat {
        o["repeat"] = json!(v);
    }
    if let Some(id) = &l.playlist {
        o["playlist"] = json!({ "id": id });
    }
    o
}

fn outbox() -> PathBuf {
    crate::store::data_dir().join("outbox.jsonl")
}

fn lines(p: &PathBuf) -> Vec<String> {
    std::fs::read_to_string(p).unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect()
}

fn add(p: &PathBuf, lines: &[String]) -> std::io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    std::fs::OpenOptions::new().create(true).append(true).open(p)?.write_all((lines.join("\n") + "\n").as_bytes())
}

fn replace(p: &PathBuf, lines: &[String]) -> std::io::Result<()> {
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, lines.iter().map(|l| format!("{l}\n")).collect::<String>())?;
    std::fs::rename(tmp, p)
}

/// Premier lancement avec la synchro : tout ce qui est déjà noté est à envoyer, ainsi que les
/// « Je n'aime pas » d'avant le journal (sans date : `at` vaut 1, un choix plus récent gagne).
fn prepare_outbox() {
    if outbox().exists() {
        return share_lists();
    }
    let mut all = lines(&file());
    let s = parse(all.iter().map(String::as_str));
    let old: Vec<String> = crate::api::disliked()
        .into_iter()
        .filter(|id| !s.disliked.iter().any(|t| t.id == *id))
        .map(|id| {
            let t = s.listens.iter().map(|l| &l.track).find(|t| t.id == id).cloned().unwrap_or(Track { id, ..Default::default() });
            dislike_json(&t, true, 1).to_string()
        })
        .collect();
    let _ = add(&file(), &old);
    all.extend(old);
    let _ = replace(&outbox(), &all);
    share_lists();
}

/// Ajoute au journal et à ce qui reste à envoyer au serveur.
fn append(v: Value) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    prepare_outbox();
    let l = [v.to_string()];
    let _ = add(&file(), &l);
    let _ = add(&outbox(), &l);
}

/// Les plus anciens événements pas encore envoyés.
pub fn pending(max: usize) -> Vec<String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    prepare_outbox();
    lines(&outbox()).into_iter().take(max).collect()
}

/// Les `sent` premiers événements en attente sont arrivés au serveur ; `received` vient de lui.
/// Rend les choix qui ont pu changer, dans leur état actuel, pour `apply`.
pub fn commit(sent: usize, received: &[Value]) -> std::io::Result<Vec<Value>> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let uid = |v: &Value| v.get("uid").and_then(Value::as_str).map(str::to_string);
    let mut all = lines(&file());
    let mut known: HashSet<String> = all.iter().filter_map(|l| serde_json::from_str(l).ok()).filter_map(|v: Value| uid(&v)).collect();
    let fresh: Vec<&Value> = received.iter().filter(|v| uid(v).is_some_and(|u| known.insert(u))).collect();
    let new: Vec<String> = fresh.iter().map(|v| v.to_string()).collect();
    add(&file(), &new)?;
    if fresh.iter().any(|v| v["type"] == "listen") {
        crate::player::history::changed();
    }
    all.extend(new);
    let mut latest = choices(all.iter().map(String::as_str));
    let changed = fresh.iter().filter_map(|v| latest.remove(&choice(v)?)).collect();
    if sent > 0 {
        replace(&outbox(), &lines(&outbox())[sent..])?;
    }
    Ok(changed)
}

/// Un choix (type et cible) que chaque appareil peut faire et défaire : le plus récent gagne.
type Choice = (&'static str, String);

fn choice(o: &Value) -> Option<Choice> {
    let s = |a: &str, b: &str| o.get(a)?.get(b)?.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    match o.get("type")?.as_str()? {
        "dislike" => Some(("dislike", s("track", "id")?)),
        "hide" => Some(("hide", s("playlist", "id")?)),
        "follow" => Some(("follow", artist_key(&s("artist", "name")?))),
        "playlist" => Some(("playlist", s("playlist", "id")?)),
        "station" => Some(("station", s("station", "id")?)),
        "show" => Some(("show", s("show", "id")?)),
        "setting" => Some(("setting", s("setting", "id")?)),
        "episode" => Some(("episode", s("track", "id")?)),
        "search" => Some(("search", s("search", "id")?)),
        _ => None,
    }
}

fn artist_key(name: &str) -> String {
    crate::api::clean_artist_name(name).to_lowercase()
}

fn is_on(o: &Value) -> bool {
    o.get("on").and_then(Value::as_bool) == Some(true)
}

/// Pour chaque choix, son événement le plus récent. À la même date (`at` à 1 : date inconnue), le
/// plus grand `uid` gagne, pour que tous les appareils gardent le même.
fn choices<'a>(lines: impl Iterator<Item = &'a str>) -> HashMap<Choice, Value> {
    let at = |o: &Value| (o.get("at").and_then(Value::as_i64).unwrap_or(0), o.get("uid").and_then(Value::as_str).unwrap_or("").to_string());
    let mut m: HashMap<Choice, Value> = HashMap::new();
    for o in lines.filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let Some(c) = choice(&o) else { continue };
        if m.get(&c).is_none_or(|old| at(old) <= at(&o)) {
            m.insert(c, o);
        }
    }
    m
}

/// Applique dans l'app des choix venus du journal.
pub fn apply(list: &[Value]) {
    for o in list {
        match choice(o) {
            Some(("dislike", id)) => crate::api::set_disliked(&id, is_on(o)),
            Some(("hide", id)) => crate::api::hide_playlist(&id, is_on(o)),
            Some(("playlist", _)) => {
                crate::playlists::receive(o);
                continue;
            }
            Some(("setting", id)) => {
                crate::shared::receive(&id, &o["value"]);
                continue;
            }
            Some(("station", _)) => {
                if let Ok(s) = serde_json::from_value(o["station"].clone()) {
                    crate::onair::receive_station(s, is_on(o));
                }
                continue;
            }
            Some(("show", _)) => {
                if let Ok(s) = serde_json::from_value(o["show"].clone()) {
                    crate::onair::receive_show(s, is_on(o));
                }
                continue;
            }
            Some(("search", _)) => {
                crate::genres::receive(o);
                continue;
            }
            Some(("episode", _)) => {
                if let (Some(t), Some(position)) = (track_from(&o["track"]), o["position"].as_f64()) {
                    crate::onair::receive_progress(t, position, o["duration"].as_f64().unwrap_or(0.0), o["at"].as_u64().unwrap_or(0));
                }
                continue;
            }
            Some(("follow", _)) => {
                let a = &o["artist"];
                crate::api::set_followed_name(a["name"].as_str().unwrap_or(""), a["image"].as_str(), is_on(o));
            }
            _ => continue,
        }
        if !matches!(choice(o), Some(("dislike", _))) {
            super::sync::LISTS_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Une seule fois : réunit les playlists masquées et les artistes suivis d'avant leur partage.
/// Ceux d'ici partent avec `at` à 1 (date inconnue), et ceux que l'autre appareil a envoyés
/// quand cette app ne les comprenait pas encore sont repris du journal.
fn share_lists() {
    share_settings();
    const DONE: &str = "lists_shared";
    if crate::store::settings().get_bool(DONE) == Some(true) {
        return;
    }
    let mut known = choices(lines(&file()).iter().map(String::as_str));
    known.retain(|c, _| c.0 == "hide" || c.0 == "follow");
    let hidden = crate::api::hidden_playlists().into_iter().map(|id| hide_json(&id, 1));
    let followed = crate::api::followed_names().into_iter().map(|a| follow_json(&a.name, a.image.as_deref(), true, 1));
    let old: Vec<String> = hidden.chain(followed).filter(|o| choice(o).is_some_and(|c| !known.contains_key(&c))).map(|o| o.to_string()).collect();
    apply(&known.into_values().collect::<Vec<_>>());
    // D'abord ce qui part : une coupure entre les deux ferait au pire un envoi en double.
    if add(&outbox(), &old).is_ok() && add(&file(), &old).is_ok() {
        crate::store::settings().set(DONE, true);
    }
}

fn setting_json(id: &str, value: Value, at: i64) -> Value {
    json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "setting", "at": at, "setting": { "id": id }, "value": value })
}

/// Réglage commun à tous les appareils.
pub fn setting(id: &str, value: Value) {
    append(setting_json(id, value, now_ms()));
    super::sync::wake();
}

/// Une seule fois, comme `share_lists` : réunit les réglages d'avant leur partage.
fn share_settings() {
    // À renommer quand `shared::KEYS` grandit, pour réunir aussi les nouveaux réglages.
    const DONE: &str = "settings_shared_8";
    if crate::store::settings().get_bool(DONE) == Some(true) {
        return;
    }
    let mut known = choices(lines(&file()).iter().map(String::as_str));
    known.retain(|c, _| c.0 == "setting");
    let mine = |k: &&str| {
        // Verrou rendu avant `setting_json`, qui lit aussi les réglages.
        let v = crate::store::settings().get(k).cloned();
        v.map(|v| setting_json(k, v, 1))
    };
    let old: Vec<String> = crate::shared::KEYS.iter().filter(|k| !known.contains_key(&("setting", k.to_string()))).filter_map(mine).map(|o| o.to_string()).collect();
    apply(&known.into_values().collect::<Vec<_>>());
    if add(&outbox(), &old).is_ok() && add(&file(), &old).is_ok() {
        crate::store::settings().set(DONE, true);
    }
}

/// Du temps passé sur une radio ou un épisode de podcast : pour le bilan seulement.
pub fn air(t: &Track, played: f64) {
    append(json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "onair", "at": now_ms(), "track": track_json(t), "played": (played * 10.0).round() / 10.0, "tz": zone(), "app": crate::config::build_number() }));
    super::sync::wake();
}

/// Titre liké, ou plus : SB'Music garde les likes mais pas leur date.
pub fn like(t: &Track, on: bool) {
    append(json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "like", "at": now_ms(), "track": track_json(t), "on": on }));
    super::sync::wake();
}

pub fn listen(l: &Listen, how: &How) {
    append(listen_json(l, how));
    super::sync::wake();
}

fn dislike_json(t: &Track, on: bool, at: i64) -> Value {
    json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "dislike", "at": at, "track": track_json(t), "on": on })
}

pub fn dislike(t: &Track, on: bool) {
    append(dislike_json(t, on, now_ms()));
    super::sync::wake();
}

fn hide_json(id: &str, at: i64) -> Value {
    json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "hide", "at": at, "playlist": { "id": id }, "on": true })
}

/// Playlist masquée parce que SB'Music ne permet pas de la supprimer.
pub fn hide(id: &str) {
    append(hide_json(id, now_ms()));
    super::sync::wake();
}

fn follow_json(name: &str, image: Option<&str>, on: bool, at: i64) -> Value {
    let mut artist = json!({ "name": name });
    if let Some(i) = image {
        artist["image"] = json!(i);
    }
    json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "follow", "at": at, "artist": artist, "on": on })
}

/// Artiste suivi (ou plus suivi) par son nom, faute d'identifiant SB'Music.
pub fn follow(name: &str, on: bool) {
    let key = artist_key(name);
    let image = crate::api::followed_names().into_iter().find(|a| artist_key(&a.name) == key).and_then(|a| a.image);
    append(follow_json(name, image.as_deref(), on, now_ms()));
    super::sync::wake();
}

/// Tous les réglages d'une playlist.
pub fn playlist(id: &str, settings: &crate::playlists::Style, at: i64) {
    append(json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "playlist", "at": at, "playlist": { "id": id }, "settings": settings }));
    super::sync::wake();
}

/// Radio gardée (`station`) ou podcast suivi (`show`), ou plus.
pub fn on_air(kind: &str, what: Value, on: bool) {
    let mut o = json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": kind, "at": now_ms(), "on": on });
    o[kind] = what;
    append(o);
    super::sync::wake();
}

/// Où tu en es dans un épisode de podcast.
pub fn episode(t: &Track, position: f64, duration: f64, at: i64) {
    let r = |x: f64| (x * 10.0).round() / 10.0;
    append(json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "episode", "at": at, "track": track_json(t), "position": r(position), "duration": r(duration) }));
    super::sync::wake();
}

/// Résultat de recherche ouvert (`on`), ou retiré des recherches récentes.
pub fn search(what: Value, on: bool) {
    let o = json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "search", "at": now_ms(), "search": what, "on": on });
    append(o.clone());
    crate::genres::receive(&o);
    super::sync::wake();
}

/// Les recherches déjà dans le journal, une par résultat.
pub fn search_events() -> Vec<Value> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    choices(lines(&file()).iter().map(String::as_str)).into_iter().filter(|(c, _)| c.0 == "search").map(|(_, o)| o).collect()
}

/// Les positions déjà dans le journal, les plus récentes seulement.
pub fn episode_events() -> Vec<Value> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    choices(lines(&file()).iter().map(String::as_str)).into_iter().filter(|(c, _)| c.0 == "episode").map(|(_, o)| o).collect()
}

/// Oublie les positions et les recherches remplacées par une plus récente.
fn drop_replaced(all: &mut Vec<String>) {
    let parsed = |l: &String| serde_json::from_str::<Value>(l).ok().filter(|o| o["type"] == "episode" || o["type"] == "search");
    let latest: HashSet<String> = choices(all.iter().map(String::as_str)).into_iter().filter(|(c, _)| matches!(c.0, "episode" | "search")).map(|(_, o)| o["uid"].to_string()).collect();
    all.retain(|l| parsed(l).is_none_or(|o| latest.contains(&o["uid"].to_string())));
}

/// Les radios et podcasts du journal, du plus ancien au plus récent.
pub fn on_air_events() -> Vec<Value> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut l: Vec<Value> = choices(lines(&file()).iter().map(String::as_str)).into_iter().filter(|(c, _)| matches!(c.0, "station" | "show")).map(|(_, o)| o).collect();
    l.sort_by_key(|o| o["at"].as_i64());
    l
}

/// Les réglages de playlists déjà dans le journal, les plus récents seulement.
pub fn playlist_events() -> Vec<Value> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    choices(lines(&file()).iter().map(String::as_str)).into_iter().filter(|(c, _)| c.0 == "playlist").map(|(_, o)| o).collect()
}

#[derive(Default)]
pub struct Snapshot {
    pub listens: Vec<Listen>,
    pub disliked: Vec<Track>,
}

fn parse<'a>(lines: impl Iterator<Item = &'a str> + Clone) -> Snapshot {
    let listens = lines
        .clone()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|o| o.get("type").and_then(Value::as_str) == Some("listen"))
        .filter_map(|o| {
            let num = |k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            let end = match o.get("end").and_then(Value::as_str) {
                Some("done") => End::Done,
                Some("skip") => End::Skip,
                _ => End::Stop,
            };
            Some(Listen { track: o.get("track").and_then(track_from)?, at: o.get("at").and_then(Value::as_i64).unwrap_or(0), played: num("played"), duration: num("duration"), end, playlist: o["playlist"]["id"].as_str().map(str::to_string) })
        })
        .collect();
    Snapshot { listens, disliked: choices(lines).into_values().filter(is_on).filter_map(|o| track_from(o.get("track")?)).collect() }
}

pub fn read() -> Snapshot {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = lines(&file());
    if all.len() > MAX {
        // On garde tous les « Je n'aime pas » et les écoutes les plus récentes (l'autre appareil
        // peut en envoyer d'anciennes : l'ordre des lignes ne suffit pas).
        let at = |l: &String| serde_json::from_str::<Value>(l).ok().filter(|o| o.get("type").and_then(Value::as_str) == Some("listen")).map(|o| o.get("at").and_then(Value::as_i64).unwrap_or(0));
        let mut dates: Vec<i64> = all.iter().filter_map(at).collect();
        dates.sort_unstable();
        let from = dates[dates.len().saturating_sub(KEEP)..].first().copied().unwrap_or(0);
        all.retain(|l| at(l).is_none_or(|a| a >= from));
        drop_replaced(&mut all);
        let _ = replace(&file(), &all);
    }
    parse(all.iter().map(String::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_both_formats() {
        let t = Track { id: "1".into(), title: "É".into(), artist: "A".into(), album_id: Some("x".into()), duration: Some(180.5), ..Default::default() };
        let l = Listen { track: t.clone(), at: 1_797_948_000_000, played: 12.34, duration: 180.5, end: End::Skip, playlist: Some("p".into()) };
        let android = r#"{"v":1,"uid":"u","device":"android","type":"dislike","at":5,"track":{"id":"2","title":"B","artist":"C"},"on":true}"#;
        let how = How { start: 1_797_947_980_000, from: 3.0, to: 15.34, volume: 0.8, source: "ton mix du jour".into(), auto: true, shuffle: false, repeat: Some("all") };
        let v = listen_json(&l, &how);
        assert_eq!((v["start"].as_i64(), v["from"].as_f64(), v["to"].as_f64(), v["volume"].as_f64()), (Some(how.start), Some(3.0), Some(15.3), Some(0.8)));
        assert_eq!((&v["source"], &v["auto"], v.get("shuffle"), &v["repeat"]), (&json!("ton mix du jour"), &json!(true), None, &json!("all")));
        assert!(v["tz"].is_i64());
        let text = format!("{}\nligne abîmée\n{android}", listen_json(&l, &how));
        let s = parse(text.lines());
        assert_eq!(s.listens.len(), 1);
        assert_eq!(s.listens[0].playlist.as_deref(), Some("p"));
        assert_eq!((&s.listens[0].track, s.listens[0].at, s.listens[0].played, s.listens[0].end), (&t, l.at, 12.3, End::Skip));
        assert_eq!(s.disliked[0].id, "2");
        assert_eq!(uid().len(), 36);
        // Le choix le plus récent gagne, quel que soit l'ordre d'arrivée.
        let off = android.replace("\"at\":5", "\"at\":4").replace("true", "false");
        assert_eq!(parse(format!("{android}\n{off}").lines()).disliked.len(), 1);
        let off = off.replace("\"at\":4", "\"at\":6");
        assert_eq!(parse(format!("{off}\n{android}").lines()).disliked.len(), 0);
    }

    #[test]
    fn keeps_the_latest_episode_position() {
        let e = |uid: &str, id: &str, at: i64| json!({ "uid": uid, "type": "episode", "at": at, "track": { "id": id }, "position": 1.0 }).to_string();
        let other = r#"{"uid":"x","type":"nouveau"}"#.to_string();
        let mut all = vec![e("1", "podcast:a", 5), e("2", "podcast:a", 9), other.clone(), e("3", "podcast:a", 7), e("4", "podcast:b", 1)];
        drop_replaced(&mut all);
        assert_eq!(all, [e("2", "podcast:a", 9), other, e("4", "podcast:b", 1)]);
    }

    #[test]
    fn latest_choice_wins() {
        let on = follow_json("Ninho", None, true, 10).to_string();
        let off = follow_json("ninho,", None, false, 11).to_string();
        let old = follow_json("Ninho", None, true, 1).to_string();
        let hidden = hide_json("p1", 1).to_string();
        let m = choices([off.as_str(), on.as_str(), old.as_str(), hidden.as_str()].into_iter());
        assert_eq!(m.len(), 2);
        assert!(!is_on(&m[&("follow", "ninho".to_string())]));
        assert!(is_on(&m[&("hide", "p1".to_string())]));
        assert_eq!(parse([hidden.as_str(), on.as_str()].into_iter()).disliked.len(), 0);
        // Même date : le même gagne partout, quel que soit l'ordre d'arrivée.
        let mut a = setting_json("transition", json!("dj"), 1);
        let mut b = setting_json("transition", json!("off"), 1);
        (a["uid"], b["uid"]) = (json!("a"), json!("b"));
        let (a, b) = (a.to_string(), b.to_string());
        for order in [[&a, &b], [&b, &a]] {
            assert_eq!(choices(order.into_iter().map(String::as_str))[&("setting", "transition".to_string())]["value"], "off");
        }
    }
}
