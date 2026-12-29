//! Écrans : accueil, recherche, album, artiste, playlist, titres likés, récents, mix.

use super::app::{App, HomeData, NameDialog, Screen, SearchData};
use super::load::Load;
use super::shell::{Vec2s, first_line, titles};
use super::theme::*;
use super::widgets::*;
use crate::api::dedup_by;
use crate::api::models::*;
use crate::api::released;
use crate::genres::{self, Found};
use crate::playlists::{self, Fade};
use crate::reco::algo::Weekly;
use crate::reco::cuts;
use egui::{Color32, CornerRadius, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use std::time::Duration;

/// Élément de carte (pochette + 2 lignes).
pub(super) struct CardItem {
    pub key: String,
    pub image: Option<String>,
    pub title: String,
    pub sub: String,
    pub round: bool,
}

enum RowAction {
    Play,
    PlayNext,
    Enqueue,
    Like,
    AddTo(Playlist),
    NewPlaylist,
    GoAlbum(String),
    GoArtist(String),
    RemoveFromPlaylist(String),
}

impl App {
    pub fn page(&mut self, ui: &mut Ui) {
        if let Some(kind) = self.outage_kind() {
            return self.outage_page(ui, kind);
        }
        match self.screen.clone() {
            Screen::Home => self.home_page(ui),
            Screen::Search => self.search_page(ui),
            Screen::Album(id, a) => self.album_page(ui, &id, a),
            Screen::Artist(id, a) => self.artist_page(ui, &id, a),
            Screen::Playlist(id, p) => self.playlist_page(ui, &id, p),
            Screen::Liked => self.liked_page(ui),
            Screen::Recent => self.recent_page(ui),
            Screen::Mix => self.mix_page(ui),
            Screen::ForYou(id) => self.for_you_page(ui, &id),
            Screen::Genre(id) => self.genre_page(ui, &id),
            Screen::ReadyLists => self.ready_lists_page(ui),
            Screen::Ready(id) => self.ready_page(ui, &id),
            Screen::Party => self.party_page(ui),
            Screen::Radios => self.radios_page(ui),
            Screen::Podcasts => self.podcasts_page(ui),
            Screen::Show(id, s) => self.show_page(ui, &id, s),
            Screen::Bilan(p) => self.bilan_page(ui, &p),
        }
    }

    /* ---------- Accueil ---------- */

    fn ensure_home(&mut self) {
        // L'app peut rester ouverte plusieurs jours : nouveau mix le lendemain.
        let day = crate::reco::today();
        if self.home.is_some() && self.home_day == day {
            return;
        }
        self.home_day = day;
        self.load_bilan_card();
        self.mix = None;
        let api = self.api.clone();
        let history = self.player.history();
        self.home = Some(Load::spawn(&self.ctx, move || {
            let (releases, recent, top_artists) = std::thread::scope(|s| {
                let a = s.spawn(|| api.new_releases().unwrap_or_default());
                let b = s.spawn(|| api.recently_played(history.clone()));
                let c = s.spawn(|| api.top_artists().unwrap_or_default());
                (a.join().unwrap_or_default(), b.join().unwrap_or_default(), c.join().unwrap_or_default())
            });
            let seed = top_artists.first().cloned().or_else(|| {
                recent.first().and_then(|t| t.artist_id.clone().map(|id| Artist { id, name: t.artist.clone(), image: None }))
            });
            let related = seed.as_ref().and_then(|s| api.related_artists(&s.id).ok()).unwrap_or_default();
            let (mix, from_api) = crate::reco::mix(&api, &history);
            Ok(HomeData { releases, recent, top_artists, mix, mix_from_api: from_api, related_to: seed, related })
        }));
    }

    fn home_page(&mut self, ui: &mut Ui) {
        self.ensure_home();
        let hour = local_hour();
        let greet = match hour {
            5..=11 => "Bonjour",
            12..=17 => "Bon après-midi",
            _ => "Bonsoir",
        };
        let name = self.user_name();
        let title = if name.is_empty() { greet.to_string() } else { format!("{greet} {name}") };
        self.update_banner(ui);
        self.outage_notice(ui);
        ui.horizontal(|ui| {
            let w = ui.available_width() - 290.0;
            let (r, _) = ui.allocate_exact_size(vec2(w.max(100.0), 44.0), Sense::hover());
            text_at(ui, pos2(r.left(), r.top() + 4.0), &title, extrabold(32.0), TEXT, r.width());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (i, n) in ["Playlists", "Musique", "Tout"].iter().enumerate() {
                    let idx = 2 - i;
                    if chip(ui, n, self.home_filter == idx).clicked() {
                        self.home_filter = idx;
                    }
                }
            });
        });
        ui.add_space(14.0);
        let data = self.home.as_ref().and_then(|l| l.get());
        // Un « Je n'aime pas » fait sur un autre appareil retire aussi le titre d'ici.
        let mut mix_tracks: Vec<Track> = data.as_ref().and_then(|r| r.as_ref().as_ref().ok().map(|d| d.mix.clone())).unwrap_or_default();
        let no = crate::api::disliked();
        mix_tracks.retain(|t| !no.contains(&t.id));
        self.shortcut_grid(ui);
        let Some(data) = data else {
            spinner(ui);
            return;
        };
        let d = match data.as_ref() {
            Ok(d) => d,
            Err(e) => {
                if center_message(ui, &first_line(e), Some("Réessayer")) {
                    self.home = None;
                }
                return;
            }
        };
        let playlists = self.my_playlists();
        if d.recent.is_empty() && d.releases.is_empty() && d.top_artists.is_empty() && d.mix.is_empty() && playlists.is_empty() {
            if center_message(ui, "Impossible de charger l'accueil. Vérifie ta connexion.", Some("Réessayer")) {
                self.home = None;
            }
            return;
        }
        let music = self.home_filter != 2;
        let lists = self.home_filter != 1;
        self.for_you_row(ui, if music { &mix_tracks } else { &[] }, music);
        if music {
            self.resume_section(ui);
        }
        let recent = self.with_history(&d.recent, 20);
        if music && !recent.is_empty() {
            if section_title(ui, "Récemment écoutés", Some("Tout voir")) {
                self.open(Screen::Recent);
            }
            let items: Vec<CardItem> = recent.iter().map(|t| CardItem { key: t.album_id.clone().unwrap_or(t.id.clone()), image: t.thumbnail.clone(), title: t.title.clone(), sub: t.artist.clone(), round: false }).collect();
            self.want_styles(&recent);
            let tracks = |app: &mut App, ui: &mut Ui, i: usize, card: &egui::Response| {
                let art = card_art(card.rect, 170.0);
                style_tag(ui, art, cuts::style(&recent[i]), 12.0, 24.0);
                if app.track_button(ui, art, &recent[i].id, card.contains_pointer(), false, None) {
                    app.play_row_of(recent.clone(), i, "tes écoutes récentes", None);
                }
                app.track_context(card, &recent[i]);
            };
            if let Some(i) = self.row_with(ui, "recent", &items, 170.0, tracks) {
                self.play_row_of(recent.clone(), i, "tes écoutes récentes", None);
            }
        }
        if self.home_filter == 0 {
            self.podcasts_section(ui);
        }
        if music {
            self.discover_sections(ui, &d.top_artists);
        }
        if lists && !playlists.is_empty() {
            section_title(ui, "Tes playlists", None);
            let items: Vec<CardItem> = playlists.iter().map(|p| CardItem { key: p.id.clone(), image: self.playlist_look(&p.id, p.image.as_deref()).0, title: p.name.clone(), sub: p.count.map(|c| titles(c as usize)).unwrap_or("Playlist".into()), round: false }).collect();
            if let Some(i) = self.play_row(ui, "pl", &items, &playlists.iter().map(playlist_screen).collect::<Vec<_>>(), 170.0) {
                let p = playlists[i].clone();
                self.open(Screen::Playlist(p.id.clone(), Some(p)));
            }
        }
        if music && !d.top_artists.is_empty() {
            section_title(ui, "Tes artistes préférés", None);
            let items: Vec<CardItem> = d.top_artists.iter().map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.name.clone(), sub: "Artiste".into(), round: true }).collect();
            if let Some(i) = self.play_row(ui, "ta", &items, &d.top_artists.iter().map(artist_screen).collect::<Vec<_>>(), 160.0) {
                let a = d.top_artists[i].clone();
                self.open(Screen::Artist(a.id.clone(), Some(a)));
            }
        }
        if music && !d.related.is_empty() {
            if let Some(seed) = &d.related_to {
                section_title(ui, &format!("Parce que tu écoutes {}", seed.name), None);
                let items: Vec<CardItem> = d.related.iter().map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.name.clone(), sub: "Artiste".into(), round: true }).collect();
                if let Some(i) = self.play_row(ui, "rel", &items, &d.related.iter().map(artist_screen).collect::<Vec<_>>(), 160.0) {
                    let a = d.related[i].clone();
                    self.open(Screen::Artist(a.id.clone(), Some(a)));
                }
            }
        }
        if music && !d.releases.is_empty() {
            section_title(ui, "Nouveautés", None);
            let items: Vec<CardItem> = d.releases.iter().map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.title.clone(), sub: a.artist.clone().unwrap_or_default(), round: false }).collect();
            if let Some(i) = self.play_row(ui, "new", &items, &d.releases.iter().map(album_screen).collect::<Vec<_>>(), 170.0) {
                let a = d.releases[i].clone();
                self.open(Screen::Album(a.id.clone(), Some(a)));
            }
        }
    }

    fn shortcut_grid(&mut self, ui: &mut Ui) {
        let mut items: Vec<(String, Option<String>, String, Color32, &str, Screen)> =
            vec![("liked".into(), None, "Titres likés".into(), LIKED, ph::HEART, Screen::Liked)];
        for p in self.shortcut_lists() {
            let cover = self.playlist_look(&p.id, p.image.as_deref()).0;
            items.push((p.id.clone(), cover, p.name.clone(), color_for(&p.id), ph::PLAYLIST, Screen::Playlist(p.id.clone(), Some(p.clone()))));
        }
        let cols = 4;
        let w = ui.available_width();
        let cw = (w - 10.0 * (cols as f32 - 1.0)) / cols as f32;
        let mut open = None;
        for row in items.chunks(cols) {
            let (rr, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
            for (i, (key, img, name, color, icon, target)) in row.iter().enumerate() {
                let r = Rect::from_min_size(pos2(rr.left() + i as f32 * (cw + 10.0), rr.top()), vec2(cw, 60.0));
                let resp = ui.interact(r, ui.id().with(("sc", key)), Sense::click());
                let over = resp.contains_pointer();
                ui.painter().rect_filled(r, CornerRadius::same(14), if over { SURFACE2 } else { SURFACE });
                let art = Rect::from_min_size(r.min, Vec2s::sq(60.0));
                // Coins gauches arrondis comme la tuile.
                let corners = CornerRadius { nw: 14, sw: 14, ne: 0, se: 0 };
                if img.is_some() {
                    artwork_in(ui, &self.images, art, img.as_deref(), key, corners, icon);
                } else {
                    ui.painter().rect_filled(art, corners, *color);
                    icon_char(ui, art.center(), icon, 22.0, TEXT, *icon == ph::HEART);
                }
                let g = wrapped(ui, name, bold(13.5), TEXT, cw - 84.0, 2);
                ui.painter().galley(pos2(art.right() + 12.0, r.center().y - g.size().y / 2.0), g, TEXT);
                self.pick_button(ui, art, target, over, Some(corners));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    open = Some(target.clone());
                }
            }
            ui.add_space(2.0);
        }
        if let Some(s) = open {
            self.open(s);
        }
    }

    /// « Pour toi » : le mix du jour en carte double, le bilan annoncé, puis les playlists de la semaine quand elles sont prêtes.
    fn for_you_row(&mut self, ui: &mut Ui, mix: &[Track], music: bool) {
        let week = self.for_you().get();
        let week = week.as_ref().and_then(|r| r.as_ref().as_ref().ok()).map(Vec::as_slice).unwrap_or_default();
        let bilan = music && self.has_bilan();
        if mix.is_empty() && week.is_empty() && !bilan {
            return;
        }
        ui.add_space(8.0);
        section_title(ui, "Pour toi", None);
        let mut clicked = None;
        egui::ScrollArea::horizontal().id_salt(("row", "foryou")).auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if !mix.is_empty() {
                    self.mix_card(ui, mix);
                }
                if bilan {
                    self.bilan_card(ui, 170.0);
                }
                for w in week {
                    let it = CardItem { key: w.id.clone(), image: w.image.clone(), title: w.name.clone(), sub: w.about.clone(), round: false };
                    let card = self.card(ui, &it, 170.0);
                    self.pick_button(ui, card_art(card.rect, 170.0), &Screen::ForYou(w.id.clone()), card.contains_pointer(), None);
                    if card.clicked() {
                        clicked = Some(w.id.clone());
                    }
                }
            });
        });
        if let Some(id) = clicked {
            self.open(Screen::ForYou(id));
        }
    }

    /// Deux fois la largeur d'une carte : trois pochettes en éventail, les artistes et le bouton Lire.
    fn mix_card(&mut self, ui: &mut Ui, mix: &[Track]) {
        let (r, resp) = ui.allocate_exact_size(vec2(392.0, 246.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(18), SURFACE);
        }
        let a = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(368.0, 170.0));
        ui.painter().rect_filled(a, CornerRadius::same(16), if resp.hovered() { mix_c(HEADER, 0.05) } else { HEADER });
        let mut covers: Vec<(String, Option<String>)> = vec![];
        for t in mix {
            if covers.len() >= 3 {
                break;
            }
            if t.thumbnail.is_some() && !covers.iter().any(|c| c.1 == t.thumbnail) {
                covers.push((t.album_id.clone().unwrap_or(t.id.clone()), t.thumbnail.clone()));
            }
        }
        while covers.len() < 3 {
            covers.push((format!("mix{}", covers.len()), None));
        }
        for i in 0..3 {
            let at = a.min + vec2(20.0 + 36.0 - 18.0 * i as f32, 20.0 + 18.0 * i as f32);
            let (k, u) = &covers[2 - i];
            artwork_at(ui, &self.images, Rect::from_min_size(at, Vec2s::sq(94.0)), u.as_deref(), k, 14.0, false, ph::MUSIC_NOTES);
        }
        let mut artists: Vec<String> = mix.iter().map(|t| t.artist.clone()).filter(|a| !a.is_empty()).collect();
        dedup_by(&mut artists, |a| a.clone());
        for (i, name) in artists.iter().take(3).enumerate() {
            text_at(ui, pos2(a.left() + 168.0, a.top() + 33.0 + 22.5 * i as f32), name, regular(14.0), ON_HEADER_MUTED, 180.0);
        }
        card_text(ui, a, "Ton mix du jour", &format!("{} titre{} d’après tes écoutes", mix.len(), if mix.len() > 1 { "s" } else { "" }));
        let play = Rect::from_min_size(a.right_bottom() - vec2(62.0, 62.0), Vec2s::sq(50.0));
        let pr = ui.interact(play, ui.id().with("mixplay"), Sense::click());
        ui.painter().rect_filled(play, CornerRadius::same(17), if pr.hovered() { mix_c(ACCENT, 0.12) } else { ACCENT });
        let src = self.player.is_source(mix);
        icon_char(ui, play.center(), play_icon(src && self.player.is_playing()), 23.0, ON_ACCENT, true);
        if pr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            if src {
                self.player.toggle();
            } else {
                self.play_tracks(mix.to_vec(), 0, "ton mix du jour");
            }
        } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.mix = Some(Load::ready(mix.to_vec()));
            self.open(Screen::Mix);
        }
    }

    /// Une carte : image, titre, sous-titre.
    fn card(&self, ui: &mut Ui, it: &CardItem, card_w: f32) -> egui::Response {
        let (r, resp) = ui.allocate_exact_size(vec2(card_w + 24.0, card_w + 76.0), Sense::click());
        if resp.contains_pointer() {
            ui.painter().rect_filled(r, CornerRadius::same(18), SURFACE);
        }
        let art = card_art(r, card_w);
        if it.round {
            avatar_at(ui, &self.images, art, it.image.as_deref(), &it.key, &it.title);
        } else {
            artwork_at(ui, &self.images, art, it.image.as_deref(), &it.key, 16.0, false, ph::MUSIC_NOTES);
        }
        card_text(ui, art, &it.title, &it.sub);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    /// Rangée horizontale de cartes ; renvoie l'indice cliqué.
    pub(super) fn card_row(&mut self, ui: &mut Ui, id: &str, items: &[CardItem], card_w: f32) -> Option<usize> {
        self.row_with(ui, id, items, card_w, |_, _, _, _| {})
    }

    /// Comme `card_row`, avec un bouton lecture au survol : `screens` dit ce que lance chaque carte.
    pub(super) fn play_row(&mut self, ui: &mut Ui, id: &str, items: &[CardItem], screens: &[Screen], card_w: f32) -> Option<usize> {
        self.row_with(ui, id, items, card_w, |app, ui, i, card| app.pick_button(ui, card_art(card.rect, card_w), &screens[i], card.contains_pointer(), None))
    }

    /// `extras` ajoute ce qui va avec une carte : bouton lecture, menu du clic droit.
    fn row_with(&mut self, ui: &mut Ui, id: &str, items: &[CardItem], card_w: f32, extras: impl Fn(&mut App, &mut Ui, usize, &egui::Response)) -> Option<usize> {
        let mut clicked = None;
        egui::ScrollArea::horizontal().id_salt(("row", id)).auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, it) in items.iter().enumerate() {
                    let card = self.card(ui, it, card_w);
                    extras(self, ui, i, &card);
                    if card.clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
        clicked
    }

    /* ---------- Recherche ---------- */

    fn search_page(&mut self, ui: &mut Ui) {
        // Recherche lancée 300 ms après la dernière frappe.
        let q = self.search_q.trim().to_string();
        if let Some(at) = self.search_edited {
            if at.elapsed() >= Duration::from_millis(300) {
                self.search_edited = None;
                if q.is_empty() {
                    self.search = None;
                } else if self.search.as_ref().map(|s| s.0 != q).unwrap_or(true) {
                    let api = self.api.clone();
                    let mine = self.my_playlists();
                    let q2 = q.clone();
                    self.search = Some((
                        q.clone(),
                        Load::spawn(&self.ctx, move || {
                            let results = api.search_all(&q2).map_err(|e| e.message)?;
                            let playlists = api.search_playlists(&q2, &mine);
                            Ok(SearchData { results, playlists })
                        }),
                    ));
                }
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
        let Some((_, load)) = self.search.clone() else {
            self.before_typing(ui);
            return;
        };
        ui.horizontal(|ui| {
            for (i, n) in ["Tout", "Titres", "Artistes", "Albums", "Playlists"].iter().enumerate() {
                if chip(ui, n, self.search_filter == i).clicked() {
                    self.search_filter = i;
                }
            }
        });
        let Some(res) = load.get() else {
            spinner(ui);
            return;
        };
        let d = match res.as_ref() {
            Ok(d) => d,
            Err(e) => {
                center_message(ui, &first_line(e), None);
                return;
            }
        };
        let r = &d.results;
        if r.is_empty() && d.playlists.is_empty() {
            center_message(ui, &format!("Aucun résultat pour « {} ».", self.search_q.trim()), None);
            return;
        }
        let f = self.search_filter;
        let none = match f {
            1 if r.tracks.is_empty() => Some("Aucun titre trouvé."),
            2 if r.artists.is_empty() => Some("Aucun artiste trouvé."),
            3 if r.albums.is_empty() => Some("Aucun album trouvé."),
            4 if d.playlists.is_empty() => Some("Aucune de tes playlists ne porte ce nom."),
            _ => None,
        };
        if let Some(msg) = none {
            ui.add_space(20.0);
            center_message(ui, msg, None);
            return;
        }
        if f == 0 && !(r.tracks.is_empty() && r.artists.is_empty()) {
            ui.add_space(12.0);
            let w = ui.available_width();
            let left_w = (w * 0.42).min(420.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    section_title(ui, "Meilleur résultat", None);
                    self.best_result(ui, r, left_w);
                });
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "Titres", None);
                    let tracks: Vec<Track> = r.tracks.iter().take(5).cloned().collect();
                    self.track_list(ui, &tracks, "ta recherche", false, None, false);
                });
            });
        }
        if (f == 0 || f == 1) && f == 1 {
            section_title(ui, "Titres", None);
            let tracks = r.tracks.clone();
            self.track_list(ui, &tracks, "ta recherche", true, None, true);
        }
        if (f == 0 || f == 2) && !r.artists.is_empty() {
            section_title(ui, "Artistes", None);
            let items: Vec<CardItem> = r.artists.iter().map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.name.clone(), sub: "Artiste".into(), round: true }).collect();
            if let Some(i) = self.play_row(ui, "sart", &items, &r.artists.iter().map(artist_screen).collect::<Vec<_>>(), 150.0) {
                let a = r.artists[i].clone();
                genres::remember(&Found::Artist(a.clone()));
                self.open(Screen::Artist(a.id.clone(), Some(a)));
            }
        }
        if (f == 0 || f == 3) && !r.albums.is_empty() {
            section_title(ui, "Albums", None);
            let items: Vec<CardItem> = r.albums.iter().map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.title.clone(), sub: a.artist.clone().unwrap_or_default(), round: false }).collect();
            if let Some(i) = self.play_row(ui, "salb", &items, &r.albums.iter().map(album_screen).collect::<Vec<_>>(), 150.0) {
                let a = r.albums[i].clone();
                genres::remember(&Found::Album { id: a.id.clone(), title: a.title.clone(), artist: a.artist.clone(), image: a.image.clone() });
                self.open(Screen::Album(a.id.clone(), Some(a)));
            }
        }
        if (f == 0 || f == 4) && !d.playlists.is_empty() {
            section_title(ui, "Playlists", None);
            let items: Vec<CardItem> = d.playlists.iter().map(|p| CardItem { key: p.id.clone(), image: self.playlist_look(&p.id, p.image.as_deref()).0, title: p.name.clone(), sub: "Playlist".into(), round: false }).collect();
            if let Some(i) = self.play_row(ui, "spl", &items, &d.playlists.iter().map(playlist_screen).collect::<Vec<_>>(), 150.0) {
                let p = d.playlists[i].clone();
                genres::remember(&Found::Playlist { id: p.id.clone(), name: p.name.clone(), image: p.image.clone() });
                self.open(Screen::Playlist(p.id.clone(), Some(p)));
            }
        }
    }

    /// Page de recherche avant la frappe : recherches récentes, puis les styles à parcourir.
    fn before_typing(&mut self, ui: &mut Ui) {
        let hidden = crate::api::hidden_playlists();
        let recent: Vec<Found> = genres::recent().into_iter().filter(|f| !matches!(f, Found::Playlist { id, .. } if hidden.contains(id))).collect();
        if !recent.is_empty() {
            if section_title(ui, "Recherches récentes", Some("Effacer")) {
                genres::forget(genres::ALL);
            }
            self.recent_row(ui, &recent);
        }
        section_title(ui, "Parcourir par style", None);
        ui.add_space(8.0);
        let styles = self.styles();
        self.style_tiles(ui, &styles);
    }

    /// Les styles du plus au moins écouté, rangés à l'ouverture de la page, pas pendant qu'elle est affichée.
    pub(super) fn styles(&mut self) -> Vec<&'static genres::Genre> {
        let pass = self.ctx.cumulative_pass_nr();
        if self.tiles.0 + 2 < pass || self.tiles.1.is_empty() {
            self.tiles.1 = genres::by_taste(&genres::heard());
            genres::ask_heard(self.api.clone());
        }
        self.tiles.0 = pass;
        self.tiles.1.clone()
    }

    pub(super) fn style_tiles(&mut self, ui: &mut Ui, styles: &[&'static genres::Genre]) {
        const GAP: f32 = 12.0;
        let w = (ui.available_width() - 3.0 * GAP) / 4.0;
        for line in styles.chunks(4) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for g in line {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 104.0), Sense::click());
                    let color = playlists::parse_hex(g.color).unwrap_or(SURFACE);
                    let bg = playlists::tile(color);
                    let over = resp.contains_pointer();
                    ui.painter().rect_filled(r, CornerRadius::same(18), if over { mix_c(bg, 0.06) } else { bg });
                    let corner = Rect::from_min_max(pos2(r.right() - r.height(), r.top()), r.max);
                    if let Some(t) = self.images.get(ui.ctx(), &format!("tile:{}:{}", g.motif, g.color), 208) {
                        ui.painter().image(t.id(), corner, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    let name = wrapped(ui, g.name, extrabold(16.0), TEXT, (w - 28.0) * 0.62, 3);
                    ui.painter().galley(r.min + vec2(14.0, 12.0), name, TEXT);
                    // Toujours là sur le style en cours, au survol sur les autres.
                    let what = Screen::Genre(g.id.into());
                    let play = Rect::from_min_size(r.right_bottom() - vec2(54.0, 54.0), Vec2s::sq(44.0));
                    self.pick_button_at(ui, play, &what, over || self.player.plays_from(g.name), None);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.open(what);
                    }
                }
            });
            ui.add_space(GAP - ui.spacing().item_spacing.y);
        }
    }

    fn recent_row(&mut self, ui: &mut Ui, recent: &[Found]) {
        let (mut opened, mut dropped) = (None, None);
        egui::ScrollArea::horizontal().id_salt(("row", "recherches")).auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for f in recent {
                    let with = |kind: &str, by: Option<&String>| by.filter(|b| !b.is_empty()).map_or(kind.to_string(), |b| format!("{kind} · {b}"));
                    let item = match f {
                        Found::Artist(a) => CardItem { key: a.id.clone(), image: a.image.clone(), title: a.name.clone(), sub: "Artiste".into(), round: true },
                        Found::Album { id, title, artist, image } => CardItem { key: id.clone(), image: image.clone(), title: title.clone(), sub: with("Album", artist.as_ref()), round: false },
                        Found::Playlist { id, name, image } => CardItem { key: id.clone(), image: self.playlist_look(id, image.as_deref()).0, title: name.clone(), sub: "Playlist".into(), round: false },
                        Found::Track(t) => CardItem { key: t.album_id.clone().unwrap_or_else(|| t.id.clone()), image: t.thumbnail.clone(), title: t.title.clone(), sub: with("Titre", Some(&t.artist)), round: false },
                    };
                    let card = self.card(ui, &item, 140.0);
                    let (art, over) = (card_art(card.rect, 140.0), card.contains_pointer());
                    match f {
                        Found::Track(t) => {
                            if self.track_button(ui, art, &t.id, over, false, None) {
                                self.play_tracks(vec![t.clone()], 0, &t.title);
                            }
                            self.track_context(&card, t);
                        }
                        _ => self.pick_button(ui, art, &found_screen(f), over, None),
                    }
                    let x = Rect::from_center_size(card.rect.right_top() + vec2(-34.0, 34.0), Vec2s::sq(32.0));
                    let xr = ui.interact(x, ui.id().with(("retirer", f.key())), Sense::click());
                    if card.contains_pointer() {
                        ui.painter().circle_filled(x.center(), 16.0, if xr.hovered() { TRACK } else { SURFACE2 });
                        icon_char(ui, x.center(), ph::X, 14.0, TEXT, false);
                    }
                    if xr.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Retirer").clicked() {
                        dropped = Some(f.key());
                    } else if card.clicked() {
                        opened = Some(f.clone());
                    }
                }
            });
        });
        if let Some(key) = dropped {
            genres::forget(&key);
        }
        if let Some(f) = opened {
            genres::remember(&f);
            match f {
                Found::Track(t) => {
                    let title = t.title.clone();
                    self.play_tracks(vec![t], 0, &title);
                }
                _ => self.open(found_screen(&f)),
            }
        }
    }

    /// Page d'un style : les artistes du jour et leurs titres.
    fn genre_page(&mut self, ui: &mut Ui, id: &str) {
        let Some(g) = genres::genre(id) else { return };
        let day = crate::reco::today();
        if self.genres.get(id).is_none_or(|(d, _)| *d != day) {
            self.load_genre(g);
        }
        let res = self.genres[id].1.get();
        let no = crate::api::disliked();
        let page = res.as_ref().and_then(|r| r.as_ref().as_ref().ok()).filter(|p| !p.artists.is_empty());
        let tracks: Vec<Track> = page.iter().flat_map(|p| &p.tracks).filter(|t| !no.contains(&t.id)).cloned().collect();
        let sub = if page.is_some() { format!("{} · nouveau choix chaque jour", titles(tracks.len())) } else { String::new() };
        let color = playlists::parse_hex(g.color).map(playlists::header);
        self.collection_header(ui, id, Some(&format!("drawn:{}::{}", g.motif, g.color)), "Style", g.name, &sub, "", color, false);
        let Some(page) = page else {
            match res.as_ref().map(|r| r.as_ref()) {
                None => spinner(ui),
                Some(r) => {
                    let e = r.as_ref().err().map_or("Aucun titre.".to_string(), |e| first_line(e));
                    if center_message(ui, &e, Some("Réessayer")) {
                        self.genres.remove(id);
                    }
                }
            }
            return;
        };
        self.play_buttons(ui, &tracks, g.name, |_, _| {});
        section_title(ui, "Artistes", None);
        let items: Vec<CardItem> = page.artists.iter().map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.name.clone(), sub: "Artiste".into(), round: true }).collect();
        if let Some(i) = self.play_row(ui, id, &items, &page.artists.iter().map(artist_screen).collect::<Vec<_>>(), 150.0) {
            let a = page.artists[i].clone();
            self.open(Screen::Artist(a.id.clone(), Some(a)));
        }
        section_title(ui, "Titres", None);
        self.track_list(ui, &tracks, g.name, true, None, true);
    }

    fn best_result(&mut self, ui: &mut Ui, r: &SearchResults, w: f32) {
        // Artiste dont le nom correspond, sinon premier titre.
        let artist = crate::api::search::best_artist(self.search_q.trim(), r).cloned();
        let (r_card, resp) = ui.allocate_exact_size(vec2(w, 270.0), Sense::click());
        ui.painter().rect_filled(r_card, CornerRadius::same(24), if resp.hovered() { mix_c(HEADER, 0.05) } else { HEADER });
        let play = Rect::from_center_size(pos2(r_card.right() - 48.0, r_card.bottom() - 48.0), Vec2s::sq(52.0));
        let pr = ui.interact(play, ui.id().with("bestplay"), Sense::click());
        if let Some(a) = artist {
            let art = Rect::from_min_size(r_card.min + vec2(22.0, 22.0), Vec2s::sq(110.0));
            artwork_at(ui, &self.images, art, a.image.as_deref(), &a.id, 0.0, true, ph::USER);
            let nr = text_at(ui, pos2(r_card.left() + 22.0, art.bottom() + 16.0), &a.name, extrabold(30.0), TEXT, w - 44.0);
            tag(ui, pos2(r_card.left() + 22.0, nr.bottom() + 12.0), "Artiste");
            ui.painter().rect_filled(play, CornerRadius::same(18), ACCENT);
            icon_char(ui, play.center(), egui_phosphor::fill::PLAY, 22.0, ON_ACCENT, true);
            if pr.clicked() || resp.clicked() {
                genres::remember(&Found::Artist(a.clone()));
            }
            if pr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let api = self.api.clone();
                let play = self.starter();
                let id = a.id.clone();
                let name = a.name.clone();
                std::thread::spawn(move || {
                    if let Ok(p) = api.artist(&id) {
                        if !p.top_tracks.is_empty() {
                            play(p.top_tracks, 0, &name);
                        }
                    }
                });
            } else if resp.clicked() {
                self.open(Screen::Artist(a.id.clone(), Some(a)));
            }
        } else if let Some(t) = r.tracks.first().cloned() {
            self.track_context(&resp, &t);
            let art = Rect::from_min_size(r_card.min + vec2(22.0, 22.0), Vec2s::sq(110.0));
            artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), 16.0, false, ph::MUSIC_NOTES);
            let tr = text_at(ui, pos2(r_card.left() + 22.0, art.bottom() + 16.0), &t.title, extrabold(28.0), TEXT, w - 44.0);
            // L'étiquette suit le nom de l'artiste : placée depuis le bas, elle le chevauchait.
            let ar = text_at(ui, pos2(r_card.left() + 22.0, tr.bottom() + 2.0), &t.artist, semibold(14.0), ON_HEADER_MUTED, w - 120.0);
            tag(ui, pos2(r_card.left() + 22.0, ar.bottom() + 10.0), "Titre");
            ui.painter().rect_filled(play, CornerRadius::same(18), ACCENT);
            icon_char(ui, play.center(), egui_phosphor::fill::PLAY, 22.0, ON_ACCENT, true);
            if pr.clicked() || resp.clicked() {
                genres::remember(&Found::Track(t));
                self.play_tracks(r.tracks.clone(), 0, "ta recherche");
            }
        }
    }

    /* ---------- Album / artiste / playlist ---------- */

    #[allow(clippy::too_many_arguments)]
    pub(super) fn collection_header(&mut self, ui: &mut Ui, key: &str, image: Option<&str>, kind: &str, title: &str, sub: &str, desc: &str, color: Option<Color32>, round: bool) -> Rect {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 260.0), Sense::hover());
        let tint = color.unwrap_or_else(|| self.tint_for(image, key));
        ui.painter().rect_filled(r, CornerRadius::same(24), tint);
        let art = Rect::from_min_size(r.min + vec2(28.0, 28.0), Vec2s::sq(204.0));
        let hi = image.map(|u| self.images.hi(u));
        artwork_at(ui, &self.images, art, hi.as_deref().or(image), key, 18.0, round, if round { ph::USER } else { ph::MUSIC_NOTES });
        let tx = art.right() + 28.0;
        let tw = r.right() - tx - 28.0;
        // Avec une description, tout remonte d'une ligne.
        let tg = wrapped(ui, title, extrabold(if title.len() > 28 { 32.0 } else { 44.0 }), TEXT, tw, 2);
        let th = tg.size().y;
        // Un titre sur deux lignes ne doit pas pousser la dernière ligne hors de l'en-tête.
        let below = 30.0 + th + if desc.is_empty() { 20.0 } else { 44.0 };
        let top = (r.top() + if desc.is_empty() { 92.0 } else { 68.0 }).min(r.bottom() - 28.0 - below);
        text_at(ui, pos2(tx, top), kind, bold(13.0), ON_HEADER_MUTED, tw);
        ui.painter().galley(pos2(tx, top + 22.0), tg, TEXT);
        let mut y = top + 30.0 + th;
        if !desc.is_empty() {
            text_at(ui, pos2(tx, y), &desc.replace('\n', " "), regular(14.0), TEXT, tw);
            y += 24.0;
        }
        text_at(ui, pos2(tx, y), sub, semibold(14.0), ON_HEADER_MUTED, tw);
        r
    }

    /// Boutons sous l'en-tête : lecture, aléatoire, + actions.
    fn play_buttons(&mut self, ui: &mut Ui, tracks: &[Track], label_src: &str, extra: impl FnOnce(&mut App, &mut Ui)) {
        ui.add_space(16.0);
        let accent = self.page_accent;
        let playlist = self.open_playlist();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2s::sq(56.0), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(18), if resp.hovered() { mix_c(accent, 0.12) } else { accent });
            let src = self.player.is_source(tracks) || playlist.is_none() && self.player.plays_from(label_src);
            icon_char(ui, rect.center(), play_icon(src && self.player.is_playing()), 24.0, ON_ACCENT, true);
            if src && resp.clicked() {
                self.player.toggle();
            } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !tracks.is_empty() {
                self.start_list(tracks.to_vec(), label_src, playlist.clone());
            }
            if icon_button(ui, ph::SHUFFLE, 44.0, 20.0, Some(SURFACE), TEXT, false).on_hover_text("Lecture aléatoire").clicked() && !tracks.is_empty() {
                if !self.player.shuffle() {
                    self.player.toggle_shuffle();
                }
                let start = (crate::auth::now() as usize) % tracks.len();
                self.play_playlist(tracks.to_vec(), start, label_src, playlist.clone());
            }
            extra(self, ui);
        });
        ui.add_space(8.0);
    }

    fn album_page(&mut self, ui: &mut Ui, id: &str, preview: Option<Album>) {
        if !self.albums.contains_key(id) {
            self.load_album(id);
        }
        let res = self.albums.get(id).and_then(|l| l.get());
        let page = res.as_ref().and_then(|r| r.as_ref().as_ref().ok());
        let known = preview.as_ref().map(|a| a.title.clone());
        let mut album = page.map(|p| p.album.clone()).or(preview).unwrap_or(Album { id: id.into(), title: "Album".into(), ..Default::default() });
        let tracks: Vec<Track> = page.map(|p| p.tracks.clone()).unwrap_or_default();
        album.title = crate::api::normalize::album_title(&album.title, known.as_deref(), &tracks);
        let total: f64 = tracks.iter().filter_map(|t| t.duration).sum();
        let sub = [album.artist.clone().unwrap_or_default(), if tracks.is_empty() { String::new() } else { titles(tracks.len()) }, if total > 0.0 { format!("{} min", (total / 60.0).round()) } else { String::new() }]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        self.collection_header(ui, &album.id, album.image.as_deref(), "Album", &album.title, &sub, "", None, false);
        let a2 = album.clone();
        self.play_buttons(ui, &tracks, &album.title, move |app, ui| {
            let saved = app.is_album_saved(&a2.id);
            if icon_button(ui, ph::HEART, 44.0, 20.0, Some(SURFACE), if saved { ACCENT } else { TEXT }, saved).on_hover_text(if saved { "Retirer de ta bibliothèque" } else { "Ajouter à ta bibliothèque" }).clicked() {
                app.toggle_album_saved(&a2);
            }
        });
        match res.as_deref() {
            None => spinner(ui),
            Some(Err(e)) => {
                if center_message(ui, &first_line(e), Some("Réessayer")) {
                    self.albums.remove(id);
                }
            }
            Some(Ok(_)) => self.track_list(ui, &tracks, &album.title, false, None, true),
        }
    }

    fn artist_page(&mut self, ui: &mut Ui, id: &str, preview: Option<Artist>) {
        if !self.artists.contains_key(id) {
            self.load_artist(id);
        }
        let res = self.artists.get(id).and_then(|l| l.get());
        let page = res.as_ref().and_then(|r| r.as_ref().as_ref().ok()).cloned();
        let mut artist = page.as_ref().map(|p| p.artist.clone()).or(preview.clone()).unwrap_or(Artist { id: id.into(), name: "Artiste".into(), image: None });
        if artist.image.is_none() {
            artist.image = preview.and_then(|p| p.image);
        }
        let n_albums = page.as_ref().map(|p| p.albums.len()).unwrap_or(0);

        // En-tête : photo ronde, « Artiste », nom en grand, nombre d'albums.
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 268.0), Sense::hover());
        let tint = if artist.image.is_some() { self.tint_for(artist.image.as_deref(), &artist.id) } else { mix(HEADER, color_for(&artist.id), 0.5) };
        ui.painter().rect_filled(r, CornerRadius::same(24), tint);
        let photo = Rect::from_min_size(pos2(r.left() + 28.0, r.bottom() - 228.0), Vec2s::sq(200.0));
        // Ombre douce et centrée sous la photo ronde.
        ui.painter().add(egui::epaint::Shadow { offset: [0, 6], blur: 36, spread: 0, color: Color32::from_black_alpha(70) }.as_shape(photo, CornerRadius::same(100)));
        let hi = artist.image.as_deref().map(|u| self.images.hi(u));
        avatar_at(ui, &self.images, photo, hi.as_deref().or(artist.image.as_deref()), &artist.id, &artist.name);
        let tx = photo.right() + 28.0;
        let tw = r.right() - tx - 28.0;
        let mut size = 64.0;
        while size > 32.0 && galley(ui, &artist.name, extrabold(size), TEXT, 10_000.0).size().x > tw {
            size -= 4.0;
        }
        let name_g = wrapped(ui, &artist.name, extrabold(size), TEXT, tw, 2);
        let n_tracks = page.as_ref().map(|p| p.top_tracks.len()).unwrap_or(0);
        let sub = if n_albums > 0 {
            format!("{n_albums} album{}", if n_albums > 1 { "s" } else { "" })
        } else if n_tracks > 0 {
            format!("{n_tracks} titre{}", if n_tracks > 1 { "s" } else { "" })
        } else {
            String::new()
        };
        let bottom = photo.bottom() - if sub.is_empty() { 4.0 } else { 30.0 };
        let name_top = bottom - name_g.size().y;
        text_at(ui, pos2(tx, name_top - 24.0), "Artiste", bold(13.0), ON_HEADER_MUTED, tw);
        ui.painter().galley(pos2(tx, name_top), name_g, TEXT);
        if !sub.is_empty() {
            text_at(ui, pos2(tx, bottom + 12.0), &sub, semibold(14.0), ON_HEADER_MUTED, tw);
        }

        // Boutons : lecture, aléatoire, suivre, options.
        let top: Vec<Track> = page.as_ref().map(|p| p.top_tracks.clone()).unwrap_or_default();
        ui.add_space(22.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2s::sq(60.0), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(20), if resp.hovered() { mix_c(ACCENT, 0.12) } else { ACCENT });
            let src = self.player.is_source(&top);
            icon_char(ui, rect.center(), play_icon(src && self.player.is_playing()), 26.0, ON_ACCENT, true);
            if src && resp.clicked() {
                self.player.toggle();
            } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Lire les titres phares").clicked() && !top.is_empty() {
                if self.player.shuffle() {
                    self.player.toggle_shuffle();
                }
                self.play_tracks(top.clone(), 0, &artist.name);
            }
            let (rect, resp) = ui.allocate_exact_size(Vec2s::sq(48.0), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(16), if resp.hovered() { SURFACE2 } else { SURFACE });
            icon_char(ui, rect.center(), ph::SHUFFLE, 20.0, TEXT, false);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Lecture aléatoire").clicked() && !top.is_empty() {
                if !self.player.shuffle() {
                    self.player.toggle_shuffle();
                }
                let start = (crate::auth::now() as usize) % top.len();
                self.play_tracks(top.clone(), start, &artist.name);
            }
            // Suivre / Abonné (impossible sans id SB'Music)
            let can_follow = true;
            let following = self.is_following(&artist.id);
            if can_follow {
            let label_txt = if following { "Abonné" } else { "Suivre" };
            let g = galley(ui, label_txt, bold(15.0), TEXT, 300.0);
            let bw = 20.0 + 18.0 + 8.0 + g.size().x + 20.0;
            let (rect, resp) = ui.allocate_exact_size(vec2(bw, 48.0), Sense::click());
            let cr = CornerRadius::same(16);
            if following {
                ui.painter().rect_filled(rect, cr, if resp.hovered() { mix(SURFACE2, TEXT, 0.06) } else { SURFACE2 });
                icon_char(ui, pos2(rect.left() + 29.0, rect.center().y), ph::CHECK, 18.0, ACCENT, false);
            } else {
                if resp.hovered() {
                    ui.painter().rect_filled(rect, cr, SURFACE);
                }
                ui.painter().rect_stroke(rect.shrink(0.75), cr, egui::Stroke::new(1.5, if resp.hovered() { TEXT } else { MUTED }), egui::StrokeKind::Inside);
                icon_char(ui, pos2(rect.left() + 29.0, rect.center().y), ph::PLUS, 18.0, TEXT, false);
            }
            ui.painter().galley(pos2(rect.left() + 46.0, rect.center().y - g.size().y / 2.0), g, TEXT);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let a = artist.clone();
                self.toggle_follow(&a);
            }
            }
            // Options
            let (rect, resp) = ui.allocate_exact_size(Vec2s::sq(48.0), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(16), if resp.hovered() { SURFACE2 } else { SURFACE });
            icon_char(ui, rect.center(), ph::DOTS_THREE, 22.0, TEXT, false);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Plus d'options");
            let mut act = 0;
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(220.0);
                if can_follow && ui.button(if following { "Ne plus suivre" } else { "Suivre" }).clicked() {
                    act = 1;
                }
                ui.add_enabled_ui(!top.is_empty(), |ui| {
                    if ui.button("Lire ensuite les titres phares").clicked() {
                        act = 2;
                    }
                    if ui.button("Ajouter les titres phares à la file").clicked() {
                        act = 3;
                    }
                });
            });
            match act {
                1 => {
                    let a = artist.clone();
                    self.toggle_follow(&a);
                }
                2 => {
                    for t in top.iter().rev() {
                        self.play_after(t.clone());
                    }
                    self.toast("Titres phares lus ensuite");
                }
                3 => {
                    for t in &top {
                        self.play_later(t.clone());
                    }
                    self.toast("Titres phares ajoutés à la file d'attente");
                }
                _ => {}
            }
        });
        ui.add_space(10.0);

        match res.as_deref() {
            None => spinner(ui),
            Some(Err(e)) => {
                if center_message(ui, &first_line(e), Some("Réessayer")) {
                    self.artists.remove(id);
                }
            }
            Some(Ok(p)) => {
                if p.top_tracks.is_empty() && p.albums.is_empty() && p.related.is_empty() {
                    center_message(ui, "Rien à afficher pour cet artiste pour l'instant.", None);
                }
                if !p.top_tracks.is_empty() {
                    let expanded = self.artist_expanded.contains(id);
                    // Dépliée, la liste montre d'abord les titres déjà là, puis tous dès qu'ils arrivent.
                    let all = if expanded {
                        if !self.artist_all.contains_key(id) {
                            let (api, page) = (self.api.clone(), p.clone());
                            self.artist_all.insert(id.to_string(), Load::spawn(&self.ctx, move || Ok(api.all_artist_tracks(&page))));
                        }
                        self.artist_all.get(id).map(|l| l.get().and_then(|r| r.as_ref().as_ref().ok().cloned()))
                    } else {
                        None
                    };
                    let loading = matches!(all, Some(None));
                    let shown: Vec<Track> = match all {
                        Some(Some(list)) => list,
                        Some(None) => p.top_tracks.clone(),
                        None => p.top_tracks.iter().take(5).cloned().collect(),
                    };
                    let title = if expanded && !loading { format!("Toutes les chansons ({})", shown.len()) } else { "Titres phares".into() };
                    section_title(ui, &title, None);
                    self.track_list(ui, &shown, &artist.name, true, None, true);
                    if loading {
                        spinner(ui);
                    } else {
                        ui.add_space(6.0);
                        let txt = if expanded { "Afficher moins" } else { "Voir toutes les chansons" };
                        let g = galley(ui, txt, bold(13.0), TEXT, 300.0);
                        let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 32.0, 40.0), Sense::click());
                        ui.painter().rect_filled(rect, CornerRadius::same(14), if resp.hovered() { SURFACE2 } else { SURFACE });
                        ui.painter().galley(rect.center() - g.size() / 2.0, g, TEXT);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if expanded {
                                self.artist_expanded.remove(id);
                            } else {
                                self.artist_expanded.insert(id.to_string());
                            }
                        }
                    }
                }
                if !p.albums.is_empty() {
                    section_title(ui, "Albums", None);
                    let items: Vec<CardItem> = p.albums.iter().map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.title.clone(), sub: album_kind_year(a), round: false }).collect();
                    if let Some(i) = self.play_grid(ui, &items, &p.albums.iter().map(album_screen).collect::<Vec<_>>(), 168.0) {
                        let a = p.albums[i].clone();
                        self.open(Screen::Album(a.id.clone(), Some(a)));
                    }
                }
                if !p.related.is_empty() {
                    section_title(ui, "Artistes similaires", None);
                    let items: Vec<CardItem> = p.related.iter().take(12).map(|a| CardItem { key: a.id.clone(), image: a.image.clone(), title: a.name.clone(), sub: "Artiste".into(), round: true }).collect();
                    if let Some(i) = self.play_grid(ui, &items, &p.related.iter().take(12).map(artist_screen).collect::<Vec<_>>(), 150.0) {
                        let a = p.related[i].clone();
                        self.open(Screen::Artist(a.id.clone(), Some(a)));
                    }
                }
                ui.add_space(24.0);
            }
        }
    }

    /// Grille de cartes qui remplit la largeur (colonnes d'au moins `min_w`).
    pub(super) fn card_grid(&mut self, ui: &mut Ui, items: &[CardItem], min_w: f32) -> Option<usize> {
        self.play_grid(ui, items, &[], min_w)
    }

    /// Comme `card_grid`, avec un bouton lecture au survol : `screens` dit ce que lance chaque carte.
    fn play_grid(&mut self, ui: &mut Ui, items: &[CardItem], screens: &[Screen], min_w: f32) -> Option<usize> {
        let gap = 16.0;
        let w = ui.available_width();
        let cols = (((w + gap) / (min_w + gap)).floor() as usize).max(1);
        let cell = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let art_w = cell - 24.0;
        let h = art_w + 24.0 + 50.0;
        let mut clicked = None;
        for (row, chunk) in items.chunks(cols).enumerate() {
            if row > 0 {
                ui.add_space(gap);
            }
            let (row_rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            for (j, it) in chunk.iter().enumerate() {
                let i = row * cols + j;
                let r = Rect::from_min_size(pos2(row_rect.left() + j as f32 * (cell + gap), row_rect.top()), vec2(cell, h));
                let resp = ui.interact(r, ui.id().with(("grid", &it.key, i)), Sense::click());
                let over = resp.contains_pointer();
                if over {
                    ui.painter().rect_filled(r, CornerRadius::same(24), SURFACE);
                }
                let art = Rect::from_min_size(r.min + vec2(12.0, 12.0), Vec2s::sq(art_w));
                if it.round {
                    avatar_at(ui, &self.images, art, it.image.as_deref(), &it.key, &it.title);
                    let g = galley(ui, &it.title, bold(14.0), TEXT, art_w);
                    let gw = g.size().x;
                    ui.painter().galley(pos2(art.center().x - gw / 2.0, art.bottom() + 10.0), g, TEXT);
                    let g2 = galley(ui, &it.sub, regular(12.0), MUTED, art_w);
                    let gw2 = g2.size().x;
                    ui.painter().galley(pos2(art.center().x - gw2 / 2.0, art.bottom() + 30.0), g2, MUTED);
                } else {
                    artwork_at(ui, &self.images, art, it.image.as_deref(), &it.key, 18.0, false, ph::VINYL_RECORD);
                    let tr = text_at(ui, pos2(art.left(), art.bottom() + 10.0), &it.title, bold(14.0), TEXT, art_w);
                    text_at(ui, pos2(art.left(), tr.bottom() + 2.0), &it.sub, regular(12.0), MUTED, art_w);
                }
                if let Some(what) = screens.get(i) {
                    self.pick_button(ui, art, what, over, None);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
        }
        clicked
    }

    fn playlist_page(&mut self, ui: &mut Ui, id: &str, preview: Option<Playlist>) {
        if !self.playlist_pages.contains_key(id) {
            self.load_playlist(id);
        }
        let res = self.playlist_pages.get(id).and_then(|l| l.get());
        let page = res.as_ref().and_then(|r| r.as_ref().as_ref().ok());
        let mut pl = page.map(|p| p.playlist.clone()).or(preview).unwrap_or(Playlist { id: id.into(), name: "Playlist".into(), ..Default::default() });
        if pl.name == "Playlist" {
            if let Some(p) = self.my_playlists().into_iter().find(|p| p.id == id) {
                pl.name = p.name;
            }
        }
        let tracks: Vec<Track> = page.map(|p| p.tracks.clone()).unwrap_or_default();
        pl.name = self.playlist_name(id, &pl.name);
        let style = self.playlist_style(id);
        let (cover, color) = self.playlist_look(id, pl.image.as_deref());
        let image = cover.or_else(|| tracks.first().and_then(|t| t.thumbnail.clone()));
        let mine = self.my_playlists().iter().any(|p| p.id == id);
        let mut sub = titles(tracks.len());
        if let Some(s) = &style {
            sub += &match s.transition {
                Fade::App => " · transition de l'appli".to_string(),
                Fade::Dj => format!(" · transition DJ {} s", s.secs()),
                Fade::Fade => format!(" · fondu {} s", s.secs()),
                Fade::Off => " · sans transition".to_string(),
            };
        }
        let desc = style.map(|s| s.description.trim().to_string()).unwrap_or_default();
        self.collection_header(ui, &pl.id, image.as_deref(), "Playlist", &pl.name, &sub, &desc, color.map(playlists::header), false);
        self.page_accent = color.map_or(ACCENT, playlists::vivid);
        let p2 = pl.clone();
        self.play_buttons(ui, &tracks, &pl.name, move |app, ui| {
            if mine {
                if icon_button(ui, ph::PENCIL_SIMPLE, 44.0, 20.0, Some(SURFACE), TEXT, false).on_hover_text("Personnaliser").clicked() {
                    app.edit_playlist(&p2.id, &p2.name);
                }
                if icon_button(ui, ph::TRASH, 44.0, 20.0, Some(SURFACE), TEXT, false).on_hover_text("Supprimer").clicked() {
                    app.dialog = Some(NameDialog::ConfirmDelete { id: p2.id.clone(), name: p2.name.clone() });
                }
            }
        });
        match res.as_deref() {
            None => spinner(ui),
            Some(Err(e)) => {
                if center_message(ui, &first_line(e), Some("Réessayer")) {
                    self.playlist_pages.remove(id);
                }
            }
            Some(Ok(_)) if tracks.is_empty() => {
                center_message(ui, "Cette playlist est vide. Ajoute des titres avec un clic droit sur un titre.", None);
            }
            Some(Ok(_)) => self.track_list(ui, &tracks, &pl.name, true, if mine { Some(id) } else { None }, true),
        }        self.page_accent = ACCENT;
    }

    /// La playlist de la page affichée.
    fn open_playlist(&self) -> Option<String> {
        match &self.screen {
            Screen::Playlist(id, _) => Some(id.clone()),
            _ => None,
        }
    }

    fn simple_list_page(&mut self, ui: &mut Ui, title: &str, color: Color32, icon: &str, load: Option<Load<Vec<Track>>>, label_src: &str) -> bool {
        let res = load.as_ref().and_then(|l| l.get());
        let tracks: Vec<Track> = res.as_ref().and_then(|r| r.as_ref().as_ref().ok()).cloned().unwrap_or_default();
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 260.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(24), mix(HEADER, color, 0.35));
        let art = Rect::from_min_size(r.min + vec2(28.0, 28.0), Vec2s::sq(204.0));
        ui.painter().rect_filled(art, CornerRadius::same(18), color);
        icon_char(ui, art.center(), icon, 80.0, TEXT, icon == ph::HEART);
        let tx = art.right() + 28.0;
        text_at(ui, pos2(tx, r.top() + 92.0), "Playlist", bold(13.0), ON_HEADER_MUTED, 300.0);
        text_at(ui, pos2(tx, r.top() + 112.0), title, extrabold(44.0), TEXT, r.right() - tx - 28.0);
        text_at(ui, pos2(tx, r.top() + 172.0), &titles(tracks.len()), semibold(14.0), ON_HEADER_MUTED, 300.0);
        self.play_buttons(ui, &tracks, label_src, |_, _| {});
        match res.as_deref() {
            None => {
                spinner(ui);
                false
            }
            Some(Err(e)) => center_message(ui, &first_line(e), Some("Réessayer")),
            Some(Ok(_)) if tracks.is_empty() => {
                center_message(ui, "Rien ici pour l'instant.", None);
                false
            }
            Some(Ok(_)) => {
                self.track_list(ui, &tracks, label_src, true, None, true);
                false
            }
        }
    }

    fn liked_page(&mut self, ui: &mut Ui) {
        if self.liked_tracks.is_none() {
            self.reload_liked();
        }
        if self.simple_list_page(ui, "Titres likés", LIKED, ph::HEART, self.liked_tracks.clone(), super::pick::LIKED_LABEL) {
            self.reload_liked();
        }
    }

    /// L'historique à jour, puis ce que `loaded` a en plus.
    fn with_history(&self, loaded: &[Track], max: usize) -> Vec<Track> {
        let mut all = self.player.history();
        all.extend_from_slice(loaded);
        crate::api::dedup_by(&mut all, |t| t.id.clone());
        all.truncate(max);
        all
    }

    fn recent_page(&mut self, ui: &mut Ui) {
        if self.recent.is_none() {
            let api = self.api.clone();
            let h = self.player.history();
            self.recent = Some(Load::spawn(&self.ctx, move || Ok(api.recently_played(h))));
        }
        // La liste suit les écoutes d'ici et des autres appareils sans tout redemander.
        let shown = match self.recent.as_ref().and_then(|l| l.get()).as_deref() {
            Some(Ok(l)) => Some(Load::ready(self.with_history(l, usize::MAX))),
            _ => self.recent.clone(),
        };
        if self.simple_list_page(ui, "Récemment écoutés", SURFACE2, ph::CLOCK_COUNTER_CLOCKWISE, shown, "tes écoutes récentes") {
            self.recent = None;
        }
    }

    fn mix_page(&mut self, ui: &mut Ui) {
        let no = crate::api::disliked();
        let stale = self.mix.as_ref().and_then(|l| l.get()).is_some_and(|r| r.as_ref().as_ref().is_ok_and(|v| v.iter().any(|t| no.contains(&t.id))));
        if stale {
            self.mix = None;
        }
        if self.mix.is_none() {
            let api = self.api.clone();
            let h = self.player.history();
            self.mix = Some(Load::spawn(&self.ctx, move || {
                Ok(crate::reco::mix(&api, &h).0)
            }));
        }
        if self.simple_list_page(ui, "Ton mix du jour", mix(ACCENT, HEADER, 0.3), ph::SPARKLE, self.mix.clone(), "ton mix du jour") {
            self.mix = None;
        }
    }

    /* ---------- Playlists de la semaine ---------- */

    fn for_you(&mut self) -> Load<Vec<Weekly>> {
        let week = crate::reco::monday();
        if let Some((_, l)) = self.week.as_ref().filter(|(w, _)| *w == week) {
            return l.clone();
        }
        let api = self.api.clone();
        let history = self.player.history();
        let load = Load::spawn(&self.ctx, move || Ok(crate::reco::week(&api, &history)));
        self.week = Some((week, load.clone()));
        load
    }

    fn for_you_page(&mut self, ui: &mut Ui, id: &str) {
        let res = self.for_you().get();
        let Some(list) = res.as_ref().and_then(|r| r.as_ref().as_ref().ok()) else {
            spinner(ui);
            return;
        };
        let Some(w) = list.iter().find(|w| w.id == id) else {
            // Rien n'a pu être calculé, ou la semaine a changé.
            if center_message(ui, "Cette playlist n'est plus proposée.", Some("Réessayer")) {
                self.week = None;
            }
            return;
        };
        let no = crate::api::disliked();
        let tracks: Vec<Track> = w.tracks.iter().filter(|t| !no.contains(&t.id)).cloned().collect();
        let color = w.image.as_deref().filter(|u| u.starts_with("drawn:")).and_then(|u| playlists::parse_hex(u.rsplit(':').next()?));
        let sub = format!("{} · nouvelle sélection lundi", titles(tracks.len()));
        self.collection_header(ui, id, w.image.as_deref(), "Playlist pour toi", &w.name, &sub, &w.about, color.map(playlists::header), false);
        // « Mix Ninho (21/12) » : deux semaines enregistrées ne se confondent pas.
        let monday = chrono::NaiveDate::default() + chrono::Duration::days(crate::reco::monday());
        let name = format!("{} ({})", w.name, monday.format("%d/%m"));
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        self.play_buttons(ui, &tracks, &w.name, move |app, ui| {
            // Une copie dans tes playlists : elle reste quand la sélection change.
            let done = app.pending_playlists_reload.is_some() || app.my_playlists().iter().any(|p| p.name == name);
            let (icon, label) = if done { (ph::CHECK, "Enregistrée dans tes playlists") } else { (ph::PLUS, "Enregistrer dans tes playlists") };
            if icon_button(ui, icon, 44.0, 20.0, Some(SURFACE), TEXT, false).on_hover_text(label).clicked() && !done {
                app.create_playlist(name, ids);
            }
        });
        self.track_list(ui, &tracks, &w.name, true, None, true);
    }

    /* ---------- Liste de titres ---------- */

    fn track_list(&mut self, ui: &mut Ui, tracks: &[Track], label_src: &str, show_album: bool, playlist_id: Option<&str>, numbered: bool) {
        let accent = self.page_accent;
        let current = self.player.current().map(|t| t.id);
        let playlists = self.my_playlists();
        let mut action: Option<(usize, RowAction)> = None;
        self.want_styles(tracks);
        let mut undated = vec![];
        for (i, t) in tracks.iter().enumerate() {
            let is_cur = current.as_deref() == Some(t.id.as_str());
            let (r, resp) = hover_row(ui, 60.0, 14, false);
            let hovered = resp.hovered();
            // Date de sortie : demandée pour les seules lignes à l'écran.
            let date = released::known(&t.id);
            if date.is_none() && !t.is_on_air() && ui.is_rect_visible(r) {
                undated.push(t.clone());
            }
            let date = date.and_then(|d| super::lyrics::date_text(&d));
            let mut x = r.left() + 12.0;
            if numbered {
                let c = Rect::from_center_size(pos2(x + 12.0, r.center().y), Vec2s::sq(24.0));
                if hovered {
                    icon_char(ui, c.center(), egui_phosphor::fill::PLAY, 16.0, TEXT, true);
                } else if is_cur {
                    icon_char(ui, c.center(), ph::SPEAKER_HIGH, 16.0, accent, false);
                } else {
                    ui.painter().text(c.center(), egui::Align2::CENTER_CENTER, format!("{}", i + 1), regular(14.0), MUTED);
                }
                x += 36.0;
            }
            let art = Rect::from_min_size(pos2(x, r.top() + 8.0), Vec2s::sq(44.0));
            artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), 10.0, false, ph::MUSIC_NOTES);
            x = art.right() + 14.0;
            // Place du style : gardée même quand il est inconnu, pour que les colonnes restent alignées.
            let style_w = if cuts::shown() && r.width() > 560.0 { 136.0 } else { 0.0 };
            let right_w = 150.0 + style_w;
            let album_w = if show_album && r.width() > 700.0 { (r.width() * 0.28).min(280.0) } else { 0.0 };
            let tw = r.right() - x - right_w - album_w - 12.0;
            text_at(ui, pos2(x, r.top() + 11.0), &t.title, bold(14.5), if is_cur { accent } else { TEXT }, tw);
            // Nom d'artiste et d'album cliquables (comme des liens).
            let mut link_hit = false;
            let (_, picked) = artist_and_date(ui, ui.id().with(("artist-link", label_src, i)), pos2(x, r.top() + 32.0), &t.artist, date, regular(13.0), MUTED, tw);
            if let Some(n) = picked {
                action = Some((i, RowAction::GoArtist(n)));
                link_hit = true;
            }
            if album_w > 0.0 {
                if let Some(al) = &t.album {
                    let g = galley(ui, al, regular(13.5), MUTED, album_w - 16.0);
                    let alr = Rect::from_min_size(pos2(r.right() - right_w - album_w, r.center().y - 9.0), g.size());
                    match &t.album_id {
                        Some(alid) => {
                            let lr = ui.interact(alr, ui.id().with(("album-link", label_src, i)), Sense::click());
                            let hot = lr.hovered();
                            ui.painter().galley(alr.min, galley(ui, al, regular(13.5), if hot { TEXT } else { MUTED }, album_w - 16.0), MUTED);
                            if lr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                action = Some((i, RowAction::GoAlbum(alid.clone())));
                                link_hit = true;
                            }
                        }
                        None => {
                            ui.painter().galley(alr.min, g, MUTED);
                        }
                    }
                }
            }
            if let Some(style) = cuts::style(t).filter(|_| style_w > 0.0) {
                let g = galley(ui, &style, bold(12.0), TEXT, style_w - 28.0);
                let pill = Rect::from_min_size(pos2(r.right() - 146.0 - g.size().x - 18.0, r.center().y - 12.0), vec2(g.size().x + 18.0, 24.0));
                ui.painter().rect_filled(pill, CornerRadius::same(12), SURFACE2);
                ui.painter().galley(pill.center() - g.size() / 2.0, g, TEXT);
            }
            // Cœur + durée + menu
            let liked = self.is_liked(t);
            let heart = Rect::from_center_size(pos2(r.right() - 120.0, r.center().y), Vec2s::sq(32.0));
            let hr = ui.interact(heart, ui.id().with(("heart", label_src, i)), Sense::click());
            if liked || hovered || hr.hovered() {
                icon_char(ui, heart.center(), ph::HEART, 18.0, if liked { accent } else { MUTED }, liked);
            }
            if hr.clicked() {
                action = Some((i, RowAction::Like));
            }
            if let Some(d) = t.duration {
                ui.painter().text(pos2(r.right() - 56.0, r.center().y), egui::Align2::RIGHT_CENTER, format_secs(d), regular(13.0), MUTED);
            }
            let more = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), Vec2s::sq(32.0));
            let mr = ui.interact(more, ui.id().with(("more", label_src, i)), Sense::click());
            if hovered || mr.hovered() {
                icon_char(ui, more.center(), ph::DOTS_THREE, 20.0, TEXT, false);
            }
            let mut menu = |ui: &mut Ui| {
                if let Some(a) = track_menu(ui, t, &playlists, playlist_id) {
                    action = Some((i, a));
                }
            };
            egui::Popup::menu(&mr).show(&mut menu);
            // Aussi sur le nom d'artiste, l'album ou le cœur de la ligne.
            resp.container_context_menu(&mut menu);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && action.is_none() && !mr.clicked() && !link_hit {
                action = Some((i, RowAction::Play));
            }
        }
        released::want(&self.api, &self.ctx, undated, tracks);
        if let Some((i, a)) = action {
            let t = tracks[i].clone();
            if let RowAction::Play = a {
                if self.screen == Screen::Search {
                    genres::remember(&Found::Track(t));
                }
                self.play_row_of(tracks.to_vec(), i, label_src, self.open_playlist());
            } else {
                self.track_action(t, a);
            }
        }
    }

    /// Clic droit sur la carte d'un titre : le même menu que dans une liste.
    fn track_context(&mut self, card: &egui::Response, t: &Track) {
        let mut action = None;
        card.context_menu(|ui| action = track_menu(ui, t, &self.my_playlists(), None));
        if let Some(a) = action {
            self.track_action(t.clone(), a);
        }
    }

    /// `next` : juste après le titre en cours, sinon à la fin de la file.
    pub(super) fn queue_track(&self, t: Track, next: bool) {
        self.queuer()(t, next);
        self.toast(queued(next));
    }

    fn track_action(&mut self, t: Track, a: RowAction) {
        match a {
            RowAction::Play => self.play_tracks(vec![t.clone()], 0, &t.title),
            RowAction::PlayNext => self.queue_track(t, true),
            RowAction::Enqueue => self.queue_track(t, false),
            RowAction::Like => self.toggle_like(&t),
            RowAction::AddTo(p) => self.add_to_playlist(&p, vec![t.id]),
            RowAction::NewPlaylist => self.dialog = Some(NameDialog::Create { text: String::new(), add: vec![t.id] }),
            RowAction::GoAlbum(id) => self.open(Screen::Album(id, None)),
            RowAction::GoArtist(n) => self.open_artist_of(&t, &n),
            RowAction::RemoveFromPlaylist(pid) => self.remove_from_playlist(pid, t.id),
        }
    }
}

