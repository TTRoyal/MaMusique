//! La lune du lecteur : choisir quand la musique s'arrête, et voir le temps qui reste.

use super::app::App;
use super::theme::*;
use super::widgets::*;
use crate::player::sleep::{CHOICES, Sleep};
use egui::{Color32, CornerRadius, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as ph;

/// Place de la lune, avec le temps qui reste s'il y a un minuteur.
const TEXT_GAP: f32 = 4.0;

impl App {
    /// `side` : hauteur du bouton ; `label` : assez de place pour écrire le temps qui reste.
    pub fn sleep_size(&self, ui: &Ui, side: f32, label: bool) -> Vec2 {
        match self.player.sleep().filter(|_| label) {
            Some(s) => vec2(side + TEXT_GAP + galley(ui, &s.short(), bold(12.0), TEXT, 100.0).size().x + 4.0, side),
            None => vec2(side, side),
        }
    }

    pub fn sleep_button(&mut self, ui: &mut Ui, rect: Rect, icon: f32, accent: Color32, label: bool) {
        let Some(t) = self.player.current() else { return };
        let now = self.player.sleep();
        let what = if t.is_podcast() { "de l'épisode" } else { "du titre" };
        let status = |s: Sleep| match s {
            Sleep::End => format!("La musique s'arrête à la fin {what}."),
            _ => format!("La musique s'arrête dans {}.", s.short()),
        };
        let r = ui.interact(rect, ui.id().with(("sleep", ui.layer_id())), Sense::click());
        let tip = now.map_or("Minuteur de sommeil".to_string(), status);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &tip));
        if r.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(16), Color32::from_white_alpha(if rect.height() > 40.0 { 28 } else { 16 }));
        }
        let color = if now.is_some() { accent } else { TEXT };
        let center = pos2(rect.left() + rect.height() / 2.0, rect.center().y);
        icon_char(ui, center, ph::MOON, icon, color, false);
        if let Some(s) = now.filter(|_| label) {
            let g = galley(ui, &s.short(), bold(12.0), color, 100.0);
            ui.painter().galley(pos2(center.x + icon / 2.0 + TEXT_GAP, rect.center().y - g.size().y / 2.0), g, color);
        }
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
        let mut pick = None;
        egui::Popup::menu(&r).show(|ui| {
            ui.label(RichText::new(now.map_or("Arrêter la musique dans".to_string(), status)).font(bold(14.0)));
            ui.separator();
            for m in CHOICES {
                let name = if m == 60 { "1 heure".to_string() } else { format!("{m} minutes") };
                if ui.button(format!("{}  {name}", ph::MOON)).clicked() {
                    pick = Some(Some(Sleep::after(m)));
                }
            }
            if !t.is_radio() {
                let glyph = if now == Some(Sleep::End) { ph::CHECK } else { ph::MUSIC_NOTES };
                if ui.button(format!("{glyph}  Fin {what}")).clicked() {
                    pick = Some(Some(Sleep::End));
                }
            }
            if now.is_some() && ui.button(format!("{}  Enlever le minuteur", ph::X)).clicked() {
                pick = Some(None);
            }
        });
        if let Some(s) = pick {
            self.player.set_sleep(s);
            self.toast(s.map_or("Minuteur enlevé".to_string(), status));
        }
    }
}
