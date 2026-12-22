//! Lecture partagée : fenêtre « Tes appareils », et barre de lecture qui pilote l'autre appareil.

use super::app::App;
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use crate::devices::{Device, Playback};
use crate::player::Repeat;
use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ph;
use serde_json::json;

fn device_icon(d: &Device) -> &'static str {
    if d.phone { ph::DEVICE_MOBILE } else { ph::DESKTOP }
}

fn cover(app: &App, ui: &Ui, rect: Rect, t: &Track, radius: f32) {
    artwork_at(ui, &app.images, rect, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), radius, false, ph::MUSIC_NOTES);
}

/// Petit bouton pilule d'une ligne.
pub fn small_pill(ui: &mut Ui, text: &str, primary: bool) -> egui::Response {
    let (bg, fg) = if primary { (ACCENT, ON_ACCENT) } else { (SURFACE2, TEXT) };
    let g = galley(ui, text, bold(13.0), fg, 160.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 36.0), Sense::click());
    ui.painter().rect_filled(rect, CornerRadius::same(18), if resp.hovered() { mix(bg, Color32::WHITE, 0.1) } else { bg });
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    pub fn devices_button(&mut self, ui: &mut Ui, remote: bool) {
        if icon_button(ui, ph::DEVICES, 32.0, 18.0, None, if remote { ACCENT } else { TEXT }, false).on_hover_text("Tes appareils").clicked() {
            self.devices_open = true;
        }
    }

    /// Barre de lecture quand c'est l'autre appareil qui joue : ses boutons le pilotent.
    pub fn remote_bar(&mut self, ui: &mut Ui, rect: Rect, d: &Device, s: &Playback) {
        let Some(t) = &s.track else { return };
        let accent = self.play_accent;
        let devices = self.devices.clone();
        let send = |cmd| devices.send(&d.id, cmd);

        // Gauche : titre et appareil.
        let art = Rect::from_min_size(pos2(rect.left() + 20.0, rect.center().y - 28.0), vec2(56.0, 56.0));
        cover(self, ui, art, t, 12.0);
        let x = art.right() + 14.0;
        let tw = (rect.width() * 0.25 - 100.0).max(120.0);
        let r = text_at(ui, pos2(x, art.top()), &t.title, bold(14.0), TEXT, tw);
        let r = text_at(ui, pos2(x, r.bottom() + 1.0), &t.artist, regular(12.5), ON_HEADER_MUTED, tw);
        icon_char(ui, pos2(x + 7.0, r.bottom() + 10.0), device_icon(d), 14.0, accent, false);
        text_at(ui, pos2(x + 20.0, r.bottom() + 2.0), &format!("En écoute sur {}", d.name), bold(12.0), accent, tw - 20.0);

        // Centre : commandes et progression.
        let cw = (rect.width() * 0.42).clamp(360.0, 620.0);
        let center = Rect::from_center_size(rect.center(), vec2(cw, rect.height()));
        ui.scope_builder(UiBuilder::new().max_rect(center.shrink2(vec2(0.0, 10.0))), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - 236.0) / 2.0).max(0.0));
                ui.spacing_mut().item_spacing.x = 16.0;
                if icon_button(ui, ph::SHUFFLE, 32.0, 18.0, None, if s.shuffle { accent } else { TEXT }, false).on_hover_text("Aléatoire").clicked() {
                    send(json!({ "action": "shuffle", "value": !s.shuffle }));
                }
                if icon_button(ui, ph::SKIP_BACK, 32.0, 20.0, None, TEXT, true).clicked() {
                    send(json!({ "action": "previous" }));
                }
                let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(14), if resp.hovered() { mix(accent, Color32::WHITE, 0.12) } else { accent });
                icon_char(ui, r.center(), if s.playing { egui_phosphor::fill::PAUSE } else { egui_phosphor::fill::PLAY }, 20.0, ON_ACCENT, true);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    send(json!({ "action": if s.playing { "pause" } else { "play" } }));
                }
                if icon_button(ui, ph::SKIP_FORWARD, 32.0, 20.0, None, TEXT, true).clicked() {
                    send(json!({ "action": "next" }));
                }
                let (icon, color, next) = match s.repeat {
                    Repeat::Off => (ph::REPEAT, TEXT, "all"),
                    Repeat::All => (ph::REPEAT, accent, "one"),
                    Repeat::One => (ph::REPEAT_ONCE, accent, "off"),
                };
                if icon_button(ui, icon, 32.0, 18.0, None, color, false).on_hover_text("Répéter").clicked() {
                    send(json!({ "action": "repeat", "value": next }));
                }
            });
            ui.horizontal(|ui| {
                let (pos, dur, w) = (s.position(), s.duration(), ui.available_width());
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 16.0), Sense::hover());
                ui.painter().text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, format_secs(pos), regular(11.5), ON_HEADER_MUTED);
                let frac = if dur > 0.0 { (pos / dur) as f32 } else { 0.0 };
                if let Some(f) = seek_bar(ui, "remote_seek", frac, w - 104.0, self.bar_colors()) {
                    if dur > 0.0 {
                        send(json!({ "action": "seek", "position": f as f64 * dur }));
                    }
                }
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 16.0), Sense::hover());
                ui.painter().text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, format_secs(dur), regular(11.5), ON_HEADER_MUTED);
            });
        });

        // Droite : volume de l'autre appareil, liste des appareils, reprise ici.
        let right = Rect::from_min_max(pos2(center.right() + 8.0, rect.top()), pos2(rect.right() - 20.0, rect.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            // Envoyé quand on lâche le curseur : pas une commande par pixel.
            if let Some(v) = slider_bar(ui, "remote_vol", s.volume, 80.0, false, self.bar_colors()) {
                send(json!({ "action": "volume", "value": v }));
            }
            let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            icon_char(ui, r.center(), ph::SPEAKER_HIGH, 18.0, TEXT, false);
            self.devices_button(ui, true);
            if small_pill(ui, "Écouter ici", true).clicked() {
                self.devices.take(d);
            }
        });
    }

    /// Panneau de droite quand c'est l'autre appareil qui joue : son titre et la suite.
    pub fn remote_panel(&mut self, ui: &mut Ui, d: &Device, s: &Playback) {
        let Some(t) = &s.track else { return };
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, w + 58.0), Sense::hover());
        cover(self, ui, Rect::from_min_size(r.min, vec2(w, w)), t, 18.0);
        let title = text_at(ui, pos2(r.left(), r.top() + w + 12.0), &t.title, extrabold(18.0), TEXT, w);
        text_at(ui, pos2(r.left(), title.bottom() + 2.0), &t.artist, regular(13.0), ON_HEADER_MUTED, w);
        ui.add_space(12.0);
        label(ui, &format!("À suivre sur {}", d.name), bold(14.0), TEXT);
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("remote_queue").auto_shrink([false, false]).show(ui, |ui| {
            for t in s.queue.iter().skip(s.index + 1) {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
                let art = Rect::from_min_size(r.min + vec2(0.0, 6.0), vec2(40.0, 40.0));
                cover(self, ui, art, t, 8.0);
                let tw = r.width() - 52.0;
                text_at(ui, pos2(art.right() + 10.0, r.top() + 8.0), &t.title, bold(13.0), TEXT, tw);
                text_at(ui, pos2(art.right() + 10.0, r.top() + 27.0), &t.artist, regular(12.0), MUTED, tw);
            }
        });
    }

    pub fn devices_dialog(&mut self, ctx: &egui::Context) {
        if !self.devices_open {
            return;
        }
        let list = self.devices.list();
        let followed = self.devices.followed().map(|d| d.id);
        let here = self.player.current();
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("devices")).frame(card_frame(SURFACE, 24, 24)).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new("Tes appareils").font(extrabold(20.0)));
            ui.add_space(8.0);
            let what = |t: Option<&Track>| t.map_or("Rien en lecture".to_string(), |t| format!("{} · {}", t.title, t.artist));
            let sub = if self.player.is_playing() { what(here.as_ref()) } else { "Cet appareil".into() };
            if device_row(ui, ph::DESKTOP, "Ici", &sub, followed.is_none(), true, |_| {}) {
                self.devices.follow(None);
            }
            for d in &list {
                let track = d.state.as_ref().and_then(|s| s.track.as_ref());
                let sub = if !d.online {
                    format!("Hors ligne · {}", what(track))
                } else if d.playing() || track.is_none() {
                    what(track)
                } else {
                    format!("En pause · {}", what(track))
                };
                let picked = device_row(ui, device_icon(d), &d.name, &sub, followed.as_ref() == Some(&d.id), d.online && track.is_some(), |ui| {
                    if d.online && here.is_some() && !d.playing() && small_pill(ui, "Envoyer", false).on_hover_text("Continuer ta lecture sur cet appareil").clicked() {
                        self.devices.give(d);
                        close = true;
                    }
                    if track.is_some() && small_pill(ui, "Écouter ici", true).on_hover_text("Reprendre ici, au même endroit").clicked() {
                        self.devices.take(d);
                        close = true;
                    }
                });
                if picked && !close && !self.player.is_playing() {
                    self.devices.follow(Some(d.id.clone()));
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

/// Ligne d'un appareil ; vrai si on l'a choisie. `buttons` se place à droite.
fn device_row(ui: &mut Ui, icon: &str, name: &str, sub: &str, active: bool, enabled: bool, buttons: impl FnOnce(&mut Ui)) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
    let resp = ui.interact(r, ui.id().with(("device", r.top() as i32)), if enabled { Sense::click() } else { Sense::hover() });
    if active || (enabled && resp.hovered()) {
        ui.painter().rect_filled(r, CornerRadius::same(16), if active { HEADER } else { SURFACE2.gamma_multiply(0.5) });
    }
    let color = if active { ACCENT } else if enabled { TEXT } else { MUTED };
    icon_char(ui, r.left_center() + vec2(26.0, 0.0), icon, 22.0, color, false);
    let right = ui
        .scope_builder(UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.set_min_height(r.height());
            buttons(ui);
            ui.cursor().right()
        })
        .inner;
    let tw = (right - r.left() - 60.0).max(60.0);
    text_at(ui, pos2(r.left() + 52.0, r.top() + 10.0), name, bold(15.0), color, tw);
    text_at(ui, pos2(r.left() + 52.0, r.top() + 32.0), sub, regular(13.0), MUTED, tw);
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    resp.clicked()
}
