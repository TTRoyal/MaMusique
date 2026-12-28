//! Paroles du titre en cours, à la place de la pochette dans le lecteur plein écran.

use super::app::App;
use super::load::Load;
use super::theme::*;
use super::widgets::*;
use crate::api::lyrics::{self, Lyrics};
use crate::api::models::Track;
use crate::api::released;
use egui::{Align, Color32, CornerRadius, CursorIcon, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

/// Temps laissé à la lecture après un défilement à la main (s).
const HANDS_OFF: f64 = 4.0;
/// La ligne s'allume un peu avant d'être chantée (s).
const LEAD: f64 = 0.2;

/// « 2014 » ou « 12 déc. 2026 », rien pour une date vide.
pub fn date_text(date: &str) -> Option<String> {
    (!date.is_empty()).then(|| released::out_text(date, chrono::Datelike::year(&chrono::Local::now())))
}

impl App {
    pub fn set_show_lyrics(&mut self, on: bool) {
        self.show_lyrics = on;
        crate::store::settings().set("show_lyrics", on);
    }

    /// Le titre a des paroles à montrer. Faux tant qu'on ne sait pas ; vrai si la recherche
    /// a échoué (réseau), pour pouvoir réessayer.
    pub fn has_lyrics(&mut self, t: &Track) -> bool {
        !t.is_on_air() && self.lyrics_of(t).get().is_some_and(|r| !matches!(r.as_ref(), Ok(Lyrics::NotFound | Lyrics::Instrumental)))
    }

    /// « 2011 », ou rien tant que la date n'est pas connue. Demandée une seule fois.
    pub fn released_text(&mut self, t: &Track) -> Option<String> {
        if t.is_on_air() {
            return None;
        }
        if let Some(date) = released::known(&t.id) {
            return date_text(&date);
        }
        if !self.released.contains_key(&t.id) {
            if self.released.len() >= 200 {
                self.released.clear();
            }
            let (http, track) = (self.api.http.clone(), t.clone());
            self.released.insert(t.id.clone(), Load::spawn(&self.ctx, move || released::fetch(&http, &track)));
        }
        let date = self.released[&t.id].get()?.as_ref().as_ref().ok()?.clone()?;
        date_text(&date)
    }

    /// Paroles du titre, demandées une seule fois.
    fn lyrics_of(&mut self, t: &Track) -> Load<Lyrics> {
        if let Some(l) = self.lyrics.get(&t.id) {
            return l.clone();
        }
        if self.lyrics.len() >= 50 {
            self.lyrics.clear();
        }
        let (http, track) = (self.api.http.clone(), t.clone());
        let l = Load::spawn(&self.ctx, move || lyrics::fetch(&http, &track));
        self.lyrics.insert(t.id.clone(), l.clone());
        l
    }

    /// Bouton « Paroles » du lecteur plein écran (allumé quand elles sont affichées).
    /// `show` : de 0 (titre sans paroles) à 1.
    pub fn lyrics_button(&mut self, ui: &mut Ui, rect: Rect, accent: Color32, show: f32) {
        if show <= 0.0 {
            return;
        }
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        ui.multiply_opacity(show);
        let ui = &mut ui;
        let on = self.show_lyrics;
        let r = ui.interact(rect, egui::Id::new("fp_lyrics"), if show < 1.0 { Sense::hover() } else { Sense::click() });
        let bg = if on { accent } else { Color32::from_white_alpha(if r.hovered() { 40 } else { 22 }) };
        ui.painter().rect_filled(rect, CornerRadius::same(16), bg);
        let fg = if on { ON_ACCENT } else { TEXT };
        icon_char(ui, pos2(rect.left() + 24.0, rect.center().y), ph::MICROPHONE_STAGE, 20.0, fg, false);
        let g = galley(ui, "Paroles", bold(14.0), fg, 80.0);
        ui.painter().galley(pos2(rect.left() + 42.0, rect.center().y - g.size().y / 2.0), g, fg);
        r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, "Paroles"));
        if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if on { "Revenir à la pochette" } else { "Afficher les paroles" }).clicked() {
            self.set_show_lyrics(!on);
        }
    }

    pub fn lyrics_view(&mut self, ui: &mut Ui, rect: Rect, t: &Track) {
        if !self.has_lyrics(t) {
            return;
        }
        let load = self.lyrics_of(t);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(Align::Min)));
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        let ui = &mut ui;
        let Some(res) = load.get() else { return };
        match res.as_ref() {
            Ok(Lyrics::Synced(lines)) => self.synced_lines(ui, rect, t, lines),
            Ok(Lyrics::Plain(lines)) => {
                egui::ScrollArea::vertical().id_salt(("lyrics", &t.id)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for l in lines {
                        let g = wrapped(ui, l, bold(19.0), TEXT, rect.width() - 20.0, 20);
                        let (r, _) = ui.allocate_exact_size(vec2(rect.width() - 20.0, g.size().y), Sense::hover());
                        ui.painter().galley(r.min, g, TEXT);
                    }
                });
            }
            // La pochette reste affichée (voir has_lyrics).
            Ok(Lyrics::Instrumental | Lyrics::NotFound) => {}
            Err(e) => {
                message(ui, rect, ph::WARNING_CIRCLE, e);
                let b = Rect::from_center_size(rect.center() + vec2(0.0, 62.0), vec2(140.0, 44.0));
                let again = ui.scope_builder(egui::UiBuilder::new().max_rect(b), |ui| pill_button(ui, "Réessayer", 140.0, true, true)).inner;
                if again.clicked() {
                    self.lyrics.remove(&t.id);
                }
            }
        }
    }

    /// Lignes qui suivent la musique ; un clic sur une ligne y va.
    fn synced_lines(&mut self, ui: &mut Ui, rect: Rect, t: &Track, lines: &[(f64, String)]) {
        let pl = self.player.clone();
        let pos = pl.position() + LEAD;
        let cur = lyrics::line_at(lines, pos);
        let now = ui.input(|i| i.time);
        // Prochaine ligne : on redessine pile à ce moment.
        if pl.is_playing() {
            if let Some((at, _)) = lines.get(cur.map_or(0, |c| c + 1)) {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((at - pos).clamp(0.02, 1.0)));
            }
        }
        let id = egui::Id::new("lyrics_follow");
        // (titre, ligne déjà centrée, dernier défilement à la main)
        let (mut song, mut shown, mut hand) = ui.data(|d| d.get_temp::<(String, Option<usize>, f64)>(id)).unwrap_or_default();
        let opened = song != t.id;
        if opened {
            (song, shown, hand) = (t.id.clone(), None, f64::NEG_INFINITY);
        }
        if ui.rect_contains_pointer(rect) && ui.input(|i| i.smooth_scroll_delta().y != 0.0) {
            hand = now;
        }
        let free = now - hand < HANDS_OFF;
        if free {
            // Au retour, on recentre même si la ligne n'a pas changé.
            shown = None;
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((HANDS_OFF - (now - hand)).max(0.02)));
        }
        let half = rect.height() / 2.0;
        let w = rect.width() - 20.0;
        egui::ScrollArea::vertical().id_salt(("lyrics", &t.id)).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(half - 30.0);
            for (i, (at, text)) in lines.iter().enumerate() {
                let text = if text.is_empty() { ph::MUSIC_NOTES } else { text.as_str() };
                let g = wrapped(ui, text, extrabold(26.0), Color32::PLACEHOLDER, w, 6);
                let (r, resp) = ui.allocate_exact_size(vec2(w, g.size().y + 18.0), Sense::click());
                if cur == Some(i) && shown != cur && !free {
                    let anim = if opened { egui::style::ScrollAnimation::none() } else { egui::style::ScrollAnimation::duration(0.35) };
                    ui.scroll_to_rect_animation(r, Some(Align::Center), anim);
                    shown = cur;
                }
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let lit = ui.ctx().animate_bool_with_time(resp.id.with("lit"), cur == Some(i), 0.25);
                // Les lignes s'effacent vers le haut et le bas.
                let edge = ((r.top() - rect.top()).min(rect.bottom() - r.bottom()) / 70.0 + 0.35).clamp(0.0, 1.0);
                let rest = if resp.hovered() { 0.8 } else { 0.45 };
                let c = TEXT.gamma_multiply((rest + (1.0 - rest) * lit) * edge);
                ui.painter().galley(pos2(r.left(), r.top() + 9.0), g, c);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    pl.seek(*at);
                    hand = f64::NEG_INFINITY;
                }
            }
            ui.add_space(half - 30.0);
        });
        ui.data_mut(|d| d.insert_temp(id, (song, shown, hand)));
    }
}

fn message(ui: &Ui, rect: Rect, icon: &str, text: &str) {
    icon_char(ui, rect.center() - vec2(0.0, 34.0), icon, 40.0, ON_HEADER_MUTED, false);
    let g = wrapped(ui, text, semibold(16.0), ON_HEADER_MUTED, rect.width() - 40.0, 3);
    ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, rect.center().y + 4.0), g, ON_HEADER_MUTED);
}
