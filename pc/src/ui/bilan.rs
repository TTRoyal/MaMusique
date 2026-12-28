//! Bilan d'écoute : le mois, l'année et le récap plein écran. Tout est calculé par le serveur
//! MaMusique (server/src/bilan.rs) ; ici on ne fait que mettre en page, avec les mesures de web/public/bilan.css.

use super::app::{App, Screen};
use super::load::Load;
use super::pages::{card_text, mix_c};
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use crate::reco::log::track_from;
use egui::{Align2, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};
use egui_phosphor::{fill, regular as ph};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const FILE: &str = "bilans.json";
/// Réglage : dernier bilan ouvert depuis l'accueil.
const SEEN: &str = "bilan_seen";
const FRESH: Duration = Duration::from_secs(60);
const GOLD: Color32 = Color32::from_rgb(0xE9, 0xB4, 0x4C);
const GOLD_DARK: Color32 = Color32::from_rgb(0xB8, 0x86, 0x2E);
const SAND: Color32 = Color32::from_rgb(0xF0, 0xDD, 0xB4);
const RACE: Color32 = Color32::from_rgb(0x7F, 0xA6, 0xDE);

struct Page {
    at: Instant,
    load: Load<Value>,
    /// Ce qu'on montre pendant qu'une version plus récente arrive.
    old: Option<Arc<Value>>,
}

struct Card {
    png: Load<Vec<u8>>,
    tex: Option<egui::TextureHandle>,
}

#[derive(Default)]
pub struct Bilan {
    pages: HashMap<String, Page>,
    home: Option<Load<Value>>,
    /// Cartes à partager : (période, carrée).
    cards: HashMap<(String, bool), Card>,
    /// Récap ouvert : ses données et l'écran affiché.
    recap: Option<(Arc<Value>, usize)>,
    share: Option<(String, bool)>,
    /// Pseudo écrit dans les bilans gardés ici : s'il change, on les redemande.
    name: String,
}

impl Bilan {
    pub fn forget(&mut self) {
        *self = Bilan::default();
        crate::store::delete(FILE);
    }
    fn named(&mut self, name: &str) {
        if self.name != name {
            self.name = name.into();
            self.pages.clear();
            self.cards.clear();
        }
    }
    /// Le partage ouvert par-dessus garde les flèches pour lui.
    pub fn recap_on(&self) -> bool {
        self.recap.is_some()
    }
    pub fn step(&mut self, by: i32) {
        if self.share.is_some() {
            return;
        }
        if let Some((d, at)) = &mut self.recap {
            let last = list(d, "slides").len().saturating_sub(1);
            *at = (*at as i32 + by).clamp(0, last as i32) as usize;
        }
    }
    /// Échap : ferme le partage, sinon le récap. Vrai si quelque chose était ouvert.
    pub fn escape(&mut self) -> bool {
        self.share.take().is_some() || self.recap.take().is_some()
    }
}

/* ---------- Données ---------- */

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn num(v: &Value, k: &str) -> f32 {
    v[k].as_f64().unwrap_or(0.0) as f32
}
fn color(s: &str) -> Color32 {
    Color32::from_hex(s).unwrap_or(HEADER)
}
fn tracks(v: &Value) -> Vec<Track> {
    list(v, "tracks").iter().filter_map(track_from).collect()
}

fn query(path: &str, params: &[(&str, &str)]) -> String {
    let tz = iana_time_zone::get_timezone().unwrap_or_default();
    let mut q = format!("/v1/bilan{path}?tz={}", urlencoding::encode(&tz));
    for (k, v) in params {
        q += &format!("&{k}={}", urlencoding::encode(v));
    }
    q
}

/// Garde le dernier résultat de chaque période, pour l'ouvrir hors ligne.
fn keep(period: &str, v: &Value) {
    let mut all: serde_json::Map<String, Value> = crate::store::read_json(FILE).unwrap_or_default();
    all.insert(period.into(), v.clone());
    crate::store::write_json(FILE, &all);
}

impl App {
    fn bilan_data(&mut self, period: &str) -> Option<Result<Arc<Value>, String>> {
        let name = self.user_name();
        self.bilan.named(&name);
        let shown = |p: &Page| p.load.get().map(|r| (*r).clone().map(Arc::new));
        let old = match self.bilan.pages.get(period) {
            Some(p) if p.at.elapsed() < FRESH => return shown(p).or_else(|| p.old.clone().map(Ok)),
            Some(p) => match shown(p) {
                None => return p.old.clone().map(Ok),
                Some(r) => r.ok(),
            },
            None => None,
        };
        let (api, p) = (self.api.clone(), period.to_string());
        let load = Load::spawn(&self.ctx, move || {
            let path = query("", &[("period", &p), ("name", &name)]);
            match crate::server::call(&api, reqwest::Method::GET, &path, None, 20) {
                Ok(v) => {
                    keep(&p, &v);
                    Ok(v)
                }
                Err(e) => {
                    eprintln!("bilan : {e:?}");
                    let kept: Option<Value> = crate::store::read_json::<Value>(FILE).and_then(|v| v.get(&p).cloned());
                    kept.ok_or("Ton bilan n’a pas pu se charger. Vérifie ta connexion.".into())
                }
            }
        });
        self.bilan.pages.insert(period.into(), Page { at: Instant::now(), load, old: old.clone() });
        old.map(Ok)
    }

    pub fn load_bilan_card(&mut self) {
        let api = self.api.clone();
        self.bilan.home = Some(Load::spawn(&self.ctx, move || crate::server::call(&api, reqwest::Method::GET, &query("/home", &[]), None, 20).map_err(|e| e.1)));
    }

    fn card_texture(&mut self, period: &str, square: bool) -> Option<egui::TextureHandle> {
        let (api, name, p) = (self.api.clone(), self.user_name(), period.to_string());
        self.bilan.named(&name);
        let ctx = self.ctx.clone();
        let c = self.bilan.cards.entry((period.into(), square)).or_insert_with(|| Card {
            png: Load::spawn(&ctx, move || {
                let format = if square { "square" } else { "story" };
                crate::server::image(&api, &query("/card", &[("period", &p), ("format", format), ("name", &name)])).map_err(|e| e.1)
            }),
            tex: None,
        });
        if c.tex.is_none() {
            let img = c.png.get().and_then(|r| r.as_ref().as_ref().ok().and_then(|b| picture(b)));
            c.tex = img.map(|i| ctx.load_texture("bilan_card", i, egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR }));
        }
        c.tex.clone()
    }

    fn card_png(&self, period: &str, square: bool) -> Option<Vec<u8>> {
        self.bilan.cards.get(&(period.to_string(), square)).and_then(|c| c.png.get()).and_then(|r| r.as_ref().clone().ok())
    }
}

