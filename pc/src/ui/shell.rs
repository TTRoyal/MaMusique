//! Mise en page principale : barre latérale, contenu, panneau « En cours », barre de lecture.

use super::app::{App, NameDialog, Screen};
use super::theme::*;
use super::widgets::*;
use crate::api::models::*;
use crate::player::{Repeat, Status};
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ph;
use std::sync::Arc;

pub const GAP: f32 = 8.0;
/// Ce qu'affiche le lecteur quand il est vide.
const NOTHING_PLAYING: (&str, &str) = ("Rien en lecture", "Choisis un titre.");

impl App {
    pub fn shell(&mut self, ui: &mut Ui) {
        let full = ui.max_rect().shrink(GAP);
        let bar_h = 88.0;
        let bar = Rect::from_min_max(pos2(full.left(), full.bottom() - bar_h), full.max);
        let top = Rect::from_min_max(full.min, pos2(full.right(), bar.top() - GAP));
        let side_w = (full.width() * 0.19).clamp(240.0, 300.0);
        let side = Rect::from_min_max(top.min, pos2(top.left() + side_w, top.bottom()));
        // La page Soirée garde toujours son panneau : le QR code et les invités.
        let party = self.screen == Screen::Party;
        let queue_w = if party {
            (full.width() * 0.25).clamp(290.0, 360.0)
        } else if self.editor.is_some() {
            320.0
        } else if self.show_queue && full.width() > 1180.0 {
            300.0
        } else {
            0.0
        };
        let right = Rect::from_min_max(pos2(top.right() - queue_w, top.top()), top.max);
        let main = Rect::from_min_max(pos2(side.right() + GAP, top.top()), pos2(if queue_w > 0.0 { right.left() - GAP } else { top.right() }, top.bottom()));

        self.sidebar(ui, side);
        ui.painter().rect_filled(main, CornerRadius::same(24), BG);
        ui.scope_builder(UiBuilder::new().max_rect(main.shrink2(vec2(0.0, 0.0))), |ui| {
            ui.set_clip_rect(main);
            self.main_area(ui, main);
        });
        if party {
            self.party_panel(ui, right);
        } else if self.editor.is_some() && queue_w > 0.0 {
            // Ouvert pendant cette image : la place du panneau n'est comptée qu'à la suivante.
            self.editor_panel(ui, right);
        } else if queue_w > 0.0 {
            self.now_playing_panel(ui, right);
        }
        self.player_bar(ui, bar);
        self.dialogs(ui);
        self.bilan_share_dialog(ui.ctx());
        self.toast_ui(ui);
    }

    /* ---------- Barre latérale ---------- */

