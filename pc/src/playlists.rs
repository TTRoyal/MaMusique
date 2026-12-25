//! Personnalisation des playlists : description, cover, couleur, transition, lecture. Les réglages
//! passent d'un appareil à l'autre par le journal (reco/log.rs, événement `playlist`), la photo par
//! /v1/playlists/{id}/cover. Même format que playlists/PlaylistStyles.kt sur Android.

use crate::api::Api;
use egui::Color32;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Drawn,
    Photo,
    Mosaic,
    First,
    /// Celle de SB'Music, sinon celle du premier titre. Aussi ce qu'une version plus récente ajouterait.
    #[default]
    #[serde(other)]
    Default,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fade {
    Dj,
    Fade,
    Off,
    /// Le réglage général de l'app.
    #[default]
    #[serde(other)]
    App,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Cover {
    pub kind: Kind,
    pub motif: String,
    pub icon: String,
    /// Version de la photo : heure de son choix, en ms.
    pub photo: Option<i64>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

impl Default for Cover {
    fn default() -> Self {
        Cover { kind: Kind::Default, motif: "vagues".into(), icon: "note".into(), photo: None, other: Map::new() }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub description: String,
    pub cover: Cover,
    /// « #RRGGBB », ou rien : tirée de la cover.
    pub color: Option<String>,
    pub tint_player: bool,
    pub transition: Fade,
    pub transition_secs: f64,
    pub shuffle: bool,
    #[serde(rename = "continue")]
    pub go_on: bool,
    /// Champs d'une version plus récente : gardés tels quels.
    #[serde(flatten)]
    other: Map<String, Value>,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            description: String::new(),
            cover: Cover::default(),
            color: None,
            tint_player: false,
            transition: Fade::App,
            transition_secs: 8.0,
            shuffle: false,
            go_on: true,
            other: Map::new(),
        }
    }
}

impl Style {
    /// Couleur choisie ; une cover dessinée en a toujours une.
    pub fn own_color(&self) -> Option<Color32> {
        let c = self.color.as_deref().and_then(parse_hex);
        c.or_else(|| (self.cover.kind == Kind::Drawn).then_some(COLORS[0].1))
    }

    pub fn secs(&self) -> f64 {
        self.transition_secs.clamp(2.0, 20.0)
    }

    /// Adresse de la cover pour `Images` (adresses `drawn:`, `cover:` et `mosaic:` comprises).
    /// `image` : celle de SB'Music ; `thumbs` : pochettes différentes des premiers titres.
    pub fn cover_url(&self, id: &str, image: Option<&str>, thumbs: &[String]) -> Option<String> {
        let first = || thumbs.first().cloned();
        let usual = || image.map(str::to_string).or_else(first);
        match self.cover.kind {
            Kind::Default => usual(),
            Kind::First => first().or_else(usual),
            Kind::Mosaic if thumbs.len() >= 4 => Some(format!("mosaic:{}", thumbs[..4].join("\n"))),
            Kind::Mosaic => usual(),
            Kind::Photo => self.cover.photo.map(|v| format!("cover:{v}:{id}")).or_else(usual),
            Kind::Drawn => {
                let c = self.own_color().unwrap_or(COLORS[0].1);
                Some(format!("drawn:{}:{}:{}", self.cover.motif, self.cover.icon, hex(c)))
            }
        }
    }
}

pub const COLORS: [(&str, Color32); 8] = [
    ("Bleu", Color32::from_rgb(0x3D, 0x78, 0xC2)),
    ("Turquoise", Color32::from_rgb(0x2E, 0x7D, 0x6B)),
    ("Vert", Color32::from_rgb(0x4E, 0x7F, 0x37)),
    ("Ambre", Color32::from_rgb(0xA8, 0x78, 0x20)),
    ("Orange", Color32::from_rgb(0xB5, 0x56, 0x2B)),
    ("Rouge", Color32::from_rgb(0x98, 0x3A, 0x3A)),
    ("Ardoise", Color32::from_rgb(0x4A, 0x5A, 0x8A)),
    ("Graphite", Color32::from_rgb(0x56, 0x60, 0x6F)),
];

pub fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    let n = u32::from_str_radix(s.strip_prefix('#').filter(|h| h.len() == 6)?, 16).ok()?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/* ---------- Réglages gardés sur cet appareil ---------- */

#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    at: i64,
    settings: Style,
    /// Photo pas encore arrivée sur le serveur : l'événement partira après elle, pour que
    /// l'autre appareil ne cherche pas une image absente.
    #[serde(default)]
    waiting: bool,
}