/// Confirme ce que `queue_choices` a fait.
pub(super) fn queued(next: bool) -> &'static str {
    if next { "Sera lu juste après" } else { "Ajouté à la file d'attente" }
}

/// « Lire après » (vrai) et « Ajouter à la file d'attente » (faux), en haut de tous les menus d'un titre.
pub(super) fn queue_choices(ui: &mut Ui) -> Option<bool> {
    let mut next = None;
    if ui.button(format!("{}  Lire après", ph::PLAY)).clicked() {
        next = Some(true);
    }
    if ui.button(format!("{}  Ajouter à la file d'attente", ph::QUEUE)).clicked() {
        next = Some(false);
    }
    if next.is_some() {
        ui.close();
    }
    next
}

/// Le menu d'un titre (clic droit ou « … »). `playlist_id` : la playlist affichée, si on peut l'en retirer.
fn track_menu(ui: &mut Ui, t: &Track, playlists: &[Playlist], playlist_id: Option<&str>) -> Option<RowAction> {
    let mut action = queue_choices(ui).map(|next| if next { RowAction::PlayNext } else { RowAction::Enqueue });
    ui.menu_button(format!("{}  Ajouter à une playlist", ph::LIST_PLUS), |ui| match playlist_choices(ui, playlists) {
        Some(PlaylistChoice::New) => action = Some(RowAction::NewPlaylist),
        Some(PlaylistChoice::Existing(p)) => action = Some(RowAction::AddTo(p)),
        None => {}
    });
    if let Some(pid) = playlist_id {
        if ui.button(format!("{}  Retirer de cette playlist", ph::TRASH)).clicked() {
            action = Some(RowAction::RemoveFromPlaylist(pid.to_string()));
            ui.close();
        }
    }
    ui.separator();
    if let Some(aid) = &t.album_id {
        if ui.button("Aller à l'album").clicked() {
            action = Some(RowAction::GoAlbum(aid.clone()));
            ui.close();
        }
    }
    let names = crate::api::split_artists(&t.artist);
    for n in &names {
        let label = if names.len() > 1 { format!("Aller à {n}") } else { "Aller à l'artiste".to_string() };
        if ui.button(label).clicked() {
            action = Some(RowAction::GoArtist(n.clone()));
            ui.close();
        }
    }
    action
}