    fn sidebar(&mut self, ui: &mut Ui, rect: Rect) {
        let nav = Rect::from_min_size(rect.min, vec2(rect.width(), 352.0));
        ui.painter().rect_filled(nav, CornerRadius::same(24), BG);
        let p = ui.painter().clone();
        // Logo
        let logo = Rect::from_min_size(nav.min + vec2(24.0, 20.0), vec2(32.0, 32.0));
        app_logo_at(&p, logo);
        text_at(ui, pos2(logo.right() + 10.0, logo.top() + 4.0), "MaMusique", extrabold(18.0), TEXT, 200.0);
        let items = [(ph::HOUSE, "Accueil", Screen::Home), (ph::MAGNIFYING_GLASS, "Recherche", Screen::Search), (ph::RADIO, "Radios", Screen::Radios), (ph::MICROPHONE, "Podcasts", Screen::Podcasts), (ph::USERS_THREE, "Soirée", Screen::Party), (ph::CHART_POLAR, "Bilan", Screen::Bilan(String::new()))];
        let guests = self.party_guests_count();
        for (i, (icon, name, target)) in items.into_iter().enumerate() {
            let r = Rect::from_min_size(nav.min + vec2(16.0, 70.0 + i as f32 * 46.0), vec2(nav.width() - 32.0, 42.0));
            let resp = ui.interact(r, ui.id().with(("nav", i)), Sense::click());
            let active = self.screen == target || (target == Screen::Podcasts && matches!(self.screen, Screen::Show(..))) || matches!((&target, &self.screen), (Screen::Bilan(_), Screen::Bilan(_)));
            if active || resp.hovered() {
                p.rect_filled(r, CornerRadius::same(14), if active { SURFACE2 } else { SURFACE });
            }
            let c = if active { TEXT } else { MUTED };
            icon_char(ui, pos2(r.left() + 22.0, r.center().y), icon, 20.0, c, false);
            let g = galley(ui, name, bold(14.0), c, 200.0);
            p.galley(pos2(r.left() + 44.0, r.center().y - g.size().y / 2.0), g, c);
            if let Some(n) = guests.filter(|_| target == Screen::Party) {
                let g = galley(ui, &super::party::guests_text(n), extrabold(12.0), ON_ACCENT, 120.0);
                let b = Rect::from_center_size(pos2(r.right() - 10.0 - g.size().x / 2.0 - 8.0, r.center().y), g.size() + vec2(16.0, 6.0));
                p.rect_filled(b, CornerRadius::same(8), ACCENT);
                p.galley(b.center() - g.size() / 2.0, g, ON_ACCENT);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                if target == Screen::Search {
                    self.focus_search = true;
                }
                self.open(target);
            }
        }

        let lib = Rect::from_min_max(pos2(rect.left(), nav.bottom() + GAP), rect.max);
        ui.painter().rect_filled(lib, CornerRadius::same(24), BG);
        ui.scope_builder(UiBuilder::new().max_rect(lib.shrink2(vec2(16.0, 18.0))), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(vec2(24.0, 32.0), Sense::hover());
                icon_char(ui, r.center(), ph::BOOKS, 20.0, MUTED, false);
                let w = ui.available_width() - 40.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
                text_at(ui, pos2(r.left() + 4.0, r.center().y - 9.0), "Bibliothèque", bold(15.0), MUTED, w);
                if icon_button(ui, ph::PLUS, 32.0, 16.0, Some(SURFACE), TEXT, false).on_hover_text("Nouvelle playlist").clicked() {
                    self.dialog = Some(NameDialog::Create { text: String::new(), add: vec![] });
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, n) in ["Playlists", "Albums", "Artistes"].iter().enumerate() {
                    if chip_small(ui, n, self.lib_tab == i).clicked() {
                        self.lib_tab = i;
                    }
                }
            });
            ui.add_space(8.0);
            // Sur l'accueil, la mise à jour a son propre bandeau en haut de page.
            let side_banner = if self.screen == Screen::Home { None } else { self.updater.banner() };
            let notes = if side_banner.is_some() { self.updater.notes() } else { vec![] };
            let side_w = ui.available_width();
            let news = (self.news_open && !notes.is_empty()).then(|| super::pages::news_lines(ui, &notes, 12.5, side_w - 32.0));
            let toggle_h = if notes.is_empty() { 0.0 } else { 34.0 };
            // Petite fenêtre : la liste dépliée prend la place de la bibliothèque, sans déborder.
            let room = (ui.available_height() - 76.0 - toggle_h - 12.0).clamp(24.0, 180.0);
            let news_h = news.as_ref().map_or(0.0, |n| n.1.min(room) + 12.0);
            let banner_h = if side_banner.is_some() { 76.0 + toggle_h + news_h } else { 0.0 };
            let list_h = (ui.available_height() - banner_h).max(if news.is_some() { 0.0 } else { 40.0 });
            // egui ne descend pas une zone défilante sous 64 px.
            if news.is_none() || list_h >= 64.0 {
                egui::ScrollArea::vertical().id_salt("lib").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                    self.library_list(ui);
                });
            }
            if let Some((text, ready)) = side_banner {
                ui.add_space(8.0);
                let (full, _) = ui.allocate_exact_size(vec2(side_w, 64.0 + toggle_h + news_h), Sense::hover());
                let r = Rect::from_min_size(full.min, vec2(side_w, 64.0));
                let resp = ui.interact(r, ui.id().with("upd_side"), Sense::click());
                ui.painter().rect_filled(full, CornerRadius::same(16), SURFACE2);
                if resp.hovered() && ready {
                    ui.painter().rect_filled(r, CornerRadius::same(16), TRACK);
                }
                icon_char(ui, pos2(r.left() + 24.0, r.center().y), ph::ARROW_CLOCKWISE, 20.0, ACCENT, false);
                let g = wrapped(ui, &text, semibold(12.5), TEXT, r.width() - 56.0, 3);
                ui.painter().galley(pos2(r.left() + 46.0, r.center().y - g.size().y / 2.0), g, TEXT);
                if !notes.is_empty() {
                    self.news_toggle(ui, Rect::from_min_size(r.left_bottom(), vec2(side_w, toggle_h - 4.0)), 12.5);
                }
                if let Some((lines, h)) = news {
                    let top = r.bottom() + toggle_h;
                    super::pages::show_news(ui, Rect::from_min_max(pos2(full.left() + 16.0, top), pos2(full.right() - 8.0, full.bottom() - 12.0)), lines, h);
                }
                if ready && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.player.shutdown();
                    self.updater.apply_and_restart();
                }
            }
        });
    }

    fn library_list(&mut self, ui: &mut Ui) {
        let mut open: Option<Screen> = None;
        match self.lib_tab {
            0 => {
                let liked_n = self.liked.lock().unwrap().len();
                if lib_item(ui, &self.images, None, "liked", "Titres likés", &format!("{liked_n} titres"), false, Some(LIKED), ph::HEART, self.screen == Screen::Liked).clicked() {
                    open = Some(Screen::Liked);
                }
                if lib_item(ui, &self.images, None, "recent", "Récemment écoutés", "Historique", false, Some(SURFACE2), ph::CLOCK_COUNTER_CLOCKWISE, self.screen == Screen::Recent).clicked() {
                    open = Some(Screen::Recent);
                }
                match self.playlists.as_ref().and_then(|l| l.get()) {
                    None => spinner(ui),
                    Some(r) => match r.as_ref() {
                        Err(e) => {
                            label(ui, &first_line(e), regular(12.0), MUTED);
                        }
                        Ok(_) => {
                            for p in &self.my_playlists() {
                                let cover = self.playlist_look(&p.id, p.image.as_deref()).0;
                                let sub = p.count.map(|c| format!("Playlist · {c} titres")).unwrap_or_else(|| "Playlist".into());
                                let active = matches!(&self.screen, Screen::Playlist(id, _) if *id == p.id);
                                let resp = lib_item(ui, &self.images, cover.as_deref(), &p.id, &p.name, &sub, false, None, ph::PLAYLIST, active);
                                if resp.clicked() {
                                    open = Some(Screen::Playlist(p.id.clone(), Some(p.clone())));
                                }
                                let p2 = p.clone();
                                resp.context_menu(|ui| {
                                    if ui.button("Personnaliser").clicked() {
                                        self.edit_playlist(&p2.id, &p2.name);
                                        self.open(Screen::Playlist(p2.id.clone(), Some(p2.clone())));
                                        ui.close();
                                    }
                                    if ui.button("Renommer").clicked() {
                                        self.dialog = Some(NameDialog::Rename { id: p2.id.clone(), text: p2.name.clone() });
                                        ui.close();
                                    }
                                    if ui.button("Supprimer").clicked() {
                                        self.dialog = Some(NameDialog::ConfirmDelete { id: p2.id.clone(), name: p2.name.clone() });
                                        ui.close();
                                    }
                                });
                            }
                        }
                    },
                }
            }
            1 => match self.saved_albums.as_ref().and_then(|l| l.get()) {
                None => spinner(ui),
                Some(r) => match r.as_ref() {
                    Err(e) => {
                        label(ui, &first_line(e), regular(12.0), MUTED);
                    }
                    Ok(list) if list.is_empty() => {
                        label(ui, "Aucun album enregistré", regular(13.0), MUTED);
                    }
                    Ok(list) => {
                        for a in list {
                            let active = matches!(&self.screen, Screen::Album(id, _) if *id == a.id);
                            if lib_item(ui, &self.images, a.image.as_deref(), &a.id, &a.title, a.artist.as_deref().unwrap_or("Album"), false, None, ph::MUSIC_NOTES, active).clicked() {
                                open = Some(Screen::Album(a.id.clone(), Some(a.clone())));
                            }
                        }
                    }
                },
            },
            _ => match self.followed_view() {
                None => spinner(ui),
                Some(r) => match &r {
                    Err(e) => {
                        label(ui, &first_line(e), regular(12.0), MUTED);
                    }
                    Ok(list) if list.is_empty() => {
                        label(ui, "Aucun artiste suivi", regular(13.0), MUTED);
                    }
                    Ok(list) => {
                        for a in list {
                            let active = matches!(&self.screen, Screen::Artist(id, _) if *id == a.id);
                            if lib_item(ui, &self.images, a.image.as_deref(), &a.id, &a.name, "Artiste", true, None, ph::USER, active).clicked() {
                                open = Some(Screen::Artist(a.id.clone(), Some(a.clone())));
                            }
                        }
                    }
                },
            },
        }
        if let Some(s) = open {
            self.open(s);
        }
    }

    /* ---------- Contenu ---------- */

    fn main_area(&mut self, ui: &mut Ui, rect: Rect) {
        // Barre du haut
        let top = Rect::from_min_size(rect.min + vec2(28.0, 18.0), vec2(rect.width() - 56.0, 44.0));
        ui.scope_builder(UiBuilder::new().max_rect(top), |ui| {
            ui.horizontal_centered(|ui| {
                let can_back = !self.back.is_empty();
                if icon_button(ui, ph::CARET_LEFT, 36.0, 16.0, Some(SURFACE), if can_back { TEXT } else { MUTED.gamma_multiply(0.5) }, false).clicked() && can_back {
                    self.go_back();
                }
                let can_fwd = !self.forward.is_empty();
                if icon_button(ui, ph::CARET_RIGHT, 36.0, 16.0, Some(SURFACE), if can_fwd { TEXT } else { MUTED.gamma_multiply(0.5) }, false).clicked() && can_fwd {
                    self.go_forward();
                }
                ui.add_space(4.0);
                self.search_field(ui, (ui.available_width() - 60.0 - if super::quota::shown() { 100.0 } else { 0.0 }).min(380.0));
                let badge = super::quota::shown().then(|| super::quota::Look::of(self.api.quota.used()));
                let badge_width = badge.as_ref().map_or(0.0, |l| l.width(ui) + 12.0);
                let rest = ui.available_width() - 44.0 - badge_width;
                ui.add_space(rest.max(0.0));
                if let Some(l) = badge {
                    super::quota::badge(ui, &l);
                    ui.add_space(4.0);
                }
                self.avatar_menu(ui);
            });
        });

        let content = Rect::from_min_max(pos2(rect.left(), top.bottom() + 10.0), rect.max);
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            let mut sa = egui::ScrollArea::vertical().id_salt(("main", screen_key(&self.screen))).auto_shrink([false, false]);
            if self.scroll_to_top {
                sa = sa.vertical_scroll_offset(0.0);
                self.scroll_to_top = false;
            }
            sa.show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin { left: 28, right: 28, top: 6, bottom: 28 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.page(ui);
                });
            });
        });
    }

    fn search_field(&mut self, ui: &mut Ui, width: f32) {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 44.0), Sense::click());
        let active = self.screen == Screen::Search;
        ui.painter().rect_filled(rect, CornerRadius::same(18), SURFACE);
        if active {
            ui.painter().rect_stroke(rect, CornerRadius::same(18), egui::Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
        }
        icon_char(ui, pos2(rect.left() + 24.0, rect.center().y), ph::MAGNIFYING_GLASS, 18.0, MUTED, false);
        if active {
            let edit_rect = Rect::from_min_max(pos2(rect.left() + 44.0, rect.top() + 6.0), pos2(rect.right() - 44.0, rect.bottom() - 6.0));
            let te = egui::TextEdit::singleline(&mut self.search_q)
                .frame(egui::Frame::NONE)
                .font(semibold(15.0))
                .hint_text(egui::RichText::new("Artistes, titres, albums…").color(MUTED))
                .vertical_align(egui::Align::Center);
            let r = ui.put(edit_rect, te);
            if self.focus_search {
                r.request_focus();
                self.focus_search = false;
            }
            if r.changed() {
                self.search_edited = Some(std::time::Instant::now());
            }
            if !self.search_q.is_empty() {
                let c = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), vec2(28.0, 28.0));
                let cr = ui.interact(c, ui.id().with("clear"), Sense::click());
                ui.painter().circle_filled(c.center(), 14.0, if cr.hovered() { TRACK } else { SURFACE2 });
                icon_char(ui, c.center(), ph::X, 13.0, TEXT, false);
                if cr.clicked() {
                    self.search_q.clear();
                    self.search = None;
                    self.focus_search = true;
                }
            }
        } else {
            let g = galley(ui, "Artistes, titres, albums…", regular(14.0), MUTED, width - 60.0);
            ui.painter().galley(pos2(rect.left() + 44.0, rect.center().y - g.size().y / 2.0), g, MUTED);
            if resp.on_hover_cursor(egui::CursorIcon::Text).clicked() {
                self.focus_search = true;
                self.open(Screen::Search);
            }
        }
    }

    fn avatar_menu(&mut self, ui: &mut Ui) {
        let name = self.user_name();
        let initial = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "M".into());
        let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
        let img = self.user.as_ref().and_then(|l| l.get()).and_then(|r| r.as_ref().as_ref().ok().and_then(|u| u.image.clone()));
        if let Some(t) = img.as_deref().and_then(|u| self.images.get(ui.ctx(), u, 128)) {
            egui::Image::new((t.id(), rect.size())).corner_radius(CornerRadius::same(20)).paint_at(ui, rect);
        } else {
            ui.painter().circle_filled(rect.center(), 20.0, ACCENT);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, initial, extrabold(16.0), ON_ACCENT);
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(290.0);
            ui.set_min_width(200.0);
            if !name.is_empty() {
                ui.label(egui::RichText::new(&name).font(bold(14.0)));
                ui.separator();
            }
            // Transitions entre les titres : DJ → Fondu → Aucune (comme sur le téléphone).
            {
                use crate::player::mixer::Transition;
                let t = Transition::get();
                let resp = ui.button(format!("{}  Transitions : {}", ph::VINYL_RECORD, t.label()));
                let resp = resp.on_hover_text("DJ : scratch, rembobinage, montée, écho… calés sur la musique. Fondu : fondu enchaîné. Aucune : enchaînement simple.");
                if resp.clicked() {
                    Transition::set(match t {
                        Transition::Dj => Transition::Fade,
                        Transition::Fade => Transition::Off,
                        Transition::Off => Transition::Dj,
                    });
                    self.toast(&format!("Transitions : {}", Transition::get().label()));
                }
                if t != Transition::Off {
                    let mut secs = Transition::seconds();
                    ui.horizontal(|ui| {
                        ui.add_space(26.0);
                        ui.label(egui::RichText::new("Durée").font(regular(13.0)).color(MUTED));
                        ui.spacing_mut().slider_width = 150.0;
                        let r = ui.add(egui::Slider::new(&mut secs, 2.0..=20.0).step_by(1.0).suffix(" s"));
                        if r.changed() || r.drag_stopped() {
                            Transition::set_seconds(secs, !r.dragged());
                        }
                    });
                }
            }
            if ui.button(format!("{}  Réglages", ph::GEAR)).clicked() {
                self.settings_open = true;
            }
            if ui.button(format!("{}  Se déconnecter", ph::SIGN_OUT)).clicked() {
                self.logout();
            }
        });
    }

    /* ---------- Panneau « En cours » ---------- */

    fn now_playing_panel(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter().rect_filled(rect, CornerRadius::same(24), BG);
        ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(20.0, 18.0))), |ui| {
            ui.horizontal(|ui| {
                let w = ui.available_width() - 34.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
                let title = self.devices.sounding().map_or("En cours".to_string(), |d| format!("En cours sur {}", d.name));
                text_at(ui, pos2(r.left(), r.center().y - 10.0), &title, extrabold(16.0), TEXT, w);
                if icon_button(ui, ph::X, 32.0, 14.0, Some(SURFACE), TEXT, false).clicked() {
                    self.show_queue = false;
                    crate::store::settings().set("show_queue", false);
                }
            });
            ui.add_space(8.0);
            let party = self.party_on();
            let Some(cur) = self.player.current() else {
                if party {
                    center_message(ui, "La file est vide : ajoute des titres, ou laisse tes invités choisir.", None);
                    ui.vertical_centered(|ui| self.fill_button(ui));
                } else {
                    let (title, text) = NOTHING_PLAYING;
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(title).font(extrabold(16.0)));
                        ui.label(egui::RichText::new(text).font(regular(13.0)).color(MUTED));
                    });
                }
                return;
            };
            let w = ui.available_width();
            let card_h = w - 32.0 + 100.0;
            let (card, _) = ui.allocate_exact_size(vec2(w, card_h), Sense::hover());
            let tint = faded_tint(ui, "np_tint", self.tint_for(cur.thumbnail.as_deref(), cur.album_id.as_deref().unwrap_or(&cur.id)));
            ui.painter().rect_filled(card, CornerRadius::same(24), tint);
            let art = Rect::from_min_size(card.min + vec2(16.0, 16.0), Vec2s::sq(w - 32.0));
            crossfade_art(ui, &self.images, "np_art", art, cur.thumbnail.as_deref(), cur.album_id.as_deref().unwrap_or(&cur.id), 18.0, false);
            if let Some(v) = self.player.mix_view() {
                super::decks::scene(ui, &self.images, art, 18.0, &v, self.play_accent);
            }
            let art_resp = ui.interact(art, ui.id().with("np_art"), Sense::click());
            if art_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.full_player = true;
            }
            let ty = art.bottom() + 16.0;
            let tw = w - 32.0 - 52.0;
            let tr = text_at(ui, pos2(card.left() + 16.0, ty), &cur.title, extrabold(18.0), TEXT, tw);
            let (_, picked) = artist_links(ui, ui.id().with("np_artist"), pos2(card.left() + 16.0, tr.bottom() + 2.0), &cur.artist, regular(13.0), ON_HEADER_MUTED, TEXT, tw);
            if let Some(n) = picked {
                let c = cur.clone();
                self.open_artist_of(&c, &n);
            }
            let heart = Rect::from_center_size(pos2(card.right() - 36.0, ty + 20.0), vec2(40.0, 40.0));
            let liked = self.is_liked(&cur);
            let hr = ui.interact(heart, ui.id().with("np_heart"), Sense::click());
            ui.painter().circle_filled(heart.center(), 20.0, if hr.hovered() { TRACK } else { SURFACE2 });
            icon_char(ui, heart.center(), ph::HEART, 18.0, if liked { ACCENT } else { TEXT }, liked);
            if hr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.toggle_like(&cur);
            }

            ui.add_space(14.0);
            let (up_next, label_src) =
                self.player.with_queue(|q| (q.up_next().into_iter().map(|(p, t)| (p, t.clone())).collect::<Vec<_>>(), q.label.clone()));
            ui.horizontal(|ui| {
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
                text_at(ui, r.min, "File d'attente", bold(14.0), TEXT, w - 80.0);
                let n = format!("{} titre{}", up_next.len(), if up_next.len() > 1 { "s" } else { "" });
                let g = galley(ui, &n, regular(12.0), MUTED, 80.0);
                ui.painter().galley(pos2(r.right() - g.size().x, r.top() + 2.0), g, MUTED);
            });
            if !label_src.is_empty() {
                label(ui, &format!("Depuis {label_src}"), regular(12.0), MUTED);
            }
            if party {
                ui.add_space(4.0);
                self.fill_button(ui);
            }
            ui.add_space(4.0);
            self.queue_list(ui, &up_next);
        });
    }

    /* ---------- Barre de lecture ---------- */

    fn player_bar(&mut self, ui: &mut Ui, rect: Rect) {
        let color = self.here_color();
        self.play_accent = color.map_or(ACCENT, crate::playlists::vivid);
        let bar = faded_tint(ui, "bar_tint", color.map_or(MINI, crate::playlists::player_bar));
        ui.painter().rect_filled(rect, CornerRadius::same(24), bar);
        let cur = self.player.current();
        let pl = self.player.clone();
        // Gauche : titre en cours
        if let Some(t) = &cur {
            let art = Rect::from_min_size(pos2(rect.left() + 20.0, rect.center().y - 28.0), Vec2s::sq(56.0));
            artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), 12.0, false, ph::MUSIC_NOTES);
            if let Some(v) = pl.mix_view() {
                super::decks::mini(ui, &self.images, art, &v, self.play_accent);
            }
            if ui.interact(art, ui.id().with("bar_art"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.full_player = !self.full_player;
            }
            let tw = (rect.width() * 0.25 - 186.0).max(80.0);
            // Barre du bas : le titre ouvre le lecteur, chaque nom d'artiste ouvre sa page.
            let tr = text_at(ui, pos2(art.right() + 14.0, art.top() + 8.0), &t.title, bold(14.0), TEXT, tw);
            if ui.interact(tr, ui.id().with("bar_info"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Ouvrir le lecteur").clicked() {
                self.full_player = true;
            }
            let (ar, picked) = artist_links(ui, ui.id().with("bar_artist"), pos2(art.right() + 14.0, tr.bottom() + 3.0), &t.artist, regular(12.5), ON_HEADER_MUTED, TEXT, tw);
            if let Some(name) = picked {
                self.full_player = false;
                let c = t.clone();
                self.open_artist_of(&c, &name);
            }
            let liked = self.is_liked(t);
            let hx = art.right() + 14.0 + tw.min(tr.width().max(ar.width())) + 22.0;
            // « Je n'aime pas » règle les recommandations de musique : rien à dire d'une radio ou d'un podcast.
            let music = !t.is_on_air();
            if music {
                let thumb = Rect::from_center_size(pos2(hx, rect.center().y), vec2(32.0, 32.0));
                let dr = ui.interact(thumb, ui.id().with("bar_dislike"), Sense::click());
                if dr.hovered() {
                    ui.painter().circle_filled(thumb.center(), 16.0, Color32::from_white_alpha(16));
                }
                let disliked = self.is_disliked(&t.id);
                icon_char(ui, thumb.center(), ph::THUMBS_DOWN, 18.0, if disliked { ACCENT } else { TEXT }, disliked);
                if dr.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if disliked { "Annuler « Je n'aime pas »" } else { "Je n'aime pas" }).clicked() {
                    let t = t.clone();
                    self.toggle_dislike(&t);
                }
            }
            let heart = Rect::from_center_size(pos2(hx + if music { 36.0 } else { 0.0 }, rect.center().y), vec2(32.0, 32.0));
            let hr = ui.interact(heart, ui.id().with("bar_heart"), Sense::click());
            if hr.hovered() {
                ui.painter().circle_filled(heart.center(), 16.0, Color32::from_white_alpha(16));
            }
            icon_char(ui, heart.center(), ph::HEART, 18.0, if liked { ACCENT } else { TEXT }, liked);
            if hr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let t = t.clone();
                self.toggle_like(&t);
            }
        } else {
            let (title, text) = NOTHING_PLAYING;
            let (x, tw) = (rect.left() + 24.0, (rect.width() * 0.25 - 24.0).max(120.0));
            text_at(ui, pos2(x, rect.center().y - 20.0), title, bold(14.0), TEXT, tw);
            text_at(ui, pos2(x, rect.center().y + 2.0), text, regular(12.5), ON_HEADER_MUTED, tw);
        }

        // Centre : commandes + progression
        let cw = (rect.width() * 0.42).clamp(360.0, 620.0);
        let center = Rect::from_center_size(rect.center(), vec2(cw, rect.height()));
        ui.scope_builder(UiBuilder::new().max_rect(center.shrink2(vec2(0.0, 10.0))), |ui| {
            self.controls(ui, 44.0);
            self.progress_row(ui);
        });

        // Droite : file, plein écran, et le volume quand on écoute ici (celui d'un autre appareil se règle sur lui).
        let here = self.devices.sounding().is_none();
        let rw = 352.0;
        let right = Rect::from_min_max(pos2(rect.right() - rw - 20.0, rect.top()), pos2(rect.right() - 20.0, rect.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            if here {
                let mut vol = pl.volume();
                if let Some(v) = slider_bar(ui, "vol", vol, if rect.width() < 1240.0 { 64.0 } else { 100.0 }, true, self.bar_colors()) {
                    vol = v;
                    pl.set_volume(v);
                }
                let vr = ui.min_rect();
                wheel_volume(ui, vr.expand2(vec2(0.0, 10.0)), &pl);
                let vicon = volume_icon(vol);
                if icon_button(ui, vicon, 32.0, 18.0, None, TEXT, false).on_hover_text("Couper le son").clicked() {
                    toggle_mute(ui, &pl);
                }
            }
            if icon_button(ui, if self.full_player { ph::CORNERS_IN } else { ph::CORNERS_OUT }, 32.0, 18.0, None, TEXT, false).on_hover_text("Lecteur plein écran (F11)").clicked() {
                self.full_player = !self.full_player;
                let on = self.full_player;
                self.set_os_fullscreen(ui.ctx(), on);
            }
            let qc = if self.show_queue { self.play_accent } else { TEXT };
            if icon_button(ui, ph::QUEUE, 32.0, 18.0, None, qc, false).on_hover_text("File d'attente").clicked() {
                self.show_queue = !self.show_queue;
                crate::store::settings().set("show_queue", self.show_queue);
            }
            // Fenêtre étroite : la lune seule, colorée quand il y a un minuteur.
            let label = rect.width() >= 1240.0;
            if cur.is_some() {
                let (r, _) = ui.allocate_exact_size(self.sleep_size(ui, 32.0, label), Sense::hover());
                self.sleep_button(ui, r, 18.0, self.play_accent, label);
            }
            // En dernier : les autres boutons ne bougent pas quand un titre n'a pas de paroles.
            if cur.as_ref().is_some_and(|t| self.has_lyrics(t))
                && icon_button(ui, ph::MICROPHONE_STAGE, 32.0, 18.0, None, TEXT, false).on_hover_text("Paroles").clicked()
            {
                self.set_show_lyrics(true);
                self.full_player = true;
            }
        });
    }

    /// Couleurs des barres de progression et de volume du lecteur.
    pub fn bar_colors(&self) -> (Color32, Color32) {
        if self.play_accent == ACCENT { BLUE } else { (Color32::from_white_alpha(48), self.play_accent) }
    }

    /// Aléatoire, précédent, lecture, suivant, répéter (centrés).
    pub fn controls(&mut self, ui: &mut Ui, play_size: f32) {
        let accent = self.play_accent;
        let pl = self.player.clone();
        let (shuffle, repeat) = pl.with_queue(|q| (q.shuffle, q.repeat));
        let status = pl.status();
        let total = 32.0 * 4.0 + play_size + 4.0 * 16.0;
        // Boutons placés à la main sur l'axe du bouton lecture : dans un ui.horizontal, les
        // premiers boutons étaient centrés sur une ligne encore basse, donc plus hauts que les autres.
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), play_size), Sense::hover());
        let cy = row.center().y;
        let mut x = row.center().x - total / 2.0;
        let mut slot = |w: f32| {
            let r = Rect::from_center_size(pos2(x + w / 2.0, cy), Vec2s::sq(w));
            x += w + 16.0;
            r
        };
        let small = |ui: &mut Ui, r: Rect, icon: &str, size: f32, color: Color32, fill: bool| {
            ui.scope_builder(UiBuilder::new().max_rect(r), |ui| icon_button(ui, icon, 32.0, size, None, color, fill)).inner
        };
        let r = slot(32.0);
        if small(ui, r, ph::SHUFFLE, 18.0, if shuffle { accent } else { TEXT }, false).on_hover_text("Aléatoire").clicked() {
            pl.toggle_shuffle();
        }
        let r = slot(32.0);
        if small(ui, r, ph::SKIP_BACK, 20.0, TEXT, true).clicked() {
            pl.previous();
        }
        let rect = slot(play_size);
        let resp = ui.interact(rect, ui.id().with("play_btn"), Sense::click());
        let bg = if resp.hovered() { mix(accent, Color32::WHITE, 0.12) } else { accent };
        ui.painter().rect_filled(rect, CornerRadius::same((play_size * 0.32) as u8), bg);
        if status == Status::Loading {
            egui::Spinner::new().size(play_size * 0.45).color(ON_ACCENT).paint_at(ui, Rect::from_center_size(rect.center(), Vec2s::sq(play_size * 0.45)));
        } else {
            let icon = if pl.is_playing() { egui_phosphor::fill::PAUSE } else { egui_phosphor::fill::PLAY };
            icon_char(ui, rect.center(), icon, play_size * 0.45, ON_ACCENT, true);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            pl.toggle();
        }
        let r = slot(32.0);
        if small(ui, r, ph::SKIP_FORWARD, 20.0, TEXT, true).clicked() {
            pl.next();
        }
        let (ri, rc) = match repeat {
            Repeat::Off => (ph::REPEAT, TEXT),
            Repeat::All => (ph::REPEAT, accent),
            Repeat::One => (ph::REPEAT_ONCE, accent),
        };
        let r = slot(32.0);
        if small(ui, r, ri, 18.0, rc, false).on_hover_text("Répéter").clicked() {
            pl.cycle_repeat();
        }
        // Erreur de lecture : icône rouge (message complet au survol), la barre ne bouge pas.
        if let Status::Error(e) = &status {
            let r = slot(32.0);
            let resp = ui.interact(r, ui.id().with("play_err"), Sense::click());
            icon_char(ui, r.center(), ph::WARNING_CIRCLE, 20.0, DANGER, false);
            if resp.on_hover_text(e.as_str()).clicked() {
                pl.toggle();
            }
        }
    }

    pub fn progress_row(&mut self, ui: &mut Ui) {
        let pl = self.player.clone();
        let pos = pl.position();
        let dur = pl.duration();
        let live = pl.current().is_some_and(|t| t.is_radio());
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let tw = 44.0;
            let (r, _) = ui.allocate_exact_size(vec2(tw, 16.0), Sense::hover());
            ui.painter().text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, format_secs(pos), regular(11.5), ON_HEADER_MUTED);
            // En direct : toujours au bout.
            let frac = if live { 1.0 } else if dur > 0.0 { (pos / dur) as f32 } else { 0.0 };
            if let Some(f) = seek_bar(ui, "seek", frac, w - tw * 2.0 - 16.0, self.bar_colors()) {
                if dur > 0.0 {
                    pl.seek(f as f64 * dur);
                }
            }
            let (r, _) = ui.allocate_exact_size(vec2(tw, 16.0), Sense::hover());
            ui.painter().text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, if live { "Direct".into() } else { format_secs(dur) }, regular(11.5), ON_HEADER_MUTED);
        });
    }

    /* ---------- Lecteur plein écran ---------- */

    /// Lecteur plein écran (maquette « Lecteur ») : pochette à gauche ; titre, progression,
    /// grandes commandes et « À suivre » à droite.
    pub fn full_player_ui(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let Some(cur) = self.player.current() else {
            self.full_player = false;
            return;
        };
        let pl = self.player.clone();
        let key = cur.album_id.clone().unwrap_or(cur.id.clone());
        let color = self.here_color();
        let accent = color.map_or(ACCENT, crate::playlists::vivid);
        let tint = faded_tint(ui, "fp_tint", color.map_or_else(|| self.tint_for(cur.thumbnail.as_deref(), &key), crate::playlists::header));
        ui.painter().rect_filled(rect, CornerRadius::ZERO, WINDOW);
        let panel = rect.shrink(GAP);
        ui.painter().rect_filled(panel, CornerRadius::same(24), tint);
        // Boutons sans fond (voile blanc au survol) : ils vont avec n'importe quelle teinte de pochette.
        let hover_bg = |r: &egui::Response| if r.hovered() { Color32::from_white_alpha(28) } else { Color32::TRANSPARENT };

        // Barre du haut : réduire, « Lecture depuis », options.
        let top = panel.top() + 24.0;
        let down = Rect::from_min_size(pos2(panel.left() + 40.0, top), Vec2s::sq(44.0));
        let r = ui.interact(down, ui.id().with("fp_down"), Sense::click());
        ui.painter().rect_filled(down, CornerRadius::same(16), hover_bg(&r));
        icon_char(ui, down.center(), ph::CARET_DOWN, 20.0, TEXT, false);
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Réduire le lecteur (Échap)").clicked() {
            self.full_player = false;
        }
        let moon = Rect::from_min_size(pos2(down.right() + 8.0, top), self.sleep_size(ui, 44.0, true));
        self.sleep_button(ui, moon, 20.0, accent, true);
        let label_src = pl.with_queue(|q| q.label.clone());
        let away = self.devices.sounding();
        if let Some(d) = &away {
            let g = galley(ui, &format!("Sur {}", d.name), extrabold(14.0), TEXT, panel.width() * 0.5);
            ui.painter().galley(pos2(panel.center().x - g.size().x / 2.0, top + 22.0 - g.size().y / 2.0), g, TEXT);
        } else if !label_src.is_empty() {
            let cx = panel.center().x;
            ui.painter().text(pos2(cx, top + 12.0), Align2::CENTER_CENTER, "Lecture depuis", bold(12.0), ON_HEADER_MUTED);
            let g = galley(ui, &label_src, extrabold(14.0), TEXT, panel.width() * 0.5);
            ui.painter().galley(pos2(cx - g.size().x / 2.0, top + 22.0), g, TEXT);
        }
        let lb = Rect::from_min_size(pos2(panel.right() - 40.0 - 112.0, top), vec2(112.0, 44.0));
        // Sans paroles, le bouton s'efface et le volume prend sa place.
        let has_lyrics = self.has_lyrics(&cur);
        let lyr = ease(ui.ctx().animate_bool_with_time(ui.id().with("fp_has_lyrics"), has_lyrics, 0.2));
        self.lyrics_button(ui, lb, accent, lyr);
        // Volume d'ici : seulement l'icône ; la barre glisse à sa gauche au survol (molette, flèches, clic sur l'icône = couper).
        if away.is_none() {
            let ib = Rect::from_min_size(pos2(lb.right() - 44.0 - 120.0 * lyr, top), Vec2s::sq(44.0));
            let full = Rect::from_min_size(pos2(ib.left() - 140.0, top), vec2(140.0, 44.0));
            let id_show = ui.id().with("fp_vol_show");
            let shown_before = ui.data(|d| d.get_temp::<bool>(id_show).unwrap_or(false));
            let zone = if shown_before { full.union(ib).expand(6.0) } else { ib };
            let dragging = ui.data(|d| d.get_temp::<bool>(ui.id().with("fp_vol_drag")).unwrap_or(false));
            let over = ui.rect_contains_pointer(zone);
            let want = over || dragging;
            ui.data_mut(|d| d.insert_temp(id_show, want));
            let show = ease(ui.ctx().animate_bool_with_time(ui.id().with("fp_vol_anim"), want, 0.18));
            let w = 140.0 * show;
            let slider = Rect::from_min_max(pos2(ib.left() - w, top), pos2(ib.left(), top + 44.0));
            let ir = ui.interact(ib, ui.id().with("fp_mute"), Sense::click());
            ui.painter().rect_filled(ib, CornerRadius::same(16), hover_bg(&ir));
            let vol = pl.volume();
            icon_char(ui, ib.center(), volume_icon(vol), 20.0, TEXT, false);
            if ir.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if vol <= 0.001 { "Remettre le son" } else { "Couper le son" }).clicked() {
                toggle_mute(ui, &pl);
            }
            wheel_volume(ui, zone, &pl);
            if show > 0.02 {
                let sense = if show > 0.6 { Sense::click_and_drag() } else { Sense::hover() };
                let sr = ui.interact(slider, ui.id().with("fp_vol"), sense);
                if let Some(p) = sr.interact_pointer_pos() {
                    if sr.dragged() || sr.is_pointer_button_down_on() {
                        pl.set_volume(((p.x - full.left() - 8.0) / (full.width() - 16.0)).clamp(0.0, 1.0));
                    }
                }
                ui.data_mut(|d| d.insert_temp(ui.id().with("fp_vol_drag"), sr.dragged() || sr.is_pointer_button_down_on()));
                if sr.has_focus() {
                    let (l, r) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
                    if l || r {
                        pl.set_volume(pl.volume() + if r { 0.05 } else { -0.05 });
                    }
                }
                let v = pl.volume();
                sr.widget_info(|| egui::WidgetInfo::slider(true, (v * 100.0).round() as f64, "Volume"));
                // Barre fine qui apparaît en fondu en glissant depuis l'icône.
                let a = |c: u8| (c as f32 * show) as u8;
                let tr = Rect::from_min_size(pos2(full.left() + 8.0, full.center().y - 2.0), vec2(full.width() - 16.0, 4.0));
                let clip = ui.painter().with_clip_rect(slider.expand2(vec2(0.0, 30.0)));
                clip.rect_filled(tr, CornerRadius::same(2), Color32::from_white_alpha(a(56)));
                let kx = tr.left() + tr.width() * v;
                clip.rect_filled(Rect::from_min_max(tr.min, pos2(kx, tr.bottom())), CornerRadius::same(2), TEXT.gamma_multiply(show));
                let grow = ui.ctx().animate_bool_with_time(ui.id().with("fp_vol_k"), sr.hovered() || sr.dragged(), 0.12);
                if grow > 0.0 {
                    clip.circle_filled(pos2(kx, tr.center().y), 6.0 * grow, TEXT.gamma_multiply(show));
                }
                if sr.hovered() || sr.dragged() {
                    clip.text(pos2(kx, full.bottom() + 4.0), Align2::CENTER_TOP, format!("{} %", (v * 100.0).round()), semibold(12.0), ON_HEADER_MUTED.gamma_multiply(show));
                }
            } else {
                ui.data_mut(|d| d.insert_temp(ui.id().with("fp_vol_drag"), false));
            }
        }
        // Zone principale.
        let area = Rect::from_min_max(pos2(panel.left() + 40.0, top + 44.0 + 24.0), pos2(panel.right() - 40.0, panel.bottom() - 36.0));
        let art_size = (area.width() * 0.42).min(area.height()).min(560.0).max(200.0);
        let gap = 48.0;
        let col_w = (area.width() - art_size - gap).min(620.0).max(320.0);
        let total_w = art_size + gap + col_w;
        let left = area.center().x - total_w / 2.0;
        let art = Rect::from_min_size(pos2(left, area.center().y - art_size / 2.0), Vec2s::sq(art_size));
        // La pochette laisse sa place aux paroles (et revient) en fondu.
        let words = ease(ui.ctx().animate_bool_with_time(ui.id().with("fp_words"), self.show_lyrics && has_lyrics, 0.25));
        if words < 1.0 {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(art));
            ui.multiply_opacity(1.0 - words);
            let ui = &mut ui;
            ui.painter().add(egui::epaint::Shadow { offset: [0, 24], blur: 64, spread: 0, color: Color32::from_black_alpha(100) }.as_shape(art, CornerRadius::same(24)));
            let hi = cur.thumbnail.as_deref().map(|u| self.images.hi(u));
            crossfade_art(ui, &self.images, "fp_art", art, hi.as_deref().or(cur.thumbnail.as_deref()), &key, 24.0, false);
            if let Some(v) = pl.mix_view() {
                super::decks::scene(ui, &self.images, art, 24.0, &v, accent);
            }
        }
        if words > 0.0 {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(art));
            ui.multiply_opacity(words);
            self.lyrics_view(&mut ui, art, &cur);
        }

        // Colonne de droite : on mesure d'abord pour la centrer verticalement.
        let x = art.right() + gap;
        let text_w = col_w - 68.0;
        let mut size = 56.0;
        while size > 30.0 && galley(ui, &cur.title, extrabold(size), TEXT, 10_000.0).size().x > text_w * 1.6 {
            size -= 4.0;
        }
        let title_g = wrapped(ui, &cur.title, extrabold(size), TEXT, text_w, 2);
        let quality = if show_audio_quality() { pl.audio_info() } else { None };
        let up_next: Vec<(usize, Track)> = pl.with_queue(|q| q.up_next().into_iter().map(|(p, t)| (p, t.clone())).collect());
        let head_h = title_g.size().y + 10.0 + 26.0 + if quality.is_some() { 24.0 } else { 0.0 };
        let fixed = head_h + 28.0 + 70.0 + 84.0 + 28.0;
        // Le haut des lettres du titre s'aligne sur le haut de la pochette (la ligne a un peu d'air au-dessus).
        let title_pad = size * 0.2;
        let start = art.top() - title_pad;
        // « À suivre » remplit l'espace restant jusqu'au bas de la pochette.
        let card_h = art.bottom() - (start + fixed);
        // Assez de place sous les commandes pour « À suivre » : colonne calée sur la pochette.
        let aligned = card_h >= 18.0 + 30.0 + 54.0 + 12.0;
        let mut y = if aligned { start } else { area.center().y - (fixed - 28.0) / 2.0 };

        // Titre, artiste (cliquable), qualité, cœur.
        let tg_h = title_g.size().y;
        ui.painter().galley(pos2(x, y), title_g, TEXT);
        y += tg_h + 10.0;
        let (_, picked) = artist_links(ui, ui.id().with("fp_artist"), pos2(x, y), &cur.artist, semibold(20.0), ON_HEADER_MUTED, TEXT, col_w - 124.0);
        if let Some(n) = picked {
            self.full_player = false;
            self.open_artist_of(&cur, &n);
        }
        y += 26.0;
        if let Some(q) = &quality {
            let qr = text_at(ui, pos2(x, y + 6.0), q, semibold(13.0), ON_HEADER_MUTED, col_w - 124.0);
            ui.interact(qr, ui.id().with("fp_q"), Sense::hover()).on_hover_text("Qualité du flux");
            y += 24.0;
        }
        let heart = Rect::from_min_size(pos2(x + col_w - 52.0, y - 52.0), Vec2s::sq(52.0));
        let hr = ui.interact(heart, ui.id().with("fp_heart"), Sense::click());
        ui.painter().rect_filled(heart, CornerRadius::same(18), hover_bg(&hr));
        let liked = self.is_liked(&cur);
        icon_char(ui, heart.center(), ph::HEART, 24.0, accent, liked);
        if hr.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(match (cur.is_radio(), cur.is_podcast(), liked) {
            (true, _, true) => "Retirer de tes radios",
            (true, _, false) => "Ajouter à tes radios",
            (_, true, true) => "Ne plus suivre ce podcast",
            (_, true, false) => "Suivre ce podcast",
            (_, _, true) => "Retirer des titres likés",
            _ => "Ajouter aux titres likés",
        }).clicked() {
            self.toggle_like(&cur);
        }
        if !cur.is_on_air() {
            let thumb = heart.translate(vec2(-56.0, 0.0));
            let dr = ui.interact(thumb, ui.id().with("fp_dislike"), Sense::click());
            ui.painter().rect_filled(thumb, CornerRadius::same(18), hover_bg(&dr));
            let disliked = self.is_disliked(&cur.id);
            icon_char(ui, thumb.center(), ph::THUMBS_DOWN, 24.0, if disliked { accent } else { TEXT }, disliked);
            if dr.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if disliked { "Annuler « Je n'aime pas »" } else { "Je n'aime pas" }).clicked() {
                self.toggle_dislike(&cur);
            }
        }
        y += 28.0;

        // Progression « Vague douce » : vagues sur la partie lue, pouce creux.
        let pos = pl.position();
        let dur = pl.duration();
        let zone = Rect::from_min_size(pos2(x, y - 12.0), vec2(col_w, 40.0));
        let base_y = zone.bottom() - 12.0;
        let hit = Rect::from_center_size(pos2(zone.center().x, base_y - 4.0), vec2(col_w, 44.0));
        let br = ui.interact(hit, ui.id().with("fp_seek"), Sense::click_and_drag());
        let drag_id = ui.id().with("fp_seek_drag");
        let mut frac = if cur.is_radio() { 1.0 } else if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        if let Some(p) = br.interact_pointer_pos().filter(|_| dur > 0.0) {
            if br.dragged() || br.is_pointer_button_down_on() {
                frac = ((p.x - zone.left()) / zone.width()).clamp(0.0, 1.0);
                ui.data_mut(|d| d.insert_temp(drag_id, frac));
            }
        }
        if br.drag_stopped() || br.clicked() {
            let f: f32 = ui.data(|d| d.get_temp(drag_id)).unwrap_or(frac);
            if dur > 0.0 {
                pl.seek(f as f64 * dur);
            }
            ui.data_mut(|d| d.remove::<f32>(drag_id));
        }
        // Clavier : flèches = ±5 s.
        if br.has_focus() && dur > 0.0 {
            let (l, r) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
            if l || r {
                pl.seek((pos + if r { 5.0 } else { -5.0 }).clamp(0.0, dur));
            }
        }
        let shown = if dur > 0.0 && (br.dragged() || br.is_pointer_button_down_on()) { frac as f64 * dur } else { pos };
        br.widget_info(|| egui::WidgetInfo::slider(true, shown, format!("Position dans le titre : {} sur {}", format_secs(shown), format_secs(dur))));
        let px = zone.left() + zone.width() * frac;
        wave_progress(ui, zone.left(), px, base_y, pl.is_playing(), 1.0, 1.0, accent);
        let track = Rect::from_min_size(pos2(zone.left(), base_y - 3.0), vec2(zone.width(), 6.0));
        ui.painter().rect_filled(track, CornerRadius::same(3), Color32::from_white_alpha(56));
        ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(px, track.bottom())), CornerRadius::same(3), accent);
        let grow = ui.ctx().animate_bool_with_time(ui.id().with("fp_thumb"), br.dragged() || br.is_pointer_button_down_on(), 0.12);
        // Pouce : 18 px (22 px pendant le glisser), contour 2,5 px ; zone de clic inchangée.
        let rad = 9.0 + 2.0 * grow;
        let thumb = Rect::from_center_size(pos2(px, base_y), Vec2s::sq(rad * 2.0));
        ui.painter().add(egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(102) }.as_shape(thumb, CornerRadius::same(rad as u8)));
        ui.painter().circle(thumb.center(), rad - 1.25, tint, egui::Stroke::new(2.5, TEXT));
        if br.has_focus() {
            ui.painter().rect_stroke(hit.expand(2.0), CornerRadius::same(12), egui::Stroke::new(2.0, accent), egui::StrokeKind::Outside);
        }
        let time_c = Color32::from_rgb(0xBC, 0xCB, 0xE6);
        ui.painter().text(pos2(x, zone.bottom() + 10.0), Align2::LEFT_TOP, format_secs(shown), semibold(13.0), time_c);
        ui.painter().text(pos2(x + col_w, zone.bottom() + 10.0), Align2::RIGHT_TOP, if cur.is_radio() { "En direct".into() } else { format_secs(dur) }, semibold(13.0), time_c);
        y += 70.0;

        // Commandes : réparties sur 460 px.
        let (shuffle, repeat) = pl.with_queue(|q| (q.shuffle, q.repeat));
        let status = pl.status();
        // Centrées sous la barre de progression.
        let cw = col_w.min(460.0);
        let cx0 = x + (col_w - cw) / 2.0;
        let cy = y + 42.0;
        let slots = [cx0 + 24.0, cx0 + cw * 0.28, cx0 + cw / 2.0, cx0 + cw * 0.72, cx0 + cw - 24.0];
        // Aléatoire
        let sr = Rect::from_center_size(pos2(slots[0], cy), Vec2s::sq(48.0));
        let resp = ui.interact(sr, ui.id().with("fp_shuffle"), Sense::click());
        ui.painter().rect_filled(sr, CornerRadius::same(16), if shuffle { accent } else { hover_bg(&resp) });
        icon_char(ui, sr.center(), ph::SHUFFLE, 22.0, if shuffle { ON_ACCENT } else { TEXT }, false);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Aléatoire").clicked() {
            pl.toggle_shuffle();
        }
        // Précédent / suivant
        for (i, (icon, tip)) in [(ph::SKIP_BACK, "Titre précédent"), (ph::SKIP_FORWARD, "Titre suivant")].into_iter().enumerate() {
            let r = Rect::from_center_size(pos2(slots[if i == 0 { 1 } else { 3 }], cy), Vec2s::sq(56.0));
            let resp = ui.interact(r, ui.id().with(("fp_skip", i)), Sense::click());
            icon_char(ui, r.center(), icon, if resp.hovered() { 32.0 } else { 30.0 }, TEXT, true);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                if i == 0 {
                    pl.previous();
                } else {
                    pl.next();
                }
            }
        }
        // Lecture / pause
        let prr = Rect::from_center_size(pos2(slots[2], cy), Vec2s::sq(84.0));
        let resp = ui.interact(prr, ui.id().with("fp_play"), Sense::click());
        ui.painter().rect_filled(prr, CornerRadius::same(28), if resp.hovered() { mix(accent, Color32::WHITE, 0.12) } else { accent });
        if status == Status::Loading {
            egui::Spinner::new().size(34.0).color(ON_ACCENT).paint_at(ui, Rect::from_center_size(prr.center(), Vec2s::sq(34.0)));
        } else {
            let icon = if pl.is_playing() { egui_phosphor::fill::PAUSE } else { egui_phosphor::fill::PLAY };
            icon_char(ui, prr.center(), icon, 34.0, ON_ACCENT, true);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            pl.toggle();
        }
        // Répéter
        let rr = Rect::from_center_size(pos2(slots[4], cy), Vec2s::sq(48.0));
        let resp = ui.interact(rr, ui.id().with("fp_repeat"), Sense::click());
        let on = repeat != Repeat::Off;
        ui.painter().rect_filled(rr, CornerRadius::same(16), if on { accent } else { hover_bg(&resp) });
        icon_char(ui, rr.center(), if repeat == Repeat::One { ph::REPEAT_ONCE } else { ph::REPEAT }, 22.0, if on { ON_ACCENT } else { TEXT }, false);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Répéter").clicked() {
            pl.cycle_repeat();
        }
        if let Status::Error(e) = &status {
            let er = Rect::from_center_size(pos2(cx0 + cw + 36.0, cy), Vec2s::sq(32.0));
            icon_char(ui, er.center(), ph::WARNING_CIRCLE, 22.0, DANGER, false);
            ui.interact(er, ui.id().with("fp_err"), Sense::hover()).on_hover_text(e.as_str());
        }
        y += 84.0 + 28.0;

        // « À suivre »
        // « À suivre » : hauteur ajustée au nombre de titres (au plus jusqu'au bas de la pochette),
        // qui change en douceur ; masqué quand la file est vide.
        let want_h = if up_next.is_empty() { 0.0 } else { (48.0 + up_next.len() as f32 * 54.0 + 12.0).min(art.bottom() - y) };
        let anim_h = ui.ctx().animate_value_with_time(ui.id().with("fp_queue_h"), if aligned { want_h } else { 0.0 }, 0.25);
        if aligned && anim_h > 64.0 {
            let qw = col_w;
            let card = Rect::from_min_size(pos2(x, y), vec2(qw, anim_h));
            ui.painter().rect_filled(card, CornerRadius::same(24), BG);
            ui.painter().text(pos2(card.left() + 24.0, card.top() + 18.0), Align2::LEFT_TOP, "À suivre", extrabold(15.0), TEXT);
            let n = up_next.len();
            ui.painter().text(pos2(card.right() - 24.0, card.top() + 20.0), Align2::RIGHT_TOP, format!("{n} titre{}", if n > 1 { "s" } else { "" }), regular(12.0), MUTED);
            // Liste déroulante : toute la file, dans la hauteur de la pochette.
            let list = Rect::from_min_max(pos2(card.left() + 12.0, card.top() + 48.0), pos2(card.right() - 6.0, card.bottom() - 12.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
            child.set_clip_rect(list);
            let mut jump: Option<usize> = None;
            egui::ScrollArea::vertical().id_salt("fp_queue").auto_shrink([false, false]).show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let rw = list.width() - 10.0;
                for (order_pos, t) in up_next.iter() {
                    let (row, resp) = ui.allocate_exact_size(vec2(rw, 54.0), Sense::click());
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    if resp.hovered() {
                        ui.painter().rect_filled(row, CornerRadius::same(14), Color32::from_white_alpha(16));
                    }
                    let a = Rect::from_min_size(pos2(row.left() + 6.0, row.top() + 7.0), Vec2s::sq(40.0));
                    artwork_at(ui, &self.images, a, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), 10.0, false, ph::MUSIC_NOTES);
                    let tw = row.width() - 120.0;
                    text_at(ui, pos2(a.right() + 12.0, row.top() + 9.0), &t.title, bold(14.0), TEXT, tw);
                    text_at(ui, pos2(a.right() + 12.0, row.top() + 28.0), &t.artist, regular(12.0), MUTED, tw);
                    if let Some(d) = t.duration {
                        ui.painter().text(pos2(row.right() - 8.0, row.center().y), Align2::RIGHT_CENTER, format_secs(d), regular(12.0), MUTED);
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Lire maintenant").clicked() {
                        jump = Some(*order_pos);
                    }
                }
            });
            if let Some(p) = jump {
                pl.jump_to(p);
            }
        }
    }

    /* ---------- Dialogues ---------- */

    fn dialogs(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.party_end_dialog(&ctx);
        if let Some(d) = &mut self.dialog {
            let mut close = false;
            let mut action: Option<Box<dyn FnOnce(&mut App)>> = None;
            let title = match d {
                NameDialog::Create { .. } => "Nouvelle playlist",
                NameDialog::Rename { .. } => "Renommer la playlist",
                NameDialog::ConfirmDelete { .. } => "Supprimer la playlist ?",
            };
            egui::Modal::new(egui::Id::new("dialog")).frame(card_frame(SURFACE, 24, 24)).show(&ctx, |ui| {
                ui.set_width(380.0);
                ui.label(egui::RichText::new(title).font(extrabold(20.0)));
                ui.add_space(10.0);
                match d {
                    NameDialog::Create { text, add } => {
                        let r = ui.add(egui::TextEdit::singleline(text).hint_text("Nom de la playlist").font(semibold(15.0)).desired_width(f32::INFINITY).margin(egui::vec2(12.0, 10.0)));
                        r.request_focus();
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if pill_button(ui, "Annuler", 120.0, false, true).clicked() {
                                close = true;
                            }
                            let ok = !text.trim().is_empty();
                            if (pill_button(ui, "Créer", ui.available_width(), true, ok).clicked() || enter) && ok {
                                let (n, a) = (text.trim().to_string(), std::mem::take(add));
                                action = Some(Box::new(move |app: &mut App| app.create_playlist(n, a)));
                                close = true;
                            }
                        });
                    }
                    NameDialog::Rename { id, text } => {
                        let r = ui.add(egui::TextEdit::singleline(text).font(semibold(15.0)).desired_width(f32::INFINITY).margin(egui::vec2(12.0, 10.0)));
                        r.request_focus();
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if pill_button(ui, "Annuler", 120.0, false, true).clicked() {
                                close = true;
                            }
                            let ok = !text.trim().is_empty();
                            if (pill_button(ui, "Renommer", ui.available_width(), true, ok).clicked() || enter) && ok {
                                let (i, n) = (id.clone(), text.trim().to_string());
                                action = Some(Box::new(move |app: &mut App| app.rename_playlist(i, n)));
                                close = true;
                            }
                        });
                    }
                    NameDialog::ConfirmDelete { id, name } => {
                        ui.label(egui::RichText::new(format!("« {name} » sera supprimée de ton compte SB'Music.")).color(MUTED));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if pill_button(ui, "Annuler", 120.0, false, true).clicked() {
                                close = true;
                            }
                            if pill_button(ui, "Supprimer", ui.available_width(), true, true).clicked() {
                                let i = id.clone();
                                action = Some(Box::new(move |app: &mut App| app.delete_playlist(i)));
                                close = true;
                            }
                        });
                    }
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
            if close {
                self.dialog = None;
            }
            if let Some(a) = action {
                a(self);
            }
        }
        if let Some(text) = self.debug_text.clone() {
            let mut close = false;
            egui::Modal::new(egui::Id::new("debug")).frame(card_frame(SURFACE, 24, 24)).show(&ctx, |ui| {
                ui.set_width(620.0);
                ui.label(egui::RichText::new("Artiste introuvable").font(extrabold(20.0)));
                ui.add_space(6.0);
                ui.label(egui::RichText::new("SB'Music ne donne pas l'artiste de ce titre. Copie ce texte et envoie-le pour qu'on corrige.").font(regular(13.0)).color(MUTED));
                ui.add_space(10.0);
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    let mut t = text.clone();
                    ui.add(egui::TextEdit::multiline(&mut t).font(egui::FontId::monospace(11.0)).desired_width(f32::INFINITY).interactive(true));
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if pill_button(ui, "Copier", 140.0, true, true).clicked() {
                        ui.ctx().copy_text(text.clone());
                        self.toast("Copié");
                    }
                    if pill_button(ui, "Fermer", 140.0, false, true).clicked() {
                        close = true;
                    }
                });
            });
            if close {
                self.debug_text = None;
            }
        }
        if self.settings_open {
            let mut open = true;
            egui::Modal::new(egui::Id::new("settings")).frame(card_frame(SURFACE, 24, 24)).show(&ctx, |ui| {
                ui.set_width(440.0);
                ui.label(egui::RichText::new("Réglages").font(extrabold(20.0)));
                ui.add_space(12.0);
                ui.label(egui::RichText::new("Lecteur").font(bold(14.0)));
                let mut q = show_audio_quality();
                if ui.checkbox(&mut q, "Afficher la qualité audio (ex. Opus · 48 kHz · 140 kb/s)").changed() {
                    crate::store::settings().set("show_audio_quality", q);
                }
                super::quota::setting(ui);
                if crate::discord::available() {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("Discord").font(bold(14.0)));
                    let mut on = crate::discord::enabled();
                    if ui.checkbox(&mut on, "Afficher ce que j'écoute sur mon profil Discord").changed() {
                        crate::discord::set_enabled(on);
                    }
                    ui.label(egui::RichText::new("Quand Discord est ouvert sur ce PC. Rien ne s'affiche en pause.").color(MUTED).font(regular(12.0)));
                }
                ui.add_space(12.0);
                ui.label(egui::RichText::new("Mises à jour automatiques").font(bold(14.0)));
                ui.label(egui::RichText::new(self.updater.status_text()).color(MUTED).font(regular(13.0)));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Canal").font(bold(13.0)));
                    let current = crate::config::channel();
                    for c in [crate::config::Channel::Prod, crate::config::Channel::Dev] {
                        if ui.selectable_label(current == c, c.label()).clicked() && current != c {
                            self.updater.set_channel(c);
                            self.toast(format!("Canal {} : recherche de la dernière version", c.label()));
                        }
                    }
                });
                ui.label(
                    egui::RichText::new("Prod : versions stables (main). Bêta : dernières nouveautés (dev), parfois instables.")
                        .color(MUTED)
                        .font(regular(12.0)),
                );
                ui.add_space(6.0);
                if ui.button(format!("{}  Chercher une mise à jour", ph::ARROW_CLOCKWISE)).clicked() {
                    self.updater.check_now();
                }
                ui.add_space(12.0);
                ui.label(egui::RichText::new(format!("MaMusique · build {} · {}", crate::config::build_number(), crate::config::built_channel().label())).color(MUTED).font(regular(12.0)));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if pill_button(ui, "Fermer", 140.0, true, true).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        open = false;
                    }
                });
            });
            self.settings_open = open;
        }
    }

    fn toast_ui(&self, ui: &mut Ui) {
        if let Some(msg) = self.current_toast() {
            let screen = ui.ctx().content_rect();
            let g = galley(ui, &msg, bold(13.5), ON_ACCENT, 520.0);
            let r = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 130.0), g.size() + vec2(36.0, 22.0));
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("toast")));
            p.rect_filled(r, CornerRadius::same(20), TEXT);
            p.galley(r.center() - g.size() / 2.0, g, ON_ACCENT);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
    }
}

