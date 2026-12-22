//! Mode party : fenêtre avec le QR code des invités, et pastille « soirée en cours ».

use super::app::App;
use super::theme::*;
use super::widgets::*;
use crate::party::Phase;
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
            ui.set_width(400.0);
            let muted = |t: &str| RichText::new(t).font(regular(14.0)).color(MUTED);
            ui.label(RichText::new(if v.phase == Phase::On { "Soirée en cours" } else { "Mode party" }).font(extrabold(20.0)));
            if v.phase == Phase::On {
                ui.label(muted("Tes invités scannent ce code avec l'appareil photo de leur téléphone."));
                ui.add_space(8.0);
                self.party_code(ui, &v.url);
                ui.add_space(8.0);
                let status = if v.offline { "Connexion au serveur perdue, nouvel essai…".to_string() } else { format!("{} en ligne", guests_text(v.guests)) };
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(status).font(bold(14.0)).color(if v.offline { DANGER } else { TEXT }));
                    if ui.button(format!("{}  Copier le lien", ph::COPY)).clicked() {
                        ui.ctx().copy_text(v.url.clone());
                        self.toast("Lien copié");
                    }
                });
            } else {
                ui.label(muted("Partage un QR code : tes invités cherchent des titres et les ajoutent à ta file depuis leur téléphone, sans appli ni compte."));
                ui.add_space(4.0);
                ui.label(muted("Pendant la soirée, les écoutes ne comptent pas dans tes recommandations."));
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
