//! Petits composants dessinés à la main (cartes, boutons ronds, pochettes, barre de lecture).

use super::theme::{self, *};
use crate::images::Images;
use egui::{Align2, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as ph;
use std::sync::Arc;

/// Texte sur une ligne, tronqué avec « … » à `max_w`.
pub fn galley(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.ctx().fonts_mut(|f| f.layout_job(job))
}

pub fn wrapped(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32, rows: usize) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, max_w.max(1.0));
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    ui.ctx().fonts_mut(|f| f.layout_job(job))
}

pub fn text_at(ui: &Ui, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> Rect {
    let g = galley(ui, text, font, color, max_w);
    let r = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, color);
    r
}

/// Libellé tronqué (largeur disponible).
pub fn label(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    let g = galley(ui, text, font, color, ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, color);
    resp
}

pub fn icon_char(ui: &Ui, center: Pos2, icon: &str, size: f32, color: Color32, fill: bool) {
    let font = if fill { theme::icon_fill(size) } else { theme::icon(size) };
    ui.painter().text(center, Align2::CENTER_CENTER, icon, font, color);
}

/// Bouton rond (ou pilule) avec icône.
pub fn icon_button(ui: &mut Ui, icon: &str, diameter: f32, icon_size: f32, bg: Option<Color32>, fg: Color32, fill_icon: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let hovered = resp.hovered();
    if let Some(bg) = bg {
        let c = if hovered { mix(bg, Color32::WHITE, 0.08) } else { bg };
        ui.painter().circle_filled(rect.center(), diameter / 2.0, c);
    } else if hovered {
        ui.painter().circle_filled(rect.center(), diameter / 2.0, Color32::from_white_alpha(14));
    }
    icon_char(ui, rect.center(), icon, icon_size, fg, fill_icon);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pilule de filtre (Tout, Musique…).
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let font = bold(13.0);
    let g = galley(ui, text, font, if selected { ON_ACCENT } else { TEXT }, 400.0);
    let size = vec2(g.size().x + 32.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if selected { ACCENT } else if resp.hovered() { SURFACE2 } else { SURFACE };
    ui.painter().rect_filled(rect, CornerRadius::same(18), bg);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Gros bouton pilule (Se connecter, Installer…).
pub fn pill_button(ui: &mut Ui, text: &str, width: f32, primary: bool, enabled: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 50.0), if enabled { Sense::click() } else { Sense::hover() });
    let (bg, fg) = if primary { (ACCENT, ON_ACCENT) } else { (SURFACE2, TEXT) };
    let bg = if !enabled { bg.gamma_multiply(0.5) } else if resp.hovered() { mix(bg, Color32::WHITE, 0.1) } else { bg };
    ui.painter().rect_filled(rect, CornerRadius::same(25), bg);
    let g = galley(ui, text, extrabold(15.0), fg, width - 24.0);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Pochette arrondie ; à défaut d'image, couleur de la palette + icône.
pub fn artwork_at(ui: &Ui, images: &Images, rect: Rect, url: Option<&str>, key: &str, radius: f32, round: bool, fallback_icon: &str) {
    let r = if round { rect.width() / 2.0 } else { radius };
    let cr = CornerRadius::same(r.min(255.0) as u8);
    let max = if rect.width() > 260.0 { 1024 } else if rect.width() > 120.0 { 512 } else { 256 };
    let tex = url.filter(|u| !u.is_empty()).and_then(|u| images.get(ui.ctx(), u, max));
    match tex {
        Some(t) => {
            egui::Image::new((t.id(), rect.size())).corner_radius(cr).paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, cr, color_for(key));
            icon_char(ui, rect.center(), fallback_icon, (rect.width() * 0.36).clamp(14.0, 64.0), TEXT, false);
        }
    }
}

/// Initiales d'un nom d'artiste (« Les Paraboles » → « LP »).
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| w.chars().next().is_some_and(|c| c.is_alphanumeric())).collect();
    let mut out: String = words.iter().take(2).filter_map(|w| w.chars().next()).flat_map(|c| c.to_uppercase()).collect();
    if out.is_empty() {
        out = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
    }
    out
}

/// Photo ronde d'artiste ; sans photo, rond de couleur avec ses initiales.
pub fn avatar_at(ui: &Ui, images: &Images, rect: Rect, url: Option<&str>, key: &str, name: &str) {
    let max = if rect.width() > 260.0 { 1024 } else if rect.width() > 120.0 { 512 } else { 256 };
    match url.filter(|u| !u.is_empty()).and_then(|u| images.get(ui.ctx(), u, max)) {
        Some(t) => {
            let cr = CornerRadius::same((rect.width() / 2.0).min(255.0) as u8);
            egui::Image::new((t.id(), rect.size())).corner_radius(cr).paint_at(ui, rect);
        }
        None => {
            ui.painter().circle_filled(rect.center(), rect.width() / 2.0, color_for(key));
            let ini = initials(name);
            if ini.is_empty() {
                icon_char(ui, rect.center(), ph::USER, rect.width() * 0.36, TEXT, false);
            } else {
                let g = galley(ui, &ini, extrabold((rect.width() * 0.3).clamp(12.0, 72.0)), TEXT, rect.width());
                let p = rect.center() - g.size() / 2.0;
                ui.painter().galley(p, g, TEXT);
            }
        }
    }
}