pub struct Vec2s;
impl Vec2s {
    pub fn sq(s: f32) -> egui::Vec2 {
        vec2(s, s)
    }
}

pub fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").to_string()
}

pub fn screen_key(s: &Screen) -> String {
    match s {
        Screen::Home => "home".into(),
        Screen::Search => "search".into(),
        Screen::Album(id, _) => format!("album:{id}"),
        Screen::Artist(id, _) => format!("artist:{id}"),
        Screen::Playlist(id, _) => format!("playlist:{id}"),
        Screen::Liked => "liked".into(),
        Screen::Recent => "recent".into(),
        Screen::Mix => "mix".into(),
        Screen::ForYou(id) => format!("pourtoi:{id}"),
        Screen::Genre(id) => format!("style:{id}"),
        Screen::Party => "party".into(),
        Screen::Radios => "radios".into(),
        Screen::Podcasts => "podcasts".into(),
        Screen::Show(id, _) => format!("show:{id}"),
        Screen::Bilan(p) => format!("bilan:{p}"),
    }
}

fn chip_small(ui: &mut Ui, text: &str, selected: bool) -> egui::Response {
    let g = galley(ui, text, bold(12.0), if selected { ON_ACCENT } else { TEXT }, 200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 30.0), Sense::click());
    let bg = if selected { ACCENT } else if resp.hovered() { SURFACE2 } else { SURFACE };
    ui.painter().rect_filled(rect, CornerRadius::same(15), bg);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Élément de la bibliothèque (pochette + titre + sous-titre).
