//! Menu de la pastille et fenêtre Réglages. Mêmes rubriques et mêmes textes que account.js (web)
//! et AccountMenu.kt (Android).

use super::app::App;
use super::theme::*;
use super::widgets::*;
use crate::config::{self, Channel};
use crate::player::mixer::Transition;
use crate::reco::cuts;
use crate::{playlists, profile};
use egui::{Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ph;
use std::sync::{Arc, Mutex};

pub(super) const GREEN: Color32 = Color32::from_rgb(0x4F, 0xB8, 0x9B);
const MODES: [Transition; 3] = [Transition::Dj, Transition::Fade, Transition::Off];

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Me,
    View,
    Play,
    Claude,
    Update,
}

const TABS: [(Tab, &str, &str); 5] = [
    (Tab::Me, ph::USER, "Profil"),
    (Tab::View, ph::EYE, "Affichage"),
    (Tab::Play, ph::MUSIC_NOTES, "Lecture"),
    (Tab::Claude, ph::SPARKLE, "Claude"),
    (Tab::Update, ph::ARROWS_CLOCKWISE, "Mises à jour"),
];

/// Photo préparée, ou pourquoi ça n'a pas marché (vide : fenêtre fermée sans choisir).
type Picked = Arc<Mutex<Option<Result<String, String>>>>;

/// Ce qui est en cours de saisie dans l'onglet Profil.
#[derive(Default)]
pub struct ProfileEdit {
    name: Option<String>,
    picking: Option<Picked>,
}

/// Réglage « Qualité audio » dans le lecteur (activé par défaut).
pub fn show_audio_quality() -> bool {
    crate::store::settings().get_bool("show_audio_quality").unwrap_or(true)
}

fn hand(r: Response) -> Response {
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Texte centré en hauteur, coupé s'il est trop long.
pub(super) fn line(ui: &Ui, left: f32, y: f32, text: &str, font: egui::FontId, color: Color32, w: f32) {
    let g = galley(ui, text, font, color, w);
    ui.painter().galley(pos2(left, y - g.size().y / 2.0), g, color);
}

/// DJ, Fondu ou Aucune, puis la durée quand il y en a une.
fn transitions(ui: &mut Ui, explain: bool) {
    let mode = Transition::get();
    let w = ui.available_width();
    let h = if explain { 52.0 } else { 48.0 };
    let (bar, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    ui.painter().rect_filled(bar, CornerRadius::same(16), BG);
    let part = (w - 16.0) / 3.0;
    for (i, t) in MODES.into_iter().enumerate() {
        let r = Rect::from_min_size(bar.min + vec2(4.0 + i as f32 * (part + 4.0), 4.0), vec2(part, h - 8.0));
        let resp = hand(ui.interact(r, ui.id().with(("transition", i)), Sense::click()));
        let on = t == mode;
        if on || resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(12), if on { ACCENT } else { SURFACE2 });
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, t.label(), bold(14.0), if on { ON_ACCENT } else { TEXT });
        if resp.clicked() && !on {
            Transition::set(t);
        }
    }
    if explain {
        ui.add_space(12.0);
        label(ui, mode.about(), regular(13.0), MUTED);
    }
    if mode == Transition::Off {
        return;
    }
    ui.add_space(if explain { 16.0 } else { 12.0 });
    if let Some((to, done)) = slider(ui, "Durée", Transition::seconds(), 2.0, 20.0, 1.0, "s") {
        Transition::set_seconds(to, done);
    }
}

/// Part de découvertes dans les mix et la suite automatique.
fn discovery(ui: &mut Ui) {
    if let Some((to, done)) = slider(ui, "Découvertes", crate::reco::discovery_percent(), 0.0, 100.0, 5.0, "%") {
        if done {
            crate::shared::set("discovery_share", to);
        } else {
            crate::store::settings().set("discovery_share", to);
        }
    }
    ui.add_space(8.0);
    label(ui, "Part de titres jamais écoutés. Les mix déjà prêts ne changent pas.", regular(13.0), MUTED);
}

