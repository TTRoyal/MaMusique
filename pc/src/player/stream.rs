//! Son lu directement sur internet, sans passer par le cache : radios en direct et épisodes de
//! podcasts. Seules quelques minutes de son décodé restent en mémoire.

use super::audio::{Source, decode_media};
use crate::onair::http;
use reqwest::blocking::Response;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use symphonia::core::io::{MediaSource, MediaSourceStream, ReadOnlySource};

/// Décode `url` dans `src` jusqu'à la fin ou l'abandon. `live` : radio, à rejoindre après une coupure.
pub fn spawn(url: String, src: Arc<Source>, start: f64, live: bool) {
    std::thread::spawn(move || {
        let r = if live { radio(&url, &src) } else { episode(&url, &src, start) };
        if let Err(e) = r {
            *src.error.lock().unwrap() = Some(e);
        }
        src.done.store(true, Ordering::Relaxed);
    });
}

/* ---------- Radio ---------- */

fn radio(url: &str, src: &Arc<Source>) -> Result<(), String> {
    let mut tries = 0;
    loop {
        let before = src.frames();
        let r = listen(url, src);
        if src.cancelled() {
            return Ok(());
        }
        // Coupure après un moment d'écoute : on rejoint le direct. Plusieurs échecs de suite : on arrête.
        tries = if src.frames() > before + 48_000 * 10 { 1 } else { tries + 1 };
        if tries >= 4 {
            return Err(r.err().unwrap_or_else(|| "La radio s'est arrêtée.".into()));
        }
        for _ in 0..tries * 10 {
            if src.cancelled() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn listen(url: &str, src: &Arc<Source>) -> Result<(), String> {
    let r = http().get(url).header("Icy-MetaData", "1").send().map_err(|_| "Cette radio ne répond pas.".to_string())?;
    if !r.status().is_success() {
        return Err(format!("Cette radio ne répond pas ({}).", r.status().as_u16()));
    }
    let every = r.headers().get("icy-metaint").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<usize>().ok()).filter(|n| *n > 0);
    let icy = Icy { inner: Mutex::new(r), every, left: every.unwrap_or(0), src: src.clone() };
    let mss = MediaSourceStream::new(Box::new(ReadOnlySource::new(icy)), Default::default());
    decode_media(mss, src, 0.0)
}

/// Retire du son le titre à l'antenne, glissé tous les `every` octets, et le note dans la source.
struct Icy<R> {
    inner: Mutex<R>,
    every: Option<usize>,
    left: usize,
    src: Arc<Source>,
}

impl<R: Read> Read for Icy<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.src.cancelled() {
            return Ok(0);
        }
        let r = self.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        let Some(every) = self.every else { return r.read(buf) };
        if self.left == 0 {
            let mut len = [0u8];
            r.read_exact(&mut len)?;
            let mut meta = vec![0u8; len[0] as usize * 16];
            r.read_exact(&mut meta)?;
            if !meta.is_empty() {
                *self.src.on_air.lock().unwrap() = title_of(&meta);
            }
            self.left = every;
        }
        let max = buf.len().min(self.left);
        let n = r.read(&mut buf[..max])?;
        self.left -= n;
        Ok(n)
    }
}

/// « StreamTitle='Artiste - Titre';StreamUrl='…'; »
fn title_of(meta: &[u8]) -> Option<String> {
    let end = meta.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let s = match std::str::from_utf8(&meta[..end]) {
        Ok(s) => s.to_string(),
        // Vieux serveurs : latin-1.
        Err(_) => meta[..end].iter().map(|b| *b as char).collect(),
    };
    let from = s.find("StreamTitle='")? + 13;
    let to = s[from..].find("';").map_or(s.len(), |i| from + i);
    let t = s[from..to].trim().trim_matches('-').trim();
    (!t.is_empty()).then(|| t.to_string())
}

/* ---------- Podcast ---------- */

fn episode(url: &str, src: &Arc<Source>, start: f64) -> Result<(), String> {
    let failed = Arc::new(AtomicBool::new(false));
    let file = Remote::open(url, src.clone(), failed.clone())?;
    let r = decode_media(MediaSourceStream::new(Box::new(file), Default::default()), src, start);
    if src.cancelled() {
        return Ok(());
    }
    if failed.load(Ordering::Relaxed) {
        return Err("La connexion a été perdue. Appuie sur lecture pour reprendre.".into());
    }
    r
}

/// Un fichier distant lu par morceaux : on peut s'y déplacer sans tout télécharger.
struct Remote {
    /// Adresse finale : les redirections (mesure d'audience, publicités) ne sont suivies qu'une fois.
    url: String,
    body: Mutex<Option<Response>>,
    pos: u64,
    len: Option<u64>,
    ranges: bool,
    src: Arc<Source>,
    failed: Arc<AtomicBool>,
}