const FILE: &str = "playlists.json";
static STYLES: Mutex<Option<HashMap<String, Saved>>> = Mutex::new(None);

fn styles() -> MutexGuard<'static, Option<HashMap<String, Saved>>> {
    let mut g = STYLES.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(crate::store::read_json(FILE).unwrap_or_default());
    }
    g
}

/// Première version qui connaît ces réglages : reprend ceux que l'autre appareil a déjà envoyés.
/// À appeler avant la synchro.
pub fn init() {
    if crate::store::data_dir().join(FILE).exists() {
        return;
    }
    let old = crate::reco::log::playlist_events();
    let mut g = styles();
    crate::store::write_json(FILE, &*g.get_or_insert_default());
    drop(g);
    old.iter().for_each(receive);
}

/// Réglages de cette playlist, si elle en a.
pub fn get(id: &str) -> Option<Style> {
    styles().as_ref()?.get(id).map(|s| s.settings.clone())
}

fn put(id: &str, saved: Saved) {
    let mut g = styles();
    let all = g.get_or_insert_default();
    all.insert(id.to_string(), saved);
    crate::store::write_json(FILE, all);
}

/// Enregistre les réglages. `new_photo` : une image rangée par `keep_photo` reste à envoyer.
pub fn save(id: &str, style: Style, new_photo: bool) {
    let at = crate::reco::log::now_ms();
    let old = styles().as_ref().and_then(|m| m.get(id)).cloned();
    if new_photo {
        drop_photo(id, old.as_ref().and_then(|s| s.settings.cover.photo));
    }
    // Une photo déjà en attente le reste.
    let waiting = new_photo || old.is_some_and(|s| s.waiting);
    put(id, Saved { at, settings: style.clone(), waiting });
    if !waiting {
        crate::reco::log::playlist(id, &style, at);
    }
    crate::reco::sync::wake();
}

/// Réglages venus du journal (événement `playlist`).
pub fn receive(event: &Value) {
    let (Some(id), Some(at)) = (event["playlist"]["id"].as_str(), event["at"].as_i64()) else { return };
    let Ok(settings) = serde_json::from_value::<Style>(event["settings"].clone()) else { return };
    if styles().as_ref().and_then(|m| m.get(id)).is_none_or(|s| s.at <= at) {
        put(id, Saved { at, settings, waiting: false });
    }
}

/// Envoie les photos en attente, puis les réglages qui vont avec.
pub fn push_photos(api: &Api) {
    let list: Vec<(String, Saved)> = styles().iter().flatten().filter(|(_, s)| s.waiting).map(|(k, s)| (k.clone(), s.clone())).collect();
    for (id, s) in list {
        let jpeg = s.settings.cover.photo.and_then(|v| std::fs::read(photo_file(&id, v)).ok());
        if let Some(jpeg) = jpeg {
            if let Err((code, m)) = crate::server::cover(api, reqwest::Method::PUT, &id, Some(jpeg)) {
                eprintln!("cover de playlist : {code} {m}");
                continue;
            }
        }
        // Changés pendant l'envoi : ils partiront au prochain passage.
        let mut g = styles();
        let all = g.get_or_insert_default();
        let Some(now) = all.get_mut(&id).filter(|n| n.at == s.at) else { continue };
        now.waiting = false;
        crate::store::write_json(FILE, all);
        drop(g);
        crate::reco::log::playlist(&id, &s.settings, s.at);
        crate::reco::sync::wake();
    }
}

/// Playlist supprimée : sa photo ne sert plus à aucun appareil.
pub fn forget(api: &Api, id: &str) {
    if get(id).is_some_and(|s| s.cover.photo.is_some()) {
        let _ = crate::server::cover(api, reqwest::Method::DELETE, id, None);
    }
}

/* ---------- Photo ---------- */

/// Côté de la photo envoyée, et taille maximale acceptée par le serveur.
const SIDE: u32 = 512;
const MAX_BYTES: usize = 100 * 1024;