enum PlaylistChoice {
    New,
    Existing(Playlist),
}

/// « Nouvelle playlist », puis les playlists : le même choix dans le menu d'un titre et dans le lecteur.
fn playlist_choices(ui: &mut Ui, playlists: &[Playlist]) -> Option<PlaylistChoice> {
    let mut choice = None;
    if ui.button(format!("{}  Nouvelle playlist", ph::PLUS)).clicked() {
        choice = Some(PlaylistChoice::New);
    }
    ui.separator();
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for p in playlists {
            if ui.button(&p.name).clicked() {
                choice = Some(PlaylistChoice::Existing(p.clone()));
            }
        }
    });
    if choice.is_some() {
        ui.close();
    }
    choice
}

impl App {
    /// Bouton « Ajouter à une playlist » du lecteur : ouvre la liste des playlists.
    pub(super) fn playlist_menu(&mut self, button: &egui::Response, track: &Track) {
        let playlists = self.my_playlists();
        let choice = egui::Popup::menu(button).show(|ui| playlist_choices(ui, &playlists)).and_then(|r| r.inner);
        match choice {
            Some(PlaylistChoice::New) => self.dialog = Some(NameDialog::Create { text: String::new(), add: vec![track.id.clone()] }),
            Some(PlaylistChoice::Existing(p)) => self.add_to_playlist(&p, vec![track.id.clone()]),
            None => {}
        }
    }
}

