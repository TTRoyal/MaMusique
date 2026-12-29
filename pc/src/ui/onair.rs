//! Pages Radios, Podcasts et page d'un podcast. Comme ui/screens/OnAirScreens.kt sur Android.

use super::app::{App, Screen};
use super::load::Load;
use super::pages::{CardItem, play_icon};
use super::shell::{Vec2s, first_line};
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use crate::onair::{self, Episode, PODCAST_GENRES, Progress, RADIO_GENRES, Show, ShowPage, Station};
use egui::{CornerRadius, CursorIcon, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Une page avec sa recherche et ses genres.
pub struct Finder<T> {
    text: String,
    edited: Option<Instant>,
    genre: usize,
    /// Ce qui est chargé, pour quelle recherche et quel genre.
    load: Option<((String, usize), Load<Vec<T>>)>,
}

impl<T> Default for Finder<T> {
    fn default() -> Self {
        Finder { text: String::new(), edited: None, genre: 0, load: None }
    }
}

impl<T: Send + Sync + 'static> Finder<T> {
    /// Titre, recherche et genres ; vrai pendant une recherche.
    fn header(&mut self, ui: &mut Ui, title: &str, hint: &str, genres: &[&str]) -> bool {
        ui.horizontal(|ui| {
            let g = galley(ui, title, extrabold(32.0), TEXT, 400.0);
            let w = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
            ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, TEXT);
            let field = Rect::from_min_max(pos2(r.right() - (w * 0.45).min(360.0), r.top() + 2.0), pos2(r.right(), r.bottom() - 2.0));
            ui.painter().rect_filled(field, CornerRadius::same(18), SURFACE);
            icon_char(ui, pos2(field.left() + 24.0, field.center().y), ph::MAGNIFYING_GLASS, 18.0, MUTED, false);
            let edit = egui::TextEdit::singleline(&mut self.text)
                .frame(egui::Frame::NONE)
                .font(semibold(14.0))
                .hint_text(egui::RichText::new(hint).color(MUTED))
                .vertical_align(egui::Align::Center);
            let resp = ui.put(Rect::from_min_max(field.min + vec2(44.0, 6.0), field.max - vec2(40.0, 6.0)), edit);
            if resp.has_focus() {
                ui.painter().rect_stroke(field, CornerRadius::same(18), egui::Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
            }
            if resp.changed() {
                self.edited = Some(Instant::now());
            }
            if !self.text.is_empty() {
                let c = Rect::from_center_size(pos2(field.right() - 22.0, field.center().y), Vec2s::sq(28.0));
                let cr = ui.interact(c, ui.id().with((title, "clear")), Sense::click());
                icon_char(ui, c.center(), ph::X, 13.0, if cr.hovered() { TEXT } else { MUTED }, false);
                if cr.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.text.clear();
                    self.edited = None;
                }
            }
        });
        ui.add_space(10.0);
        let searching = !self.text.trim().is_empty();
        if !searching {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for (i, n) in genres.iter().enumerate() {
                    if chip(ui, n, self.genre == i).clicked() {
                        self.genre = i;
                    }
                }
            });
        }
        searching
    }

    /// La liste à montrer, chargée si besoin ; `None` après avoir montré l'attente ou l'erreur.
    fn results(&mut self, ui: &mut Ui, fetch: impl FnOnce(String, usize) -> Result<Vec<T>, String> + Send + 'static) -> Option<super::load::Res<Vec<T>>> {
        // Recherche lancée 400 ms après la dernière frappe.
        if self.edited.is_some_and(|at| at.elapsed() < Duration::from_millis(400)) {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        } else {
            self.edited = None;
            let q = self.text.trim().to_string();
            let key = if q.is_empty() { (q, self.genre) } else { (q, 0) };
            if self.load.as_ref().is_none_or(|l| l.0 != key) {
                let (q, g) = key.clone();
                self.load = Some((key, Load::spawn(ui.ctx(), move || fetch(q, g))));
            }
        }
        let Some(res) = self.load.as_ref().and_then(|l| l.1.get()) else {
            spinner(ui);
            return None;
        };
        match res.as_ref() {
            Err(e) => {
                if center_message(ui, &first_line(e), Some("Réessayer")) {
                    self.load = None;
                }
                None
            }
            Ok(l) if l.is_empty() => {
                center_message(ui, "Aucun résultat.", None);
                None
            }
            Ok(_) => Some(res),
        }
    }
}