pub fn artwork(ui: &mut Ui, images: &Images, size: f32, url: Option<&str>, key: &str, radius: f32, round: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    artwork_at(ui, images, rect, url, key, radius, round, if round { ph::USER } else { ph::MUSIC_NOTES });
    resp
}

/// Barre de progression / volume fine. Renvoie la nouvelle valeur (0..1) quand on la déplace.
pub fn seek_bar(ui: &mut Ui, id: &str, frac: f32, width: f32) -> Option<f32> {
    slider_bar(ui, id, frac, width, false)
}

/// Comme `seek_bar`, mais `live` renvoie la valeur pendant le glisser (volume).
pub fn slider_bar(ui: &mut Ui, id: &str, frac: f32, width: f32, live: bool) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 16.0), Sense::click_and_drag());
    let id = ui.id().with(id);
    let dragging_val: Option<f32> = ui.data(|d| d.get_temp(id));
    let mut out = None;
    let to_frac = |p: Pos2| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    if resp.dragged() || (live && resp.is_pointer_button_down_on()) {
        if let Some(p) = resp.interact_pointer_pos() {
            ui.data_mut(|d| d.insert_temp(id, to_frac(p)));
            if live {
                out = Some(to_frac(p));
            }
        }
    }
    if resp.drag_stopped() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            out = Some(to_frac(p));
        }
        ui.data_mut(|d| d.remove::<f32>(id));
    }
    let shown = if resp.dragged() { dragging_val.unwrap_or(frac) } else { frac }.clamp(0.0, 1.0);
    let hot = resp.hovered() || resp.dragged();
    let h = if hot { 6.0 } else { 4.0 };
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), h));
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(3), TRACK);
    let fill = Rect::from_min_max(track.min, pos2(track.left() + track.width() * shown, track.bottom()));
    p.rect_filled(fill, CornerRadius::same(3), if hot { ACCENT } else { TEXT });
    if hot {
        p.circle_filled(pos2(fill.right(), track.center().y), 6.0, TEXT);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    out
}

/// Ligne cliquable avec fond au survol ; renvoie (rect, réponse).
pub fn hover_row(ui: &mut Ui, height: f32, radius: u8, highlight: bool) -> (Rect, Response) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if highlight || resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(radius), if highlight { SURFACE2 } else { SURFACE });
    }
    (rect, resp)
}

/// Titre de section avec lien « Tout voir » optionnel.
pub fn section_title(ui: &mut Ui, title: &str, action: Option<&str>) -> bool {
    let mut clicked = false;
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let w = ui.available_width();
        let g = galley(ui, title, extrabold(22.0), TEXT, w - 100.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
        ui.painter().galley(r.min, g, TEXT);
        if let Some(a) = action {
            let ag = galley(ui, a, bold(13.0), MUTED, 120.0);
            let ar = Rect::from_min_size(pos2(r.right() - ag.size().x, r.center().y - ag.size().y / 2.0), ag.size());
            let resp = ui.interact(ar, ui.id().with(("section", title)), Sense::click());
            let c = if resp.hovered() { TEXT } else { MUTED };
            ui.painter().galley(ar.min, ag, c);
            clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        }
    });
    ui.add_space(4.0);
    clicked
}

pub fn spinner(ui: &mut Ui) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.add(egui::Spinner::new().size(28.0).color(ACCENT));
    });
}

/// Message centré avec bouton optionnel ; renvoie true si le bouton est cliqué.
pub fn center_message(ui: &mut Ui, text: &str, button: Option<&str>) -> bool {
    let mut clicked = false;
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        let g = wrapped(ui, text, regular(14.0), MUTED, 420.0, 6);
        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        ui.painter().galley(r.min, g, MUTED);
        if let Some(b) = button {
            ui.add_space(12.0);
            clicked = pill_button(ui, b, 160.0, false, true).clicked();
        }
    });
    clicked
}

pub fn card_frame(fill: Color32, radius: u8, margin: i8) -> egui::Frame {
    egui::Frame::new().fill(fill).corner_radius(CornerRadius::same(radius)).inner_margin(egui::Margin::same(margin))
}

pub fn stroke_none() -> Stroke {
    Stroke::NONE
}