fn picture(png: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(png).ok()?.into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

/* ---------- Texte ---------- */

/// Texte sur plusieurs lignes, avec l'interligne et le resserrement des lettres du site (en parts de la taille).
fn para(ui: &Ui, s: &str, font: FontId, color: Color32, w: f32, line: f32, tight: f32, center: bool) -> Arc<Galley> {
    let size = font.size;
    let format = egui::TextFormat { line_height: Some(size * line), extra_letter_spacing: size * tight, valign: egui::Align::Center, ..egui::TextFormat::simple(font, color) };
    let mut job = egui::text::LayoutJob { wrap: egui::text::TextWrapping::wrap_at_width(w.max(40.0)), ..Default::default() };
    if center {
        job.halign = egui::Align::Center;
    }
    job.append(s, 0.0, format);
    ui.ctx().fonts_mut(|f| f.layout_job(job))
}

/// Un titre réparti sur ses lignes sans laisser un mot seul (`text-wrap: balance`).
fn headline(ui: &Ui, s: &str, size: f32, color: Color32, w: f32, line: f32, tight: f32) -> Arc<Galley> {
    let make = |w: f32| para(ui, s, extrabold(size), color, w, line, tight, false);
    let g = make(w);
    let rows = g.rows.len();
    let (mut lo, mut hi) = (w / rows as f32 * 0.8, w);
    if rows < 2 {
        return g;
    }
    while hi - lo > 8.0 {
        let mid = (lo + hi) / 2.0;
        if make(mid).rows.len() > rows { lo = mid } else { hi = mid }
    }
    make(hi)
}

fn put(ui: &Ui, at: Pos2, g: Arc<Galley>) -> f32 {
    let h = g.size().y;
    ui.painter().galley(at, g, TEXT);
    h
}

/// Bouton à icône, coins 16. `at` : coin en haut à gauche.
fn button(ui: &Ui, id: &str, at: Pos2, icon: &str, label: &str, bg: Color32, fg: Color32) -> Response {
    let g = galley(ui, label, extrabold(15.0), fg, 400.0);
    let r = Rect::from_min_size(at, vec2(g.size().x + 70.0, 48.0));
    let resp = ui.interact(r, ui.id().with(("bilan", id)), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(16), if resp.hovered() { mix_c(bg, 0.1) } else { bg });
    icon_char(ui, pos2(r.left() + 30.0, r.center().y), icon, 20.0, fg, icon == fill::PLAY);
    ui.painter().galley(pos2(r.left() + 50.0, r.center().y - g.size().y / 2.0), g, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section(ui: &mut Ui, title: &str) {
    let g = galley(ui, title, extrabold(22.0), TEXT, ui.available_width());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0 - ui.spacing().item_spacing.y), Sense::hover());
    ui.painter().galley(r.min, g, TEXT);
}

/* ---------- L'aurore ---------- */

/// Fond des cases qui montrent une aurore.
const NIGHT: Color32 = Color32::from_rgb(0x04, 0x07, 0x16);

type Layers = Vec<([u8; 3], [f64; 24])>;
/// Couleur et valeurs cumulées de chaque couche, de la plus large à la plus étroite.
fn values(layers: &[Value]) -> Layers {
    layers.iter().map(|l| (crate::aurora::rgb(text(l, "color")), std::array::from_fn(|h| list(l, "v").get(h).and_then(Value::as_f64).unwrap_or(0.0)))).collect()
}
/// Durée, en secondes, de l'heure la plus écoutée : absente d'un serveur pas encore à jour.
fn peak(layers: &[Value]) -> f64 {
    layers.first().and_then(|l| l["max"].as_f64()).unwrap_or(0.0)
}

static KEPT: LazyLock<Mutex<HashMap<egui::Id, egui::TextureHandle>>> = LazyLock::new(Default::default);

/// L'image de l'aurore pour cette case, gardée tant que rien ne change.
fn aurora_tex(ui: &Ui, layers: &[Value], size: Vec2, bg: Color32) -> egui::TextureHandle {
    let k = ui.ctx().pixels_per_point().min(2.0);
    let (w, h) = ((size.x * k).round().max(1.0) as usize, (size.y * k).round().max(1.0) as usize);
    let key = egui::Id::new(("aurora", layers.iter().map(Value::to_string).collect::<Vec<_>>(), w, h, bg));
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() > 48 && !kept.contains_key(&key) {
        kept.clear();
    }
    let make = || {
        let img = crate::aurora::aurora(&values(layers), w, h, crate::aurora::STILL, 0.0, 0.0, [bg.r(), bg.g(), bg.b()]);
        ui.ctx().load_texture("aurora", egui::ColorImage::from_rgba_unmultiplied([w, h], &img), egui::TextureOptions::LINEAR)
    };
    kept.entry(key).or_insert_with(make).clone()
}

/// Une première lueur, pour la page d'un bilan qui n'a pas encore assez d'écoutes.
fn first_light() -> Value {
    let mut v = [0.0; 24];
    (v[19], v[20], v[21]) = (0.4, 1.0, 0.5);
    serde_json::json!({ "color": "#4696FF", "v": v })
}

/// L'aurore seule, dans une case arrondie.
fn aurora_tile(ui: &Ui, rect: Rect, layers: &[Value], radius: u8) {
    let t = aurora_tex(ui, layers, rect.size(), NIGHT);
    egui::Image::new((t.id(), rect.size())).corner_radius(CornerRadius::same(radius)).paint_at(ui, rect);
}

/// « 1 h 24 », « 38 min ».
fn span(secs: f64) -> String {
    let m = (secs / 60.0).round() as u64;
    match (m / 60, m % 60) {
        (0, m) => format!("{m}\u{a0}min"),
        (h, 0) => format!("{h}\u{a0}h"),
        (h, m) => format!("{h}\u{a0}h\u{a0}{m:02}"),
    }
}

/// Secondes d'une couche à une heure, ou sur toute la période. Les couches sont cumulées.
fn part(v: &Layers, max: f64, i: usize, hour: Option<usize>) -> f64 {
    let at = |h: usize| (v[i].1[h] - v.get(i + 1).map_or(0.0, |l| l.1[h])) * max;
    hour.map_or_else(|| (0..24).map(at).sum(), at)
}

/// Ce qu'on lit en grand au-dessus de l'aurore : le total, ou l'heure pointée et l'artiste qui y
/// domine. Sans durée de l'heure la plus écoutée (ancien serveur), pas de temps.
fn told(layers: &[Value], hour: Option<usize>) -> (String, String) {
    let (v, max) = (values(layers), peak(layers));
    let Some(hour) = hour else {
        return if max > 0.0 { (span(v[0].1.iter().sum::<f64>() * max), "au total".into()) } else { Default::default() };
    };
    let own = |i: usize| v[i].1[hour] - v.get(i + 1).map_or(0.0, |l| l.1[hour]);
    let lead = (1..v.len()).fold(0, |lead, i| if own(i) > if lead > 0 { own(lead) } else { 0.0 } { i } else { lead });
    let secs = v[0].1[hour] * max;
    let big = if max <= 0.0 { String::new() } else if secs < 30.0 { "Silence".into() } else { span(secs) };
    let mostly = if lead > 0 { format!(", surtout {}", text(&layers[lead], "name")) } else { String::new() };
    // L'aurore d'une année : le serveur donne le nom de chaque tranche (« du 14 au 31 décembre »).
    match layers[0]["slots"][hour].as_str() {
        Some(when) => (big, format!("{when}{mostly}")),
        None => (big, format!("de {hour}\u{a0}h à {}\u{a0}h{mostly}", (hour + 1) % 24)),
    }
}

/// L'aurore vivante d'un graphique : son image du moment, l'endroit pointé et sa force.
#[derive(Default)]
struct Live {
    tex: Option<egui::TextureHandle>,
    t: f64,
    x: f64,
    to: f64,
    on: f64,
    last: f64,
}

/// Le graphique : l'aurore qui ondule, le temps lu en grand, les heures ; rend l'heure sous la souris.
/// Mêmes mesures que `mm-aurora` (bilan.js) et `AuroraChart` (BilanViews.kt).
fn aurora_chart(ui: &Ui, rect: Rect, layers: &[Value], bg: Color32, id: &str) -> Option<usize> {
    let hour = aurora_live(ui, rect, layers, bg, id)?;
    let (p, (big, small)) = (ui.painter(), told(layers, hour));
    p.text(rect.min + vec2(22.0, 18.0), Align2::LEFT_TOP, big, extrabold(32.0), Color32::WHITE);
    p.text(rect.min + vec2(22.0, 60.0), Align2::LEFT_TOP, small, semibold(14.0), Color32::from_rgb(0xD5, 0xE0, 0xF5));
    let tick = |x: f32, name: &str| p.text(pos2(x, rect.bottom() - 12.0), Align2::LEFT_BOTTOM, name, semibold(13.0), Color32::from_rgb(0xC3, 0xD3, 0xEE));
    match layers[0]["ticks"].as_array() {
        // Une année : les mois, à leur place.
        Some(ticks) => ticks.iter().for_each(|t| {
            tick((rect.left() + t[0].as_f64().unwrap_or(0.0) as f32 * rect.width()).max(rect.left() + 22.0), t[1].as_str().unwrap_or(""));
        }),
        None => ["Minuit", "6\u{a0}h", "12\u{a0}h", "18\u{a0}h"].into_iter().enumerate().for_each(|(i, h)| {
            tick(rect.left() + 22.0 + i as f32 * (rect.width() - 44.0) / 4.0, h);
        }),
    }
    hour
}

/// L'aurore vivante seule : elle ondule et sa lumière monte sous la souris. Rend l'heure pointée
/// (`None` sans couche à dessiner, `Some(None)` quand rien n'est pointé).
fn aurora_live(ui: &Ui, rect: Rect, layers: &[Value], bg: Color32, id: &str) -> Option<Option<usize>> {
    let v = values(layers);
    v.first()?;
    let resp = ui.interact(rect, ui.id().with(("aurora", id)), Sense::hover());
    let at = resp.hover_pos().map(|q| f64::from(((q.x - rect.left()) / rect.width()).clamp(0.0, 0.999)));
    // Sur une année, les deux cases de chaque bord sont vides (le dessin s'y fond) : on y lit la tranche voisine.
    let hour = at.map(|u| (u * 24.0) as usize).map(|h| if layers.first().is_some_and(|l| l["slots"].is_array()) { h.clamp(2, 21) } else { h });
    let live = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Live>>>(resp.id).clone());
    let mut live = live.lock().unwrap_or_else(|e| e.into_inner());
    // L'aurore est floue par nature : un point d'image par point d'écran suffit, et moins sur un grand bloc.
    let k = (110_000.0 / (rect.width() * rect.height())).sqrt().min(1.0);
    let size = [(rect.width() * k).round().max(1.0) as usize, (rect.height() * k).round().max(1.0) as usize];
    let now = ui.input(|i| i.time);
    let dt = ((now - live.last) * 1000.0).min(100.0);
    if live.tex.as_ref().is_none_or(|t| t.size() != size) || dt >= 38.0 {
        if live.tex.is_none() {
            (live.t, live.x, live.to) = (crate::aurora::STILL, 0.7, 0.7);
        }
        if let Some(u) = at {
            if live.on < 0.05 {
                live.x = u;
            }
            live.to = u;
        }
        live.last = now;
        live.t += dt / 1000.0;
        live.x += (live.to - live.x) * (1.0 - (-dt / 110.0).exp());
        live.on += (if at.is_some() { 1.0 } else { 0.0 } - live.on) * (1.0 - (-dt / 240.0).exp());
        let img = egui::ColorImage::from_rgba_unmultiplied(size, &crate::aurora::aurora(&v, size[0], size[1], live.t, live.x, live.on, [bg.r(), bg.g(), bg.b()]));
        match &mut live.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => live.tex = Some(ui.ctx().load_texture("aurora", img, egui::TextureOptions::LINEAR)),
        }
    }
    // Vingt-cinq images par seconde au plus, tant que le graphique est à l'écran.
    if ui.is_rect_visible(rect) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    }
    if let Some(t) = &live.tex {
        egui::Image::new((t.id(), rect.size())).corner_radius(CornerRadius::same(20)).paint_at(ui, rect);
    }
    Some(hour)
}