/// Pause des recommandations, à portée de main dans le menu et dans les réglages.
fn pause(ui: &mut Ui) {
    let on = crate::reco::pause::on();
    if switch(ui, "Pause des recommandations", "Rien n'est noté jusqu'à 5 h", on) {
        crate::reco::pause::set(!on);
    }
}

/// Couper des styles : l'interrupteur, puis le choix des styles quand il est mis.
fn cutting(ui: &mut Ui) {
    let (on, picked) = (cuts::on(), cuts::chosen());
    let note = if picked.is_empty() { "Leurs titres sont sautés jusqu'à 5 h".into() } else { format!("{} · jusqu'à 5 h", picked.join(", ")) };
    if switch(ui, "Couper des styles", &note, on) {
        cuts::set(!on);
    }
    if !on {
        return;
    }
    // Tous les styles, tant que ce menu reste ouvert.
    let (key, frame) = (ui.id().with("all_styles"), ui.ctx().cumulative_frame_nr());
    let every = ui.data(|d| d.get_temp::<u64>(key)).is_some_and(|seen| seen + 2 >= frame);
    if every {
        ui.data_mut(|d| d.insert_temp(key, frame));
    }
    let all = crate::genres::all();
    let list = cuts::offer(&all, every, &picked, 8);
    if list.is_empty() {
        label(ui, "La liste des styles arrive dès que tu es en ligne.", regular(13.0), MUTED);
    }
    let more = list.len() < all.len();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.horizontal_wrapped(|ui| {
            for name in &list {
                if chip(ui, name, Some(picked.contains(name))) {
                    cuts::toggle(name);
                }
            }
            if more && chip(ui, "Tous les styles", None) {
                ui.data_mut(|d| d.insert_temp(key, frame));
            }
        });
    });
    ui.add_space(12.0);
}

/// Un style à choisir ; sans état, un simple bouton.
fn chip(ui: &mut Ui, text: &str, on: Option<bool>) -> bool {
    let ink = match on {
        Some(true) => ON_ACCENT,
        Some(false) => TEXT,
        None => MUTED,
    };
    let g = galley(ui, text, bold(13.0), ink, 240.0);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 36.0), Sense::click());
    let resp = hand(resp);
    let fill = match on {
        Some(true) => ACCENT,
        _ if resp.hovered() => TRACK,
        Some(false) => SURFACE2,
        None => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(r, CornerRadius::same(12), fill);
    ui.painter().galley(r.center() - g.size() / 2.0, g, ink);
    resp.clicked()
}

/// Curseur avec sa valeur en face du nom. Rend la nouvelle valeur, et vrai quand il est lâché.
fn slider(ui: &mut Ui, name: &str, value: f64, min: f64, max: f64, step: f64, unit: &str) -> Option<(f64, bool)> {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    line(ui, r.left(), r.center().y, name, semibold(14.0), TEXT, w);
    ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("{value} {unit}"), extrabold(14.0), TEXT);
    ui.add_space(4.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click_and_drag());
    let resp = hand(resp);
    let track = Rect::from_center_size(r.center(), vec2(w, 6.0));
    let x = track.left() + 10.0 + (w - 20.0) * ((value - min) / (max - min)) as f32;
    ui.painter().rect_filled(track, CornerRadius::same(3), TRACK);
    ui.painter().rect_filled(track.with_max_x(x), CornerRadius::same(3), ACCENT);
    ui.painter().circle_filled(pos2(x, r.center().y), 10.0, TEXT);
    let p = resp.interact_pointer_pos()?;
    let part = ((p.x - r.left() - 10.0) / (w - 20.0)).clamp(0.0, 1.0) as f64;
    let done = resp.drag_stopped() || resp.clicked();
    let to = min + ((max - min) * part / step).round() * step;
    (done || to != value).then_some((to, done))
}

