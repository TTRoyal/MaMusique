//! Compteur discret des requêtes SB'Music, version Bêta seulement. Même règle que quota-ui.js (web)
//! et QuotaBadge.kt (Android).

use super::theme::*;
use super::widgets::*;
use crate::api::quota::{KEPT, LIMIT};
use crate::config::{Channel, built_channel};
use egui::{Color32, CornerRadius, Rect, Sense, Ui, pos2, vec2};
use std::time::Duration;

const AMBER: Color32 = Color32::from_rgb(0xE9, 0xB4, 0x4C);
const CORAL: Color32 = Color32::from_rgb(0xFF, 0x9A, 0x8A);

fn available() -> bool {
    built_channel() == Channel::Dev || cfg!(debug_assertions)
}

pub fn shown() -> bool {
    available() && crate::store::settings().get_bool("show_quota").unwrap_or(true)
}

/// Ce que le compteur affiche : ambre quand les pages attendent, corail quand SB'Music a refusé une requête.
pub struct Look {
    text: String,
    title: String,
    part: f32,
    ink: Color32,
    ring: Color32,
    active: bool,
}

impl Look {
    pub fn of((count, pause): (usize, Duration)) -> Look {
        if !pause.is_zero() {
            let text = format!("Pause {} s", pause.as_secs_f32().ceil() as u32);
            return Look { text, title: "SB'Music demande une pause".into(), part: 1.0, ink: CORAL, ring: CORAL, active: true };
        }
        let (ink, ring) = if count >= LIMIT - KEPT { (AMBER, AMBER) } else { (MUTED, ACCENT) };
        Look {
            text: format!("{count}/{LIMIT}"),
            title: format!("{count} requête{} sur {LIMIT}", if count > 1 { "s" } else { "" }),
            part: (count as f32 / LIMIT as f32).min(1.0),
            ink,
            ring,
            active: count > 0,
        }
    }

    pub fn width(&self, ui: &Ui) -> f32 {
        galley(ui, &self.text, bold(12.0), self.ink, 200.0).size().x + 39.0
    }
}

pub fn badge(ui: &mut Ui, look: &Look) {
    let g = galley(ui, &look.text, bold(12.0), look.ink, 200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(look.width(ui), 28.0), Sense::click());
    ui.painter().rect_filled(rect, CornerRadius::same(14), if resp.hovered() { SURFACE2 } else { SURFACE });
    let c = pos2(rect.left() + 15.0, rect.center().y);
    ui.painter().circle_stroke(c, 5.7, egui::Stroke::new(2.4, TRACK));
    if look.part > 0.0 {
        let n = (look.part * 40.0).ceil() as usize;
        let arc = (0..=n)
            .map(|i| {
                let a = std::f32::consts::TAU * (look.part * i as f32 / n as f32 - 0.25);
                c + 5.7 * vec2(a.cos(), a.sin())
            })
            .collect();
        ui.painter().add(egui::Shape::line(arc, egui::Stroke::new(2.4, look.ring)));
    }
    ui.painter().galley(pos2(rect.left() + 28.0, rect.center().y - g.size().y / 2.0), g, look.ink);
    // Le compte redescend tout seul : on redessine tant qu'il n'est pas à zéro.
    if look.active {
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    egui::Popup::menu(&resp).layout(egui::Layout::top_down(egui::Align::LEFT)).show(|ui| {
        ui.set_width(264.0);
        ui.label(egui::RichText::new(&look.title).font(bold(14.0)));
        let (bar, _) = ui.allocate_exact_size(vec2(264.0, 16.0), Sense::hover());
        let line = Rect::from_center_size(bar.center(), vec2(264.0, 8.0));
        ui.painter().rect_filled(line, CornerRadius::same(4), TRACK);
        ui.painter().rect_filled(line.with_max_x(line.left() + 264.0 * look.part), CornerRadius::same(4), look.ring);
        let mark = line.left() + 264.0 * (LIMIT - KEPT) as f32 / LIMIT as f32;
        ui.painter().vline(mark, bar.y_range().shrink(1.0), egui::Stroke::new(2.0, TEXT));
        let note = |s: String| egui::Label::new(egui::RichText::new(s).color(MUTED).font(regular(12.0))).wrap();
        ui.add(note(format!("Les pages s'arrêtent au repère, à {}. Les {KEPT} dernières requêtes sont gardées pour la musique.", LIMIT - KEPT)));
        ui.add(note("Compté sur cet appareil, sur les 30 dernières secondes.".into()));
    });
}

/// La case des réglages.
pub fn setting(ui: &mut Ui) {
    if !available() {
        return;
    }
    ui.add_space(12.0);
    ui.label(egui::RichText::new("Requêtes SB'Music").font(bold(14.0)));
    let mut on = shown();
    if ui.checkbox(&mut on, "Afficher le compteur de requêtes").changed() {
        crate::store::settings().set("show_quota", on);
    }
    let note = "40 requêtes possibles toutes les 30 secondes. Ce réglage n'existe que dans la version Bêta.";
    ui.label(egui::RichText::new(note).color(MUTED).font(regular(12.0)));
}
