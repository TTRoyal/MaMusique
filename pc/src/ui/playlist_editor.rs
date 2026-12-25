//! « Personnaliser » : panneau de droite où l'on règle une playlist. Tout ce qu'on change se voit
//! tout de suite sur la page, dans la bibliothèque et dans le lecteur ; Annuler revient en arrière.

use super::app::App;
use super::shell::{Vec2s, first_line};
use super::theme::*;
use super::widgets::*;
use crate::api::models::*;
use crate::playlists::{self, Fade, Kind, Style};
use egui::{Color32, CornerRadius, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ph;
use std::sync::{Arc, Mutex};

/// Photo choisie et préparée : sa version, ou pourquoi ça n'a pas marché.
type Picked = Arc<Mutex<Option<Result<i64, String>>>>;

pub struct Editor {
    pub id: String,
    pub name: String,
    pub style: Style,
    /// Nom et photo avant d'ouvrir l'éditeur.
    old_name: String,
    old_photo: Option<i64>,
    tab: usize,
    picking: Option<Picked>,
    error: Option<String>,
}

impl App {
    pub fn edit_playlist(&mut self, id: &str, name: &str) {
        self.cancel_editor();
        let style = playlists::get(id).unwrap_or_default();
        self.editor = Some(Editor { id: id.into(), name: name.into(), old_name: name.into(), old_photo: style.cover.photo, style, tab: 0, picking: None, error: None });
    }

    pub fn cancel_editor(&mut self) {
        if let Some(e) = self.editor.take() {
            if e.style.cover.photo != e.old_photo {
                playlists::drop_photo(&e.id, e.style.cover.photo);
            }
        }
    }

    fn save_editor(&mut self) {
        let Some(mut e) = self.editor.take() else { return };
        e.style.description = e.style.description.trim().to_string();
        let new_photo = e.style.cover.photo != e.old_photo;
        if playlists::get(&e.id).unwrap_or_default() != e.style {
            playlists::save(&e.id, e.style, new_photo);
        }
        let name = e.name.trim().to_string();
        if !name.is_empty() && name != e.old_name {
            self.rename_playlist(e.id, name);
        } else {
            self.toast("Playlist enregistrée");
        }
    }

    /// Réglages à montrer : ceux de l'éditeur s'il est ouvert sur cette playlist.
    pub fn playlist_style(&self, id: &str) -> Option<Style> {
        match &self.editor {
            Some(e) if e.id == id => Some(e.style.clone()),
            _ => playlists::get(id),
        }
    }

    /// Nom à montrer : en cours de saisie, ou changé et pas encore relu sur SB'Music.
    pub fn playlist_name(&self, id: &str, name: &str) -> String {
        match &self.editor {
            Some(e) if e.id == id && !e.name.trim().is_empty() => e.name.clone(),
            _ => self.renamed.lock().unwrap().get(id).cloned().unwrap_or_else(|| name.to_string()),
        }
    }

    /// Cover et couleur d'une playlist. Sans réglage : son image habituelle et pas de couleur.
    pub fn playlist_look(&mut self, id: &str, image: Option<&str>) -> (Option<String>, Option<Color32>) {
        let Some(style) = self.playlist_style(id) else { return (image.map(str::to_string), None) };
        let needs_tracks = match style.cover.kind {
            Kind::First | Kind::Mosaic => true,
            Kind::Default | Kind::Photo => image.is_none(),
            Kind::Drawn => false,
        };
        let thumbs = if needs_tracks { self.playlist_thumbs(id) } else { vec![] };
        let url = style.cover_url(id, image, &thumbs);
        let color = style.own_color().or_else(|| {
            let u = url.as_deref()?;
            // La couleur se lit sur l'image : on la charge, même si la page n'est pas ouverte.
            self.images.get(&self.ctx, u, 256);
            self.images.tone(u)
        });
        (url, color)
    }

    /// Pochettes différentes des premiers titres (4 au plus), gardées d'un lancement à l'autre.
    fn playlist_thumbs(&mut self, id: &str) -> Vec<String> {
        if let Some(page) = self.playlist_pages.get(id).and_then(|l| l.ok()) {
            let mut list: Vec<String> = Vec::new();
            for u in page.tracks.iter().filter_map(|t| t.thumbnail.as_ref()) {
                if list.len() < 4 && !list.contains(u) {
                    list.push(u.clone());
                }
            }
            if self.thumbs.get(id) != Some(&list) {
                self.thumbs.insert(id.to_string(), list.clone());
                crate::store::write_json("playlist-thumbs.json", &self.thumbs);
            }
            return list;
        }
        if let Some(l) = self.thumbs.get(id) {
            return l.clone();
        }
        // Réglée sur l'autre appareil et jamais ouverte ici : on lit ses titres, une à la fois.
        if !self.playlist_pages.contains_key(id) && self.playlist_pages.values().all(|l| l.get().is_some()) {
            self.load_playlist(id);
        }
        vec![]
    }

    /// Couleur du lecteur pendant une playlist réglée sur « Teinter aussi le lecteur ».
    pub fn player_color(&mut self, playlist: Option<&str>) -> Option<Color32> {
        let id = playlist?;
        if !self.playlist_style(id)?.tint_player {
            return None;
        }
        let image = self.my_playlists().into_iter().find(|p| p.id == id).and_then(|p| p.image);
        self.playlist_look(id, image.as_deref()).1
    }

    pub fn here_color(&mut self) -> Option<Color32> {
        let id = self.player.with_queue(|q| q.playing_playlist().map(str::to_string));
        self.player_color(id.as_deref())
    }

    /* ---------- Panneau ---------- */

    pub fn editor_panel(&mut self, ui: &mut Ui, rect: Rect) {
        let Some(mut e) = self.editor.take() else { return };
        self.photo_picked(&mut e);
        let tracks = self.playlist_pages.get(&e.id).and_then(|l| l.ok()).map(|p| p.tracks.clone()).unwrap_or_default();
        let (mut save, mut cancel) = (false, false);
        ui.painter().rect_filled(rect, CornerRadius::same(24), BG);
        let inner = rect.shrink2(vec2(20.0, 18.0));
        let body = Rect::from_min_max(inner.min, pos2(inner.right(), inner.bottom() - 62.0));
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(rect);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 40.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
                text_at(ui, pos2(r.left(), r.center().y - 10.0), "Personnaliser", extrabold(16.0), TEXT, w);
                cancel = icon_button(ui, ph::X, 32.0, 14.0, Some(SURFACE), TEXT, false).on_hover_text("Annuler").clicked();
            });
            ui.add_space(4.0);
            field(ui, "Nom", egui::TextEdit::singleline(&mut e.name).font(semibold(14.0)).char_limit(100));
            field(ui, "Description", egui::TextEdit::multiline(&mut e.style.description).font(regular(13.5)).desired_rows(2).char_limit(200));
            ui.add_space(4.0);
            tabs(ui, &mut e.tab);
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt(("editor", e.tab)).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width());
                match e.tab {
                    0 => self.cover_tab(ui, &mut e, &tracks),
                    1 => color_tab(ui, &mut e, self),
                    _ => play_tab(ui, &mut e.style),
                }
            });
        });
        let foot = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 50.0), inner.max);
        ui.scope_builder(UiBuilder::new().max_rect(foot), |ui| {
            ui.horizontal(|ui| {
                let w = ui.available_width();
                cancel |= pill_button(ui, "Annuler", (w - 8.0) * 0.42, false, true).clicked();
                let ready = !e.name.trim().is_empty() && e.picking.is_none();
                save = pill_button(ui, "Enregistrer", (w - 8.0) * 0.58, true, ready).clicked();
            });
        });
        self.editor = Some(e);
        if save {
            self.save_editor();
        } else if cancel {
            self.cancel_editor();
        }
    }

    fn cover_tab(&mut self, ui: &mut Ui, e: &mut Editor, tracks: &[Track]) {
        let image = self.my_playlists().into_iter().find(|p| p.id == e.id).and_then(|p| p.image);
        let kind = e.style.cover.kind;
        let is_first = kind == Kind::First || (kind == Kind::Default && image.is_none());
        let options = [
            (ph::SPARKLE, "Dessinée", kind == Kind::Drawn),
            (ph::IMAGE, "Ma photo", kind == Kind::Photo),
            (ph::SQUARES_FOUR, "Mosaïque", kind == Kind::Mosaic),
            (ph::VINYL_RECORD, "1er titre", is_first),
        ];
        match choices(ui, "cover_kind", &options) {
            Some(0) => {
                e.style.cover.kind = Kind::Drawn;
                // Une cover dessinée a sa propre couleur, au départ choisie d'après la playlist.
                if e.style.color.is_none() {
                    let n: usize = e.id.bytes().map(usize::from).sum();
                    e.style.color = Some(playlists::hex(playlists::COLORS[n % playlists::COLORS.len()].1));
                }
            }
            Some(1) if e.style.cover.photo.is_some() => e.style.cover.kind = Kind::Photo,
            Some(1) => self.pick_photo(e),
            Some(2) => e.style.cover.kind = Kind::Mosaic,
            Some(3) => e.style.cover.kind = Kind::First,
            _ => {}
        }
        match kind {
            Kind::Drawn => {
                caption(ui, "Motif");
                let color = playlists::hex(e.style.own_color().unwrap_or(LIKED));
                let w = (ui.available_width() - 24.0) / 4.0;
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), w + 20.0), Sense::hover());
                for (i, (key, name, ..)) in playlists::MOTIFS.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(row.left() + i as f32 * (w + 8.0), row.top()), Vec2s::sq(w));
                    artwork_at(ui, &self.images, r.shrink(3.0), Some(&format!("drawn:{key}::{color}")), key, 12.0, false, "");
                    let on = e.style.cover.motif == *key;
                    if tile(ui, r, ("motif", i), on, name) {
                        e.style.cover.motif = key.to_string();
                    }
                    let g = galley(ui, name, regular(12.0), if on { TEXT } else { MUTED }, w);
                    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() + 3.0), g, TEXT);
                }
                caption(ui, "Icône");
                let h = 44.0;
                let (grid, _) = ui.allocate_exact_size(vec2(ui.available_width(), h * 2.0 + 8.0), Sense::hover());
                for (i, (key, name, _)) in playlists::ICONS.iter().enumerate() {
                    let r = Rect::from_min_size(grid.min + vec2((i % 4) as f32 * (w + 8.0), (i / 4) as f32 * (h + 8.0)), vec2(w, h));
                    let resp = ui.interact(r, ui.id().with(("icon", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(*name);
                    let on = e.style.cover.icon == *key;
                    ui.painter().rect_filled(r, CornerRadius::same(14), if on { ACCENT } else if resp.hovered() { SURFACE2 } else { SURFACE });
                    if let Some(t) = self.images.get(ui.ctx(), &format!("drawn::{key}:none"), 64) {
                        let ir = Rect::from_center_size(r.center(), Vec2s::sq(22.0));
                        egui::Image::new((t.id(), ir.size())).tint(if on { ON_ACCENT } else { TEXT }).paint_at(ui, ir);
                    }
                    if resp.clicked() {
                        e.style.cover.icon = key.to_string();
                    }
                }
            }
            Kind::Photo => {
                ui.add_space(8.0);
                if pill_button(ui, "Changer d'image", ui.available_width(), false, e.picking.is_none()).clicked() {
                    self.pick_photo(e);
                }
                note(ui, "L'image est recadrée en carré et allégée avant d'être envoyée sur ton serveur.");
            }
            Kind::Mosaic => {
                let mut seen: Vec<&String> = Vec::new();
                for u in tracks.iter().filter_map(|t| t.thumbnail.as_ref()) {
                    if !seen.contains(&u) {
                        seen.push(u);
                    }
                }
                note(ui, if seen.len() < 4 { "Il faut quatre pochettes différentes. En attendant, c'est celle du premier titre." } else { "Les pochettes des quatre premiers titres. Elle suit la playlist quand tu la changes." });
            }
            _ => note(ui, if is_first { "La pochette du premier titre." } else { "La cover de SB'Music." }),
        }
        if e.picking.is_some() {
            note(ui, "Préparation de l'image…");
        }
        if let Some(m) = &e.error {
            note(ui, m);
        }
    }

    fn pick_photo(&self, e: &mut Editor) {
        if e.picking.is_some() {
            return;
        }
        let slot: Picked = Arc::default();
        e.picking = Some(slot.clone());
        e.error = None;
        let (id, ctx) = (e.id.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = match choose_file() {
                // Fenêtre fermée sans choisir.
                None => Err(String::new()),
                Some(p) => std::fs::read(p).map_err(|_| "Ce fichier ne peut pas être lu.".to_string()).and_then(|b| playlists::prepare_photo(&b)).and_then(|jpeg| playlists::keep_photo(&id, &jpeg)),
            };
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn photo_picked(&self, e: &mut Editor) {
        let Some(r) = e.picking.as_ref().and_then(|p| p.lock().unwrap().take()) else { return };
        e.picking = None;
        match r {
            Ok(v) => {
                if e.style.cover.photo != e.old_photo {
                    playlists::drop_photo(&e.id, e.style.cover.photo);
                }
                e.style.cover.photo = Some(v);
                e.style.cover.kind = Kind::Photo;
            }
            Err(m) if m.is_empty() => {}
            Err(m) => e.error = Some(first_line(&m)),
        }
    }
}

#[cfg(windows)]
pub(super) fn choose_file() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().set_title("Choisir une image").add_filter("Images", &["jpg", "jpeg", "png", "webp", "gif"]).pick_file()
}