#[allow(clippy::too_many_arguments)]
fn lib_item(ui: &mut Ui, images: &Arc<crate::images::Images>, image: Option<&str>, key: &str, title: &str, sub: &str, round: bool, color: Option<Color32>, icon: &str, active: bool) -> egui::Response {
    let (r, resp) = hover_row(ui, 60.0, 14, active);
    let art = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 6.0), Vec2s::sq(48.0));
    match color {
        Some(c) => {
            ui.painter().rect_filled(art, CornerRadius::same(10), c);
            icon_char(ui, art.center(), icon, 20.0, TEXT, icon == ph::HEART);
        }
        None if round => avatar_at(ui, images, art, image, key, title),
        None => artwork_at(ui, images, art, image, key, 10.0, round, icon),
    }
    let tw = r.width() - 70.0;
    text_at(ui, pos2(art.right() + 12.0, r.top() + 12.0), title, bold(14.0), if active && round { ACCENT } else { TEXT }, tw);
    text_at(ui, pos2(art.right() + 12.0, r.top() + 32.0), sub, regular(12.0), MUTED, tw);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(dead_code)]
fn unused(_: &Playlist) {}

/// Les 3 couches de vagues de la barre « Vague douce », sur la partie lue (de `x0` à `px`),
/// posées sur la ligne de base, effacées en fondu sur les 90 derniers px. `scale` agrandit les vagues, `fade` leurs fondus.
pub fn wave_progress(ui: &Ui, x0: f32, px: f32, base: f32, playing: bool, scale: f32, fade: f32, accent: Color32) {
    if px - x0 < 2.0 {
        return;
    }
    // Horloge des vagues : n'avance que pendant la lecture (et sans réduction des animations).
    let clock_id = egui::Id::new("fp_wave_clock");
    let animate = playing && !reduce_motion();
    let dt = ui.input(|i| i.stable_dt).min(0.1) as f64;
    let t: f64 = ui.data_mut(|d| {
        let c = d.get_temp_mut_or(clock_id, 0.0f64);
        if animate {
            *c += dt;
        }
        *c
    });
    if animate {
        ui.ctx().request_repaint();
    }
    let light = if accent == ACCENT { Color32::from_rgb(0x9B, 0xE7, 0xFF) } else { mix(accent, Color32::WHITE, 0.45) };
    let layers: [(f32, f32, Color32, f32, f64); 3] = [(64.0, 7.0, accent, 0.75, 2.2), (96.0, 10.0, light, 0.45, 3.4), (140.0, 8.0, TEXT, 0.30, 4.8)];
    // Les vagues s'aplatissent et s'effacent aux deux bouts (début de la barre, pouce).
    let fade_end = 90.0 * fade;
    // Zone de fondu du début : fixe, ancrée au bord gauche (ne suit pas le rond). En début
    // de titre, les deux fondus se recouvrent et les vagues restent simplement basses.
    let fade_start = 150.0 * fade;
    let feather = 1.0 / ui.ctx().pixels_per_point(); // bord anticrénelé d'un pixel
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for (l, a, rgb, op, period) in layers {
        let (l, a) = (l * scale, a * scale);
        let offset = ((t / period).fract() as f32) * l;
        let mut mesh = egui::Mesh::default();
        let step = 1.0f32;
        let n = ((px - x0) / step).ceil() as usize;
        for i in 0..=n {
            let x = (x0 + i as f32 * step).min(px);
            // Au début de la barre : la hauteur s'aplatit plus tôt (courbe au carré), puis l'opacité suit.
            let s0 = smooth((x - x0) / fade_start);
            let s1 = smooth((px - x) / fade_end);
            let u = ((x - x0 + offset) % l) / l;
            let h = a * 4.0 * u * (1.0 - u) * s0 * s0 * s1;
            let k = s0 * s1 * op;
            let c = Color32::from_rgba_unmultiplied(rgb.r(), rgb.g(), rgb.b(), (k * 255.0).round() as u8);
            let idx = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(x, base - h - feather), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(x, base - h), c);
            mesh.colored_vertex(pos2(x, base), c);
            if i > 0 {
                let p = idx - 3;
                // bande de fondu du bord, puis le corps de la vague
                mesh.add_triangle(p, p + 1, idx);
                mesh.add_triangle(p + 1, idx, idx + 1);
                mesh.add_triangle(p + 1, p + 2, idx + 1);
                mesh.add_triangle(p + 2, idx + 1, idx + 2);
            }
        }
        ui.painter().add(egui::Shape::mesh(mesh));
    }
}

