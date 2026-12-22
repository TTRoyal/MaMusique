//! Lecture partagée : le choix de l'appareil d'où sort le son.

use super::app::App;
use super::theme::*;
use super::widgets::*;
use egui::{CornerRadius, RichText, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

impl App {
    /// Bleu quand le son sort d'un autre appareil.
    pub fn devices_button(&mut self, ui: &mut Ui) {
        let from = self.devices.shown().filter(|d| d.reachable()).map(|d| d.name);
        let tip = from.as_ref().map_or("Tes appareils".to_string(), |n| format!("Le son sort de {n}"));
        if icon_button(ui, ph::DEVICES, 32.0, 18.0, None, if from.is_some() { self.play_accent } else { TEXT }, false).on_hover_text(tip).clicked() {
            self.devices_open = true;
        }
    }

    pub fn devices_dialog(&mut self, ctx: &egui::Context) {
        if !self.devices_open {
            return;
        }
        let list = self.devices.list();
        let from = self.devices.shown().filter(|d| d.reachable());
        let any = self.player.current().is_some();
        // La soirée d'un autre appareil ne se reprend que d'ici.
        let party_away = self.devices.party().is_some();
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("devices")).frame(card_frame(SURFACE, 24, 24)).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new("D'où sort le son ?").font(extrabold(20.0)));
            ui.label(RichText::new("La musique et la file sont les mêmes partout.").font(regular(14.0)).color(MUTED));
            ui.add_space(8.0);
            let sub = |active| if active { "Le son sort d'ici" } else { "Mettre le son ici" };
            if device_row(ui, ph::DESKTOP, "Cet ordinateur", sub(from.is_none()), from.is_none(), any) {
                if let Some(d) = &from {
                    self.devices.take(d);
                }
                close = true;
            }
            for d in &list {
                let active = from.as_ref().is_some_and(|f| f.id == d.id);
                let sub = match (d.online, active) {
                    (false, _) => "Hors ligne",
                    (_, true) => "Le son sort d'ici",
                    _ => "Mettre le son ici",
                };
                if device_row(ui, if d.phone { ph::DEVICE_MOBILE } else { ph::DESKTOP }, &d.name, sub, active, d.online && any && !party_away) {
                    if !active {
                        self.devices.give(d);
                    }
                    close = true;
                }
            }
            if let Some(e) = self.devices.error() {
                ui.label(RichText::new(e).font(regular(13.0)).color(DANGER));
            } else if list.is_empty() {
                ui.label(RichText::new("Ouvre MaMusique sur ton téléphone, avec le même compte SB'Music : il apparaîtra ici.").font(regular(14.0)).color(MUTED));
            }
            ui.add_space(8.0);
            if pill_button(ui, "Fermer", ui.available_width(), false, true).clicked() {
                close = true;
            }
        });
        if close || modal.should_close() {
            self.devices_open = false;
        }
    }
}

/// Ligne d'un appareil ; vrai si on l'a choisie.
fn device_row(ui: &mut Ui, icon: &str, name: &str, sub: &str, active: bool, enabled: bool) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
    let resp = ui.interact(r, ui.id().with(("device", r.top() as i32)), if enabled { Sense::click() } else { Sense::hover() });
    if active || (enabled && resp.hovered()) {
        ui.painter().rect_filled(r, CornerRadius::same(16), if active { HEADER } else { SURFACE2.gamma_multiply(0.5) });
    }
    let color = if active { ACCENT } else if enabled { TEXT } else { MUTED };
    icon_char(ui, r.left_center() + vec2(26.0, 0.0), icon, 22.0, color, false);
    let tw = r.width() - 70.0;
    text_at(ui, pos2(r.left() + 52.0, r.top() + 10.0), name, bold(15.0), color, tw);
    text_at(ui, pos2(r.left() + 52.0, r.top() + 32.0), sub, regular(13.0), MUTED, tw);
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    resp.clicked()
}
