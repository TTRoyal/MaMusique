//! Le bouton « Appareils » du lecteur : écouter ici, ou contrôler un autre appareil.

use super::app::App;
use super::shell::GAP;
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

impl App {
    /// Bleu quand on contrôle un autre appareil. La liste s'ouvre au-dessus de `bar`.
    pub fn devices_button(&mut self, ui: &mut Ui, bar: Rect) {
        let from = self.devices.shown().map(|d| d.name);
        let tip = from.as_ref().map_or("Appareils".to_string(), |n| format!("Tu contrôles {n}"));
        let r = icon_button(ui, ph::DEVICES, 32.0, 18.0, None, if from.is_some() { self.play_accent } else { TEXT }, false).on_hover_text(tip);
        if r.clicked() {
            self.devices_open = !self.devices_open;
        }
        if self.devices_open {
            self.devices_panel(ui.ctx(), bar, r.clicked());
        }
    }

    /// `opening` : le clic en cours est celui du bouton, pas un clic à côté de la liste.
    fn devices_panel(&mut self, ctx: &egui::Context, bar: Rect, opening: bool) {
        // App fermée : l'appareil n'est pas proposé.
        let list: Vec<_> = self.devices.list().into_iter().filter(|d| d.online).collect();
        let shown = self.devices.shown();
        // Une soirée d'ici se gère d'ici.
        let locked = crate::party::active();
        let (track, playing) = self.devices.local();
        let mut close = false;
        let area = egui::Area::new(egui::Id::new("devices"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(pos2(bar.right(), bar.top() - GAP))
            .show(ctx, |ui| {
                card_frame(SURFACE, 24, 20).show(ui, |ui| {
                    ui.set_width(360.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(RichText::new("Appareils").font(extrabold(20.0)));
                    egui::ScrollArea::vertical().max_height((bar.top() - 120.0).max(160.0)).show(ui, |ui| {
                        ui.label(RichText::new("Écouter ici, les autres continuent").font(semibold(13.0)).color(MUTED));
                        if device_row(ui, "here", ph::DESKTOP, "Cet ordinateur", &playing_text(track.as_ref(), playing), playing, shown.is_none(), true) {
                            self.devices.listen_here();
                            close = true;
                        }
                        if !list.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new("Contrôler un autre appareil").font(semibold(13.0)).color(MUTED));
                        }
                        for d in &list {
                            let sub = playing_text(d.track(), d.playing());
                            let icon = match d.kind.as_str() {
                                "android" => ph::DEVICE_MOBILE,
                                "web" => ph::GLOBE,
                                _ => ph::DESKTOP,
                            };
                            let active = shown.as_ref().is_some_and(|s| s.id == d.id);
                            if device_row(ui, &d.id, icon, &d.name, &sub, d.playing(), active, !locked) {
                                self.devices.control(d);
                                close = true;
                            }
                        }
                        let hint = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).font(regular(13.0)).color(MUTED));
                        if let Some(e) = self.devices.error() {
                            ui.label(RichText::new(e).font(regular(13.0)).color(DANGER));
                        } else if list.is_empty() {
                            hint(ui, "Ouvre MaMusique sur ton téléphone, avec le même compte SB'Music : il apparaîtra ici.");
                        } else if locked {
                            hint(ui, "Termine ta soirée pour contrôler un autre appareil.");
                        }
                    });
                });
            });
        let outside = !opening && area.response.clicked_elsewhere();
        if close || outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.devices_open = false;
        }
    }

    /// Ce qu'affiche le lecteur quand il est vide : quoi, et où partira le prochain titre.
    pub fn nothing_playing(&self) -> (String, &'static str) {
        match self.devices.shown() {
            Some(d) => (format!("Rien sur {}", d.name), "Choisis un titre, il se lancera là-bas."),
            None if self.devices.list().iter().any(|d| d.playing()) => ("Rien en lecture ici".into(), "Choisis un titre, les autres continuent."),
            None => ("Rien en lecture".into(), "Choisis un titre."),
        }
    }
}

fn playing_text(t: Option<&Track>, playing: bool) -> String {
    match t {
        Some(t) if playing => format!("{} · {}", t.title, t.artist),
        Some(t) => format!("En pause · {} · {}", t.title, t.artist),
        None => "Rien en lecture".into(),
    }
}

/// Ligne d'un appareil ; vrai si on l'a choisie.
#[allow(clippy::too_many_arguments)]
fn device_row(ui: &mut Ui, id: &str, icon: &str, name: &str, sub: &str, playing: bool, active: bool, enabled: bool) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
    let resp = ui.interact(r, ui.id().with(("device", id)), if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, enabled, active, name));
    let bg = if active { HEADER } else if !enabled { SURFACE2.gamma_multiply(0.45) } else if resp.hovered() { TRACK } else { SURFACE2 };
    ui.painter().rect_filled(r, CornerRadius::same(18), bg);
    if active {
        ui.painter().rect_stroke(r, CornerRadius::same(18), Stroke::new(2.0, ACCENT), StrokeKind::Inside);
    }
    let tile = Rect::from_center_size(pos2(r.left() + 31.0, r.center().y), vec2(42.0, 42.0));
    ui.painter().rect_filled(tile, CornerRadius::same(14), Color32::from_rgb(0x0F, 0x21, 0x40));
    let color = if enabled { TEXT } else { MUTED };
    icon_char(ui, tile.center(), icon, 20.0, if active { ACCENT } else { color }, false);
    let mut right = r.right() - 16.0;
    if active {
        icon_char(ui, pos2(right - 9.0, r.center().y), ph::CHECK, 18.0, ACCENT, false);
        right -= 28.0;
    }
    if playing {
        bars(ui, pos2(right - 13.0, r.center().y + 6.0), if active { ACCENT } else { TEXT });
        right -= 23.0;
    }
    let x = tile.right() + 12.0;
    text_at(ui, pos2(x, r.center().y - 20.0), name, bold(15.0), color, right - x);
    text_at(ui, pos2(x, r.center().y + 1.0), sub, regular(13.0), ON_HEADER_MUTED, right - x);
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    resp.clicked()
}

/// Trois petites barres animées : cet appareil joue. `at` : leur coin en bas à gauche.
fn bars(ui: &Ui, at: egui::Pos2, color: Color32) {
    let t = ui.input(|i| i.time) as f32;
    for (i, speed) in [3.5_f32, 5.2, 4.2].into_iter().enumerate() {
        let h = 12.0 * (0.675 + 0.325 * (t * speed + i as f32).sin());
        let x = at.x + i as f32 * 5.0;
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, at.y - h), pos2(x + 3.0, at.y)), CornerRadius::same(1), color);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
}