impl Remote {
    fn open(url: &str, src: Arc<Source>, failed: Arc<AtomicBool>) -> Result<Self, String> {
        let r = http().get(url).header("Range", "bytes=0-").send().map_err(|_| "L'épisode ne répond pas. Vérifie ta connexion.".to_string())?;
        if !r.status().is_success() {
            return Err(format!("Épisode indisponible ({}).", r.status().as_u16()));
        }
        Ok(Remote { url: r.url().to_string(), len: r.content_length(), ranges: r.status().as_u16() == 206, pos: 0, body: Mutex::new(Some(r)), src, failed })
    }

    fn reopen(&self) -> Option<Response> {
        let r = http().get(&self.url).header("Range", format!("bytes={}-", self.pos)).send().ok()?;
        (r.status().as_u16() == 206 || (self.pos == 0 && r.status().is_success())).then_some(r)
    }
}

impl Read for Remote {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.len.is_some_and(|l| self.pos >= l) {
            return Ok(0);
        }
        for wait in [0u64, 1, 3, 6] {
            for _ in 0..wait * 10 {
                if self.src.cancelled() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if self.src.cancelled() {
                return Ok(0);
            }
            let mut body = self.body.lock().unwrap_or_else(|e| e.into_inner());
            if body.is_none() {
                *body = self.reopen();
            }
            match body.as_mut().map(|r| r.read(buf)) {
                Some(Ok(n)) if n > 0 || self.len.is_none() => {
                    self.pos += n as u64;
                    return Ok(n);
                }
                // Coupé avant la fin : on reprend au même endroit.
                _ => *body = None,
            }
        }
        self.failed.store(true, Ordering::Relaxed);
        Err(io::Error::other("connexion perdue"))
    }
}

impl Seek for Remote {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => self.len.and_then(|l| l.checked_add_signed(d)),
        }
        .ok_or_else(|| io::Error::other("déplacement impossible"))?;
        if at != self.pos {
            self.pos = at;
            *self.body.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        Ok(at)
    }
}

impl MediaSource for Remote {
    fn is_seekable(&self) -> bool {
        self.ranges && self.len.is_some()
    }
    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_title_out_of_the_sound() {
        let src = Arc::new(Source::stream(0.0));
        let mut meta = b"StreamTitle='L'Imp\xc3\xa9ratrice - Voodoo?';StreamUrl='';".to_vec();
        let blocks = meta.len().div_ceil(16);
        meta.resize(blocks * 16, 0);
        let mut bytes = b"abcd".to_vec();
        bytes.push(blocks as u8);
        bytes.extend(meta);
        bytes.extend(b"efgh\0ij");
        let mut out = vec![];
        Icy { inner: Mutex::new(&bytes[..]), every: Some(4), left: 4, src: src.clone() }.read_to_end(&mut out).unwrap();
        assert_eq!(out, b"abcdefghij");
        assert_eq!(src.on_air.lock().unwrap().as_deref(), Some("L'Impératrice - Voodoo?"));
        assert_eq!(title_of(b"StreamTitle=' - ';\0"), None);
        assert_eq!(title_of(b"StreamTitle='Caf\xe9';").as_deref(), Some("Café"));
    }

    /// Un serveur qui coupe tous les 150 Ko : l'épisode se lit quand même en entier, sans trou.
    #[test]
    fn survives_cuts() {
        use std::io::{BufRead, BufReader, Write};
        let pcm: Vec<i16> = (0..48_000 * 3 * 2).map(|i| (i / 8) as i16).collect();
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0data".to_vec();
        wav.extend((pcm.len() as u32 * 2).to_le_bytes());
        wav.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
        let size = wav.len() as u32 - 8;
        wav[4..8].copy_from_slice(&size.to_le_bytes());
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/ep.wav", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in server.incoming().flatten() {
                let from = BufReader::new(&c).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).find_map(|l| l.to_lowercase().strip_prefix("range: bytes=")?.trim_end_matches('-').parse::<usize>().ok()).unwrap_or(0);
                let end = wav.len().min(from + 150_000);
                let _ = write!(&c, "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", wav.len() - from).and_then(|_| (&c).write_all(&wav[from..end]));
            }
        });
        let src = Arc::new(Source::stream(0.0));
        episode(&url, &src, 0.0).unwrap();
        // Aller-retour i16 → flottant → i16 : à 1 près.
        let got = src.pcm.read().unwrap();
        assert_eq!(got.len(), pcm.len());
        assert!(got.iter().zip(&pcm).all(|(a, b)| (*a as i32 - *b as i32).abs() <= 1));
    }
}