/// Le logo MaMusique (le seul, partout) : carré arrondi #5AB8FF et note Material « music_note »
/// en #07111D — même dessin que l'icône de l'exe et que l'app Android.
pub fn app_logo_at(painter: &egui::Painter, r: Rect) {
    let size = r.width();
    painter.rect_filled(r, CornerRadius::same((size * 0.28).min(255.0) as u8), ACCENT);
    // Note dans un repère 24×24 (x 6..18, y 3..21), mise à l'échelle sur 56 % de la hauteur.
    let k = size * 0.56 / 18.0;
    let o = r.center() - egui::vec2(12.0 * k, 12.0 * k);
    let p = |x: f32, y: f32| o + egui::vec2(x * k, y * k);
    painter.rect_filled(Rect::from_min_max(p(12.0, 3.0), p(14.0, 17.0)), CornerRadius::ZERO, ON_ACCENT);
    painter.rect_filled(Rect::from_min_max(p(14.0, 3.0), p(18.0, 7.0)), CornerRadius::ZERO, ON_ACCENT);
    painter.circle_filled(p(10.0, 17.0), 4.0 * k, ON_ACCENT);
}

/// Découpe « A & B feat. C » en morceaux : (texte, vrai si c'est un nom d'artiste).
pub fn artist_segments(s: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut rest = s;
    for name in crate::api::split_artists(s) {
        if let Some(i) = rest.find(&name) {
            if i > 0 {
                out.push((rest[..i].to_string(), false));
            }
            out.push((name.clone(), true));
            rest = &rest[i + name.len()..];
        }
    }
    if !rest.is_empty() {
        out.push((rest.to_string(), false));
    }
    out
}

/// Noms d'artistes cliquables un par un (« A & B » : A et B sont deux liens).
/// Renvoie la zone occupée et le nom cliqué.
pub fn artist_links(ui: &Ui, id: egui::Id, pos: Pos2, text: &str, font: FontId, color: Color32, hot: Color32, max_w: f32) -> (Rect, Option<String>) {
    let mut x = pos.x;
    let right = pos.x + max_w;
    let mut clicked = None;
    let mut h: f32 = 0.0;
    for (i, (piece, is_name)) in artist_segments(text).into_iter().enumerate() {
        let room = right - x;
        if room < 8.0 {
            break;
        }
        let g = galley(ui, &piece, font.clone(), color, room);
        let r = Rect::from_min_size(pos2(x, pos.y), g.size());
        h = h.max(r.height());
        if is_name {
            let resp = ui.interact(r, id.with(i), Sense::click());
            let c = if resp.hovered() { hot } else { color };
            ui.painter().galley(r.min, galley(ui, &piece, font.clone(), c, room), c);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(piece.clone());
            }
        } else {
            ui.painter().galley(r.min, g, color);
        }
        x = r.right();
    }
    (Rect::from_min_size(pos, vec2(x - pos.x, h)), clicked)
}

pub enum TitleClick {
    Title,
    Artist(String),
}

/// Titre dont les artistes invités (« (feat. A & B) ») sont cliquables un par un ;
/// le reste du titre renvoie `TitleClick::Title`.
pub fn title_links(ui: &Ui, id: egui::Id, pos: Pos2, title: &str, font: FontId, color: Color32, hot: Color32, max_w: f32) -> (Rect, Option<TitleClick>) {
    let lower = title.to_lowercase();
    let feat = ["(feat. ", "(feat ", "(ft. ", "(ft ", "(featuring ", "[feat. ", " feat. ", " ft. "]
        .iter()
        .filter_map(|k| lower.find(k).map(|i| (i, i + k.len())))
        .min_by_key(|p| p.0)
        .filter(|(_, e)| title.is_char_boundary(*e));
    let Some((_, names_start)) = feat else {
        let g = galley(ui, title, font, color, max_w);
        let r = Rect::from_min_size(pos, g.size());
        let resp = ui.interact(r, id, Sense::click());
        ui.painter().galley(pos, g, color);
        let c = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        return (r, c.then_some(TitleClick::Title));
    };
    let names_end = title[names_start..].find([')', ']']).map(|i| names_start + i).unwrap_or(title.len());
    let mut x = pos.x;
    let right = pos.x + max_w;
    let mut h: f32 = 0.0;
    let mut click = None;
    let mut pieces: Vec<(String, Option<bool>)> = vec![(title[..names_start].to_string(), None)];
    pieces.extend(artist_segments(&title[names_start..names_end]).into_iter().map(|(p, n)| (p, Some(n))));
    if names_end < title.len() {
        pieces.push((title[names_end..].to_string(), None));
    }
    for (i, (piece, kind)) in pieces.into_iter().enumerate() {
        let room = right - x;
        if room < 8.0 {
            break;
        }
        let r_g = galley(ui, &piece, font.clone(), color, room);
        let r = Rect::from_min_size(pos2(x, pos.y), r_g.size());
        h = h.max(r.height());
        let resp = ui.interact(r, id.with(i), Sense::click());
        let is_name = kind == Some(true);
        let c = if is_name && resp.hovered() { hot } else { color };
        ui.painter().galley(r.min, galley(ui, &piece, font.clone(), c, room), c);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            click = Some(if is_name { TitleClick::Artist(piece.trim().to_string()) } else { TitleClick::Title });
        }
        x = r.right();
    }
    (Rect::from_min_size(pos, vec2(x - pos.x, h)), click)
}