fn photo_file(id: &str, version: i64) -> PathBuf {
    let d = crate::store::data_dir().join("covers");
    let _ = std::fs::create_dir_all(&d);
    let id: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    d.join(format!("{id}-{version}.jpg"))
}

/// Range une photo préparée et rend sa version.
pub fn keep_photo(id: &str, jpeg: &[u8]) -> Result<i64, String> {
    let v = crate::reco::log::now_ms();
    std::fs::write(photo_file(id, v), jpeg).map(|_| v).map_err(|_| "Impossible de garder cette image.".into())
}

pub fn drop_photo(id: &str, version: Option<i64>) {
    if let Some(v) = version {
        let _ = std::fs::remove_file(photo_file(id, v));
    }
}

/// Photo d'une adresse `cover:<version>:<id>`, demandée au serveur la première fois.
pub fn photo(api: &Api, url: &str) -> Option<Vec<u8>> {
    let (version, id) = url.strip_prefix("cover:")?.split_once(':')?;
    let f = photo_file(id, version.parse().ok()?);
    if let Ok(b) = std::fs::read(&f) {
        return Some(b);
    }
    let b = crate::server::cover(api, reqwest::Method::GET, id, None).ok()?;
    let _ = std::fs::write(&f, &b);
    Some(b)
}

/// Recadre l'image en carré et l'allège, en tenant compte de l'orientation des photos de téléphone.
pub fn prepare_photo(bytes: &[u8]) -> Result<Vec<u8>, String> {
    square_jpeg(bytes, SIDE, MAX_BYTES)
}

/// Image recadrée en carré de `size` pixels, en JPEG de `max` octets au plus.
pub fn square_jpeg(bytes: &[u8], size: u32, max: usize) -> Result<Vec<u8>, String> {
    use image::ImageDecoder;
    let bad = |_| "Cette image ne peut pas être lue.".to_string();
    let mut dec = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|_| "Fichier illisible.".to_string())?.into_decoder().map_err(bad)?;
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).map_err(bad)?;
    img.apply_orientation(turn);
    let side = img.width().min(img.height());
    let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let small = img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).into_rgba8();
    // Une image transparente est posée sur le fond de l'app.
    let rgb = image::RgbImage::from_fn(size, size, |x, y| {
        let p = small.get_pixel(x, y).0;
        let on = |c: u8, bg: u8| ((c as u32 * p[3] as u32 + bg as u32 * (255 - p[3] as u32)) / 255) as u8;
        image::Rgb([on(p[0], 0x0B), on(p[1], 0x10), on(p[2], 0x18)])
    });
    for quality in [86, 78, 68, 55, 40, 25, 10] {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&rgb).map_err(bad)?;
        if out.len() <= max {
            return Ok(out);
        }
    }
    Err("Cette image reste trop lourde.".into())
}

/* ---------- Cover dessinée ---------- */

/// Motifs (repère 200 × 200) : clé, nom, formes claire et foncée. Mêmes tracés que sur Android.
pub const MOTIFS: [(&str, &str, &str, &str); 4] = [
    ("uni", "Uni", "", ""),
    ("vagues", "Vagues", "M0 120C40 90 70 90 100 115S165 145 200 110V200H0z", "M0 160C35 135 70 140 105 160S170 180 200 155V200H0z"),
    ("disque", "Disque", "M100 -10a110 110 0 1 0 0 220 110 110 0 0 0 0-220zM100 20a80 80 0 1 1 0 160 80 80 0 0 1 0-160z", "M100 42a58 58 0 1 0 0 116 58 58 0 0 0 0-116z"),
    ("bandes", "Bandes", "M-20 110L110 -20H160L-20 160z", "M40 200L200 40V90L90 200z"),
];

/// Motifs réservés aux covers de l'app (styles de la page Recherche).
const EXTRA: [(&str, &str, &str, &str); 3] = [
    ("barres", "", "M20 200V120H52V200zM116 200V60H148V200z", "M68 200V90H100V200zM164 200V100H196V200z"),
    ("sommets", "", "M0 200L70 70L140 200z", "M80 200L145 100L210 200z"),
    ("damier", "", "M0 0H100V100H0zM100 100H200V200H100z", "M100 50a50 50 0 1 0 0 100a50 50 0 0 0 0-100z"),
];

