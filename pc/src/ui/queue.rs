//! La file d'attente du panneau « En cours » : cliquer pour lire, glisser pour déplacer, retirer.

use super::app::App;
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use crate::reco::cuts::{self, Cuts};
use egui::{CornerRadius, CursorIcon, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use serde_json::json;
use std::collections::HashMap;

impl App {
    /// `up_next` : les titres à venir, avec leur position dans l'ordre de lecture.
    pub fn queue_list(&mut self, ui: &mut Ui, up_next: &[(usize, Track)]) {
        egui::ScrollArea::vertical().id_salt("queue").auto_shrink([false, false]).show(ui, |ui| self.queue_rows(ui, up_next, false));
    }

    /// Style du titre en cours, demandé au serveur s'il n'est pas encore connu.
    pub fn style_of(&self, t: &Track) -> Option<String> {
        self.want_styles(std::slice::from_ref(t));
        cuts::style(t)
    }

    /// Demande au serveur les styles pas encore connus de ces titres, pour les montrer.
    pub fn want_styles(&self, tracks: &[Track]) {
        if cuts::shown() && cuts::unknown(tracks) {
            self.learn_styles(tracks.to_vec());
        }
    }

    fn learn_styles(&self, tracks: Vec<Track>) {
        let (api, ctx) = (self.api.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            cuts::learn(&api, &tracks);
            ctx.request_repaint();
        });
    }

    /// Titres à venir qui seront sautés, par position : « Sauté · Hard techno ». Une soirée joue tout.
    pub fn queue_cuts(&self, up_next: &[(usize, Track)]) -> HashMap<usize, String> {
        let cuts = Cuts::now();
        if cuts.is_empty() || crate::party::active() || self.devices.shown().is_some_and(|d| d.party.is_some()) {
            return HashMap::new();
        }
        let ahead: Vec<Track> = up_next.iter().take(60).map(|(_, t)| t.clone()).collect();
        if cuts::unknown(&ahead) {
            self.learn_styles(ahead);
        }
        self.player.with_queue(|q| up_next.iter().filter_map(|(p, _)| Some((*p, format!("Sauté · {}", q.cut_by(*p, &cuts)?)))).collect())
    }

    /// `page` : lignes larges de la page Soirée, où les suggestions ont leur propre titre.
    pub fn queue_rows(&mut self, ui: &mut Ui, up_next: &[(usize, Track)], page: bool) {
        // La soirée peut jouer sur un autre de tes appareils : on lui envoie alors les changements.
        let (v, remote) = self.party_view();
        let remote = remote.filter(|d| page || self.devices.shown().is_some_and(|s| s.id == d.id));
        let by = v.added;
        let split = self.first_auto(up_next, remote.as_ref());
        let cuts = self.queue_cuts(up_next);
        let (mut jump, mut remove, mut moved) = (None, None, None);
        ui.spacing_mut().item_spacing.y = 0.0;
        let shown = up_next.len().min(200);
        let mut rows: Vec<Rect> = Vec::with_capacity(shown);
        for (n, (pos, t)) in up_next.iter().take(shown).enumerate() {
            if page && n == split {
                self.suggestions_title(ui);
            }
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), if page { 56.0 } else { 52.0 }), Sense::hover());
            rows.push(r);
            let resp = ui.interact(r, egui::Id::new(("queue_row", *pos, &t.id)), Sense::click_and_drag());
            let dragged = self.queue_drag.as_ref().is_some_and(|(p, id)| p == pos && *id == t.id);
            if !ui.is_rect_visible(r) && !dragged {
                continue;
            }
            // Le bouton passe devant la ligne : elle n'est alors plus « survolée ».
            let over = self.queue_drag.is_none() && ui.rect_contains_pointer(r);
            if over || dragged {
                ui.painter().rect_filled(r, CornerRadius::same(14), if dragged { SURFACE2 } else { SURFACE });
            }
            let mid = r.center().y;
            let mut x = r.left() + 6.0;
            if page {
                icon_char(ui, pos2(x + 9.0, mid), ph::DOTS_SIX_VERTICAL, 18.0, MUTED, false);
                x += 24.0;
            }
            let size = if page { 42.0 } else { 40.0 };
            let art = Rect::from_min_size(pos2(x, mid - size / 2.0), vec2(size, size));
            artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), 10.0, false, ph::MUSIC_NOTES);
            let x = art.right() + if page { 12.0 } else { 10.0 };
            let who = by.get(&t.id);
            // Colonnes de droite : qui l'a choisi, durée, retirer.
            let who_w = if page && who.is_some() { 124.0 } else { 0.0 };
            let right = r.right() - if page { 46.0 } else { 8.0 };
            let tw = right - 44.0 - who_w - x;
            let (title, sub) = if page { (14.0, 13.0) } else { (13.0, 12.0) };
            let cut = cuts.get(pos);
            text_at(ui, pos2(x, mid - 19.0), &t.title, bold(title), if cut.is_some() { MUTED } else { TEXT }, tw);
            let mut sx = x;
            if let (Some((_, name)), false) = (who, page) {
                sx = text_at(ui, pos2(x, mid + 1.0), &format!("{name} · "), bold(sub), ACCENT, tw - 40.0).right();
            }
            text_at(ui, pos2(sx, mid + 1.0), cut.unwrap_or(&t.artist), regular(sub), MUTED, x + tw - sx);
            if let (Some((guest, name)), true) = (who, page) {
                let face = Rect::from_min_size(pos2(right - 44.0 - who_w + 8.0, mid - 12.0), vec2(24.0, 24.0));
                avatar_at(ui, &self.images, face, None, guest, name);
                let g = galley(ui, name, bold(13.0), ON_HEADER_MUTED, who_w - 44.0);
                ui.painter().galley(pos2(face.right() + 8.0, mid - g.size().y / 2.0), g, ON_HEADER_MUTED);
            }
            if page || !over {
                if let Some(d) = t.duration {
                    let g = galley(ui, &format_secs(d), regular(sub), MUTED, 60.0);
                    ui.painter().galley(pos2(right - g.size().x, mid - g.size().y / 2.0), g, MUTED);
                }
            }
            if page || over {
                let b = Rect::from_center_size(pos2(r.right() - 22.0, mid), vec2(36.0, 36.0));
                let br = ui.interact(b, resp.id.with("remove"), Sense::click());
                if br.hovered() {
                    ui.painter().rect_filled(b, CornerRadius::same(12), SURFACE2);
                }
                icon_char(ui, b.center(), ph::X, 14.0, if br.hovered() { TEXT } else { MUTED }, false);
                if br.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Retirer de la file").clicked() {
                    remove = Some((*pos, t.id.clone()));
                }
            }
            // En soirée, un clic de travers ne doit pas faire sauter les titres des invités.
            if if page { resp.double_clicked() } else { resp.clicked() } {
                jump = Some(*pos);
            }
            if resp.drag_started() {
                self.queue_drag = Some((*pos, t.id.clone()));
            }
            if page {
                resp.clone().on_hover_cursor(CursorIcon::Grab);
            }
            resp.context_menu(|ui| {
                if ui.button("Lire maintenant").clicked() {
                    jump = Some(*pos);
                    ui.close();
                }
                if *pos != up_next[0].0 && ui.button("Lire juste après").clicked() {
                    moved = Some((*pos, up_next[0].0, t.id.clone()));
                    ui.close();
                }
                if ui.button("Retirer de la file").clicked() {
                    remove = Some((*pos, t.id.clone()));
                    ui.close();
                }
            });
        }
        if page && split >= shown {
            self.suggestions_title(ui);
        }
        if let Some((from, id)) = self.queue_drag.clone() {
            let (pointer, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
            match pointer.filter(|_| shown > 0) {
                None => self.queue_drag = None,
                Some(p) => {
                    // Trait à l'endroit où le titre sera posé.
                    let gap = rows.iter().filter(|r| r.center().y < p.y).count();
                    if down {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let y = if gap == 0 { rows[0].top() } else { rows[gap - 1].bottom() };
                        ui.painter().line_segment([pos2(rows[0].left() + 6.0, y), pos2(rows[0].right() - 6.0, y)], egui::Stroke::new(3.0, ACCENT));
                        // La liste défile quand on approche d'un bord.
                        let clip = ui.clip_rect();
                        let push = if p.y < clip.top() + 30.0 { 6.0 } else if p.y > clip.bottom() - 30.0 { -6.0 } else { 0.0 };
                        if push != 0.0 {
                            ui.scroll_with_delta(vec2(0.0, push));
                            ui.ctx().request_repaint();
                        }
                    } else {
                        self.queue_drag = None;
                        let first = up_next[0].0;
                        // Une fois le titre retiré de sa place, tout ce qui le suit remonte d'un cran.
                        let to = first + gap - usize::from(first + gap > from);
                        if to != from {
                            moved = Some((from, to, id));
                        }
                    }
                }
            }
        }
        if let Some(d) = remote {
            let id = |p: usize| up_next.iter().find(|(n, _)| *n == p).map(|(_, t)| t.id.clone());
            if let Some(id) = jump.and_then(id) {
                self.devices.send_party(&d, json!({ "action": "party_jump", "id": id }));
            } else if let Some((_, id)) = remove {
                self.devices.send_party(&d, json!({ "action": "party_remove", "id": id }));
            } else if let Some((from, to, t)) = moved {
                // Celui qui le suivra une fois posé.
                let before = id(to + usize::from(to > from));
                self.devices.send_party(&d, json!({ "action": "party_move", "id": t, "before": before }));
            }
            return;
        }
        if let Some(p) = jump {
            self.player.jump_to(p);
        }
        let ok = match (&remove, &moved) {
            (Some((p, id)), _) => self.player.remove_from_queue(*p, id),
            (_, Some((from, to, id))) => self.player.move_in_queue(*from, *to, id),
            _ => true,
        };
        if !ok {
            self.toast("Trop tard : ce titre est déjà en train d'arriver");
        }
    }
}