/// Hors Windows (tests en local) : le fichier donné par MAMUSIQUE_PHOTO.
#[cfg(not(windows))]
pub(super) fn choose_file() -> Option<std::path::PathBuf> {
    std::env::var_os("MAMUSIQUE_PHOTO").map(Into::into)
}

/* ---------- Onglets Couleur et Lecture ---------- */

fn color_tab(ui: &mut Ui, e: &mut Editor, app: &mut App) {
    let drawn = e.style.cover.kind == Kind::Drawn;
    let image = app.my_playlists().into_iter().find(|p| p.id == e.id).and_then(|p| p.image);
    let auto = !drawn && e.style.color.is_none();
    // Couleur affichée en ce moment, pour partir d'elle en quittant le mode automatique.
    let shown = if auto {
        let url = e.style.cover_url(&e.id, image.as_deref(), &app.playlist_thumbs(&e.id));
        url.and_then(|u| app.images.tone(&u)).unwrap_or(playlists::COLORS[0].1)
    } else {
        e.style.own_color().unwrap_or(playlists::COLORS[0].1)
    };
    if !drawn {
        let mut on = auto;
        if toggle_row(ui, "Couleur automatique", "Tirée de la cover choisie", &mut on) {
            e.style.color = if on { None } else { Some(playlists::hex(shown)) };
        }
        ui.add_space(4.0);
    }
    let w = (ui.available_width() - 24.0) / 4.0;
    let h = 52.0;
    let (grid, _) = ui.allocate_exact_size(vec2(ui.available_width(), h * 2.0 + 8.0), Sense::hover());
    for (i, (name, c)) in playlists::COLORS.iter().enumerate() {
        let r = Rect::from_min_size(grid.min + vec2((i % 4) as f32 * (w + 8.0), (i / 4) as f32 * (h + 8.0)), vec2(w, h));
        ui.painter().rect_filled(r.shrink(3.0), CornerRadius::same(12), *c);
        let on = !auto && shown == *c;
        if on {
            icon_char(ui, r.center(), ph::CHECK, 20.0, TEXT, false);
        }
        if tile(ui, r, ("color", i), on, name) {
            e.style.color = Some(playlists::hex(*c));
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 60.0, 32.0), Sense::hover());
        text_at(ui, pos2(r.left(), r.center().y - 9.0), "Autre couleur", bold(14.0), TEXT, r.width());
        ui.spacing_mut().interact_size = vec2(52.0, 32.0);
        let mut rgb = [shown.r(), shown.g(), shown.b()];
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            e.style.color = Some(playlists::hex(Color32::from_rgb(rgb[0], rgb[1], rgb[2])));
        }
    });
    ui.add_space(4.0);
    toggle_row(ui, "Teinter aussi le lecteur", "Pendant que cette playlist joue", &mut e.style.tint_player);
}