/// Légende centrée, sur autant de lignes qu'il faut, avec le temps de chaque artiste (à l'heure
/// pointée, sinon sur la période) ; rend sa hauteur. Sans `draw`, mesure seulement.
fn legend(ui: &Ui, at: Pos2, w: f32, layers: &[Value], hour: Option<usize>, draw: bool) -> f32 {
    let (v, max) = (values(layers), peak(layers));
    // La place du temps est fixe : la légende ne bouge pas quand la souris change d'heure.
    let slot = if max > 0.0 { 60.0 } else { 0.0 };
    let item = |(i, l): (usize, &Value)| (color(text(l, "color")), galley(ui, text(l, "name"), semibold(13.0), ON_HEADER_MUTED, w - 20.0 - slot), (max > 0.0).then(|| span(part(&v, max, i, hour))));
    let mut rows: Vec<(f32, Vec<(Color32, Arc<Galley>, Option<String>)>)> = vec![];
    for it in layers.iter().enumerate().rev().map(item) {
        let iw = it.1.size().x + 18.0 + slot;
        match rows.last_mut() {
            Some((x, r)) if *x + 18.0 + iw <= w => {
                *x += 18.0 + iw;
                r.push(it);
            }
            _ => rows.push((iw, vec![it])),
        }
    }
    let n = rows.len() as f32;
    for (y, (rw, row)) in rows.into_iter().enumerate().filter(|_| draw) {
        let (mut x, y) = (at.x + (w - rw) / 2.0, at.y + y as f32 * 26.0);
        for (c, g, time) in row {
            ui.painter().circle_filled(pos2(x + 5.0, y + 9.0), 5.0, c);
            let gw = g.size().x;
            ui.painter().galley(pos2(x + 18.0, y + 9.0 - g.size().y / 2.0), g, TEXT);
            if let Some(t) = time {
                ui.painter().text(pos2(x + 18.0 + gw + 8.0, y + 9.0), Align2::LEFT_CENTER, t, extrabold(13.0), TEXT);
            }
            x += gw + 36.0 + slot;
        }
    }
    n * 26.0 - 8.0
}

/* ---------- Pages ---------- */

/// Ce qu'un clic demande, fait une fois la page dessinée.
enum Do {
    Go(String),
    Recap,
    Share,
    Soundtrack,
    Title(usize),
    Artist(String),
    Mix,
}

impl App {
    pub fn bilan_page(&mut self, ui: &mut Ui, period: &str) {
        let period = if period.is_empty() { chrono::Local::now().format("%Y-%m").to_string() } else { period.to_string() };
        let data = self.bilan_data(&period);
        let mut act = None;
        let d = data.as_ref().and_then(|r| r.as_ref().ok()).cloned();
        header(ui, d.as_deref(), &mut act);
        match (&data, &d) {
            (None, _) => spinner(ui),
            (Some(Err(e)), _) => {
                if center_message(ui, e, Some("Réessayer")) {
                    self.bilan.pages.remove(&period);
                }
            }
            (_, Some(d)) if d["enough"] != true => early(ui, d, &mut act),
            (_, Some(d)) if d["slides"].is_array() => year(ui, d, &mut act, |ui| self.on_air(ui, &d["onair"])),
            (_, Some(d)) => self.month(ui, d, &mut act),
            _ => {}
        }
        let Some(d) = d else {
            if let Some(Do::Go(p)) = act {
                self.open(Screen::Bilan(p));
            }
            return;
        };
        let source = text(&d["soundtrack"], "name").to_string();
        match act {
            Some(Do::Go(p)) => self.open(Screen::Bilan(p)),
            Some(Do::Recap) => self.bilan.recap = Some((d, 0)),
            Some(Do::Share) => self.bilan.share = Some((period, false)),
            Some(Do::Soundtrack) => {
                let list = tracks(&d["soundtrack"]);
                if self.player.is_source(&list) { self.player.toggle() } else { self.play_tracks(list, 0, &source) }
            }
            Some(Do::Title(i)) => self.play_row_of(list(&d, "titles").iter().filter_map(|t| track_from(&t["track"])).collect(), i, &source, None),
            Some(Do::Artist(n)) => self.open_artist_name(&n),
            Some(Do::Mix) => self.open(Screen::Mix),
            None => {}
        }
    }

