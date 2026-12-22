//! Journal des écoutes et des « Je n'aime pas » (events.jsonl) : un objet JSON par ligne, même
//! format que sur Android (app/…/reco/EventLog.kt). Chaque ligne a un `uid` unique et ne change
//! plus : deux journaux se fusionnent en gardant une ligne par `uid`.
//!
//!     {"v":1,"uid":"…","device":"pc","deviceId":"…","type":"listen","at":<ms>,"track":{…},"played":<s>,"duration":<s>,"end":"done|skip|stop"}
//!     {"v":1,"uid":"…","device":"pc","deviceId":"…","type":"dislike","at":<ms>,"track":{…},"on":true}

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
    for (k, v) in [("artistId", &t.artist_id), ("album", &t.album), ("albumId", &t.album_id), ("thumbnail", &t.thumbnail)] {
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
    })
}

fn listen_json(l: &Listen) -> Value {
    let r = |x: f64| (x * 10.0).round() / 10.0;
    let end = match l.end {
        End::Done => "done",
        End::Skip => "skip",
        End::Stop => "stop",
    };
    json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "listen", "at": l.at, "track": track_json(&l.track),
        "played": r(l.played), "duration": r(l.duration), "end": end })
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
        return;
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
/// Rend les titres dont le « Je n'aime pas » a pu changer, avec leur état actuel.
pub fn commit(sent: usize, received: &[Value]) -> std::io::Result<Vec<(String, bool)>> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let uid = |v: &Value| v.get("uid").and_then(Value::as_str).map(str::to_string);
    let mut all = lines(&file());
    let mut known: HashSet<String> = all.iter().filter_map(|l| serde_json::from_str(l).ok()).filter_map(|v: Value| uid(&v)).collect();
    let fresh: Vec<&Value> = received.iter().filter(|v| uid(v).is_some_and(|u| known.insert(u))).collect();
    let new: Vec<String> = fresh.iter().map(|v| v.to_string()).collect();
    add(&file(), &new)?;
    all.extend(new);
    let states = dislike_states(all.iter().map(String::as_str));
    let changed = fresh
        .iter()
        .filter(|v| v.get("type").and_then(Value::as_str) == Some("dislike"))
        .filter_map(|v| v.get("track").and_then(track_from))
        .filter_map(|t| states.get(&t.id).map(|s| (t.id, s.1)))
        .collect();
    if sent > 0 {
        replace(&outbox(), &lines(&outbox())[sent..])?;
    }
    Ok(changed)
}

/// Pour chaque titre, le « Je n'aime pas » le plus récent : (date, actif, titre).
fn dislike_states<'a>(lines: impl Iterator<Item = &'a str>) -> HashMap<String, (i64, bool, Track)> {
    let mut m: HashMap<String, (i64, bool, Track)> = HashMap::new();
    for o in lines.filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|o| o.get("type").and_then(Value::as_str) == Some("dislike")) {
        let Some(t) = o.get("track").and_then(track_from) else { continue };
        let at = o.get("at").and_then(Value::as_i64).unwrap_or(0);
        if m.get(&t.id).is_none_or(|s| s.0 <= at) {
            m.insert(t.id.clone(), (at, o.get("on").and_then(Value::as_bool) == Some(true), t));
        }
    }
    m
}

pub fn listen(l: &Listen) {
    append(listen_json(l));
    super::sync::wake();
}

fn dislike_json(t: &Track, on: bool, at: i64) -> Value {
    json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "dislike", "at": at, "track": track_json(t), "on": on })
}

pub fn dislike(t: &Track, on: bool) {
    append(dislike_json(t, on, now_ms()));
    super::sync::wake();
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
            Some(Listen { track: o.get("track").and_then(track_from)?, at: o.get("at").and_then(Value::as_i64).unwrap_or(0), played: num("played"), duration: num("duration"), end })
        })
        .collect();
    Snapshot { listens, disliked: dislike_states(lines).into_values().filter(|s| s.1).map(|s| s.2).collect() }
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
        let l = Listen { track: t.clone(), at: 1_797_948_000_000, played: 12.34, duration: 180.5, end: End::Skip };
        let android = r#"{"v":1,"uid":"u","device":"android","type":"dislike","at":5,"track":{"id":"2","title":"B","artist":"C"},"on":true}"#;
        let text = format!("{}\nligne abîmée\n{android}", listen_json(&l));
        let s = parse(text.lines());
        assert_eq!(s.listens.len(), 1);
        assert_eq!((&s.listens[0].track, s.listens[0].at, s.listens[0].played, s.listens[0].end), (&t, l.at, 12.3, End::Skip));
        assert_eq!(s.disliked[0].id, "2");
        assert_eq!(uid().len(), 36);
        // Le choix le plus récent gagne, quel que soit l'ordre d'arrivée.
        let off = android.replace("\"at\":5", "\"at\":4").replace("true", "false");
        assert_eq!(parse(format!("{android}\n{off}").lines()).disliked.len(), 1);
        let off = off.replace("\"at\":4", "\"at\":6");
        assert_eq!(parse(format!("{off}\n{android}").lines()).disliked.len(), 0);
    }
}
