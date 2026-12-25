//! Pochettes : téléchargées en arrière-plan (cache disque), décodées, réduites puis gardées en texture.

use crate::api::Api;
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

enum Slot {
    Loading,
    Ready(TextureHandle),
    /// Une photo de playlist peut arriver plus tard sur le serveur : on réessaie.
    Failed(std::time::Instant),
}

pub struct Images {
    slots: Mutex<HashMap<String, Slot>>,
    tx: Sender<(String, Option<ColorImage>)>,
    rx: Mutex<Receiver<(String, Option<ColorImage>)>>,
    api: Arc<Api>,
    pool: Arc<Mutex<Vec<(String, u32)>>>,
    workers: Arc<std::sync::atomic::AtomicUsize>,
    /// Meilleure texture déjà chargée pour chaque adresse (toutes tailles confondues) :
    /// affichée tout de suite pendant qu'une autre taille charge.
    by_url: Mutex<HashMap<String, (u32, TextureHandle)>>,
    /// Version haute résolution → miniature d'origine (affichée en attendant).
    aliases: Mutex<HashMap<String, String>>,
    /// Couleur dominante de chaque image chargée.
    tones: Mutex<HashMap<String, egui::Color32>>,
    /// Covers dessinées les plus récentes (choisir une couleur en crée beaucoup).
    drawn: Mutex<Vec<(String, TextureHandle)>>,
    /// Temps passé ce frame à lire des images du cache disque (frame, durée).
    budget: Mutex<(u64, std::time::Duration)>,
}

/// Temps maximal par image affichée à lire des images déjà sur le disque, sans attendre.
const SYNC_BUDGET: std::time::Duration = std::time::Duration::from_millis(12);

fn cache_file(url: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(url.as_bytes());
    let name: String = h.iter().take(16).map(|b| format!("{b:02x}")).collect();
    let d = crate::store::cache_dir().join("images");
    let _ = std::fs::create_dir_all(&d);
    d.join(name)
}

fn decode(bytes: &[u8], max: u32) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > max || img.height() > max { img.thumbnail(max, max) } else { img };
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

/// Quatre pochettes en carré. Il en manque une : rien, la cover habituelle reste affichée.
fn mosaic(api: &Api, urls: &str, max: u32) -> Option<ColorImage> {
    let half = (max / 2) as usize;
    let mut out = ColorImage::filled([half * 2; 2], egui::Color32::BLACK);
    for (i, url) in urls.split('\n').take(4).enumerate() {
        let hi = crate::api::normalize::hi_res(url);
        let img = (max > 512).then(|| fetch(api, &hi, max)).flatten().or_else(|| fetch(api, url, max))?;
        // Recadrée au centre : certaines pochettes ne sont pas carrées.
        let [w, h] = img.size();
        let side = w.min(h);
        let (x0, y0) = ((w - side) / 2, (h - side) / 2);
        let whole = image::RgbaImage::from_raw(w as u32, h as u32, img.as_raw().to_vec())?;
        let buf = image::imageops::crop_imm(&whole, x0 as u32, y0 as u32, side as u32, side as u32).to_image();
        let buf = image::imageops::resize(&buf, half as u32, half as u32, image::imageops::FilterType::Triangle);
        let (left, top) = ((i % 2) * half, (i / 2) * half);
        for (x, y, p) in buf.enumerate_pixels() {
            out.pixels_mut()[(top + y as usize) * half * 2 + left + x as usize] = egui::Color32::from_rgb(p[0], p[1], p[2]);
        }
    }
    Some(out)
}

/// Logo d'une radio sur un carré : grand et carré, il le remplit ; sinon il reste net, au centre d'un
/// fond assorti. Trop petit : rien, une icône le remplace. Comme PlaylistCovers.logo sur Android.
fn logo(img: image::DynamicImage, side: u32) -> Option<ColorImage> {
    use image::{Rgba, RgbaImage, imageops};
    let img = img.into_rgba8();
    let (w, h) = img.dimensions();
    let (small, big) = (w.min(h).max(1), w.max(h));
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].map(|(x, y)| *img.get_pixel(x, y));
    let opaque = corners.iter().all(|c| c[3] >= 250);
    let full = opaque && big * 4 < small * 5 && small * 2 >= side;
    let part = if full { 1.0 } else { (big as f32 * 2.5 / side as f32).min(0.68) };
    if !full && (big < 32 || part < 0.25) {
        return None;
    }
    let ground = if opaque {
        let mean = |i: usize| (corners.iter().map(|c| c[i] as u32).sum::<u32>() / 4) as u8;
        Rgba([mean(0), mean(1), mean(2), 255])
    } else {
        // Un logo clair ne se verrait pas sur un fond clair.
        let (sum, n) = img.pixels().filter(|p| p[3] > 128).fold((0.0, 0.0), |(s, n), p| (s + 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32, n + 1.0));
        if n > 0.0 && sum / n > 200.0 { Rgba([27, 33, 48, 255]) } else { Rgba([244, 246, 250, 255]) }
    };
    let mut out = RgbaImage::from_pixel(side, side, ground);
    let scale = if full { side as f32 / small as f32 } else { part * side as f32 / big as f32 };
    let size = |x: u32| ((x as f32 * scale).round() as u32).max(1);
    let img = imageops::resize(&img, size(w), size(h), imageops::FilterType::CatmullRom);
    imageops::overlay(&mut out, &img, (side as i64 - img.width() as i64) / 2, (side as i64 - img.height() as i64) / 2);
    Some(ColorImage::from_rgba_unmultiplied([side as usize; 2], out.as_raw()))
}