    fn month(&mut self, ui: &mut Ui, d: &Value, act: &mut Option<Do>) {
        let playing = self.player.is_playing() && self.player.is_source(&tracks(&d["soundtrack"]));
        hero(ui, d, playing, act);
        ui.add_space(24.0);
        two(ui, |ui, right| {
            if right {
                section(ui, "Tes titres");
                self.titles(ui, list(d, "titles"), act);
            } else {
                section(ui, "Tes artistes");
                self.artists(ui, list(d, "artists"), act);
            }
        });
        self.on_air(ui, &d["onair"]);
        ui.add_space(32.0);
        let days = |ui: &mut Ui| {
            section(ui, "Jour par jour");
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 206.0), Sense::hover());
            bars(ui, r, list(d, "bars"), &BARS);
        };
        if d["style"].is_object() {
            two(ui, |ui, right| {
                if right {
                    days(ui);
                } else {
                    section(ui, "Ton style musical");
                    style(ui, &d["style"]);
                }
            });
        } else {
            days(ui);
        }
        let m = list(d, "moments");
        if !m.is_empty() {
            ui.add_space(32.0);
            section(ui, "Ce qui n’arrive qu’à toi");
            moments(ui, m);
        }
        ui.add_space(32.0);
        note(ui, text(d, "note"));
    }

    /// Radios et podcasts de la période, quand il y en a : des lignes comme celles des artistes, sans lien.
    fn on_air(&self, ui: &mut Ui, d: &Value) {
        if !d.is_object() {
            return;
        }
        ui.add_space(32.0);
        section(ui, text(d, "title"));
        ui.add_space(-12.0);
        label(ui, text(d, "text"), regular(14.0), MUTED);
        ui.add_space(6.0);
        self.artists(ui, list(d, "rows"), &mut None);
    }

    fn artists(&self, ui: &mut Ui, items: &[Value], act: &mut Option<Do>) {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, a) in items.iter().enumerate() {
            let (r, resp) = row(ui, 70.0);
            number(ui, r, i);
            let art = Rect::from_center_size(pos2(r.left() + 64.0, r.center().y), Vec2::splat(48.0));
            let name = text(a, "name");
            // Une radio ou une émission : sa pochette carrée, et rien à ouvrir.
            let air = a["track"]["id"].as_str().filter(|id| id.starts_with("radio:") || id.starts_with("podcast:"));
            if let Some(id) = air {
                artwork_at(ui, &self.images, art, a["track"]["thumbnail"].as_str(), id, 10.0, false, if id.starts_with("podcast:") { ph::MICROPHONE } else { ph::RADIO });
            } else {
                avatar_at(ui, &self.images, art, a["track"]["thumbnail"].as_str(), &format!("name:{name}"), name);
            }
            let (x, right) = (art.right() + 14.0, r.right() - 8.0);
            let t = galley(ui, text(a, "time"), bold(15.0), TEXT, 120.0);
            ui.painter().galley(pos2(right - t.size().x, r.top() + 8.0), t.clone(), TEXT);
            text_at(ui, pos2(x, r.top() + 8.0), name, bold(15.0), TEXT, right - x - t.size().x - 10.0);
            gauge(ui, Rect::from_min_size(pos2(x, r.top() + 34.5), vec2(right - x, 6.0)), num(a, "v"), color(text(a, "color")), Some(SURFACE2));
            text_at(ui, pos2(x, r.top() + 44.5), text(a, "tracks"), regular(12.5), MUTED, right - x);
            if air.is_none() && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *act = Some(Do::Artist(name.into()));
            }
        }
    }

    fn titles(&self, ui: &mut Ui, items: &[Value], act: &mut Option<Do>) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let current = self.player.current().map(|t| t.id);
        for (i, v) in items.iter().enumerate() {
            let Some(t) = track_from(&v["track"]) else { continue };
            let (r, resp) = row(ui, 64.0);
            number(ui, r, i);
            let art = Rect::from_center_size(pos2(r.left() + 64.0, r.center().y), Vec2::splat(48.0));
            artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), &t.id, 10.0, false, ph::MUSIC_NOTES);
            let (x, right) = (art.right() + 14.0, r.right() - 8.0);
            let plays = galley(ui, text(v, "plays"), bold(14.0), TEXT, 120.0);
            let time = galley(ui, text(v, "time"), regular(12.5), MUTED, 120.0);
            let w = right - x - plays.size().x.max(time.size().x) - 14.0;
            ui.painter().galley(pos2(right - plays.size().x, r.top() + 13.0), plays, TEXT);
            ui.painter().galley(pos2(right - time.size().x, r.top() + 33.0), time, TEXT);
            let on = current.as_deref() == Some(&t.id);
            text_at(ui, pos2(x, r.top() + 12.0), &t.title, bold(15.0), if on { ACCENT } else { TEXT }, w);
            text_at(ui, pos2(x, r.top() + 33.0), &t.artist, regular(12.5), MUTED, w);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *act = Some(Do::Title(i));
            }
        }
    }

    /// Ce que le serveur annonce sur l'accueil : récap de l'année ou bilan du mois passé.
    fn announced(&self) -> Option<Arc<Result<Value, String>>> {
        self.bilan.home.as_ref()?.get().filter(|r| r.as_ref().as_ref().is_ok_and(|d| d["print"].is_array()))
    }

    pub fn has_bilan(&self) -> bool {
        self.announced().is_some()
    }

    /// Sa carte dans « Pour toi », « Nouveau » tant qu'elle n'a pas été ouverte.
    pub fn bilan_card(&mut self, ui: &mut Ui, w: f32) {
        let Some(res) = self.announced() else { return };
        let Ok(d) = res.as_ref() else { return };
        let period = text(d, "period");
        let (r, resp) = ui.allocate_exact_size(vec2(w + 24.0, w + 76.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(18), SURFACE);
        }
        let art = Rect::from_min_size(r.min + vec2(12.0, 12.0), Vec2::splat(w));
        aurora_tile(ui, art, list(d, "print"), 16);
        let seen = crate::store::settings().get_str(SEEN);
        if seen.as_deref() != Some(period) {
            let g = galley(ui, "Nouveau", extrabold(12.0), ON_ACCENT, w);
            let tag = Rect::from_min_size(art.min + vec2(10.0, 10.0), vec2(g.size().x + 18.0, 24.0));
            ui.painter().rect_filled(tag, CornerRadius::same(9), TEXT);
            ui.painter().galley(tag.center() - g.size() / 2.0, g, ON_ACCENT);
        }
        // Le serveur envoie une phrase entière ; la carte n'en garde que le début.
        let (title, sub) = (text(d, "title"), text(d, "text"));
        card_text(ui, art, title.strip_suffix(" est prêt").unwrap_or(title), sub.split(',').next().unwrap_or(sub));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            crate::store::settings().set(SEEN, period);
            self.open(Screen::Bilan(period.into()));
        }
    }
}

/// Deux colonnes, ou l'une sous l'autre quand la place manque. La fermeture reçoit vrai pour la seconde.
fn two(ui: &mut Ui, mut f: impl FnMut(&mut Ui, bool)) {
    if ui.available_width() <= 640.0 {
        f(ui, false);
        ui.add_space(24.0);
        return f(ui, true);
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 40.0;
        ui.columns(2, |c| {
            f(&mut c[0], false);
            f(&mut c[1], true);
        });
    });
}

/// Une ligne cliquable, teintée au survol.
fn row(ui: &mut Ui, h: f32) -> (Rect, Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(14), SURFACE);
    }
    (r, resp)
}

fn number(ui: &Ui, r: Rect, i: usize) {
    ui.painter().text(pos2(r.left() + 17.0, r.center().y), Align2::CENTER_CENTER, i + 1, extrabold(14.0), MUTED);
}

fn gauge(ui: &Ui, r: Rect, v: f32, c: Color32, bg: Option<Color32>) {
    let cr = CornerRadius::same((r.height() / 2.0) as u8);
    if let Some(bg) = bg {
        ui.painter().rect_filled(r, cr, bg);
    }
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2((r.width() * v).max(r.height()), r.height())), cr, c);
}

/// Titre de la page et choix Mois / Année.
fn header(ui: &mut Ui, d: Option<&Value>, act: &mut Option<Do>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
    let g = galley(ui, "Bilan", extrabold(28.0), TEXT, 300.0);
    put(ui, pos2(r.left(), r.center().y - g.size().y / 2.0), g);
    let labels = [("Mois", "month"), ("Année", "year")].map(|(l, k)| (galley(ui, l, extrabold(14.0), TEXT, 200.0), l, k));
    let w: f32 = labels.iter().map(|(g, ..)| g.size().x + 40.0).sum::<f32>() + 10.0;
    let seg = Rect::from_min_size(pos2(r.right() - w, r.top()), vec2(w, 50.0));
    ui.painter().rect_filled(seg, CornerRadius::same(16), SURFACE);
    let mut x = seg.left() + 3.0;
    let is_year = d.is_some_and(|d| text(d, "period").len() == 4);
    for (g, l, k) in labels {
        let b = Rect::from_min_size(pos2(x, seg.top() + 3.0), vec2(g.size().x + 40.0, 44.0));
        x = b.right() + 4.0;
        let on = d.is_some() && is_year == (k == "year");
        if segment(ui, b, l, on) {
            if let Some(d) = d {
                *act = Some(Do::Go(text(d, k).into()));
            }
        }
    }
    ui.add_space(10.0);
}