/// Ligne avec un titre, une précision et un interrupteur. Vrai quand on la touche.
fn switch(ui: &mut Ui, name: &str, note: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::click());
    let resp = hand(resp);
    line(ui, r.left(), r.center().y - 10.0, name, bold(15.0), TEXT, r.width() - 64.0);
    line(ui, r.left(), r.center().y + 12.0, note, regular(13.0), MUTED, r.width() - 64.0);
    let t = ui.ctx().animate_bool_responsive(resp.id, on);
    let pill = Rect::from_min_size(pos2(r.right() - 48.0, r.center().y - 14.0), vec2(48.0, 28.0));
    ui.painter().rect_filled(pill, CornerRadius::same(14), mix(TRACK, ACCENT, t));
    ui.painter().circle_filled(pos2(pill.left() + 14.0 + 20.0 * t, pill.center().y), 10.0, mix(TEXT, ON_ACCENT, t));
    ui.add_space(16.0);
    resp.clicked()
}

pub(super) fn soft_button(ui: &mut Ui, glyph: &str, text: &str, right_center: egui::Pos2) -> bool {
    let g = galley(ui, text, bold(14.0), TEXT, 260.0);
    let size = vec2(g.size().x + 58.0, 44.0);
    let r = Rect::from_min_size(right_center - vec2(size.x, 22.0), size);
    let resp = hand(ui.interact(r, ui.id().with(text), Sense::click()));
    ui.painter().rect_filled(r, CornerRadius::same(14), if resp.hovered() { TRACK } else { SURFACE2 });
    icon_char(ui, pos2(r.left() + 25.0, r.center().y), glyph, 18.0, TEXT, false);
    ui.painter().galley(pos2(r.left() + 42.0, r.center().y - g.size().y / 2.0), g, TEXT);
    resp.clicked()
}