/// Windows : « Afficher les animations » désactivé dans les réglages d'accessibilité.
fn reduce_motion() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
        let mut on: i32 = 1;
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as *mut _, 0) };
        return ok != 0 && on == 0;
    }
    #[allow(unreachable_code)]
    false
}

fn volume_icon(vol: f32) -> &'static str {
    if vol <= 0.001 { ph::SPEAKER_X } else if vol < 0.5 { ph::SPEAKER_LOW } else { ph::SPEAKER_HIGH }
}

/// Couper / remettre le son (revient au volume d'avant).
fn toggle_mute(ui: &Ui, pl: &crate::deck::Deck) {
    let vol = pl.volume();
    let last: f32 = ui.data(|d| d.get_temp(egui::Id::new("last_vol"))).unwrap_or(0.8);
    if vol > 0.001 {
        ui.data_mut(|d| d.insert_temp(egui::Id::new("last_vol"), vol));
        pl.set_volume(0.0);
    } else {
        pl.set_volume(last.max(0.1));
    }
}

/// Molette de la souris au-dessus du volume : ±5 % par cran.
fn wheel_volume(ui: &Ui, rect: Rect, pl: &crate::deck::Deck) {
    if !ui.rect_contains_pointer(rect) {
        return;
    }
    let step: f32 = ui.input(|i| {
        i.events.iter().map(|e| match e {
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => 0.05 * delta.y,
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Page, delta, .. } => 0.2 * delta.y,
            egui::Event::MouseWheel { delta, .. } => delta.y / 400.0,
            _ => 0.0,
        }).sum()
    });
    if step != 0.0 {
        pl.set_volume((pl.volume() + step).clamp(0.0, 1.0));
    }
}

