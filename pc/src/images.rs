//! Pochettes : téléchargées en arrière-plan (cache disque), décodées, réduites puis gardées en texture.

use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

enum Slot {
    Loading,
    Ready(TextureHandle),
    Failed,
}

pub struct Images {
    slots: Mutex<HashMap<String, Slot>>,
    tx: Sender<(String, Option<ColorImage>)>,
    rx: Mutex<Receiver<(String, Option<ColorImage>)>>,
    http: reqwest::blocking::Client,
    pool: Arc<Mutex<Vec<(String, u32)>>>,
    workers: Arc<std::sync::atomic::AtomicUsize>,
}

fn cache_file(url: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(url.as_bytes());
    let name: String = h.iter().take(16).map(|b| format!("{b:02x}")).collect();
    let d = crate::store::cache_dir().join("images");
    let _ = std::fs::create_dir_all(&d);
    d.join(name)
}

fn fetch(http: &reqwest::blocking::Client, url: &str, max: u32) -> Option<ColorImage> {
    let f = cache_file(url);
    let bytes = match std::fs::read(&f) {
        Ok(b) => b,
        Err(_) => {
            let res = http.get(url).send().ok()?;
            if !res.status().is_success() {
                return None;
            }
            let b = res.bytes().ok()?.to_vec();
            let _ = std::fs::write(&f, &b);
            b
        }
    };
    let img = image::load_from_memory(&bytes).ok()?;
    let img = if img.width() > max || img.height() > max { img.thumbnail(max, max) } else { img };
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

impl Images {
    pub fn new(http: reqwest::blocking::Client) -> Self {
        let (tx, rx) = channel();
        Images {
            slots: Mutex::new(HashMap::new()),
            tx,
            rx: Mutex::new(rx),
            http,
            pool: Arc::new(Mutex::new(Vec::new())),
            workers: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }
    }

    /// Texture de l'image (None tant qu'elle charge ou si elle a échoué).
    pub fn get(&self, ctx: &egui::Context, url: &str, max: u32) -> Option<TextureHandle> {
        let key = format!("{max}|{url}");
        let mut slots = self.slots.lock().unwrap();
        match slots.get(&key) {
            Some(Slot::Ready(t)) => return Some(t.clone()),
            Some(_) => return None,
            None => {}
        }
        slots.insert(key.clone(), Slot::Loading);
        drop(slots);
        self.pool.lock().unwrap().push((url.to_string(), max));
        self.spawn_worker(ctx);
        None
    }

    pub fn failed(&self, url: &str, max: u32) -> bool {
        matches!(self.slots.lock().unwrap().get(&format!("{max}|{url}")), Some(Slot::Failed))
    }

    /// Jusqu'à 6 téléchargements en parallèle, les plus récents d'abord.
    fn spawn_worker(&self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        if self.workers.load(Ordering::Relaxed) >= 6 {
            return;
        }
        self.workers.fetch_add(1, Ordering::Relaxed);
        let pool = self.pool.clone();
        let workers = self.workers.clone();
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            loop {
                let job = pool.lock().unwrap().pop();
                let Some((url, max)) = job else { break };
                let img = fetch(&http, &url, max);
                let _ = tx.send((format!("{max}|{url}"), img));
                ctx.request_repaint();
            }
            workers.fetch_sub(1, Ordering::Relaxed);
        });
    }

    /// Transforme en textures les images arrivées (une fois par image).
    pub fn pump(&self, ctx: &egui::Context) {
        let rx = self.rx.lock().unwrap();
        let mut slots = self.slots.lock().unwrap();
        while let Ok((key, img)) = rx.try_recv() {
            let slot = match img {
                Some(img) => Slot::Ready(ctx.load_texture(&key, img, TextureOptions::LINEAR)),
                None => Slot::Failed,
            };
            slots.insert(key, slot);
        }
    }
}
