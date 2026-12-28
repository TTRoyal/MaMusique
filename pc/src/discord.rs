//! Statut Discord : le titre que tu écoutes, ici ou sur un autre de tes appareils, s'affiche sur ton
//! profil (« Écoute … »). On parle à l'app Discord ouverte sur le même PC, par son canal local : ni
//! compte à relier, ni mot de passe.
//! Doc : https://docs.discord.com/developers/topics/rpc
//! Le téléphone a sa propre version (discord/DiscordStatus.kt), aux mêmes règles. S'il ne peut pas
//! l'afficher, ou si la musique sort du site, c'est ce PC, allumé, qui le fait.

use crate::api::models::Track;
use crate::deck::Deck;
use crate::player::now_ms;
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// Discord ignore les changements trop rapprochés (environ 5 en 20 secondes).
const GAP: Duration = Duration::from_secs(4);
/// Renvoyé de temps en temps, pour revenir si Discord a redémarré entre-temps.
const REFRESH: Duration = Duration::from_secs(15);
/// Discord fermé : prochain essai.
const RETRY: Duration = Duration::from_secs(15);
/// Au-delà de cet écart, on a bougé dans le titre : la barre de temps est à refaire.
const DRIFT_MS: u64 = 3_000;
const MAX_TEXT: usize = 128;
const MAX_URL: usize = 256;
const MAX_BUTTON_URL: usize = 512;

const PROJECT: &str = "https://github.com/TTRoyal/MaMusique";
/// Le logo, dans le coin de la pochette. Lu par Discord sur le dépôt, qui doit rester public.
const LOGO: &str = "https://raw.githubusercontent.com/TTRoyal/MaMusique/main/pc/assets/icon.png";

pub fn available() -> bool {
    !crate::config::DISCORD_APP_ID.is_empty()
}

pub fn enabled() -> bool {
    crate::store::settings().get_bool("discord_status").unwrap_or(true)
}

pub fn set_enabled(on: bool) {
    crate::shared::set("discord_status", on);
}