fn segment(ui: &Ui, r: Rect, label: &str, on: bool) -> bool {
    let resp = ui.interact(r, ui.id().with(("seg", label)), Sense::click());
    if on || resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(14), if on { ACCENT } else { SURFACE2 });
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, extrabold(14.0), if on { ON_ACCENT } else { TEXT });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// « ‹ Décembre 2026 › », dans 44 px de haut.
fn when(ui: &Ui, at: Pos2, d: &Value, act: &mut Option<Do>) {
    let mut arrow = |x: f32, icon: &str, key: &str, tip: &str| {
        let r = Rect::from_min_size(pos2(x, at.y), Vec2::splat(44.0));
        let Some(to) = d[key].as_str() else {
            return icon_char(ui, r.center(), icon, 18.0, TEXT.gamma_multiply(0.35), false);
        };
        let resp = ui.interact(r, ui.id().with(("when", key)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(14), TRACK);
        }
        icon_char(ui, r.center(), icon, 18.0, TEXT, false);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
            *act = Some(Do::Go(to.into()));
        }
    };
    let g = galley(ui, text(d, "label"), bold(15.0), TEXT, 300.0);
    arrow(at.x, ph::CARET_LEFT, "previous", "Période précédente");
    arrow(at.x + 44.0 + g.size().x, ph::CARET_RIGHT, "next", "Période suivante");
    put(ui, pos2(at.x + 44.0, at.y + 22.0 - g.size().y / 2.0), g);
}

fn stats(ui: &Ui, at: Pos2, w: f32, items: &[Value]) {
    let step = (w + 18.0) / items.len().max(1) as f32;
    for (i, s) in items.iter().enumerate() {
        let x = at.x + i as f32 * step;
        text_at(ui, pos2(x, at.y), s[0].as_str().unwrap_or(""), extrabold(30.0), TEXT, step - 8.0);
        text_at(ui, pos2(x, at.y + 39.0), s[1].as_str().unwrap_or(""), regular(13.5), ON_HEADER_MUTED, step - 8.0);
    }
}
const STATS_H: f32 = 58.0;

fn hero(ui: &mut Ui, d: &Value, playing: bool, act: &mut Option<Do>) {
    let w = ui.available_width();
    let (px, py, gap, size) = if w > 900.0 { (36.0, 28.0, 48.0, 50.0) } else { (24.0, 24.0, 28.0, 38.0) };
    let stacked = w <= 640.0;
    let inner = w - px * 2.0;
    let draw_w = if stacked { inner } else { (inner - gap) / 2.0 };
    let plot_h = if stacked { 300.0 } else { 360.0 };
    let say_w = if stacked { inner } else { inner - draw_w - gap };
    let layers = list(d, "print");

    let title = headline(ui, text(d, "title"), size, TEXT, say_w, 1.08, -0.02);
    let body = para(ui, text(d, "text"), regular(17.0), ON_HEADER_MUTED, say_w.min(460.0), 1.5, 0.0, false);
    let play = if playing { "Pause" } else { "Écouter ta bande-son" };
    let needed = galley(ui, play, extrabold(15.0), TEXT, 400.0).size().x + galley(ui, "Partager", extrabold(15.0), TEXT, 400.0).size().x + 150.0;
    let buttons = if needed > say_w { 106.0 } else { 48.0 };
    let say_h = 44.0 + 18.0 + title.size().y + 18.0 + body.size().y + 18.0 + STATS_H + 24.0 + buttons;
    let draw_h = plot_h + 14.0 + legend(ui, Pos2::ZERO, draw_w, layers, None, false);
    let h = if stacked { say_h + 16.0 + draw_h } else { say_h.max(draw_h) } + py * 2.0;

    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(24), NIGHT);
    let (say, draw) = if stacked {
        (pos2(r.left() + px, r.top() + py + draw_h + 16.0), pos2(r.left() + px, r.top() + py))
    } else {
        (pos2(r.left() + px, r.center().y - say_h / 2.0), pos2(r.right() - px - draw_w, r.center().y - draw_h / 2.0))
    };
    let hour = aurora_chart(ui, Rect::from_min_size(draw, vec2(draw_w, plot_h)), layers, NIGHT, "hero");
    legend(ui, pos2(draw.x, draw.y + plot_h + 14.0), draw_w, layers, hour, true);

    when(ui, say - vec2(12.0, 0.0), d, act);
    let mut y = say.y + 62.0;
    y += put(ui, pos2(say.x, y), title) + 18.0;
    y += put(ui, pos2(say.x, y), body) + 18.0;
    stats(ui, pos2(say.x, y), say_w, &list(d, "stats")[..list(d, "stats").len().min(3)]);
    y += STATS_H + 24.0;
    let b = button(ui, "sound", pos2(say.x, y), if playing { fill::PAUSE } else { fill::PLAY }, play, ACCENT, ON_ACCENT);
    let next = if buttons > 48.0 { pos2(say.x, y + 58.0) } else { pos2(b.rect.right() + 10.0, y) };
    if b.clicked() {
        *act = Some(Do::Soundtrack);
    }
    if button(ui, "share", next, ph::SHARE_NETWORK, "Partager", TRACK, TEXT).clicked() {
        *act = Some(Do::Share);
    }
}

fn moments(ui: &mut Ui, items: &[Value]) {
    let w = ui.available_width();
    let cols = if w > 900.0 { 4 } else { 2 };
    let cw = (w - 12.0 * (cols as f32 - 1.0)) / cols as f32;
    ui.spacing_mut().item_spacing.y = 12.0;
    for line in items.chunks(cols) {
        let soft = |m: &Value| if text(m, "kind") == "loop" { SAND } else { ON_HEADER_MUTED };
        let texts: Vec<_> = line.iter().map(|m| (para(ui, text(m, "title"), extrabold(16.0), TEXT, cw - 36.0, 1.25, 0.0, false), para(ui, text(m, "text"), regular(13.5), soft(m), cw - 36.0, 1.5, 0.0, false))).collect();
        let h = texts.iter().map(|(a, b)| a.size().y + b.size().y).fold(0.0, f32::max) + 80.0;
        let (rr, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        for (i, (m, (t, b))) in line.iter().zip(texts).enumerate() {
            let r = Rect::from_min_size(pos2(rr.left() + i as f32 * (cw + 12.0), rr.top()), vec2(cw, h));
            let (icon, bg) = match text(m, "kind") {
                "night" => (ph::MOON, HEADER),
                "loop" => (ph::REPEAT, Color32::from_rgb(0x3A, 0x2C, 0x10)),
                "heart" => (ph::HEART, Color32::from_rgb(0x10, 0x3A, 0x33)),
                "car" => (ph::CAR, Color32::from_rgb(0x14, 0x3F, 0x52)),
                "first" => (ph::FLAG, SURFACE2),
                _ => (ph::CALENDAR_BLANK, SURFACE2),
            };
            ui.painter().rect_filled(r, CornerRadius::same(20), bg);
            icon_char(ui, r.min + vec2(30.0, 30.0), icon, 24.0, TEXT, icon == ph::HEART);
            let y = put(ui, r.min + vec2(18.0, 52.0), t);
            put(ui, r.min + vec2(18.0, 62.0 + y), b);
        }
    }
}

struct Bars {
    normal: Color32,
    top: Color32,
    label: Color32,
    value: f32,
    max_w: f32,
    round: u8,
}
const BARS: Bars = Bars { normal: TRACK, top: ACCENT, label: MUTED, value: 14.0, max_w: 88.0, round: 12 };

fn bars(ui: &Ui, r: Rect, items: &[Value], look: &Bars) {
    let many = items.len() > 7;
    let gap = if many { 3.0 } else { 14.0 };
    let n = items.len().max(1) as f32;
    let cw = (r.width() - gap * (n - 1.0)) / n;
    let max = r.height() - 58.0;
    let size = if many { 12.0 } else { 13.0 };
    for (i, b) in items.iter().enumerate() {
        let x = r.left() + i as f32 * (cw + gap) + cw / 2.0;
        let h = (max * num(b, "v")).max(6.0);
        let bar = Rect::from_min_max(pos2(x - cw.min(look.max_w) / 2.0, r.bottom() - 26.0 - h), pos2(x + cw.min(look.max_w) / 2.0, r.bottom() - 26.0));
        ui.painter().rect_filled(bar, CornerRadius::same(if many { 5 } else { look.round }), if b["top"] == true { look.top } else { look.normal });
        ui.painter().text(pos2(x, bar.top() - 8.0), Align2::CENTER_BOTTOM, text(b, "time"), extrabold(look.value), TEXT);
        ui.painter().text(pos2(x, r.bottom() - 18.0), Align2::CENTER_TOP, text(b, "label"), if look.label == TEXT { bold(size) } else { regular(size) }, look.label);
    }
}

fn style(ui: &mut Ui, d: &Value) {
    let items = list(d, "styles");
    let w = ui.available_width();
    let title = para(ui, text(d, "title"), extrabold(28.0), TEXT, w - 44.0, 1.15, -0.02, false);
    let body = para(ui, text(d, "text"), regular(14.0), MUTED, w - 44.0, 1.5, 0.0, false);
    let row = |d: &Value| if text(d, "text").is_empty() { 19.0 } else { 36.0 };
    let top = title.size().y + 6.0 + body.size().y + 18.0;
    let h = 44.0 + top + 16.0 + 18.0 + items.iter().map(|d| row(d) + 12.0).sum::<f32>() - 12.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(20), SURFACE);
    let i = r.shrink(22.0);
    let y = i.top() + put(ui, i.min, title) + 6.0;
    put(ui, pos2(i.left(), y), body);
    let room = i.width() - 4.0 * (items.len() as f32 - 1.0);
    let (mut x, mut y) = (i.left(), i.top() + top + 34.0);
    for d in items {
        let (c, h) = (color(text(d, "color")), row(d));
        let part = Rect::from_min_size(pos2(x, i.top() + top), vec2((room * num(d, "v")).max(6.0).min((i.right() - x).max(0.0)), 16.0));
        ui.painter().rect_filled(part, CornerRadius::same(6), c);
        x = part.right() + 4.0;
        ui.painter().circle_filled(pos2(i.left() + 5.0, y + h / 2.0), 5.0, c);
        let time = galley(ui, text(d, "time"), regular(14.0), TEXT, 120.0);
        let room = i.width() - 20.0 - time.size().x - 10.0;
        text_at(ui, pos2(i.left() + 20.0, y), text(d, "name"), bold(14.0), TEXT, room);
        text_at(ui, pos2(i.left() + 20.0, y + 19.0), text(d, "text"), regular(12.5), MUTED, room);
        ui.painter().galley(pos2(i.right() - time.size().x, y + (h - time.size().y) / 2.0), time, TEXT);
        y += h + 12.0;
    }
}