/// Icônes au trait (repère 24 × 24) : clé, nom, tracé.
pub const ICONS: [(&str, &str, &str); 8] = [
    ("note", "Note", "M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM21 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"),
    ("route", "Voiture", "M3 17v-5l2-6h14l2 6v5zM3 12h18M5 17v2M19 17v2M7 14.5h.01M17 14.5h.01"),
    ("coeur", "Cœur", "M12 21s-7-4.5-9.5-9A5.5 5.5 0 0 1 12 6a5.5 5.5 0 0 1 9.5 6C19 16.5 12 21 12 21z"),
    ("eclair", "Éclair", "M13 2L4 14h7l-1 8 9-12h-7z"),
    ("lune", "Lune", "M20 14A8.5 8.5 0 1 1 10 4a7 7 0 0 0 10 10z"),
    ("soleil", "Soleil", "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M19 5l-1.5 1.5M6.5 17.5L5 19"),
    ("sport", "Haltère", "M6 7v10M3 9v6M18 7v10M21 9v6M6 12h12"),
    ("casque", "Casque", "M4 15v-3a8 8 0 0 1 16 0v3M4 14h3v6H4zM17 14h3v6h-3z"),
];

const DARK: Color32 = Color32::from_rgb(0x0B, 0x10, 0x18);

/// Dessine une adresse `drawn:<motif>:<icône>:<couleur>` ; motif ou icône vide : pas dessiné.
/// La couleur « none » donne l'icône seule sur fond transparent.
pub fn draw(url: &str, size: u32) -> Option<egui::ColorImage> {
    use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Pixmap, Stroke, Transform};
    let mut parts = url.strip_prefix("drawn:")?.splitn(3, ':');
    let (motif, icon, color) = (parts.next()?, parts.next()?, parts.next()?);
    let mut map = Pixmap::new(size, size)?;
    let paint = |c: Color32| {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color_rgba8(c.r(), c.g(), c.b(), 255);
        p
    };
    let k = size as f32 / 200.0;
    if let Some(base) = parse_hex(color) {
        map.fill(tiny_skia::Color::from_rgba8(base.r(), base.g(), base.b(), 255));
        let shapes = MOTIFS.iter().chain(&EXTRA).find(|m| m.0 == motif).unwrap_or(&MOTIFS[0]);
        for (d, dark) in [(shapes.2, 0.22), (shapes.3, 0.42)] {
            if let Some(p) = path(d) {
                map.fill_path(&p, &paint(crate::ui::theme::mix(base, DARK, dark)), FillRule::EvenOdd, Transform::from_scale(k, k), None);
            }
        }
    }
    if let Some(p) = ICONS.iter().find(|i| i.0 == icon).and_then(|i| path(i.2)) {
        let stroke = Stroke { width: 1.9, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        // Seule, l'icône remplit l'image ; sur une cover, elle est centrée à 42 %.
        let t = if color == "none" { Transform::from_scale(size as f32 / 24.0, size as f32 / 24.0) } else { Transform::from_row(3.5 * k, 0.0, 0.0, 3.5 * k, 58.0 * k, 58.0 * k) };
        map.stroke_path(&p, &paint(Color32::WHITE), &stroke, t, None);
    }
    Some(egui::ColorImage::from_rgba_premultiplied([size as usize; 2], map.data()))
}