/// Réglage « Afficher la qualité audio » dans le lecteur (activé par défaut).
fn show_audio_quality() -> bool {
    crate::store::settings().get_bool("show_audio_quality").unwrap_or(true)
}

/// Durée des fondus au changement de titre (pochette et couleur de fond).
const SWAP_FADE: f64 = 0.45;

/// Décélération (ouverture/fermeture du lecteur).
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Couleur de fond qui passe en fondu à sa nouvelle valeur.
pub(super) fn faded_tint(ui: &Ui, name: &str, target: Color32) -> Color32 {
    let id = egui::Id::new(name);
    let now = ui.input(|i| i.time);
    // (couleur de départ, couleur visée, début du fondu)
    let (from, to, t0) = match ui.data(|d| d.get_temp::<(Color32, Color32, f64)>(id)) {
        Some(v) => v,
        None => {
            // Première fois : on retient la couleur, sinon le prochain changement ne serait pas vu.
            ui.data_mut(|d| d.insert_temp(id, (target, target, 0.0)));
            (target, target, 0.0)
        }
    };
    let shown = mix(from, to, ease(((now - t0) / SWAP_FADE) as f32));
    if to != target {
        ui.data_mut(|d| d.insert_temp(id, (shown, target, now)));
        ui.ctx().request_repaint();
        return shown;
    }
    if now - t0 < SWAP_FADE {
        ui.ctx().request_repaint();
    }
    shown
}