fn play_tab(ui: &mut Ui, s: &mut Style) {
    caption(ui, "Transition entre les titres");
    let t = s.transition;
    let options = [
        (ph::SLIDERS_HORIZONTAL, "Comme l'appli", t == Fade::App),
        (ph::VINYL_RECORD, "DJ", t == Fade::Dj),
        (ph::WAVE_SINE, "Fondu", t == Fade::Fade),
        (ph::ARROW_LINE_RIGHT, "Aucune", t == Fade::Off),
    ];
    if let Some(i) = choices(ui, "transition", &options) {
        s.transition = [Fade::App, Fade::Dj, Fade::Fade, Fade::Off][i];
    }
    note(ui, match s.transition {
        Fade::App => "Suit le réglage général de MaMusique.",
        Fade::Dj => "Scratch, rembobinage, montée, écho : les titres s'enchaînent comme avec un DJ.",
        Fade::Fade => "Le titre baisse pendant que le suivant monte.",
        Fade::Off => "Un titre finit, le suivant commence.",
    });
    if matches!(s.transition, Fade::Dj | Fade::Fade) {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
        text_at(ui, r.min, "Durée", bold(14.0), TEXT, w);
        let g = galley(ui, &format!("{} s", s.secs()), bold(14.0), TEXT, 60.0);
        ui.painter().galley(pos2(r.right() - g.size().x, r.top()), g, TEXT);
        if let Some(f) = slider_bar(ui, "playlist_secs", ((s.secs() - 2.0) / 18.0) as f32, w, true, BLUE) {
            s.transition_secs = (2.0 + f as f64 * 18.0).round();
        }
    }
    ui.add_space(8.0);
    toggle_row(ui, "Toujours en aléatoire", "Le bouton Lire mélange la playlist", &mut s.shuffle);
    toggle_row(ui, "Continuer à la fin", "Avec des titres du même style", &mut s.go_on);
}