/// Coin droit d'une tuile de style (`tile:<motif>:<couleur>`), carré de la hauteur de la tuile :
/// la cover penchée, coupée par les coins arrondis. `round` : arrondi de la tuile, en part du côté.
pub fn draw_tile(url: &str, size: u32, round: f32) -> Option<egui::ColorImage> {
    use tiny_skia::{FillRule, FilterQuality, Mask, Paint, Pattern, Pixmap, SpreadMode, Transform};
    let (motif, color) = url.strip_prefix("tile:")?.split_once(':')?;
    let h = size as f32;
    let side = h * 0.86;
    let cover = draw(&format!("drawn:{motif}::{color}"), side.round() as u32)?;
    let raw: Vec<u8> = cover.pixels().iter().flat_map(|p| p.to_array()).collect();
    let cover = Pixmap::from_vec(raw, tiny_skia::IntSize::from_wh(cover.width() as u32, cover.height() as u32)?)?;
    let rounded = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        use kurbo::Shape;
        path(&kurbo::RoundedRect::new(x as f64, y as f64, (x + w) as f64, (y + h) as f64, r as f64).to_path(0.05).to_svg())
    };
    // À gauche, la tuile continue : seuls les coins de droite sont arrondis.
    let mut mask = Mask::new(size, size)?;
    mask.fill_path(&rounded(-h, 0.0, 2.0 * h, h, round * h)?, FillRule::Winding, true, Transform::identity());
    let mut map = Pixmap::new(size, size)?;
    let paint = Paint { anti_alias: true, shader: Pattern::new(cover.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, Transform::identity()), ..Default::default() };
    let start = h - side * 0.8; // dépasse de 20 % à droite et en bas
    let turn = Transform::from_rotate_at(-16.0, side / 2.0, side / 2.0).post_translate(start, start);
    map.fill_path(&rounded(0.0, 0.0, side, side, 0.156 * side)?, &paint, FillRule::Winding, turn, Some(&mask));
    Some(egui::ColorImage::from_rgba_premultiplied([size as usize; 2], map.data()))
}

fn path(d: &str) -> Option<tiny_skia::Path> {
    use kurbo::PathEl::*;
    let mut b = tiny_skia::PathBuilder::new();
    let f = |p: kurbo::Point| (p.x as f32, p.y as f32);
    for el in kurbo::BezPath::from_svg(d).ok()?.elements() {
        match *el {
            MoveTo(p) => b.move_to(f(p).0, f(p).1),
            LineTo(p) => b.line_to(f(p).0, f(p).1),
            QuadTo(a, p) => b.quad_to(f(a).0, f(a).1, f(p).0, f(p).1),
            CurveTo(a, c, p) => b.cubic_to(f(a).0, f(a).1, f(c).0, f(c).1, f(p).0, f(p).1),
            ClosePath => b.close(),
        }
    }
    b.finish()
}

/* ---------- Couleurs ---------- */