/// Suit ta musique, même fenêtre cachée.
pub fn start(player: Arc<Deck>) {
    if !available() {
        return;
    }
    std::thread::spawn(move || {
        let mut presence = Presence::new(crate::config::DISCORD_APP_ID);
        loop {
            let heard = if enabled() { player.heard() } else { None };
            presence.show(heard.map(|(track, position, duration)| Shown::of(track, position, duration, now_ms())));
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Ce qui s'affiche sur le profil.
#[derive(Clone, Debug)]
struct Shown {
    track: Track,
    /// Début et fin du titre (ms depuis 1970), d'où Discord tire la barre de temps.
    start: u64,
    /// Aucune pour une radio : Discord montre alors depuis quand tu l'écoutes.
    end: Option<u64>,
}

impl Shown {
    fn of(track: Track, position: f64, duration: f64, now: u64) -> Self {
        if track.is_radio() {
            return Shown { track, start: now, end: None };
        }
        let start = now.saturating_sub((position.max(0.0) * 1000.0) as u64);
        let end = (duration > 1.0).then(|| start + (duration * 1000.0) as u64);
        Shown { track, start, end }
    }

    /// Rien à changer sur le profil.
    fn same(&self, o: &Shown) -> bool {
        self.track == o.track
            && self.start.abs_diff(o.start) < DRIFT_MS
            && match (self.end, o.end) {
                (Some(a), Some(b)) => a.abs_diff(b) < DRIFT_MS,
                (a, b) => a == b,
            }
    }

    fn activity(&self) -> Value {
        let t = &self.track;
        // 2 = « Écoute » ; status_display_type 2 = le titre (et pas « MaMusique ») dans la liste d'amis.
        let mut a = json!({ "type": 2, "status_display_type": 2, "timestamps": { "start": self.start } });
        if let Some(end) = self.end {
            a["timestamps"]["end"] = json!(end);
        }
        if let Some(s) = text(&t.title) {
            a["details"] = json!(s);
        }
        if let Some(s) = text(&t.artist) {
            a["state"] = json!(s);
        }
        // Sans pochette utilisable, Discord montre l'icône de l'application.
        if let Some(url) = t.thumbnail.as_deref().filter(|u| u.starts_with("https://") && u.len() <= MAX_URL) {
            a["assets"] = json!({ "large_image": url, "small_image": LOGO, "small_text": "MaMusique" });
            if let Some(s) = t.album.as_deref().and_then(text) {
                a["assets"]["large_text"] = json!(s);
            }
        }
        // Visibles par les autres seulement, pas sur ton propre profil ; deux au plus.
        let discover = json!({ "label": "Découvrir MaMusique", "url": PROJECT });
        a["buttons"] = match self.listen_url() {
            Some(url) => json!([{ "label": "Écouter ce titre", "url": url }, discover]),
            None => json!([discover]),
        };
        a
    }

    /// Le morceau sur YouTube, pour l'écouter sans compte SB'Music. Rien pour une radio ou un podcast.
    fn listen_url(&self) -> Option<String> {
        let t = &self.track;
        if t.is_on_air() || t.title.trim().is_empty() {
            return None;
        }
        let words = format!("{} {}", t.artist, t.title);
        let url = format!("https://www.youtube.com/results?search_query={}", urlencoding::encode(words.trim()));
        (url.len() <= MAX_BUTTON_URL).then_some(url)
    }
}

/// Discord refuse tout le statut si un texte fait moins de 2 ou plus de 128 caractères.
fn text(s: &str) -> Option<String> {
    let s = s.trim();
    match s.chars().count() {
        0 => None,
        1 => Some(format!("{s}\u{200b}")),
        n if n > MAX_TEXT => Some(s.chars().take(MAX_TEXT - 1).chain(['…']).collect()),
        _ => Some(s.to_string()),
    }
}

/// Le statut affiché. Rien ne joue : aucune connexion à Discord.
struct Presence {
    app_id: String,
    link: Option<Link>,
    sent: Option<Shown>,
    sent_at: Option<Instant>,
    retry_at: Option<Instant>,
}

impl Presence {
    fn new(app_id: &str) -> Self {
        Presence { app_id: app_id.to_string(), link: None, sent: None, sent_at: None, retry_at: None }
    }

    fn show(&mut self, want: Option<Shown>) {
        let Some(mut want) = want else {
            if let Some(mut link) = self.link.take() {
                let _ = link.set_activity(None);
            }
            self.sent = None;
            return;
        };
        if let Some(sent) = &self.sent {
            // Radio : on compte depuis le début de l'écoute, même quand le titre à l'antenne change.
            if want.track.is_radio() && want.track.id == sent.track.id {
                want.start = sent.start;
            }
            if want.same(sent) && self.link.is_some() && self.sent_at.is_some_and(|t| t.elapsed() < REFRESH) {
                return;
            }
        }
        if self.sent_at.is_some_and(|t| t.elapsed() < GAP) || self.retry_at.is_some_and(|t| Instant::now() < t) {
            return;
        }
        if self.link.is_none() {
            self.link = Link::open(&self.app_id).ok();
        }
        let ok = self.link.as_mut().is_some_and(|l| l.set_activity(Some(want.activity())).is_ok());
        if ok {
            self.retry_at = None;
            self.sent_at = Some(Instant::now());
        } else {
            self.link = None;
            self.retry_at = Some(Instant::now() + RETRY);
        }
        // Gardé même sans Discord : une radio garde son heure de début.
        self.sent = Some(want);
    }
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;

#[cfg(windows)]
fn connect(n: u32) -> io::Result<Pipe> {
    std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\?\pipe\discord-ipc-{n}"))
}

#[cfg(unix)]
fn connect(n: u32) -> io::Result<Pipe> {
    let dir = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(std::env::var_os).unwrap_or_else(|| "/tmp".into());
    let s = Pipe::connect(std::path::Path::new(&dir).join(format!("discord-ipc-{n}")))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    Ok(s)
}

/// La connexion à Discord : des messages JSON précédés de leur type et de leur taille.
struct Link<S = Pipe> {
    pipe: S,
    nonce: u64,
}

impl Link {
    /// Discord, Discord PTB et Canary prennent chacun un numéro.
    fn open(app_id: &str) -> io::Result<Self> {
        let mut last = io::Error::from(io::ErrorKind::NotFound);
        for n in 0..10 {
            match connect(n).and_then(|p| Link::greet(p, app_id)) {
                Ok(l) => return Ok(l),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

impl<S: Read + Write> Link<S> {
    fn greet(pipe: S, app_id: &str) -> io::Result<Self> {
        let mut l = Link { pipe, nonce: 0 };
        l.send(HANDSHAKE, &json!({ "v": 1, "client_id": app_id }))?;
        while l.receive()?["evt"] != "READY" {}
        Ok(l)
    }

    fn set_activity(&mut self, activity: Option<Value>) -> io::Result<()> {
        self.nonce += 1;
        let nonce = self.nonce.to_string();
        self.send(FRAME, &json!({ "cmd": "SET_ACTIVITY", "nonce": nonce, "args": { "pid": std::process::id(), "activity": activity } }))?;
        loop {
            let r = self.receive()?;
            if r["nonce"] == nonce.as_str() {
                if r["evt"] == "ERROR" {
                    eprintln!("statut Discord refusé : {}", r["data"]["message"]);
                }
                return Ok(());
            }
        }
    }

    fn send(&mut self, op: u32, v: &Value) -> io::Result<()> {
        let body = v.to_string();
        let mut b = Vec::with_capacity(8 + body.len());
        b.extend(op.to_le_bytes());
        b.extend((body.len() as u32).to_le_bytes());
        b.extend(body.as_bytes());
        // En une seule fois : Discord lit un message par écriture.
        self.pipe.write_all(&b)
    }

    /// Le prochain message ; répond aux « ping » en chemin.
    fn receive(&mut self) -> io::Result<Value> {
        loop {
            let mut head = [0u8; 8];
            self.pipe.read_exact(&mut head)?;
            let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
            if len > 1 << 20 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut body = vec![0u8; len];
            self.pipe.read_exact(&mut body)?;
            let v: Value = serde_json::from_slice(&body).unwrap_or_default();
            match op {
                FRAME => return Ok(v),
                PING => self.send(PONG, &v)?,
                CLOSE => return Err(io::Error::other(v["message"].as_str().unwrap_or("fermé").to_string())),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track { id: id.into(), title: "Titre".into(), artist: "Artiste".into(), album: Some("Album".into()), thumbnail: Some("https://x.fr/a.jpg".into()), ..Default::default() }
    }

    #[test]
    fn describes_a_track() {
        let a = Shown::of(track("1"), 10.0, 200.0, 1_000_000).activity();
        assert_eq!(a["type"], 2);
        assert_eq!((&a["details"], &a["state"]), (&json!("Titre"), &json!("Artiste")));
        assert_eq!(a["timestamps"], json!({ "start": 990_000, "end": 1_190_000 }));
        assert_eq!(a["assets"], json!({ "large_image": "https://x.fr/a.jpg", "large_text": "Album", "small_image": LOGO, "small_text": "MaMusique" }));
    }

    #[test]
    fn buttons_open_the_track_and_the_project() {
        let buttons = |t: Track| Shown::of(t, 0.0, 200.0, 0).activity()["buttons"].clone();
        let mut t = track("1");
        t.title = "Été & moi".into();
        let b = buttons(t.clone());
        assert_eq!(b[0]["url"], "https://www.youtube.com/results?search_query=Artiste%20%C3%89t%C3%A9%20%26%20moi");
        assert_eq!(b[1]["url"], PROJECT);
        // Discord refuse un texte de plus de 32 caractères ou une adresse trop longue.
        assert!(b.as_array().unwrap().iter().all(|b| b["label"].as_str().unwrap().chars().count() <= 32));
        t.title = "é".repeat(200);
        assert_eq!(buttons(t).as_array().unwrap().len(), 1);
        assert_eq!(buttons(track("radio:1")).as_array().unwrap().len(), 1);
        assert_eq!(buttons(track("podcast:1")).as_array().unwrap().len(), 1);
    }

    #[test]
    fn radio_has_no_end() {
        let a = Shown::of(track("radio:1"), 10.0, 0.0, 1_000_000).activity();
        assert_eq!(a["timestamps"], json!({ "start": 1_000_000 }));
    }

    #[test]
    fn keeps_texts_and_images_discord_accepts() {
        assert_eq!(text("  "), None);
        assert_eq!(text("U").unwrap().chars().count(), 2);
        assert_eq!(text(&"é".repeat(300)).unwrap().chars().count(), MAX_TEXT);
        let mut t = track("1");
        t.thumbnail = Some(format!("https://x.fr/{}", "a".repeat(300)));
        assert!(Shown::of(t, 0.0, 0.0, 0).activity().get("assets").is_none());
    }

    #[test]
    fn a_seek_or_a_new_track_is_a_change() {
        let s = Shown::of(track("1"), 10.0, 200.0, 1_000_000);
        assert!(s.same(&Shown::of(track("1"), 15.0, 200.0, 1_005_000)));
        assert!(!s.same(&Shown::of(track("1"), 60.0, 200.0, 1_005_000)));
        assert!(!s.same(&Shown::of(track("2"), 10.0, 200.0, 1_000_000)));
    }

    /// Faux Discord sur un vrai canal local : bonjour, titre, ping, pause, fermeture et retour.
    #[cfg(unix)]
    #[test]
    fn talks_to_discord() {
        use std::os::unix::net::UnixListener;
        fn read(s: &mut Pipe) -> (u32, Value) {
            let mut h = [0u8; 8];
            s.read_exact(&mut h).unwrap();
            let mut b = vec![0u8; u32::from_le_bytes(h[4..].try_into().unwrap()) as usize];
            s.read_exact(&mut b).unwrap();
            (u32::from_le_bytes(h[..4].try_into().unwrap()), serde_json::from_slice(&b).unwrap())
        }
        let dir = std::env::temp_dir().join(format!("mamusique-discord-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("XDG_RUNTIME_DIR", &dir) };

        let mut p = Presence::new("42");
        // Discord fermé : rien ne casse, et on n'insiste pas.
        p.show(Some(Shown::of(track("1"), 0.0, 200.0, now_ms())));
        assert!(p.link.is_none() && p.retry_at.is_some());
        p.retry_at = None;

        let server = UnixListener::bind(dir.join("discord-ipc-0")).unwrap();
        let discord = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for _ in 0..2 {
                let (s, _) = server.accept().unwrap();
                let mut l = Link { pipe: s, nonce: 0 };
                let (op, hello) = read(&mut l.pipe);
                assert_eq!((op, &hello["client_id"]), (HANDSHAKE, &json!("42")));
                l.send(FRAME, &json!({ "cmd": "DISPATCH", "evt": "READY" })).unwrap();
                loop {
                    let (_, m) = read(&mut l.pipe);
                    l.send(PING, &json!({})).unwrap();
                    l.send(FRAME, &json!({ "cmd": "SET_ACTIVITY", "nonce": m["nonce"] })).unwrap();
                    assert_eq!(read(&mut l.pipe).0, PONG);
                    let act = m["args"]["activity"].clone();
                    seen.push(act["details"].as_str().map(str::to_string));
                    if act.is_null() {
                        break;
                    }
                }
            }
            seen
        });
        let play = |p: &mut Presence, t| p.show(Some(Shown::of(track(t), 0.0, 200.0, now_ms())));
        play(&mut p, "1");
        assert!(p.link.is_some());
        // Trop tôt : le titre suivant attend, puis passe.
        play(&mut p, "2");
        assert_eq!(p.sent.as_ref().unwrap().track.id, "1");
        p.sent_at = Instant::now().checked_sub(GAP);
        play(&mut p, "2");
        assert_eq!(p.sent.as_ref().unwrap().track.id, "2");
        // Pause : effacé tout de suite, connexion fermée. Puis reprise.
        p.show(None);
        assert!(p.link.is_none());
        p.sent_at = None;
        play(&mut p, "1");
        p.show(None);
        let t = Some("Titre".to_string());
        assert_eq!(discord.join().unwrap(), vec![t.clone(), t.clone(), None, t, None]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
