//! Journal des écoutes et des « Je n'aime pas » (events.jsonl) : un objet JSON par ligne, même
//! format que sur Android (app/…/reco/EventLog.kt). Chaque ligne a un `uid` unique et ne change
//! plus : deux journaux se fusionnent en gardant une ligne par `uid`.
//!
//!     {"v":1,"uid":"…","device":"pc","deviceId":"…","type":"listen","at":<ms>,"track":{…},"played":<s>,"duration":<s>,"end":"done|skip|stop"}
//!     {"v":1,"uid":"…","device":"pc","deviceId":"…","type":"dislike","at":<ms>,"track":{…},"on":true}

use super::algo::{End, Listen};
use crate::api::models::Track;
use serde_json::{Map, Value, json};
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

fn track_json(t: &Track) -> Value {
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

fn track_from(v: &Value) -> Option<Track> {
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

fn append(v: Value) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file()) {
        let _ = f.write_all(format!("{v}\n").as_bytes());
    }
}

pub fn listen(l: &Listen) {
    append(listen_json(l));
}

pub fn dislike(t: &Track, on: bool) {
    append(json!({ "v": 1, "uid": uid(), "device": "pc", "deviceId": device_id(), "type": "dislike", "at": now_ms(), "track": track_json(t), "on": on }));
}

#[derive(Default)]
pub struct Snapshot {
    pub listens: Vec<Listen>,
    pub disliked: Vec<Track>,
}

fn parse<'a>(lines: impl Iterator<Item = &'a str>) -> Snapshot {
    let mut s = Snapshot::default();
    for line in lines {
        let Ok(o) = serde_json::from_str::<Value>(line) else { continue };
        let Some(track) = o.get("track").and_then(track_from) else { continue };
        let num = |k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        match o.get("type").and_then(Value::as_str) {
            Some("listen") => {
                let end = match o.get("end").and_then(Value::as_str) {
                    Some("done") => End::Done,
                    Some("skip") => End::Skip,
                    _ => End::Stop,
                };
                s.listens.push(Listen { track, at: o.get("at").and_then(Value::as_i64).unwrap_or(0), played: num("played"), duration: num("duration"), end });
            }
            Some("dislike") => {
                s.disliked.retain(|t| t.id != track.id);
                if o.get("on").and_then(Value::as_bool) == Some(true) {
                    s.disliked.push(track);
                }
            }
            _ => {}
        }
    }
    s
}

pub fn read() -> Snapshot {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.len() > MAX {
        lines.drain(..lines.len() - KEEP);
        let tmp = file().with_extension("tmp");
        if std::fs::write(&tmp, lines.join("\n") + "\n").is_ok() {
            let _ = std::fs::rename(tmp, file());
        }
    }
    parse(lines.into_iter())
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
    }
}