impl App {
    /// La photo du compte, ou son initiale.
    pub(super) fn face(&self, ui: &Ui, rect: Rect) {
        let color = profile::color();
        let sb = || self.user.as_ref().and_then(|l| l.get()).and_then(|r| r.as_ref().as_ref().ok().and_then(|u| u.image.clone()));
        let img = profile::photo().or_else(|| if color.is_none() { sb() } else { None });
        let radius = rect.width() / 2.0;
        if let Some(t) = img.as_deref().and_then(|u| self.images.get(ui.ctx(), u, 160)) {
            egui::Image::new((t.id(), rect.size())).corner_radius(CornerRadius::same(radius as u8)).paint_at(ui, rect);
        } else {
            let initial = self.user_name().chars().next().map_or("M".into(), |c| c.to_uppercase().to_string());
            ui.painter().circle_filled(rect.center(), radius, color.unwrap_or(ACCENT));
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, initial, extrabold(radius * 0.77), if color.is_some() { TEXT } else { ON_ACCENT });
        }
    }

    /// Photo et nom ; vrai quand on les touche.
    fn who(&self, ui: &mut Ui, size: f32) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), size), Sense::click());
        let resp = hand(resp);
        self.face(ui, Rect::from_min_size(r.min, vec2(size, size)));
        let name = self.user_name();
        let left = r.left() + size + 12.0;
        line(ui, left, r.center().y - 10.0, if name.is_empty() { "Ton compte" } else { &name }, extrabold(16.0), TEXT, r.right() - left);
        line(ui, left, r.center().y + 12.0, "Modifier mon profil", regular(13.0), if resp.hovered() { TEXT } else { MUTED }, r.right() - left);
        resp.clicked()
    }

    /// Pseudo, photo et couleur propres à MaMusique ; enregistrés dès qu'on les change.
    fn profile_tab(&mut self, ui: &mut Ui) {
        self.face_picked();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
        self.face(ui, Rect::from_min_size(r.min, vec2(72.0, 72.0)));
        let left = r.left() + 88.0;
        line(ui, left, r.top() + 10.0, "Pseudo", bold(13.0), MUTED, r.right() - left);
        let field = Rect::from_min_max(pos2(left, r.bottom() - 46.0), r.max);
        ui.painter().rect_filled(field, CornerRadius::same(14), BG);
        let hint = Some(self.sb_name()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Ton pseudo".into());
        let mut text = self.profile.name.clone().unwrap_or_else(|| profile::name().unwrap_or_default());
        let edit = egui::TextEdit::singleline(&mut text)
            .frame(egui::Frame::NONE)
            .font(semibold(16.0))
            .char_limit(profile::NAME_MAX)
            .hint_text(egui::RichText::new(hint).color(MUTED))
            .vertical_align(egui::Align::Center);
        let resp = ui.put(field.shrink2(vec2(14.0, 6.0)), edit);
        if resp.has_focus() {
            ui.painter().rect_stroke(field, CornerRadius::same(14), Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }
        if resp.changed() {
            self.profile.name = Some(text);
        }
        if resp.lost_focus() {
            self.save_name();
        }
        ui.add_space(16.0);
        let has_photo = profile::photo().is_some();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let text = if has_photo { "Changer la photo" } else { "Choisir une photo" };
        let w = galley(ui, text, bold(14.0), TEXT, 260.0).size().x + 58.0;
        if soft_button(ui, ph::PENCIL_SIMPLE, text, pos2(row.left() + w, row.center().y)) && self.profile.picking.is_none() {
            self.pick_face();
        }
        if has_photo {
            let next = galley(ui, "Retirer", bold(14.0), TEXT, 260.0).size().x + 58.0;
            if soft_button(ui, ph::TRASH, "Retirer", pos2(row.left() + w + 8.0 + next, row.center().y)) {
                crate::shared::set("profile_photo", "");
            }
        } else {
            ui.add_space(16.0);
            tints(ui);
        }
        ui.add_space(16.0);
        label(ui, "Visible dans MaMusique, sur tous tes appareils.", regular(13.0), MUTED);
        ui.add_space(4.0);
        label(ui, "Ton compte SB'Music ne change pas.", regular(13.0), MUTED);
        ui.add_space(20.0);
    }

    fn save_name(&mut self) {
        let Some(name) = self.profile.name.take() else { return };
        let name = profile::clean_name(&name);
        if name != profile::name().unwrap_or_default() {
            crate::shared::set("profile_name", name);
        }
    }

    fn pick_face(&mut self) {
        let slot: Picked = Arc::default();
        self.profile.picking = Some(slot.clone());
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = match super::playlist_editor::choose_file() {
                None => Err(String::new()),
                Some(p) => std::fs::read(p).map_err(|_| "Ce fichier ne peut pas être lu.".to_string()).and_then(|b| profile::prepare(&b)),
            };
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn face_picked(&mut self) {
        let Some(r) = self.profile.picking.as_ref().and_then(|p| p.lock().unwrap().take()) else { return };
        self.profile.picking = None;
        match r {
            Ok(photo) => crate::shared::set("profile_photo", photo),
            Err(m) if m.is_empty() => {}
            Err(m) => self.toast(m),
        }
    }

    pub(super) fn avatar_menu(&mut self, ui: &mut Ui) {
        let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
        self.face(ui, rect);
        let frame = card_frame(SURFACE, 24, 8).shadow(egui::Shadow { offset: [0, 16], blur: 48, spread: 0, color: Color32::from_black_alpha(140) });
        egui::Popup::menu(&hand(resp)).gap(8.0).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(304.0);
            let tall = ui.ctx().content_rect().height() - 96.0;
            egui::ScrollArea::vertical().max_height(tall).min_scrolled_height(tall).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                if self.who(ui, 44.0) {
                    self.settings = Some(Tab::Me);
                    ui.close();
                }
            });
            ui.add_space(16.0);
            egui::Frame::new().fill(SURFACE2).corner_radius(CornerRadius::same(18)).outer_margin(egui::Margin::symmetric(4, 0)).inner_margin(egui::Margin::symmetric(12, 14)).show(ui, |ui| {
                label(ui, "Transitions", bold(14.0), TEXT);
                ui.add_space(12.0);
                transitions(ui, false);
            });
            ui.add_space(4.0);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 0)).show(ui, |ui| {
                    pause(ui);
                    cutting(ui);
                });
                let row = |ui: &mut Ui, glyph: &str, text: &str, more: bool| {
                let (r, resp) = ui.allocate_exact_size(vec2(304.0, 48.0), Sense::click());
                let resp = hand(resp);
                if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(14), SURFACE2);
                }
                icon_char(ui, pos2(r.left() + 22.0, r.center().y), glyph, 20.0, TEXT, false);
                line(ui, r.left() + 44.0, r.center().y, text, bold(15.0), TEXT, 220.0);
                if more {
                    icon_char(ui, pos2(r.right() - 20.0, r.center().y), ph::CARET_RIGHT, 16.0, TEXT, false);
                }
                resp.clicked()
            };
            if row(ui, ph::SLIDERS_HORIZONTAL, "Réglages", true) {
                self.settings = Some(TABS[0].0);
                ui.close();
            }
            if row(ui, ph::SIGN_OUT, "Se déconnecter", false) {
                ui.close();
                self.logout();
            }
            });
        });
    }

    pub(super) fn settings_ui(&mut self, ctx: &egui::Context) {
        let Some(mut tab) = self.settings else { return };
        let mut open = true;
        let modal = egui::Modal::new(egui::Id::new("settings")).frame(card_frame(SURFACE, 24, 0)).show(ctx, |ui| {
            let screen = ctx.content_rect();
            let (all, _) = ui.allocate_exact_size(vec2(760.0, 480.0_f32.min(screen.height() - 32.0)), Sense::hover());
            let side = all.with_max_x(all.left() + 224.0);
            ui.painter().rect_filled(side, CornerRadius { nw: 24, sw: 24, ne: 0, se: 0 }, HEADER);
            line(ui, side.left() + 24.0, side.top() + 36.0, "Réglages", extrabold(18.0), TEXT, 190.0);
            for (i, (t, glyph, name)) in TABS.into_iter().enumerate() {
                let r = Rect::from_min_size(side.min + vec2(12.0, 65.0 + 48.0 * i as f32), vec2(200.0, 44.0));
                let resp = hand(ui.interact(r, ui.id().with(("tab", i)), Sense::click()));
                let on = t == tab;
                if on || resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(14), if on { TRACK } else { Color32::from_white_alpha(15) });
                }
                let ink = if on { TEXT } else { ON_HEADER_MUTED };
                icon_char(ui, pos2(r.left() + 22.0, r.center().y), glyph, 20.0, ink, false);
                line(ui, r.left() + 44.0, r.center().y, name, bold(14.0), ink, 150.0);
                if resp.clicked() {
                    tab = t;
                }
            }
            let body = Rect::from_min_max(all.min + vec2(252.0, 18.0), all.max - vec2(20.0, 20.0));
            let title = TABS.iter().find(|t| t.0 == tab).map_or("", |t| t.2);
            line(ui, body.left(), body.top() + 22.0, title, extrabold(22.0), TEXT, 360.0);
            let mut head = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(body.right() - 44.0, body.top()), vec2(44.0, 44.0))));
            if icon_button(&mut head, ph::X, 44.0, 22.0, None, TEXT, false).on_hover_text("Fermer").clicked() {
                open = false;
            }
            let mut ui = ui.new_child(UiBuilder::new().max_rect(body.with_min_y(body.top() + 60.0)).id_salt(title));
            egui::ScrollArea::vertical().id_salt(title).auto_shrink([false, false]).show(&mut ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                match tab {
                    Tab::Play => {
                        // La page défile : place pour la barre.
                        ui.set_max_width(ui.available_width() - 16.0);
                        label(ui, "Transitions entre les titres", bold(15.0), TEXT);
                        ui.add_space(16.0);
                        transitions(ui, true);
                        ui.add_space(28.0);
                        label(ui, "Styles", bold(15.0), TEXT);
                        cutting(ui);
                        label(ui, "Un titre que tu lances toi-même passe quand même.", regular(13.0), MUTED);
                        ui.add_space(4.0);
                        label(ui, "Tout revient seul à 5 h du matin.", regular(13.0), MUTED);
                        ui.add_space(28.0);
                        label(ui, "Recommandations", bold(15.0), TEXT);
                        ui.add_space(16.0);
                        discovery(ui);
                        ui.add_space(12.0);
                        pause(ui);
                        label(ui, "Rien n'entre dans « Récemment écoutés » ni dans ton bilan.", regular(13.0), MUTED);
                        ui.add_space(4.0);
                        label(ui, "Tout reprend seul à 5 h du matin.", regular(13.0), MUTED);
                        ui.add_space(20.0);
                    }
                    Tab::View => view(ui),
                    Tab::Claude => self.claude_tab(ui),
                    Tab::Update => self.updates(ui),
                    Tab::Me => {
                        self.profile_tab(ui);
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                        let w = galley(ui, "Se déconnecter", bold(14.0), TEXT, 260.0).size().x + 58.0;
                        if soft_button(ui, ph::SIGN_OUT, "Se déconnecter", pos2(r.left() + w, r.center().y)) {
                            open = false;
                            self.logout();
                        }
                    }
                }
            });
        });
        self.settings = (open && !modal.should_close()).then_some(tab);
        if self.settings != Some(Tab::Me) {
            self.save_name();
        }
    }

    fn updates(&mut self, ui: &mut Ui) {
        use crate::update::State;
        let build = config::build_number();
        let state = self.updater.state();
        let (glyph, ink, title, note) = match &state {
            State::Idle => (ph::CHECK, GREEN, "À jour".into(), if build == 0 { "Version locale".into() } else { format!("Version {build}") }),
            State::Checking => (ph::ARROWS_CLOCKWISE, ACCENT, "Recherche…".into(), format!("Version {build}")),
            State::Downloading { build: to, done, total } => (ph::DOWNLOAD_SIMPLE, ACCENT, format!("Version {to} en route"), format!("{} %", if *total > 0 { done * 100 / total } else { 0 })),
            State::Ready { build: to, .. } => (ph::DOWNLOAD_SIMPLE, ACCENT, format!("Version {to} prête"), "Installée à la fermeture".into()),
            State::Failed(e) => (ph::WARNING, DANGER, "Vérification impossible".into(), e.clone()),
        };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let c = pos2(r.left() + 20.0, r.center().y);
        ui.painter().circle_filled(c, 20.0, BG);
        icon_char(ui, c, glyph, 20.0, ink, false);
        line(ui, r.left() + 54.0, r.center().y - 10.0, &title, bold(15.0), TEXT, 270.0);
        line(ui, r.left() + 54.0, r.center().y + 12.0, &note, regular(13.0), MUTED, 270.0);
        if let State::Failed(e) = &state {
            resp.on_hover_text(e);
        }
        match state {
            State::Ready { .. } => {
                if soft_button(ui, ph::DOWNLOAD_SIMPLE, "Installer", r.right_center()) {
                    self.player.shutdown();
                    self.updater.apply_and_restart();
                }
            }
            State::Idle | State::Failed(_) => {
                if soft_button(ui, ph::ARROWS_CLOCKWISE, "Vérifier", r.right_center()) {
                    self.updater.check_now();
                }
            }
            _ => {}
        }
        ui.add_space(16.0);
        let current = config::channel();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::hover());
        let w = (row.width() - 10.0) / 2.0;
        for (i, (c, note)) in [(Channel::Prod, "Stable, déjà testée"), (Channel::Dev, "Nouveautés en avance")].into_iter().enumerate() {
            let r = Rect::from_min_size(row.min + vec2((w + 10.0) * i as f32, 0.0), vec2(w, 68.0));
            let resp = hand(ui.interact(r, ui.id().with(("channel", i)), Sense::click()));
            let on = c == current;
            let fill = if resp.hovered() { SURFACE2 } else { BG };
            ui.painter().rect(r, CornerRadius::same(16), fill, Stroke::new(2.0, if on { ACCENT } else { TRACK }), StrokeKind::Inside);
            line(ui, r.left() + 14.0, r.top() + 24.0, c.label(), extrabold(15.0), TEXT, w - 50.0);
            line(ui, r.left() + 14.0, r.top() + 46.0, note, regular(13.0), MUTED, w - 28.0);
            if on {
                icon_char(ui, pos2(r.right() - 23.0, r.top() + 24.0), ph::CHECK, 18.0, ACCENT, false);
            }
            if resp.clicked() && !on {
                self.updater.set_channel(c);
                self.toast(format!("Canal {} : recherche de la dernière version", c.label()));
            }
        }
        // Les nouveautés de la mise à jour trouvée, sinon celles de la version installée.
        let (version, notes) = match self.updater.offer() {
            Some((to, _)) => (to, self.updater.notes()),
            None => (build, self.updater.installed_notes()),
        };
        if notes.is_empty() {
            return;
        }
        ui.add_space(16.0);
        let key = egui::Id::new("settings_news");
        let shut: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
        let w = ui.available_width();
        let (lines, h) = super::pages::news_lines(ui, &notes, 13.5, w - 28.0);
        let shown = h.min(150.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, if shut { 48.0 } else { 60.0 + shown }), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(16), BG);
        let top = r.with_max_y(r.top() + 48.0);
        line(ui, r.left() + 14.0, top.center().y, &format!("Nouveautés de la version {version}"), bold(15.0), TEXT, w - 60.0);
        icon_char(ui, pos2(r.right() - 23.0, top.center().y), if shut { ph::CARET_DOWN } else { ph::CARET_UP }, 18.0, TEXT, false);
        if hand(ui.interact(top, key, Sense::click())).clicked() {
            ui.data_mut(|d| d.insert_temp(key, !shut));
        }
        if !shut {
            super::pages::show_news(ui, Rect::from_min_size(pos2(r.left() + 14.0, top.bottom()), vec2(w - 28.0, shown)), lines, h);
        }
    }
}