fn tone(img: &ColorImage) -> egui::Color32 {
    let step = (img.pixels().len() / 4096).max(1) | 1;
    crate::playlists::dominant(img.pixels().iter().step_by(step).copied())
}

fn fetch(api: &Api, url: &str, max: u32) -> Option<ColorImage> {
    if let Some(urls) = url.strip_prefix("mosaic:") {
        return mosaic(api, urls, max);
    }
    if url.starts_with("data:") {
        return decode(&crate::profile::decode(url)?, max);
    }
    if url.starts_with("cover:") {
        return decode(&crate::playlists::photo(api, url)?, max);
    }
    if let Some(url) = url.strip_prefix("logo:") {
        return logo(image::load_from_memory(&download(api, url)?).ok()?, max);
    }
    decode(&download(api, url)?, max)
}

fn download(api: &Api, url: &str) -> Option<Vec<u8>> {
    let f = cache_file(url);
    if let Ok(b) = std::fs::read(&f) {
        return Some(b);
    }
    let res = api.http.get(url).send().ok()?;
    if !res.status().is_success() {
        return None;
    }
    let b = res.bytes().ok()?.to_vec();
    let _ = std::fs::write(&f, &b);
    Some(b)
}

impl Images {
    pub fn new(api: Arc<Api>) -> Self {
        let (tx, rx) = channel();
        Images {
            slots: Mutex::new(HashMap::new()),
            tx,
            rx: Mutex::new(rx),
            api,
            pool: Arc::new(Mutex::new(Vec::new())),
            workers: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            by_url: Mutex::new(HashMap::new()),
            aliases: Mutex::new(HashMap::new()),
            tones: Mutex::new(HashMap::new()),
            drawn: Mutex::new(Vec::new()),
            budget: Mutex::new((0, std::time::Duration::ZERO)),
        }
    }

    /// Texture de l'image (None tant qu'elle charge ou si elle a échoué).
    pub fn get(&self, ctx: &egui::Context, url: &str, max: u32) -> Option<TextureHandle> {
        let key = format!("{max}|{url}");
        if url.starts_with("drawn:") || url.starts_with("tile:") {
            return self.drawn(ctx, key, url, max);
        }
        let mut slots = self.slots.lock().unwrap();
        match slots.get(&key) {
            Some(Slot::Ready(t)) => return Some(t.clone()),
            Some(Slot::Failed(at)) if url.starts_with("cover:") && at.elapsed().as_secs() > 60 => {}
            Some(_) => return self.fallback(url),
            None => {}
        }
        // Déjà sur le disque : lue tout de suite (dans la limite d'un petit budget par frame),
        // pour que la page s'affiche directement avec ses images.
        let file = cache_file(url);
        if file.exists() && self.take_budget(ctx) {
            let t0 = std::time::Instant::now();
            let img = std::fs::read(&file).ok().and_then(|b| decode(&b, max));
            self.spend(t0.elapsed());
            if let Some(img) = img {
                self.tones.lock().unwrap().entry(url.to_string()).or_insert_with(|| tone(&img));
                let tex = ctx.load_texture(&key, img, TextureOptions::LINEAR);
                slots.insert(key, Slot::Ready(tex.clone()));
                drop(slots);
                self.remember(url, max, &tex);
                return Some(tex);
            }
        }
        slots.insert(key.clone(), Slot::Loading);
        drop(slots);
        self.pool.lock().unwrap().push((url.to_string(), max));
        self.spawn_worker(ctx);
        self.fallback(url)
    }