fn note(ui: &mut Ui, s: &str) {
    let g = para(ui, s, regular(13.0), MUTED, ui.available_width().min(720.0), 1.55, 0.0, false);
    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    put(ui, r.min, g);
}

/// `on_air` : le bloc des radios et podcasts, qui a besoin des pochettes de l'app.
fn year(ui: &mut Ui, d: &Value, act: &mut Option<Do>, on_air: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    // Le bandeau du récap : l'aurore de l'année à droite (au-dessus du texte quand la place manque), comme
    // celle du mois : le temps lu en grand, les mois, la légende, et la période sous la souris. Sans cadre,
    // elle se fond dans la nuit du bandeau. Comme `.brecap` sur le site.
    let wide = w > 640.0;
    let layers = list(d, "print");
    let (px, tw) = if wide { (44.0, w * 0.42 - 44.0) } else { (20.0, w - 40.0) };
    let (cw, plot_h) = if wide { (w - (w * 0.42 + 28.0) - 24.0, 230.0) } else { (w - 16.0, 210.0) };
    let chart_h = plot_h + 14.0 + legend(ui, Pos2::ZERO, cw, layers, None, false);
    let title = headline(ui, text(&d["recap"], "title"), if wide { 40.0 } else { 28.0 }, TEXT, tw, 1.1, -0.02);
    let body = para(ui, text(&d["recap"], "text"), semibold(if wide { 16.0 } else { 14.0 }), ON_HEADER_MUTED, tw, 1.5, 0.0, false);
    let th = title.size().y + 10.0 + body.size().y + 20.0 + 48.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, if wide { (th + 80.0).max(chart_h + 48.0).max(270.0) } else { 8.0 + chart_h + 16.0 + th + 20.0 }), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(24), NIGHT);
    let plot = if wide { Rect::from_min_size(pos2(r.right() - 24.0 - cw, r.center().y - chart_h / 2.0), vec2(cw, plot_h)) } else { Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(cw, plot_h)) };
    let hour = aurora_chart(ui, plot, layers, NIGHT, "banner");
    legend(ui, pos2(plot.left(), plot.bottom() + 14.0), cw, layers, hour, true);
    let (x, mut y) = (r.left() + px, if wide { r.center().y - th / 2.0 } else { r.top() + 8.0 + chart_h + 16.0 });
    y += put(ui, pos2(x, y), title) + 10.0;
    y += put(ui, pos2(x, y), body) + 20.0;
    if button(ui, "recap", pos2(x, y), fill::PLAY, "Lancer le récap", ACCENT, ON_ACCENT).clicked() {
        *act = Some(Do::Recap);
    }
    ui.add_space(24.0);
    if d["previous"].is_string() || d["next"].is_string() {
        let (r, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());
        when(ui, r.min - vec2(12.0, 0.0), d, act);
        ui.add_space(24.0);
    }
    let (s, _) = ui.allocate_exact_size(vec2(w, STATS_H), Sense::hover());
    stats(ui, s.min, w, list(d, "stats"));
    on_air(ui);
    ui.add_space(32.0);
    section(ui, "Ta collection d’empreintes");
    ui.add_space(-12.0);
    label(ui, "Une par mois. Chacune prend la forme de tes heures et la couleur de tes artistes.", regular(14.0), MUTED);
    ui.add_space(6.0);
    collection(ui, list(d, "prints"), act);
    ui.add_space(24.0);
    note(ui, text(d, "note"));
}

fn collection(ui: &mut Ui, items: &[Value], act: &mut Option<Do>) {
    let w = ui.available_width();
    let cols = if w > 900.0 { 6 } else if w > 640.0 { 4 } else { 3 };
    let cw = (w - 12.0 * (cols as f32 - 1.0)) / cols as f32;
    let side = (cw - 28.0).min(130.0);
    let h = side + 80.0;
    ui.spacing_mut().item_spacing.y = 12.0;
    for line in items.chunks(cols) {
        let (rr, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        for (i, m) in line.iter().enumerate() {
            let r = Rect::from_min_size(pos2(rr.left() + i as f32 * (cw + 12.0), rr.top()), vec2(cw, h));
            let c = r.center().x;
            if !m["print"].is_array() {
                ui.painter().extend(dashes(r.shrink(0.75), 20.0, SURFACE2));
                ui.painter().extend(dashes(Rect::from_center_size(pos2(c, r.center().y - 16.0), Vec2::splat(48.0)), 24.0, TRACK));
                ui.painter().text(pos2(c, r.center().y + 20.0), Align2::CENTER_TOP, text(m, "label"), bold(13.0), MUTED);
                continue;
            }
            let resp = ui.interact(r, ui.id().with(("print", text(m, "period"))), Sense::click());
            let bg = if resp.hovered() { MINI } else { HEADER };
            ui.painter().rect_filled(r, CornerRadius::same(20), bg);
            aurora_tile(ui, Rect::from_center_size(pos2(c, r.top() + 14.0 + side / 2.0), Vec2::splat(side)), list(m, "print"), 18);
            ui.painter().text(pos2(c, r.top() + side + 22.0), Align2::CENTER_TOP, text(m, "label"), extrabold(14.0), TEXT);
            let g = galley(ui, text(m, "title"), regular(12.5), ON_HEADER_MUTED, cw - 20.0);
            put(ui, pos2(c - g.size().x / 2.0, r.top() + side + 46.0), g);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *act = Some(Do::Go(text(m, "period").into()));
            }
        }
    }
}