#[derive(Default)]
pub struct OnAirPages {
    radios: Finder<Station>,
    podcasts: Finder<Show>,
    shows: HashMap<String, Load<ShowPage>>,
}

pub(super) fn minutes(secs: f64) -> String {
    let m = (secs / 60.0).round().max(1.0) as u64;
    if m < 60 { format!("{m} min") } else { format!("{} h {:02}", m / 60, m % 60) }
}

pub(super) fn cards(shows: &[Show]) -> Vec<CardItem> {
    shows.iter().map(|s| CardItem { key: s.id.clone(), image: s.image.clone(), title: s.name.clone(), sub: s.author.clone(), round: false }).collect()
}

impl App {
    pub fn keep_station(&mut self, s: &Station, on: bool) {
        onair::keep(s, on);
        self.toast(if on { "Ajoutée à tes radios" } else { "Retirée de tes radios" });
    }

    pub fn follow_show(&mut self, s: &Show, on: bool) {
        onair::follow(s, on);
        self.toast(if on { "Podcast suivi" } else { "Podcast retiré" });
    }

    /// Radios et épisodes se suivent dans l'ordre affiché.
    pub(super) fn play_on_air(&mut self, tracks: Vec<Track>, index: usize, label: &str) {
        if self.player.shuffle() {
            self.player.toggle_shuffle();
        }
        self.play_tracks(tracks, index, label);
    }

    /* ---------- Radios ---------- */

    pub fn radios_page(&mut self, ui: &mut Ui) {
        let mut f = std::mem::take(&mut self.on_air.radios);
        let searching = f.header(ui, "Radios", "Chercher une radio…", &RADIO_GENRES.map(|g| g.0));
        if !searching && f.genre == 0 {
            let mine = onair::my_stations();
            if !mine.is_empty() {
                section_title(ui, "Tes radios", None);
                self.station_grid(ui, &mine, "Tes radios");
            }
        }
        let title = match (searching, f.genre) {
            (true, _) => "Résultats".to_string(),
            (_, 0) => "Les plus écoutées en France".to_string(),
            (_, g) => format!("Radios {}", RADIO_GENRES[g].0.to_lowercase()),
        };
        section_title(ui, &title, None);
        let res = f.results(ui, |q, g| if q.is_empty() { onair::stations(RADIO_GENRES[g].1) } else { onair::search_stations(&q) });
        if let Some(Ok(list)) = res.as_deref() {
            self.station_grid(ui, list, "Radios");
        }
        self.on_air.radios = f;
    }