/// Couleur de la pastille sans photo ; la première est celle de l'app.
fn tints(ui: &mut Ui) {
    let current = profile::color();
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let all = std::iter::once(("Bleu clair", None)).chain(playlists::COLORS.into_iter().map(|(n, c)| (n, Some(c))));
    for (i, (name, c)) in all.enumerate() {
        let r = Rect::from_min_size(pos2(row.left() - 2.0 + 48.0 * i as f32, row.top() - 2.0), vec2(40.0, 40.0));
        let resp = hand(ui.interact(r, ui.id().with(("tint", i)), Sense::click())).on_hover_text(name);
        ui.painter().circle_filled(r.center(), 16.0, c.unwrap_or(ACCENT));
        if c == current {
            ui.painter().circle_stroke(r.center(), 19.0, Stroke::new(2.0, TEXT));
            icon_char(ui, r.center(), ph::CHECK, 18.0, if c.is_some() { TEXT } else { ON_ACCENT }, false);
        }
        if resp.clicked() && c != current {
            crate::shared::set("profile_color", c.map(playlists::hex).unwrap_or_default());
        }
    }
}

fn view(ui: &mut Ui) {
    let on = show_audio_quality();
    if switch(ui, "Qualité audio", "Opus · 48 kHz · 140 kb/s", on) {
        crate::shared::set("show_audio_quality", !on);
    }
    let on = crate::reco::cuts::shown();
    if switch(ui, "Style des titres", "Sur les pochettes et dans les listes", on) {
        crate::shared::set(crate::reco::cuts::SHOW, !on);
    }
    let on = crate::home_rows::podcasts_shown();
    if switch(ui, "Podcasts sur l'accueil", "Les tiens, puis les plus écoutés en France", on) {
        crate::shared::set(crate::home_rows::PODCASTS, !on);
    }
    if super::quota::available() {
        let on = super::quota::shown();
        if switch(ui, "Compteur de requêtes", "En Bêta, à côté de l'avatar", on) {
            crate::shared::set("show_quota", !on);
        }
    }
    if crate::discord::available() {
        let on = crate::discord::enabled();
        if switch(ui, "Statut Discord", "Ce que tu écoutes, même sur le téléphone", on) {
            crate::discord::set_enabled(!on);
        }
    }
}