/// Contour en tirets d'un rectangle arrondi (d'un cercle si `radius` vaut la moitié du côté).
fn dashes(r: Rect, radius: f32, c: Color32) -> Vec<Shape> {
    let mut p = vec![];
    for (corner, from) in [(r.right_top() + vec2(-radius, radius), -90.0), (r.right_bottom() - Vec2::splat(radius), 0.0), (r.left_bottom() + vec2(radius, -radius), 90.0), (r.min + Vec2::splat(radius), 180.0f32)] {
        p.extend((0..=15).map(|i| corner + Vec2::angled((from + i as f32 * 6.0).to_radians()) * radius));
    }
    p.push(p[0]);
    Shape::dashed_line(&p, Stroke::new(1.2, c.gamma_multiply(0.75)), 4.0, 4.0)
}

fn early(ui: &mut Ui, d: &Value, act: &mut Option<Do>) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 520.0), Sense::hover());
    let c = pos2(r.center().x, r.top() + 24.0 + 125.0);
    aurora_tile(ui, Rect::from_center_size(c, Vec2::splat(220.0)), &[first_light()], 28);

    let mid = |y: f32, g: Arc<Galley>| ui.painter().galley(pos2(c.x, y), g, TEXT);
    let title = para(ui, text(d, "title"), extrabold(26.0), TEXT, w, 1.2, 0.0, true);
    let body = para(ui, text(d, "text"), regular(15.0), MUTED, w.min(380.0), 1.5, 0.0, true);
    let y = c.y + 125.0 + 18.0;
    let y2 = y + title.size().y + 18.0;
    let y3 = y2 + body.size().y + 18.0;
    mid(y, title);
    mid(y2, body);
    let bw = galley(ui, "Ouvrir ton mix du jour", extrabold(15.0), TEXT, 400.0).size().x + 70.0;
    if button(ui, "mix", pos2(c.x - bw / 2.0, y3), fill::PLAY, "Ouvrir ton mix du jour", ACCENT, ON_ACCENT).clicked() {
        *act = Some(Do::Mix);
    }
    if let Some(p) = d["previous"].as_str() {
        let l = if p.len() == 4 { "Revoir l’année précédente" } else { "Revoir le mois précédent" };
        let g = galley(ui, l, bold(15.0), TEXT, 400.0);
        let r = Rect::from_center_size(pos2(c.x, y3 + 48.0 + 18.0 + 22.0), vec2(g.size().x + 20.0, 44.0));
        let resp = ui.interact(r, ui.id().with("again"), Sense::click());
        ui.painter().galley(r.center() - g.size() / 2.0, g, TEXT);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *act = Some(Do::Go(p.into()));
        }
    }
}

/* ---------- Partage ---------- */

impl App {
    pub fn bilan_share_dialog(&mut self, ctx: &egui::Context) {
        let Some((period, mut square)) = self.bilan.share.clone() else { return };
        let tex = self.card_texture(&period, square);
        let mut close = false;
        let mut done = None;
        let modal = egui::Modal::new(egui::Id::new("bilan_share")).frame(card_frame(SURFACE, 24, 24)).show(ctx, |ui| {
            let w = 380.0;
            ui.set_width(w);
            let (r, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
            text_at(ui, pos2(r.left(), r.top() + 4.0), "Partager", extrabold(20.0), TEXT, 200.0);
            ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_size(pos2(r.right() - 36.0, r.top()), Vec2::splat(36.0))), |ui| {
                close = icon_button(ui, ph::X, 36.0, 18.0, None, TEXT, false).clicked();
            });
            let h = (ui.ctx().content_rect().height() * 0.52).min(466.0);
            let (box_, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            match &tex {
                Some(t) => paint_card(ui, box_, t),
                None if self.bilan.cards.get(&(period.clone(), square)).is_some_and(|c| c.png.get().is_some()) => {
                    ui.painter().text(box_.center(), Align2::CENTER_CENTER, "L’image n’a pas pu se charger.", regular(14.0), MUTED);
                }
                None => {
                    ui.put(Rect::from_center_size(box_.center(), Vec2::splat(28.0)), egui::Spinner::new().size(28.0).color(ACCENT));
                }
            }
            ui.add_space(10.0);
            let (seg, _) = ui.allocate_exact_size(vec2(w, 50.0), Sense::hover());
            ui.painter().rect_filled(seg, CornerRadius::same(16), SURFACE);
            let half = (w - 10.0) / 2.0;
            for (i, l) in ["Story", "Carré"].iter().enumerate() {
                if segment(ui, Rect::from_min_size(seg.min + vec2(3.0 + i as f32 * (half + 4.0), 3.0), vec2(half, 44.0)), l, square == (i == 1)) {
                    square = i == 1;
                }
            }
            ui.add_space(10.0);
            let (row, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
            for (i, (icon, l)) in [(ph::DOWNLOAD_SIMPLE, "Enregistrer"), (ph::COPY, "Copier")].iter().enumerate() {
                let r = Rect::from_min_size(row.min + vec2(i as f32 * w / 2.0, 0.0), vec2(w / 2.0, 84.0));
                let resp = ui.interact(r, ui.id().with(("way", i)), Sense::click());
                let b = Rect::from_center_size(pos2(r.center().x, r.top() + 28.0), Vec2::splat(56.0));
                ui.painter().rect_filled(b, CornerRadius::same(20), if resp.hovered() { TRACK } else { SURFACE2 });
                icon_char(ui, b.center(), icon, 24.0, TEXT, false);
                ui.painter().text(pos2(r.center().x, r.top() + 64.0), Align2::CENTER_TOP, l, bold(13.0), TEXT);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    done = Some(i);
                }
            }
        });
        if let (Some(way), Some(png)) = (done, self.card_png(&period, square)) {
            if way == 1 {
                if let Some(i) = picture(&png) {
                    ctx.copy_image(i);
                    self.toast("Image copiée");
                }
            } else if let Some(path) = choose_place(&format!("mamusique-{period}{}.png", if square { "-carre" } else { "" })) {
                self.toast(if std::fs::write(path, png).is_ok() { "Image enregistrée" } else { "Impossible d’enregistrer l’image" });
            }
        }
        self.bilan.share = (!close && !modal.should_close()).then_some((period, square));
    }
}

#[cfg(windows)]
fn choose_place(name: &str) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().set_title("Enregistrer l’image").set_file_name(name).add_filter("Image PNG", &["png"]).save_file()
}

/// Hors Windows (tests en local) : le dossier donné par MAMUSIQUE_PHOTO.
#[cfg(not(windows))]
fn choose_place(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("MAMUSIQUE_PHOTO").map(|d| std::path::Path::new(&d).join(name))
}

/// La carte, entière et centrée dans `room`.
fn paint_card(ui: &Ui, room: Rect, t: &egui::TextureHandle) {
    let s = t.size_vec2();
    let size = s * (room.height() / s.y).min(room.width() / s.x);
    egui::Image::new((t.id(), size)).corner_radius(CornerRadius::same(22)).paint_at(ui, Rect::from_center_size(room.center(), size));
}

/* ---------- Récap ---------- */