/// Pochette qui passe en fondu à la suivante quand le titre change.
pub(super) fn crossfade_art(ui: &mut Ui, images: &crate::images::Images, name: &str, rect: Rect, url: Option<&str>, key: &str, radius: f32, round: bool) {
    #[derive(Clone)]
    struct Swap {
        prev: Option<(Option<String>, String)>,
        cur: (Option<String>, String),
        t0: f64,
    }
    let id = egui::Id::new(name);
    let now = ui.input(|i| i.time);
    let me = (url.map(str::to_string), key.to_string());
    let mut st = ui.data(|d| d.get_temp::<Swap>(id)).unwrap_or(Swap { prev: None, cur: me.clone(), t0: 0.0 });
    if st.cur.1 != me.1 {
        st = Swap { prev: Some(st.cur.clone()), cur: me.clone(), t0: now };
    } else {
        st.cur = me.clone(); // même titre, adresse plus nette : pas de fondu
    }
    let a = ease(((now - st.t0) / SWAP_FADE) as f32);
    if a >= 1.0 {
        st.prev = None;
    }
    if let Some((purl, pkey)) = &st.prev {
        artwork_at(ui, images, rect, purl.as_deref(), pkey, radius, round, ph::MUSIC_NOTES);
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        child.multiply_opacity(a);
        artwork_at(&child, images, rect, url, key, radius, round, ph::MUSIC_NOTES);
        ui.ctx().request_repaint();
    } else {
        artwork_at(ui, images, rect, url, key, radius, round, ph::MUSIC_NOTES);
    }
    ui.data_mut(|d| d.insert_temp(id, st));
}