impl App {
    /// Bandeau en haut de l'accueil dès qu'une mise à jour sort (pas besoin de la chercher).
    fn update_banner(&mut self, ui: &mut Ui) {
        let Some((build, progress)) = self.updater.offer() else { return };
        let w = ui.available_width();
        let notes = self.updater.notes();
        let news = (self.news_open && !notes.is_empty()).then(|| news_lines(ui, &notes, 13.5, w - 74.0 - 24.0));
        let news_h = news.as_ref().map_or(0.0, |n| n.1.min(200.0) + 16.0);
        let (full, _) = ui.allocate_exact_size(vec2(w, 76.0 + news_h), Sense::hover());
        ui.painter().rect_filled(full, CornerRadius::same(24), MINI);
        if let Some((lines, h)) = news {
            show_news(ui, Rect::from_min_max(pos2(full.left() + 74.0, full.top() + 76.0), pos2(full.right() - 16.0, full.bottom() - 16.0)), lines, h);
        }
        let r = Rect::from_min_size(full.min, vec2(w, 76.0));
        let logo = Rect::from_min_size(pos2(r.left() + 16.0, r.center().y - 22.0), Vec2s::sq(44.0));
        app_logo_at(ui.painter(), logo);
        let tx = logo.right() + 14.0;
        let btn_w = 150.0;
        let news_w = if notes.is_empty() { 0.0 } else { 132.0 };
        let tw = r.right() - tx - btn_w - news_w - 32.0;
        let title = match progress {
            Some(_) => format!("Nouvelle version de MaMusique ({build})"),
            None => format!("Nouvelle version prête ({build})"),
        };
        text_at(ui, pos2(tx, r.top() + 17.0), &title, extrabold(16.0), TEXT, tw);
        let sub = match progress {
            Some(p) => format!("Téléchargement… {p} %"),
            None => "La musique reprend toute seule.".into(),
        };
        text_at(ui, pos2(tx, r.top() + 41.0), &sub, regular(13.0), ON_HEADER_MUTED, tw);
        if !notes.is_empty() {
            let n = Rect::from_min_size(pos2(r.right() - 16.0 - btn_w - news_w, r.center().y - 22.0), vec2(news_w - 8.0, 44.0));
            self.news_toggle(ui, n, 13.0);
        }
        let b = Rect::from_min_size(pos2(r.right() - 16.0 - btn_w, r.center().y - 22.0), vec2(btn_w, 44.0));
        match progress {
            Some(p) => {
                ui.painter().rect_filled(b, CornerRadius::same(16), TRACK);
                ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(b.width() * p as f32 / 100.0, b.height())), CornerRadius::same(16), mix(TRACK, ACCENT, 0.5));
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, format!("{p} %"), bold(14.0), TEXT);
            }
            None => {
                let resp = ui.interact(b, ui.id().with("upd_install"), Sense::click());
                ui.painter().rect_filled(b, CornerRadius::same(16), if resp.hovered() { mix(ACCENT, Color32::WHITE, 0.12) } else { ACCENT });
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "Installer", bold(15.0), ON_ACCENT);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Installe et relance l'app, la musique reprend").clicked() {
                    self.player.shutdown();
                    self.updater.apply_and_restart();
                }
            }
        }
        ui.add_space(16.0);
    }

    /// « Nouveautés » et sa flèche : déplie la liste des modifications de la mise à jour.
    pub(super) fn news_toggle(&mut self, ui: &Ui, r: Rect, size: f32) {
        let resp = ui.interact(r, ui.id().with("upd_news"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if resp.hovered() { TEXT } else { ON_HEADER_MUTED };
        let g = galley(ui, "Nouveautés", bold(size), color, r.width() - 24.0);
        let x = r.center().x - (g.size().x + 20.0) / 2.0;
        let end = x + g.size().x;
        ui.painter().galley(pos2(x, r.center().y - g.size().y / 2.0), g, color);
        icon_char(ui, pos2(end + 13.0, r.center().y), if self.news_open { ph::CARET_UP } else { ph::CARET_DOWN }, 14.0, color, false);
        if resp.clicked() {
            self.news_open = !self.news_open;
        }
    }
}

type NewsLines = Vec<std::sync::Arc<egui::Galley>>;

/// Les phrases mises en page, et leur hauteur totale.
pub(super) fn news_lines(ui: &Ui, notes: &[String], size: f32, w: f32) -> (NewsLines, f32) {
    let lines: NewsLines = notes.iter().map(|n| wrapped(ui, n, regular(size), TEXT, w - 14.0, 6)).collect();
    let h = lines.iter().map(|g| g.size().y + 6.0).sum::<f32>() - 6.0;
    (lines, h)
}

pub(super) fn show_news(ui: &mut Ui, r: Rect, lines: NewsLines, h: f32) {
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt("upd_news_list"));
    egui::ScrollArea::vertical().id_salt("upd_news").min_scrolled_height(0.0).max_height(r.height()).auto_shrink([false, false]).show(&mut inner, |ui| {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let mut y = area.top();
        for g in lines {
            let row = g.rows.first().map_or(0.0, |r| r.height());
            ui.painter().circle_filled(pos2(area.left() + 3.0, y + row / 2.0), 2.5, ACCENT);
            let next = y + g.size().y + 6.0;
            ui.painter().galley(pos2(area.left() + 14.0, y), g, TEXT);
            y = next;
        }
    });
}