impl App {
    pub fn recap_ui(&mut self, ui: &mut Ui) {
        let Some((d, at)) = self.bilan.recap.clone() else { return };
        let period = text(&d, "period").to_string();
        let slides = list(&d, "slides");
        let Some(s) = slides.get(at) else { return self.bilan.recap = None };
        let card = self.card_texture(&period, false); // prête avant le dernier écran
        let full = ui.max_rect();
        ui.painter().rect_filled(full, CornerRadius::ZERO, color(text(s, "bg")));

        let area = Rect::from_min_max(full.min + vec2(120.0, 90.0), full.max - vec2(120.0, 60.0));
        let tw = (area.width() - 80.0 - 480.0).clamp(280.0, 620.0);
        let left = area.center().x - (tw + 80.0 + 480.0) / 2.0;
        let see = Rect::from_min_size(pos2(left + tw + 80.0, area.top()), vec2(480.0, area.height()));
        self.slide(ui, see, s, card.as_ref());

        let kind = text(s, "kind");
        let soft = match kind {
            "time" => Color32::from_rgb(0xCF, 0xE9, 0xE2),
            "loop" => SAND,
            _ => ON_HEADER_MUTED,
        };
        let title = headline(ui, text(s, "title"), (full.width() * 0.053).clamp(44.0, 76.0), TEXT, tw, 1.04, -0.03);
        let body = para(ui, text(s, "text"), semibold(20.0), soft, tw.min(600.0), 1.45, 0.0, false);
        let glyph = match kind {
            "night" => Some(ph::MOON),
            _ if text(s, "icon") == "car" => Some(ph::CAR),
            _ => None,
        };
        let end = kind == "card";
        let h = title.size().y + 24.0 + body.size().y + if glyph.is_some() { 68.0 } else { 0.0 } + if end { 72.0 } else { 0.0 };
        let mut y = area.center().y - h / 2.0;
        if let Some(glyph) = glyph {
            icon_char(ui, pos2(left + 22.0, y + 22.0), glyph, 44.0, GOLD, false);
            y += 68.0;
        }
        y += put(ui, pos2(left, y), title) + 24.0;
        y += put(ui, pos2(left, y), body) + 24.0;
        if end {
            let b = button(ui, "recap_share", pos2(left, y), ph::SHARE_NETWORK, "Partager", ACCENT, ON_ACCENT);
            if b.clicked() {
                self.bilan.share = Some((period, false));
            }
            if button(ui, "recap_play", pos2(b.rect.right() + 10.0, y), fill::PLAY, "Ta bande-son", TRACK, TEXT).clicked() {
                self.play_tracks(tracks(&d["soundtrack"]), 0, text(&d["soundtrack"], "name"));
                self.bilan.recap = None;
            }
        }

        let bar = Rect::from_min_max(full.min + vec2(32.0, 24.0), pos2(full.right() - 32.0 - 56.0, full.top() + 68.0));
        let n = slides.len() as f32;
        let sw = (bar.width() - 6.0 * (n - 1.0)) / n;
        let mut go = None;
        for i in 0..slides.len() {
            let r = Rect::from_min_size(pos2(bar.left() + i as f32 * (sw + 6.0), bar.center().y - 14.0), vec2(sw, 28.0));
            ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(sw, 4.0)), CornerRadius::same(2), if i <= at { TEXT } else { TEXT.gamma_multiply(0.35) });
            if ui.interact(r, ui.id().with(("step", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(i as i32 - at as i32);
            }
        }
        let close = Rect::from_min_size(pos2(full.right() - 76.0, full.top() + 24.0), Vec2::splat(44.0));
        let shut = square(ui, "recap_close", close, ph::X, false);
        for (icon, by, x, show) in [(ph::CARET_LEFT, -1, full.left() + 60.0, at > 0), (ph::CARET_RIGHT, 1, full.right() - 60.0, at + 1 < slides.len())] {
            if show && square(ui, icon, Rect::from_center_size(pos2(x, full.center().y), Vec2::splat(56.0)), icon, true) {
                go = Some(by);
            }
        }
        if let Some(by) = go {
            self.bilan.step(by);
        }
        if shut {
            self.bilan.recap = None;
        }
    }

    /// Le dessin d'un écran.
    fn slide(&self, ui: &mut Ui, r: Rect, s: &Value, card: Option<&egui::TextureHandle>) {
        let c = r.center();
        let art = |at: Pos2, t: &Track| artwork_at(ui, &self.images, Rect::from_min_size(at, Vec2::splat(48.0)), t.thumbnail.as_deref(), &t.id, 10.0, false, ph::MUSIC_NOTES);
        let lines = |n: usize| (0..n).map(move |i| c.y - (n as f32 * 66.0 - 18.0) / 2.0 + i as f32 * 66.0);
        let (left, right) = (c.x - 230.0, c.x + 230.0);
        match text(s, "kind") {
            "time" => {
                let look = Bars { normal: Color32::from_rgb(0x5F, 0xAE, 0x9C), top: TEXT, label: TEXT, value: 17.0, max_w: 400.0, round: 18 };
                bars(ui, Rect::from_center_size(c, vec2(420.0, 400.0_f32.min(r.height()))), list(s, "bars"), &look);
            }
            "styles" => {
                let items = list(s, "styles");
                for (v, y) in items.iter().zip(lines(items.len())) {
                    let time = galley(ui, text(v, "time"), extrabold(16.0), TEXT, 120.0);
                    text_at(ui, pos2(left, y + 4.0), text(v, "name"), extrabold(16.0), TEXT, right - left - time.size().x - 10.0);
                    ui.painter().galley(pos2(right - time.size().x, y + 4.0), time, TEXT);
                    gauge(ui, Rect::from_min_size(pos2(left, y + 34.0), vec2(right - left, 10.0)), num(v, "v"), color(text(v, "color")), None);
                }
            }
            "titles" => {
                let items = list(s, "titles");
                for ((i, v), y) in items.iter().enumerate().zip(lines(items.len())) {
                    let Some(t) = track_from(&v["track"]) else { continue };
                    art(pos2(left, y), &t);
                    let time = galley(ui, text(v, "time"), extrabold(16.0), TEXT, 120.0);
                    let x = left + 62.0;
                    text_at(ui, pos2(x, y + 4.0), &t.title, extrabold(16.0), TEXT, right - x - time.size().x - 10.0);
                    ui.painter().galley(pos2(right - time.size().x, y + 4.0), time, TEXT);
                    gauge(ui, Rect::from_min_size(pos2(x, y + 34.0), vec2(right - x, 10.0)), num(v, "v"), if i == 0 { GOLD } else { RACE }, None);
                }
            }
            "night" => {
                let items = list(s, "tracks");
                for (v, y) in items.iter().zip(lines(items.len())) {
                    let Some(t) = track_from(&v["track"]) else { continue };
                    ui.painter().text(pos2(left, y + 24.0), Align2::LEFT_CENTER, text(v, "at"), extrabold(15.0), GOLD);
                    art(pos2(left + 66.0, y), &t);
                    text_at(ui, pos2(left + 128.0, y + 3.0), &t.title, extrabold(16.0), TEXT, right - left - 128.0);
                    text_at(ui, pos2(left + 128.0, y + 26.0), &t.artist, regular(13.5), ON_HEADER_MUTED, right - left - 128.0);
                }
            }
            "loop" => {
                let count = s["count"].as_u64().unwrap_or(3) as usize;
                let n = count.min(6);
                let from = c - Vec2::splat((210.0 + 46.0 * 5.0) / 2.0);
                for i in 0..n {
                    let q = Rect::from_min_size(from + Vec2::splat(46.0 * i as f32), Vec2::splat(210.0));
                    ui.painter().rect_filled(q, CornerRadius::same(24), if i % 2 == 0 { GOLD_DARK } else { GOLD });
                    text_at(ui, q.min + vec2(16.0, 12.0), &(if i + 1 == n { count } else { i + 1 }).to_string(), extrabold(20.0), ON_ACCENT, 100.0);
                }
            }
            "card" => match card {
                Some(t) => paint_card(ui, Rect::from_center_size(c, vec2(480.0, ((r.height() + 150.0) * 0.7).min(620.0))), t),
                None => {
                    ui.put(Rect::from_center_size(c, Vec2::splat(28.0)), egui::Spinner::new().size(28.0).color(ACCENT));
                }
            },
            _ => {
                // Comme sur le site : le graphique, puis sa légende.
                let (layers, bg, h) = (list(s, "print"), color(text(s, "bg")), 400.0_f32.min(r.height() - 80.0));
                let plot = Rect::from_center_size(c - vec2(0.0, 30.0), vec2(520.0, h));
                let hour = aurora_chart(ui, plot, layers, bg, "recap");
                legend(ui, pos2(plot.left(), plot.bottom() + 14.0), plot.width(), layers, hour, true);
            }
        }
    }
}

fn square(ui: &Ui, id: &str, r: Rect, icon: &str, plate: bool) -> bool {
    let resp = ui.interact(r, ui.id().with(("square", id)), Sense::click());
    if plate || resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(20), TEXT.gamma_multiply(if resp.hovered() { 0.22 } else { 0.14 }));
    }
    icon_char(ui, r.center(), icon, 24.0, TEXT, false);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
