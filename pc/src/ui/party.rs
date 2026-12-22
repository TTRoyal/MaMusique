//! Mode party : fenêtre avec le QR code des invités, et pastille « soirée en cours ».

use super::app::App;
use super::theme::*;
use super::widgets::*;
use super::devices::small_pill;
use crate::party::{Phase, View};
use egui::{Color32, CornerRadius, Rect, RichText, Sense, Ui, vec2};
use egui_phosphor::regular as ph;

fn guests_text(n: u64) -> String {
    match n {
        0 => "Aucun invité".into(),
        1 => "1 invité".into(),
        n => format!("{n} invités"),
    }
}

/// QR code noir sur blanc, avec la marge de 4 modules qu'attendent les appareils photo.
fn qr_image(text: &str) -> Option<egui::ColorImage> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M).ok()?;
    let n = code.width();
    let side = n + 8;
    let mut pixels = vec![Color32::WHITE; side * side];
    for (i, c) in code.to_colors().into_iter().enumerate() {
        if c == qrcode::Color::Dark {
            pixels[(i / n + 4) * side + i % n + 4] = ON_ACCENT;
        }
    }
    Some(egui::ColorImage::new([side, side], pixels))
}

impl App {
    /// Place prise par la pastille dans la barre du haut (0 hors soirée).
    pub fn party_pill_width(&self, ui: &Ui) -> f32 {
        let v = self.party.view();
        if v.phase != Phase::On {
            return 0.0;
        }
        galley(ui, &guests_text(v.guests), bold(13.0), ACCENT, 200.0).size().x + 58.0
    }