fn tag(ui: &Ui, pos: egui::Pos2, text: &str) {
    let g = galley(ui, text, bold(12.0), TEXT, 200.0);
    let r = Rect::from_min_size(pos, g.size() + vec2(20.0, 12.0));
    ui.painter().rect_filled(r, CornerRadius::same(8), BG);
    ui.painter().galley(r.min + vec2(10.0, 6.0), g, TEXT);
}

pub(super) fn mix_c(c: Color32, t: f32) -> Color32 {
    mix(c, Color32::WHITE, t)
}

fn local_hour() -> u32 {
    use chrono::Timelike;
    chrono::Local::now().hour()
}

/// « Album · 2024 », « Single · 2023 », « EP » : l'année seulement si l'API la donne.
fn album_kind_year(a: &Album) -> String {
    let kind = match a.kind.as_deref().map(|k| k.to_lowercase()) {
        Some(k) if k == "single" => "Single",
        Some(k) if k == "ep" => "EP",
        Some(k) if k == "compilation" => "Compilation",
        _ => "Album",
    };
    match &a.year {
        Some(y) => format!("{kind} · {y}"),
        None => kind.to_string(),
    }
}

pub(super) fn playlist_screen(p: &Playlist) -> Screen {
    Screen::Playlist(p.id.clone(), Some(p.clone()))
}