    fn station_grid(&mut self, ui: &mut Ui, list: &[Station], label: &str) {
        let (gap, h) = (12.0, 76.0);
        let w = ui.available_width();
        let cols = (((w + gap) / (270.0 + gap)).floor() as usize).max(1);
        let cell = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let current = self.player.current().map(|t| t.id);
        ui.spacing_mut().item_spacing.y = gap;
        for (row, chunk) in list.chunks(cols).enumerate() {
            let (line, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            if !ui.is_rect_visible(line) {
                continue;
            }
            for (j, s) in chunk.iter().enumerate() {
                let i = row * cols + j;
                let t = s.track();
                let r = Rect::from_min_size(pos2(line.left() + j as f32 * (cell + gap), line.top()), vec2(cell, h));
                let resp = ui.interact(r, ui.id().with(("station", label, i)), Sense::click());
                let over = ui.rect_contains_pointer(r);
                let playing = current.as_deref() == Some(t.id.as_str());
                ui.painter().rect_filled(r, CornerRadius::same(18), if over || playing { SURFACE2 } else { SURFACE });
                let art = Rect::from_min_size(r.min + vec2(10.0, 10.0), Vec2s::sq(56.0));
                artwork_at(ui, &self.images, art, s.logo().as_deref(), &format!("radio:{}", s.id), 12.0, false, ph::RADIO);
                if over || playing {
                    ui.painter().rect_filled(art, CornerRadius::same(12), egui::Color32::from_black_alpha(120));
                    icon_char(ui, art.center(), play_icon(playing && self.player.is_playing()), 22.0, TEXT, true);
                }
                let x = art.right() + 12.0;
                let tw = r.right() - 48.0 - x;
                text_at(ui, pos2(x, r.center().y - 20.0), &s.name, bold(14.0), if playing { ACCENT } else { TEXT }, tw);
                text_at(ui, pos2(x, r.center().y + 2.0), &s.about, regular(12.5), MUTED, tw);
                let kept = onair::is_kept(&t.id);
                let heart = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), Vec2s::sq(36.0));
                let hr = ui.interact(heart, ui.id().with(("station_heart", label, i)), Sense::click());
                if kept || over {
                    icon_char(ui, heart.center(), ph::HEART, 18.0, if kept { ACCENT } else if hr.hovered() { TEXT } else { MUTED }, kept);
                }
                if hr.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if kept { "Retirer de tes radios" } else { "Ajouter à tes radios" }).clicked() {
                    self.keep_station(s, !kept);
                } else if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    if playing {
                        self.player.toggle();
                    } else {
                        self.play_on_air(list.iter().map(Station::track).collect(), i, label);
                    }
                }
            }
        }
    }

    /* ---------- Podcasts ---------- */

    pub fn podcasts_page(&mut self, ui: &mut Ui) {
        let mut f = std::mem::take(&mut self.on_air.podcasts);
        let searching = f.header(ui, "Podcasts", "Chercher un podcast…", &PODCAST_GENRES.map(|g| g.0));
        let mut open = None;
        if !searching && f.genre == 0 {
            let started = onair::started();
            if !started.is_empty() {
                section_title(ui, "Reprendre", None);
                self.resume_row(ui, &started);
            }
            let mine = onair::my_shows();
            if !mine.is_empty() {
                section_title(ui, "Tes podcasts", None);
                open = self.card_row(ui, "my_shows", &cards(&mine), 150.0).map(|i| mine[i].clone());
            }
        }
        let title = match (searching, f.genre) {
            (true, _) => "Résultats".to_string(),
            (_, 0) => "Les plus écoutés en France".to_string(),
            (_, g) => format!("Les plus écoutés : {}", PODCAST_GENRES[g].0),
        };
        section_title(ui, &title, None);
        let res = f.results(ui, |q, g| if q.is_empty() { onair::top_shows(PODCAST_GENRES[g].1) } else { onair::search_shows(&q) });
        if let Some(Ok(list)) = res.as_deref() {
            if let Some(i) = self.card_grid(ui, &cards(list), 170.0) {
                open = Some(list[i].clone());
            }
        }
        self.on_air.podcasts = f;
        if let Some(s) = open {
            self.open(Screen::Show(s.id.clone(), Some(s)));
        }
    }

    /// Épisodes commencés : un clic reprend là où tu en étais.
    fn resume_row(&mut self, ui: &mut Ui, started: &[Progress]) {
        let mut play = None;
        egui::ScrollArea::horizontal().id_salt("resume_row").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for p in started {
                    let (r, resp) = ui.allocate_exact_size(vec2(320.0, 84.0), Sense::click());
                    ui.painter().rect_filled(r, CornerRadius::same(18), if resp.hovered() { SURFACE2 } else { SURFACE });
                    let art = Rect::from_min_size(r.min + vec2(10.0, 10.0), Vec2s::sq(64.0));
                    artwork_at(ui, &self.images, art, p.track.thumbnail.as_deref(), &p.track.id, 12.0, false, ph::MICROPHONE);
                    let x = art.right() + 12.0;
                    let tw = r.right() - 14.0 - x;
                    text_at(ui, pos2(x, r.top() + 13.0), &p.track.title, bold(14.0), TEXT, tw);
                    let left = if p.duration > p.position { format!("Reste {}", minutes(p.duration - p.position)) } else { p.track.artist.clone() };
                    text_at(ui, pos2(x, r.top() + 34.0), &left, regular(12.5), MUTED, tw);
                    progress_line(ui, Rect::from_min_size(pos2(x, r.bottom() - 20.0), vec2(tw, 4.0)), p);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&p.track.artist).clicked() {
                        play = Some(p.track.clone());
                    }
                }
            });
        });
        if let Some(t) = play {
            if self.player.current().is_some_and(|c| c.id == t.id) {
                self.player.toggle();
            } else {
                let label = t.artist.clone();
                self.play_on_air(vec![t], 0, &label);
            }
        }
    }

    pub fn show_page(&mut self, ui: &mut Ui, id: &str, preview: Option<Show>) {
        if !self.on_air.shows.contains_key(id) {
            let id2 = id.to_string();
            self.on_air.shows.insert(id.to_string(), Load::spawn(&self.ctx, move || onair::show(&id2)));
        }
        let res = self.on_air.shows.get(id).and_then(|l| l.get());
        let page = res.as_ref().and_then(|r| r.as_ref().as_ref().ok());
        let show = page.map(|p| p.show.clone()).or(preview).unwrap_or(Show { id: id.into(), name: "Podcast".into(), ..Default::default() });
        let mut sub = show.author.clone();
        if let Some(p) = page {
            sub += &format!("{}{} épisode{}", if sub.is_empty() { "" } else { " · " }, p.episodes.len(), if p.episodes.len() > 1 { "s" } else { "" });
        }
        self.collection_header(ui, &show.id, show.image.as_deref(), "Podcast", &show.name, &sub, "", None, false);
        ui.add_space(16.0);
        let followed = onair::is_followed(id);
        if pill_button(ui, if followed { "Abonné" } else { "Suivre" }, 130.0, !followed, true).clicked() {
            self.follow_show(&show, !followed);
        }
        ui.add_space(8.0);
        match res.as_deref() {
            None => spinner(ui),
            Some(Err(e)) => {
                if center_message(ui, &first_line(e), Some("Réessayer")) {
                    self.on_air.shows.remove(id);
                }
            }
            Some(Ok(p)) if p.episodes.is_empty() => {
                center_message(ui, "Aucun épisode à écouter.", None);
            }
            Some(Ok(p)) => self.episode_list(ui, &p.episodes, &show.name),
        }
    }

    fn episode_list(&mut self, ui: &mut Ui, list: &[Episode], label: &str) {
        let current = self.player.current().map(|t| t.id);
        let mut play = None;
        for (i, e) in list.iter().enumerate() {
            let t = &e.track;
            let (r, resp) = hover_row(ui, 92.0, 16, false);
            if !ui.is_rect_visible(r) {
                continue;
            }
            let is_cur = current.as_deref() == Some(t.id.as_str());
            let art = Rect::from_min_size(r.min + vec2(12.0, 14.0), Vec2s::sq(64.0));
            artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), &t.id, 12.0, false, ph::MICROPHONE);
            if resp.hovered() || is_cur {
                ui.painter().rect_filled(art, CornerRadius::same(12), egui::Color32::from_black_alpha(120));
                icon_char(ui, art.center(), play_icon(is_cur && self.player.is_playing()), 24.0, TEXT, true);
            }
            let x = art.right() + 16.0;
            let tw = r.right() - 20.0 - x;
            text_at(ui, pos2(x, r.top() + 13.0), &t.title, bold(15.0), if is_cur { ACCENT } else { TEXT }, tw);
            text_at(ui, pos2(x, r.top() + 36.0), &e.about, regular(13.0), MUTED, tw);
            let at = onair::progress_of(&t.id);
            let mut info: Vec<String> = [onair::nice_date(&e.date)].into_iter().chain(t.duration.map(minutes)).filter(|s| !s.is_empty()).collect();
            if let Some(p) = &at {
                info.push(if p.done() { "Écouté".into() } else { format!("reste {}", minutes(p.duration - p.position)) });
            }
            let ir = text_at(ui, pos2(x, r.top() + 59.0), &info.join(" · "), semibold(12.5), ON_HEADER_MUTED, tw);
            if let Some(p) = at.filter(|p| !p.done()) {
                progress_line(ui, Rect::from_min_size(pos2(ir.right() + 14.0, ir.center().y - 2.0), vec2(120.0, 4.0)), &p);
            }
            resp.context_menu(|ui| {
                if ui.button(format!("{}  Lire ensuite", ph::PLAY)).clicked() {
                    self.play_after(t.clone());
                    self.toast("Sera lu ensuite");
                    ui.close();
                }
                if ui.button(format!("{}  Ajouter à la file d'attente", ph::QUEUE)).clicked() {
                    self.play_later(t.clone());
                    self.toast("Ajouté à la file d'attente");
                    ui.close();
                }
            });
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                play = Some((i, is_cur));
            }
        }
        match play {
            Some((_, true)) => self.player.toggle(),
            Some((i, _)) => self.play_on_air(list.iter().map(|e| e.track.clone()).collect(), i, label),
            None => {}
        }
    }
}

fn progress_line(ui: &Ui, r: Rect, p: &Progress) {
    share_line(ui, r, p.share());
}

pub(super) fn share_line(ui: &Ui, r: Rect, f: f32) {
    ui.painter().rect_filled(r, CornerRadius::same(2), TRACK);
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), CornerRadius::same(2), ACCENT);
}