fn to_hsl(c: Color32) -> (f32, f32, f32) {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|x| x as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (hi - lo, (hi + lo) / 2.0);
    if d <= 0.0 {
        return (0.0, 0.0, l);
    }
    let h = if hi == r { ((g - b) / d).rem_euclid(6.0) } else if hi == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h, d / (1.0 - (2.0 * l - 1.0).abs()), l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> Color32 {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h * 2.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).min(1.0).max(-1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(f(0.0), f(8.0), f(4.0))
}

/// Version claire de la couleur, pour les boutons et le titre en cours.
pub fn vivid(c: Color32) -> Color32 {
    let (h, s, _) = to_hsl(c);
    from_hsl(h, (s * 1.35).min(0.9), 0.68)
}

/// Fond d'une tuile de style.
pub fn tile(c: Color32) -> Color32 {
    crate::ui::theme::mix(c, DARK, 0.18)
}

pub fn header(c: Color32) -> Color32 {
    crate::ui::theme::mix(c, DARK, 0.48)
}

pub fn player_bar(c: Color32) -> Color32 {
    crate::ui::theme::mix(c, DARK, 0.40)
}

/// Couleur dominante d'une image : la teinte la plus présente et la plus vive, ramenée à une
/// clarté qui va avec du texte blanc. Même calcul que sur Android.
pub fn dominant(pixels: impl Iterator<Item = Color32>) -> Color32 {
    let mut bins = [[0.0f32; 4]; 13];
    for p in pixels {
        let (h, s, l) = to_hsl(p);
        let vivid = s * (1.0 - (2.0 * l - 1.0).abs());
        // Dernière case : les gris, qui ne gagnent que si l'image n'a pas de couleur.
        let (i, w) = if vivid < 0.12 { (12, 0.02) } else { (((h * 2.0) as usize).min(11), vivid * vivid) };
        let b = &mut bins[i];
        for (t, c) in b.iter_mut().zip([p.r(), p.g(), p.b()]) {
            *t += c as f32 * w;
        }
        b[3] += w;
    }
    let b = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3])).filter(|b| b[3] > 0.0);
    let Some(b) = b else { return COLORS[7].1 };
    let (h, s, l) = to_hsl(Color32::from_rgb((b[0] / b[3]) as u8, (b[1] / b[3]) as u8, (b[2] / b[3]) as u8));
    from_hsl(h, s.min(0.6), l.clamp(0.32, 0.46))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_shared_format() {
        let v = json!({ "description": "d", "cover": { "kind": "drawn", "motif": "disque", "icon": "lune", "photo": null, "neuf": 1 },
            "color": "#B5562B", "tint_player": true, "transition": "fade", "transition_secs": 12, "shuffle": true, "continue": false, "plus": [2] });
        let s: Style = serde_json::from_value(v).unwrap();
        assert_eq!((s.transition, s.secs(), s.go_on), (Fade::Fade, 12.0, false));
        assert_eq!(s.cover_url("p", None, &[]).unwrap(), "drawn:disque:lune:#B5562B");
        // Ce qu'une version plus récente a ajouté n'est pas perdu.
        let back = serde_json::to_value(&s).unwrap();
        assert_eq!((&back["plus"], &back["cover"]["neuf"], &back["continue"]), (&json!([2]), &json!(1), &json!(false)));
        // Valeurs inconnues ou absentes : comme sans réglage.
        let s: Style = serde_json::from_value(json!({ "cover": { "kind": "hologramme" }, "transition": "scratch" })).unwrap();
        assert_eq!((s.cover.kind, s.transition, s.go_on), (Kind::Default, Fade::App, true));
    }

    #[test]
    fn picks_the_cover() {
        let mut s = Style::default();
        let four: Vec<String> = ["a", "b", "c", "d"].map(String::from).into();
        assert_eq!(s.cover_url("p", Some("sb"), &four).as_deref(), Some("sb"));
        s.cover.kind = Kind::First;
        assert_eq!(s.cover_url("p", Some("sb"), &four).as_deref(), Some("a"));
        s.cover.kind = Kind::Mosaic;
        assert_eq!(s.cover_url("p", None, &four).as_deref(), Some("mosaic:a\nb\nc\nd"));
        assert_eq!(s.cover_url("p", None, &four[..2]).as_deref(), Some("a"));
        s.cover.kind = Kind::Photo;
        s.cover.photo = Some(7);
        assert_eq!(s.cover_url("p:1", None, &four).as_deref(), Some("cover:7:p:1"));
    }

    #[test]
    fn draws_every_cover() {
        for m in &MOTIFS {
            for i in &ICONS {
                let img = draw(&format!("drawn:{}:{}:#B5562B", m.0, i.0), 64).unwrap();
                assert!(img.pixels().iter().any(|p| *p == Color32::WHITE), "{} sans icône", i.0);
                assert!(m.0 == "uni" || img.pixels().iter().any(|p| *p == crate::ui::theme::mix(COLORS[4].1, DARK, 0.42)), "{} vide", m.0);
            }
        }
    }

    #[test]
    fn photo_is_square_and_light() {
        // Du bruit : le pire cas pour le JPEG.
        let mut n = 1u32;
        let img = image::RgbImage::from_fn(900, 600, |_, _| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(n >> 8) as u8, (n >> 16) as u8, (n >> 24) as u8])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let jpeg = prepare_photo(png.get_ref()).unwrap();
        assert!(jpeg.len() <= MAX_BYTES && jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (SIDE, SIDE));
        assert!(prepare_photo(b"pas une image").is_err());
    }

    #[test]
    fn colors() {
        assert_eq!(parse_hex("#b5562b"), Some(COLORS[4].1));
        assert_eq!(parse_hex("rouge"), None);
        let red = Color32::from_rgb(200, 30, 30);
        // Beaucoup de gris, un peu de rouge : c'est le rouge qu'on retient.
        let c = dominant((0..100).map(|i| if i < 15 { red } else { Color32::from_gray(90) }));
        assert!(c.r() > c.g() * 2 && c.r() > c.b() * 2, "{c:?}");
        let gray = dominant((0..9).map(|_| Color32::from_gray(200)));
        assert_eq!(gray.r(), gray.b());
        assert_eq!(hex(vivid(COLORS[4].1)), "#F1946A");
    }
}
