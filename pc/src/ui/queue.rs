//! La file d'attente du panneau « En cours » : cliquer pour lire, glisser pour déplacer, retirer.

use super::app::App;
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use egui::{CornerRadius, CursorIcon, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

const ROW: f32 = 52.0;

impl App {
    /// `up_next` : les titres à venir, avec leur position dans l'ordre de lecture.
    pub fn queue_list(&mut self, ui: &mut Ui, up_next: &[(usize, Track)]) {
        let by = self.party.added_by();
        let (mut jump, mut remove, mut moved) = (None, None, None);
        egui::ScrollArea::vertical().id_salt("queue").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let top = ui.cursor().top();
            let shown = up_next.len().min(200);
            for (pos, t) in up_next.iter().take(shown) {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                let resp = ui.interact(r, egui::Id::new(("queue_row", *pos, &t.id)), Sense::click_and_drag());
                let dragged = self.queue_drag.as_ref().is_some_and(|(p, id)| p == pos && *id == t.id);
                if !ui.is_rect_visible(r) && !dragged {
                    continue;
                }
                // Le bouton passe devant la ligne : elle n'est alors plus « survolée ».
                let over = self.queue_drag.is_none() && ui.rect_contains_pointer(r);
                if over || dragged {
                    ui.painter().rect_filled(r, CornerRadius::same(12), if dragged { SURFACE2 } else { SURFACE });
                }
                let art = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(40.0, 40.0));
                artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), 8.0, false, ph::MUSIC_NOTES);
                let x = art.right() + 10.0;
                let tw = r.width() - 104.0;
                text_at(ui, pos2(x, r.top() + 8.0), &t.title, bold(13.0), TEXT, tw);
                match by.get(&t.id) {
                    Some(name) => {
                        let n = text_at(ui, pos2(x, r.top() + 27.0), &format!("Ajouté par {name}"), regular(12.0), ACCENT, tw);
                        let left = tw - n.width();
                        if left > 40.0 {
                            text_at(ui, pos2(n.right(), r.top() + 27.0), &format!(" · {}", t.artist), regular(12.0), MUTED, left);
                        }
                    }
                    None => {
                        text_at(ui, pos2(x, r.top() + 27.0), &t.artist, regular(12.0), MUTED, tw);
                    }
                };
                if over {
                    let b = Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), vec2(32.0, 32.0));
                    let br = ui.interact(b, resp.id.with("remove"), Sense::click());
                    if br.hovered() {
                        ui.painter().circle_filled(b.center(), 16.0, SURFACE2);
                    }
                    icon_char(ui, b.center(), ph::X, 14.0, TEXT, false);
                    if br.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Retirer de la file").clicked() {
                        remove = Some((*pos, t.id.clone()));
                    }
                } else if let Some(d) = t.duration {
                    let g = galley(ui, &format_secs(d), regular(12.0), MUTED, 60.0);
                    ui.painter().galley(pos2(r.right() - 8.0 - g.size().x, r.center().y - g.size().y / 2.0), g, MUTED);
                }
                if resp.clicked() {
                    jump = Some(*pos);
                }
                if resp.drag_started() {
                    self.queue_drag = Some((*pos, t.id.clone()));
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
            let Some((from, id)) = self.queue_drag.clone() else { return };
            let (pointer, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
            let Some(p) = pointer.filter(|_| shown > 0) else {
                self.queue_drag = None;
                return;
            };
            // Trait à l'endroit où le titre sera posé.
            let gap = ((p.y - top) / ROW).round().clamp(0.0, shown as f32) as usize;
            if down {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let y = top + gap as f32 * ROW;
                let w = ui.min_rect();
                ui.painter().line_segment([pos2(w.left() + 6.0, y), pos2(w.right() - 6.0, y)], egui::Stroke::new(3.0, ACCENT));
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
        });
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