pub(super) fn album_screen(a: &Album) -> Screen {
    Screen::Album(a.id.clone(), Some(a.clone()))
}

pub(super) fn artist_screen(a: &Artist) -> Screen {
    Screen::Artist(a.id.clone(), Some(a.clone()))
}

/// La page d'une recherche récente ; un titre n'en a pas.
fn found_screen(f: &Found) -> Screen {
    match f.clone() {
        Found::Artist(a) => artist_screen(&a),
        Found::Album { id, title, artist, image } => album_screen(&Album { id, title, artist, image, ..Default::default() }),
        Found::Playlist { id, name, image } => playlist_screen(&Playlist { id, name, image, count: None }),
        Found::Track(_) => Screen::Search,
    }
}

/// Place de la pochette dans une carte.
fn card_art(card: Rect, card_w: f32) -> Rect {
    Rect::from_min_size(card.min + vec2(12.0, 12.0), Vec2s::sq(card_w))
}

/// Titre et sous-titre sous l'image d'une carte.
pub(super) fn card_text(ui: &Ui, art: Rect, title: &str, sub: &str) {
    let tr = text_at(ui, pos2(art.left(), art.bottom() + 10.0), title, bold(14.0), TEXT, art.width());
    text_at(ui, pos2(art.left(), tr.bottom() + 2.0), sub, regular(12.5), MUTED, art.width());
}

/// Icône du gros bouton lecture : pause quand cette liste est en cours de lecture.
pub(super) fn play_icon(playing: bool) -> &'static str {
    if playing { egui_phosphor::fill::PAUSE } else { egui_phosphor::fill::PLAY }
}