    fn drawn(&self, ctx: &egui::Context, key: String, url: &str, size: u32) -> Option<TextureHandle> {
        let mut all = self.drawn.lock().unwrap();
        if let Some(i) = all.iter().position(|d| d.0 == key) {
            let d = all.remove(i);
            let tex = d.1.clone();
            all.push(d);
            return Some(tex);
        }
        let tex = ctx.load_texture(&key, crate::playlists::draw(url, size).or_else(|| crate::playlists::draw_tile(url, size, 18.0 / 104.0))?, TextureOptions::LINEAR);
        if all.len() >= 80 {
            drop(all.remove(0));
        }
        all.push((key, tex.clone()));
        Some(tex)
    }

    /// Couleur dominante d'une image, une fois chargée (par `get`).
    pub fn tone(&self, url: &str) -> Option<egui::Color32> {
        self.tones.lock().unwrap().get(url).copied()
    }

    /// Adresse haute résolution d'une pochette ; la miniature d'origine s'affiche en attendant.
    pub fn hi(&self, url: &str) -> String {
        let hi = crate::api::normalize::hi_res(url);
        if hi != url {
            self.aliases.lock().unwrap().insert(hi.clone(), url.to_string());
        }
        hi
    }

    /// Ce qu'on peut montrer tout de suite pendant le chargement : la même image à une autre
    /// taille, ou la miniature d'origine d'une version haute résolution.
    fn fallback(&self, url: &str) -> Option<TextureHandle> {
        let by = self.by_url.lock().unwrap();
        if let Some((_, t)) = by.get(url) {
            return Some(t.clone());
        }
        let low = self.aliases.lock().unwrap().get(url).cloned()?;
        by.get(&low).map(|(_, t)| t.clone())
    }

    fn remember(&self, url: &str, max: u32, tex: &TextureHandle) {
        let mut by = self.by_url.lock().unwrap();
        if by.get(url).map(|(m, _)| max > *m).unwrap_or(true) {
            by.insert(url.to_string(), (max, tex.clone()));
        }
    }

    fn take_budget(&self, ctx: &egui::Context) -> bool {
        let frame = ctx.cumulative_pass_nr();
        let mut b = self.budget.lock().unwrap();
        if b.0 != frame {
            *b = (frame, std::time::Duration::ZERO);
        }
        b.1 < SYNC_BUDGET
    }

    fn spend(&self, d: std::time::Duration) {
        self.budget.lock().unwrap().1 += d;
    }

    pub fn failed(&self, url: &str, max: u32) -> bool {
        matches!(self.slots.lock().unwrap().get(&format!("{max}|{url}")), Some(Slot::Failed(_)))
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
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            loop {
                let job = pool.lock().unwrap().pop();
                let Some((url, max)) = job else { break };
                let img = fetch(&api, &url, max);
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
                Some(img) => {
                    if let Some((_, url)) = key.split_once('|') {
                        self.tones.lock().unwrap().entry(url.to_string()).or_insert_with(|| tone(&img));
                    }
                    let tex = ctx.load_texture(&key, img, TextureOptions::LINEAR);
                    if let Some((m, url)) = key.split_once('|') {
                        self.remember(url, m.parse().unwrap_or(0), &tex);
                    }
                    Slot::Ready(tex)
                }
                None => Slot::Failed(std::time::Instant::now()),
            };
            slots.insert(key, slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logos_stay_sharp() {
        let img = |w, h, c: [u8; 4]| image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(w, h, image::Rgba(c)));
        let at = |i: &ColorImage, x: usize, y: usize| i.pixels()[y * i.size()[0] + x].to_array();
        // Grand et opaque : tout le carré. Petit : au centre, sur sa propre couleur. Minuscule : l'icône.
        assert_eq!(at(&logo(img(512, 512, [200, 0, 0, 255]), 256).unwrap(), 0, 0), [200, 0, 0, 255]);
        assert!(logo(img(16, 16, [200, 0, 0, 255]), 256).is_none());
        assert!(logo(img(64, 64, [200, 0, 0, 255]), 1024).is_none());
        // Transparent : fond clair, ou foncé pour un logo clair ; une image large n'est ni étirée ni coupée.
        let mut wide = img(200, 50, [0; 4]).into_rgba8();
        (0..200).for_each(|x| wide.put_pixel(x, 25, image::Rgba([255; 4])));
        let l = logo(image::DynamicImage::ImageRgba8(wide), 256).unwrap();
        assert_eq!((l.size(), at(&l, 0, 0), at(&l, 128, 64)), ([256, 256], [27, 33, 48, 255], [27, 33, 48, 255]));
    }
}