/* ---------- Petits composants du panneau ---------- */

fn field(ui: &mut Ui, name: &str, edit: egui::TextEdit) {
    label(ui, name, bold(12.0), MUTED);
    ui.add(edit.desired_width(f32::INFINITY).margin(vec2(12.0, 9.0)).background_color(SURFACE));
}

fn caption(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    label(ui, text, bold(13.0), TEXT);
}

fn note(ui: &mut Ui, text: &str) {
    let g = wrapped(ui, text, regular(12.5), MUTED, ui.available_width(), 4);
    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(r.min, g, MUTED);
}

fn tabs(ui: &mut Ui, tab: &mut usize) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(16), SURFACE);
    let w = (r.width() - 8.0) / 3.0;
    for (i, name) in ["Cover", "Couleur", "Lecture"].iter().enumerate() {
        let t = Rect::from_min_size(r.min + vec2(4.0 + i as f32 * w, 4.0), vec2(w, 32.0));
        let resp = ui.interact(t, ui.id().with(("editor_tab", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = *tab == i;
        if on || resp.hovered() {
            ui.painter().rect_filled(t, CornerRadius::same(12), if on { ACCENT } else { SURFACE2 });
        }
        ui.painter().text(t.center(), egui::Align2::CENTER_CENTER, name, bold(13.0), if on { ON_ACCENT } else { TEXT });
        if resp.clicked() {
            *tab = i;
        }
    }
}

/// Grille de choix sur deux colonnes ; rend celui qu'on vient de cliquer.
fn choices(ui: &mut Ui, id: &str, options: &[(&str, &str, bool)]) -> Option<usize> {
    let (h, gap) = (46.0, 8.0);
    let w = (ui.available_width() - gap) / 2.0;
    let rows = options.len().div_ceil(2) as f32;
    let (grid, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows * (h + gap) - gap), Sense::hover());
    let mut hit = None;
    for (i, (icon, name, on)) in options.iter().enumerate() {
        let r = Rect::from_min_size(grid.min + vec2((i % 2) as f32 * (w + gap), (i / 2) as f32 * (h + gap)), vec2(w, h));
        let resp = ui.interact(r, ui.id().with((id, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(r, CornerRadius::same(14), if *on { ACCENT } else if resp.hovered() { SURFACE2 } else { SURFACE });
        let c = if *on { ON_ACCENT } else { TEXT };
        icon_char(ui, pos2(r.left() + 20.0, r.center().y), icon, 17.0, c, false);
        let g = galley(ui, name, bold(12.5), c, w - 40.0);
        ui.painter().galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, c);
        if resp.clicked() {
            hit = Some(i);
        }
    }
    hit
}

/// Contour et clic d'une vignette (motif, couleur).
fn tile(ui: &Ui, r: Rect, id: (&str, usize), on: bool, name: &str) -> bool {
    let resp = ui.interact(r, ui.id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name);
    if on || resp.hovered() {
        let c = if on { TEXT } else { TEXT.gamma_multiply(0.35) };
        ui.painter().rect_stroke(r, CornerRadius::same(15), egui::Stroke::new(2.0, c), egui::StrokeKind::Inside);
    }
    resp.clicked()
}

/// Ligne avec interrupteur ; vrai si on vient de le changer.
fn toggle_row(ui: &mut Ui, title: &str, sub: &str, on: &mut bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    let w = r.width() - 60.0;
    text_at(ui, pos2(r.left(), r.top() + 5.0), title, bold(14.0), TEXT, w);
    text_at(ui, pos2(r.left(), r.top() + 25.0), sub, regular(12.0), MUTED, w);
    let clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    if clicked {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(ui.id().with(("toggle", title)), *on, 0.12);
    let sw = Rect::from_min_size(pos2(r.right() - 46.0, r.center().y - 13.0), vec2(46.0, 26.0));
    ui.painter().rect_filled(sw, CornerRadius::same(13), mix(Color32::from_rgb(0x2B, 0x3A, 0x55), ACCENT, t));
    ui.painter().circle_filled(pos2(sw.left() + 13.0 + 20.0 * t, sw.center().y), 10.0, mix(TEXT, ON_ACCENT, t));
    clicked
}
