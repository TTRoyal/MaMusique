//! Les rangées de l'accueil « Reprendre », « Podcasts », « Nouveautés de tes artistes », « Tes styles » et « Le top du
//! moment ». Comme web/public/js/homerows-ui.js et ui/screens/HomeRows.kt sur Android.

use super::app::{App, Screen};
use super::load::Load;
use super::onair::{cards, minutes, share_line};
use super::pages::{CardItem, album_screen, play_icon, queue_choices, queued};
use super::shell::{Vec2s, first_line, titles};
use super::theme::*;
use super::widgets::*;
use crate::api::Api;
use crate::api::models::{Album, AlbumPage, Artist, Playlist, Track};
use crate::home_rows::{self, Release, Song};
use crate::onair;
use crate::player::feed;
use crate::playlists;
use crate::ready::{self, Order, Ready};
use egui::{CornerRadius, CursorIcon, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Un album commencé et la place du titre à jouer.
#[derive(Clone)]
pub struct Started {
    title: String,
    page: Arc<AlbumPage>,
    at: usize,
    thumbnail: Option<String>,
}

#[derive(Default)]
pub struct HomeRows {
    /// L'album à reprendre, et pour quel état du journal il a été cherché.
    album: Option<(String, Load<Option<Started>>)>,
    /// Playlists écoutées, la dernière d'abord ; lues avec l'album.
    heard: Arc<Mutex<Vec<String>>>,
    /// Le dernier trouvé, montré pendant qu'on cherche à nouveau.
    started: Option<Started>,
    albums: Arc<Mutex<HashMap<String, Arc<AlbumPage>>>>,
    news: Option<(i64, Load<Vec<Release>>)>,
    top: Option<(i64, Load<Vec<Song>>)>,
    /// Podcasts les plus écoutés : le jour, l'heure de la demande et la liste.
    shows: Option<(i64, Instant, Load<Vec<onair::Show>>)>,
    /// « Tout voir ».
    whole: bool,
    /// Titres du jour des playlists toutes prêtes déjà ouvertes.
    ready: HashMap<String, (i64, Load<Vec<Song>>)>,
    /// Ce qu'on cherche sur SB'Music : « liste:place » pour un titre, « liste » pour une playlist entière.
    busy: Arc<Mutex<Option<String>>>,
}

enum Resume {
    Episode(onair::Progress),
    Album(Started),
    Station(Track),
}

const GAP: f32 = 14.0;

impl App {
    /// Relu quand un titre change ou que le journal reçoit des écoutes d'ailleurs.
    fn started_album(&mut self) -> Option<Started> {
        let state = format!("{}:{}", crate::player::history::version(), self.player.current().map(|t| t.id).unwrap_or_default());
        if self.rows.album.as_ref().is_none_or(|(s, _)| *s != state) {
            let (api, albums, heard, first) = (self.api.clone(), self.rows.albums.clone(), self.rows.heard.clone(), self.rows.album.is_none());
            if first {
                // Tout de suite, pour que les raccourcis ne bougent pas une fois affichés.
                *heard.lock().unwrap() = home_rows::heard_playlists(&crate::reco::log::read().listens);
            }
            let ctx = self.ctx.clone();
            let load = Load::spawn(&self.ctx, move || {
                // Le titre d'avant est noté juste après le changement.
                std::thread::sleep(Duration::from_millis(500));
                let listens = crate::reco::log::read().listens;
                *heard.lock().unwrap() = home_rows::heard_playlists(&listens);
                ctx.request_repaint();
                let Some(last) = home_rows::last_of_album(&listens, crate::reco::log::now_ms()) else { return Ok(None) };
                let id = last.album_id.clone().unwrap_or_default();
                let known = albums.lock().unwrap().get(&id).cloned();
                let page = match known {
                    Some(p) => p,
                    None => {
                        let p = Arc::new(api.album(&id).map_err(|e| e.message)?);
                        albums.lock().unwrap().insert(id, p.clone());
                        p
                    }
                };
                let title = last.album.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| page.album.title.clone());
                Ok(home_rows::next_in(&page.tracks, &last.id).map(|at| Started { title, at, thumbnail: page.album.image.clone().or(last.thumbnail), page }))
            });
            self.rows.album = Some((state, load));
        }
        if let Some(r) = self.rows.album.as_ref().and_then(|(_, l)| l.get()) {
            self.rows.started = r.as_ref().as_ref().ok().cloned().flatten();
        }
        self.rows.started.clone()
    }

    /// Les playlists des raccourcis, après « Titres likés ».
    pub(super) fn shortcut_lists(&mut self) -> Vec<Playlist> {
        self.started_album();
        let playing = self.player.origin().1;
        let mut l = home_rows::heard_first(self.my_playlists(), &self.rows.heard.lock().unwrap(), playing.as_deref());
        l.truncate(7);
        l
    }

    pub(super) fn resume_section(&mut self, ui: &mut Ui) {
        let album = self.started_album().map(Resume::Album);
        let stations = onair::my_stations().iter().map(|s| Resume::Station(s.track())).collect();
        // Réglage éteint : aucun podcast sur l'accueil, pas même un épisode commencé.
        let episodes = if home_rows::podcasts_shown() { onair::started() } else { Vec::new() };
        let items = home_rows::resume_order(episodes.into_iter().map(Resume::Episode).collect(), album, stations);
        if items.is_empty() {
            return;
        }
        section_title(ui, "Reprendre", None);
        let w = (ui.available_width() - 2.0 * GAP) / 3.0;
        let current = self.player.current().map(|t| t.id).unwrap_or_default();
        let mut clicked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (i, item) in items.iter().enumerate() {
                let (image, key, icon, title, sub, here) = match item {
                    Resume::Episode(p) => {
                        let left = if p.duration > p.position { format!("Reste {}", minutes(p.duration - p.position)) } else { p.track.artist.clone() };
                        (&p.track.thumbnail, &p.track.id, ph::MICROPHONE, &p.track.title, left, current == p.track.id)
                    }
                    Resume::Album(a) => (&a.thumbnail, &a.page.album.id, ph::MUSIC_NOTES, &a.title, format!("Titre {} sur {}", a.at + 1, a.page.tracks.len()), self.player.plays_from(&a.title)),
                    Resume::Station(t) => (&t.thumbnail, &t.id, ph::RADIO, &t.title, t.album.clone().filter(|a| !a.is_empty()).unwrap_or("Radio".into()), current == t.id),
                };
                let (r, resp) = ui.allocate_exact_size(vec2(w, 88.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(18), if resp.hovered() { SURFACE2 } else { SURFACE });
                let art = Rect::from_min_size(r.min + vec2(12.0, 12.0), Vec2s::sq(64.0));
                artwork_at(ui, &self.images, art, image.as_deref(), key, 14.0, false, icon);
                let play = Rect::from_center_size(pos2(r.right() - 36.0, r.center().y), Vec2s::sq(44.0));
                ui.painter().rect_filled(play, CornerRadius::same(15), ACCENT);
                icon_char(ui, play.center(), play_icon(here && self.player.is_playing()), 21.0, ON_ACCENT, true);
                let x = art.right() + 14.0;
                let tw = play.left() - 14.0 - x;
                let live = matches!(item, Resume::Station(_));
                let top = r.top() + if live { 13.0 } else { 18.0 };
                text_at(ui, pos2(x, top), title, bold(14.0), TEXT, tw);
                text_at(ui, pos2(x, top + 21.0), &sub, regular(12.5), MUTED, tw);
                let line = Rect::from_min_size(pos2(x, top + 47.0), vec2(tw, 4.0));
                match item {
                    Resume::Episode(p) => share_line(ui, line, p.share()),
                    Resume::Album(a) => share_line(ui, line, a.at as f32 / a.page.tracks.len() as f32),
                    Resume::Station(_) => {
                        ui.painter().circle_filled(pos2(x + 3.5, top + 51.0), 3.5, ACCENT);
                        text_at(ui, pos2(x + 13.0, top + 42.0), "En direct", extrabold(12.0), ACCENT, tw - 13.0);
                    }
                }
                if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(title.as_str()).clicked() {
                    clicked = Some((i, here));
                }
            }
        });
        match clicked.map(|(i, here)| (&items[i], here)) {
            None => {}
            Some((_, true)) => self.player.toggle(),
            Some((Resume::Episode(p), _)) => self.play_on_air(vec![p.track.clone()], 0, &p.track.artist.clone()),
            Some((Resume::Station(t), _)) => self.play_on_air(vec![t.clone()], 0, "tes radios"),
            Some((Resume::Album(a), _)) => self.play_on_air(a.page.tracks.clone(), a.at, &a.title),
        }
    }

    /// La rangée « Podcasts », si le réglage est allumé.
    pub(super) fn podcasts_section(&mut self, ui: &mut Ui) {
        if !home_rows::podcasts_shown() {
            return;
        }
        let day = crate::reco::today();
        // Pas de réponse : on redemande une minute plus tard.
        let failed = |at: &Instant, l: &Load<Vec<onair::Show>>| at.elapsed() > Duration::from_secs(60) && l.get().is_some_and(|r| r.is_err());
        if self.rows.shows.as_ref().is_none_or(|(d, at, l)| *d != day || failed(at, l)) {
            self.rows.shows = Some((day, Instant::now(), Load::spawn(&self.ctx, || onair::top_shows(0))));
        }
        let top = self.rows.shows.as_ref().and_then(|(_, _, l)| l.ok());
        let list = home_rows::home_shows(onair::my_shows(), top.as_deref().map_or(&[], |l| l.as_slice()));
        if list.is_empty() {
            return;
        }
        if section_title(ui, "Podcasts", Some("Tout voir")) {
            self.open(Screen::Podcasts);
        }
        if let Some(i) = self.card_row(ui, "podcasts", &cards(&list), 170.0) {
            self.open(Screen::Show(list[i].id.clone(), Some(list[i].clone())));
        }
    }

    /// Ce qui suit « Récemment écoutés ».
    pub(super) fn discover_sections(&mut self, ui: &mut Ui, favorites: &[Artist]) {
        let day = crate::reco::today();
        if self.rows.news.as_ref().is_none_or(|(d, _)| *d != day) {
            let api = self.api.clone();
            let top: Vec<String> = favorites.iter().map(|a| a.name.clone()).collect();
            self.rows.news = Some((day, Load::spawn(&self.ctx, move || {
                let followed: Vec<String> = api.followed_artists().unwrap_or_default().into_iter().map(|a| a.name).collect();
                Ok(api.releases(&home_rows::artists_to_watch(&followed, &top), day))
            })));
        }
        let news = self.rows.news.as_ref().and_then(|(_, l)| l.ok()).filter(|l| !l.is_empty());
        if let Some(news) = news {
            section_title(ui, "Nouveautés de tes artistes", None);
            let items: Vec<CardItem> = news.iter().map(|r| CardItem { key: home_rows::release_id(r), image: r.image.clone(), title: r.title.clone(), sub: format!("{} · {}", r.artist, home_rows::when(r.day, day)), round: false }).collect();
            let screens: Vec<Screen> = news.iter().map(|r| album_screen(&Album { id: home_rows::release_id(r), title: r.title.clone(), artist: Some(r.artist.clone()), image: r.image.clone(), ..Default::default() })).collect();
            if let Some(i) = self.play_row(ui, "sorties", &items, &screens, 170.0) {
                self.open(screens[i].clone());
            }
        }
        if section_title(ui, "Tes styles", Some("Tout voir")) {
            self.open(Screen::Search);
        }
        ui.add_space(4.0);
        let styles = self.styles();
        self.style_tiles(ui, &styles[..4]);
        if section_title(ui, "Playlists toutes prêtes", Some("Tout voir")) {
            self.open(Screen::ReadyLists);
        }
        self.ready_row(ui, "accueil", &ready::featured());
        self.top_section(ui, day);
    }

    fn top_section(&mut self, ui: &mut Ui, day: i64) {
        if self.rows.top.as_ref().is_none_or(|(d, _)| *d != day) {
            let api = self.api.clone();
            self.rows.top = Some((day, Load::spawn(&self.ctx, move || Ok(api.top_songs()))));
        }
        let Some(songs) = self.rows.top.as_ref().and_then(|(_, l)| l.ok()).filter(|l| !l.is_empty()) else { return };
        const FEW: usize = 9;
        let action = (songs.len() > FEW).then_some(if self.rows.whole { "Voir moins" } else { "Tout voir" });
        if section_title(ui, "Le top du moment", action) {
            self.rows.whole = !self.rows.whole;
        }
        let shown = if self.rows.whole { songs.len() } else { FEW };
        self.song_grid(ui, "top", "le top du moment", songs, shown, true);
    }

    /// Titres venus de Deezer, sur trois colonnes. `list` les distingue des autres listes, `source` est le nom que montrera le lecteur.
    fn song_grid(&mut self, ui: &mut Ui, list: &str, source: &str, songs: Arc<Vec<Song>>, shown: usize, ranked: bool) {
        const ROW: f32 = 62.0;
        let shown = &songs[..songs.len().min(shown)];
        let lines = shown.len().div_ceil(3).max(1);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), lines as f32 * ROW), Sense::hover());
        let w = (area.width() - 2.0 * GAP) / 3.0;
        let current = self.player.current().map(|t| t.id);
        let busy = self.rows.busy.lock().unwrap().clone();
        let mut clicked = None;
        for (i, s) in shown.iter().enumerate() {
            // Rangés en colonnes : 1, 2, 3 puis 4, 5, 6 à côté.
            let r = Rect::from_min_size(area.min + vec2((i / lines) as f32 * (w + GAP), (i % lines) as f32 * ROW), vec2(w, ROW));
            if !ui.is_rect_visible(r) {
                continue;
            }
            let known = feed::known(s).map(|t| t.id).unwrap_or_default();
            let here = current.as_ref() == Some(&known);
            let busy = busy.as_ref().is_some_and(|b| *b == format!("{list}:{i}"));
            let resp = ui.interact(r, ui.id().with((list, i)), Sense::click());
            let over = resp.contains_pointer();
            if over {
                ui.painter().rect_filled(r, CornerRadius::same(14), SURFACE);
            }
            if ranked {
                let place = galley(ui, &(i + 1).to_string(), extrabold(15.0), if i < 3 { ACCENT } else { MUTED }, 24.0);
                ui.painter().galley(pos2(r.left() + 16.0, r.center().y) - place.size() / 2.0, place, MUTED);
            }
            let art = Rect::from_min_size(pos2(r.left() + if ranked { 38.0 } else { 6.0 }, r.center().y - 22.0), Vec2s::sq(44.0));
            artwork_at(ui, &self.images, art, s.image.as_deref(), &s.title, 10.0, false, ph::MUSIC_NOTES);
            if self.track_button(ui, art, &known, over, false, Some(CornerRadius::same(10))) {
                clicked = Some((i, false));
            }
            let x = art.right() + 12.0;
            let tw = r.right() - x - if busy { 44.0 } else { 12.0 };
            text_at(ui, pos2(x, r.center().y - 19.0), &s.title, bold(14.0), if here { ACCENT } else { TEXT }, tw);
            text_at(ui, pos2(x, r.center().y + 1.0), &s.artist, regular(12.5), MUTED, tw);
            if busy {
                ui.put(Rect::from_center_size(pos2(r.right() - 24.0, r.center().y), Vec2s::sq(20.0)), egui::Spinner::new().size(20.0).color(ACCENT));
            }
            resp.context_menu(|ui| {
                if let Some(next) = queue_choices(ui) {
                    self.queue_song(s.clone(), next);
                }
            });
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                clicked = Some((i, here));
            }
        }
        match clicked {
            Some((_, true)) => self.player.toggle(),
            Some((i, _)) => {
                let songs = songs.clone();
                self.play_songs(format!("{list}:{i}"), source, move |_| Ok(songs), Some(i));
            }
            None => {}
        }
    }

    /// Cherche ce titre sur SB'Music puis l'ajoute à la file : juste après celui en cours si `next`.
    fn queue_song(&self, s: Song, next: bool) {
        let (api, queue) = (self.api.clone(), self.queuer());
        let (toast, ctx) = self.toast_handle();
        std::thread::spawn(move || {
            let msg = match feed::one(&api, &s) {
                Ok(t) => {
                    queue(t, next);
                    queued(next).to_string()
                }
                Err(e) => first_line(&e),
            };
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
    }

    /// Cherche ces titres sur SB'Music puis les lance. `touched` : celui sur lequel on a cliqué ; sinon depuis le début.
    fn play_songs(&mut self, what: String, source: &str, songs: impl FnOnce(&Api) -> Result<Arc<Vec<Song>>, String> + Send + 'static, touched: Option<usize>) {
        {
            let mut busy = self.rows.busy.lock().unwrap();
            if busy.is_some() {
                return;
            }
            *busy = Some(what);
        }
        if self.player.shuffle() {
            self.player.toggle_shuffle();
        }
        let (api, busy, start, source) = (self.api.clone(), self.rows.busy.clone(), self.starter(), source.to_string());
        let (toast, ctx) = self.toast_handle();
        std::thread::spawn(move || {
            match songs(&api).and_then(|songs| feed::start(&api, &source, songs, touched.unwrap_or(0), touched.is_some())) {
                Ok(tracks) => start(tracks, 0, &source),
                Err(e) => *toast.lock().unwrap() = Some((first_line(&e), std::time::Instant::now())),
            }
            *busy.lock().unwrap() = None;
            ctx.request_repaint();
        });
    }

    /* ---------- Playlists toutes prêtes ---------- */

    /// Cherche-t-on les premiers titres de cette playlist ?
    pub(super) fn searching(&self, id: &str) -> bool {
        self.rows.busy.lock().unwrap().as_deref() == Some(id)
    }

    pub(super) fn play_ready(&mut self, id: &str, shuffled: bool) {
        let Some((r, _)) = ready::ready(id) else { return };
        let day = crate::reco::today();
        let known = self.rows.ready.get(id).filter(|(d, _)| *d == day).and_then(|(_, l)| l.ok());
        let key = id.to_string();
        self.play_songs(id.to_string(), r.name, move |api| {
            let songs = known.map_or_else(|| api.ready_songs(&key, day).map(Arc::new), Ok)?;
            if !shuffled {
                return Ok(songs);
            }
            let seed = crate::reco::log::now_ms().to_string();
            let mut l = (*songs).clone();
            l.sort_by_cached_key(|s| (crate::reco::algo::noise(&seed, &s.key()) * 1e15) as u64);
            Ok(Arc::new(l))
        }, None);
    }

    fn ready_row(&mut self, ui: &mut Ui, id: &str, lists: &[&'static Ready]) {
        let items: Vec<CardItem> = lists.iter().map(|r| CardItem { key: r.id.into(), image: Some(r.cover()), title: r.name.into(), sub: r.about.into(), round: false }).collect();
        let screens: Vec<Screen> = lists.iter().map(|r| Screen::Ready(r.id.into())).collect();
        if let Some(i) = self.play_row(ui, &format!("pretes-{id}"), &items, &screens, 170.0) {
            self.open(screens[i].clone());
        }
    }

    /// Toutes les playlists toutes prêtes, par famille.
    pub(super) fn ready_lists_page(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Playlists toutes prêtes").font(extrabold(32.0)).color(TEXT));
        for g in &ready::GROUPS {
            section_title(ui, g.name, None);
            self.ready_row(ui, g.name, &g.lists.iter().collect::<Vec<_>>());
        }
    }

    pub(super) fn ready_page(&mut self, ui: &mut Ui, id: &str) {
        let Some((r, order)) = ready::ready(id) else { return };
        let day = crate::reco::today();
        if self.rows.ready.get(id).is_none_or(|(d, _)| *d != day) {
            let (api, key) = (self.api.clone(), id.to_string());
            self.rows.ready.insert(id.into(), (day, Load::spawn(&self.ctx, move || api.ready_songs(&key, day))));
        }
        let load = &self.rows.ready[id].1;
        let (songs, res) = (load.ok(), load.get());
        let about = match order {
            Order::Top => "mis à jour chaque jour",
            Order::Keep => "mis à jour par Deezer",
            Order::Mix => "nouvel ordre chaque jour",
        };
        let sub = songs.as_ref().map(|l| format!("{} · {about}", titles(l.len()))).unwrap_or_default();
        self.collection_header(ui, id, Some(&r.cover()), "Playlist toute prête", r.name, &sub, r.about, playlists::parse_hex(r.color).map(playlists::header), false);
        let Some(songs) = songs else {
            match res.as_ref().and_then(|r| r.as_ref().as_ref().err()) {
                None => spinner(ui),
                Some(e) => {
                    if center_message(ui, e, Some("Réessayer")) {
                        self.rows.ready.remove(id);
                    }
                }
            }
            return;
        };
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let (rect, _) = ui.allocate_exact_size(Vec2s::sq(56.0), Sense::hover());
            self.pick_button_at(ui, rect, &Screen::Ready(id.into()), true, None);
            if icon_button(ui, ph::SHUFFLE, 44.0, 20.0, Some(SURFACE), TEXT, false).on_hover_text("Lecture aléatoire").clicked() {
                self.play_ready(id, true);
            }
        });
        ui.add_space(8.0);
        let n = songs.len();
        self.song_grid(ui, id, r.name, songs, n, order == Order::Top);
    }
}