    pub fn party_pill(&mut self, ui: &mut Ui, width: f32) {
        if width <= 0.0 {
            return;
        }
        let v = self.party.view();
        let (rect, resp) = ui.allocate_exact_size(vec2(width - 8.0, 40.0), Sense::click());
        ui.painter().rect_filled(rect, CornerRadius::same(20), if resp.hovered() { TRACK } else { SURFACE2 });
        icon_char(ui, rect.left_center() + vec2(22.0, 0.0), ph::QR_CODE, 18.0, ACCENT, false);
        let g = galley(ui, &guests_text(v.guests), bold(13.0), TEXT, 200.0);
        ui.painter().galley(rect.left_center() + vec2(36.0, -g.size().y / 2.0), g, TEXT);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Soirée en cours : afficher le QR code").clicked() {
            self.party_open = true;
        }
    }

    pub fn party_dialog(&mut self, ctx: &egui::Context) {
        if !self.party_open {
            return;
        }
        let v = self.party.view();
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("party")).frame(card_frame(SURFACE, 24, 24)).show(ctx, |ui| {
            let on = v.phase == Phase::On;
            ui.set_width(if on { 720.0 } else { 400.0 });
            let muted = |t: &str| RichText::new(t).font(regular(14.0)).color(MUTED);
            ui.label(RichText::new(if on { "Soirée en cours" } else { "Mode party" }).font(extrabold(20.0)));
            if on {
                ui.label(muted("Tes invités scannent ce code avec l'appareil photo de leur téléphone."));
                ui.add_space(10.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(280.0);
                        self.party_code(ui, &v.url);
                        ui.add_space(8.0);
                        ui.vertical_centered(|ui| {
                            if ui.button(format!("{}  Copier le lien", ph::COPY)).clicked() {
                                ui.ctx().copy_text(v.url.clone());
                                self.toast("Lien copié");
                            }
                        });
                    });
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        self.party_people(ui, &v);
                    });
                });
            } else {
                ui.label(muted("Partage un QR code : tes invités cherchent des titres et les ajoutent à ta file depuis leur téléphone, sans appli ni compte."));
                ui.add_space(4.0);
                ui.label(muted("La file démarre vide ; la tienne revient à la fin. Pendant la soirée, les écoutes ne comptent pas dans tes recommandations."));
            }
            ui.add_space(8.0);
            let mut control = v.control;
            if ui.checkbox(&mut control, "Les invités peuvent mettre en pause et changer de titre").changed() {
                self.party.set_control(control);
            }
            if let Some(e) = &v.error {
                ui.add_space(4.0);
                ui.label(RichText::new(e).font(regular(13.0)).color(DANGER));
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if pill_button(ui, "Fermer", 130.0, false, true).clicked() {
                    close = true;
                }
                let w = ui.available_width();
                match v.phase {
                    Phase::On => {
                        if pill_button(ui, "Terminer la soirée", w, true, true).clicked() {
                            self.party.stop();
                            self.toast("Soirée terminée");
                            close = true;
                        }
                    }
                    Phase::Starting => {
                        pill_button(ui, "Ouverture…", w, true, false);
                    }
                    Phase::Off => {
                        if pill_button(ui, "Lancer la soirée", w, true, true).clicked() {
                            self.party.start(self.user_name());
                        }
                    }
                }
            });
        });
        if close || modal.should_close() {
            self.party_open = false;
        }
    }

    /// Les invités, avec ce que l'hôte peut faire de chacun, et « Remplir ».
    fn party_people(&mut self, ui: &mut Ui, v: &View) {
        let (status, color) = if v.offline { ("Connexion au serveur perdue, nouvel essai…".to_string(), DANGER) } else { (guests_text(v.guests), TEXT) };
        label(ui, &status, bold(16.0), color);
        ui.add_space(6.0);
        let party = self.party.clone();
        egui::ScrollArea::vertical().id_salt("party_people").max_height(226.0).min_scrolled_height(226.0).auto_shrink([false, false]).show(ui, |ui| {
            if v.people.is_empty() {
                ui.label(RichText::new("Tes invités apparaîtront ici. Tu pourras limiter ou retirer chacun d'eux.").font(regular(14.0)).color(MUTED));
            }
            for p in &v.people {
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 48.0), Sense::hover());
                let face = Rect::from_center_size(row.left_center() + vec2(18.0, 0.0), vec2(36.0, 36.0));
                avatar_at(ui, &self.images, face, None, &p.id, &p.name);
                let x = face.right() + 12.0;
                let tw = row.right() - 88.0 - x;
                text_at(ui, egui::pos2(x, row.top() + 5.0), &p.name, bold(14.0), if p.blocked { MUTED } else { TEXT }, tw);
                let line = match (p.blocked, p.waiting) {
                    (true, _) => "Retiré de la soirée".to_string(),
                    (_, 0) => "Aucun titre en attente".to_string(),
                    (_, 1) => "1 titre en attente".to_string(),
                    (_, n) => format!("{n} titres en attente"),
                };
                text_at(ui, egui::pos2(x, row.top() + 25.0), &line, regular(12.5), MUTED, tw);
                let buttons = Rect::from_min_max(egui::pos2(row.right() - 84.0, row.top()), row.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if p.blocked {
                        if small_pill(ui, "Reprendre", false).clicked() {
                            party.set_guest(&p.id, None, Some(false));
                        }
                        return;
                    }
                    if icon_button(ui, ph::USER_MINUS, 36.0, 18.0, Some(SURFACE2), TEXT, false).on_hover_text("Retirer de la soirée, avec ses titres en attente").clicked() {
                        party.set_guest(&p.id, None, Some(true));
                    }
                    // Sans objet si aucun invité n'a la main.
                    if v.control {
                        let (bg, fg, tip) = if p.control {
                            (ACCENT, ON_ACCENT, "Peut mettre en pause et changer de titre. Clique pour ne lui laisser que les ajouts.")
                        } else {
                            (SURFACE2, MUTED, "Peut seulement ajouter des titres. Clique pour lui rendre la lecture.")
                        };
                        if icon_button(ui, ph::PLAY_PAUSE, 36.0, 18.0, Some(bg), fg, false).on_hover_text(tip).clicked() {
                            party.set_guest(&p.id, Some(!p.control), None);
                        }
                    }
                });
            }
        });
        ui.add_space(10.0);
        self.fill_button(ui);
    }

    /// « Remplir » : complète la file avec des suggestions de ton compte.
    pub fn fill_button(&mut self, ui: &mut Ui) {
        if self.party.view().filling {
            small_pill(ui, "Recherche de titres…", false);
        } else if small_pill(ui, "Remplir", false).on_hover_text("Ajoute 20 suggestions de ton compte, après les titres des invités").clicked() {
            self.party.fill();
        }
    }

    fn party_code(&mut self, ui: &mut Ui, url: &str) {
        if self.party_qr.as_ref().is_none_or(|(u, _)| u != url) {
            self.party_qr = qr_image(url).map(|img| (url.to_string(), ui.ctx().load_texture("party_qr", img, egui::TextureOptions::NEAREST)));
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 280.0), Sense::hover());
        if let Some((_, tex)) = &self.party_qr {
            let r = Rect::from_center_size(row.center(), vec2(280.0, 280.0));
            egui::Image::new((tex.id(), r.size())).corner_radius(CornerRadius::same(18)).paint_at(ui, r);
        }
    }
}
