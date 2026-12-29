//! Bouton lecture posé sur une pochette quand la souris passe dessus.
//! Une playlist, un album, un artiste ou un style est désigné par l'écran qu'il ouvre.

use super::app::{App, Screen};
use super::load::Load;
use super::pages::play_icon;
use super::shell::first_line;
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use crate::api::normalize::album_title;
use crate::genres;
use egui::{vec2, Color32, CornerRadius, Rect, Sense, Ui};

/// Nom de la liste et playlist d'où vient la file.
pub type Origin = (String, Option<String>);

/// Marge entre le bouton et le coin de la pochette d'une carte.
const INSET: f32 = 10.0;
const SIZE: f32 = 48.0;

/// La même page, sans regarder l'aperçu qu'elle porte.
fn same(a: &Screen, b: &Screen) -> bool {
    match (a, b) {
        (Screen::Playlist(a, _), Screen::Playlist(b, _)) | (Screen::Album(a, _), Screen::Album(b, _)) | (Screen::Artist(a, _), Screen::Artist(b, _)) => a == b,
        _ => a == b,
    }
}

/// À charger : jamais lu, ou la lecture a raté.
fn missing<T: Send + Sync + 'static>(l: Option<&Load<T>>) -> bool {
    l.is_none_or(|l| l.get().is_some_and(|r| r.is_err()))
}

impl App {
    /// Le bouton, si `over` (la souris est sur la carte ou la ligne). `small` : il couvre toute la petite pochette.
    pub(super) fn pick_button(&mut self, ui: &mut Ui, art: Rect, what: &Screen, over: bool, small: Option<CornerRadius>) {
        self.pick_button_at(ui, place(art, small), what, over, small);
    }

    /// Vrai si le bouton vient d'être cliqué.
    pub(super) fn pick_button_at(&mut self, ui: &mut Ui, r: Rect, what: &Screen, over: bool, small: Option<CornerRadius>) -> bool {
        let busy = self.starting.as_ref().is_some_and(|s| same(&s.0, what));
        let busy = busy || matches!(what, Screen::Ready(id) if self.searching(id));
        if !over && !busy {
            return false;
        }
        let playing = self.player.is_playing() && self.picked(what);
        let clicked = draw(ui, r, playing, busy, small);
        if clicked {
            self.pick(what);
        }
        clicked
    }

    /// Le bouton d'un titre. Il met en pause ou reprend celui qui est dans le lecteur ; sinon renvoie vrai : à lancer.
    pub(super) fn track_button(&self, ui: &mut Ui, art: Rect, id: &str, over: bool, busy: bool, small: Option<CornerRadius>) -> bool {
        if !over && !busy {
            return false;
        }
        self.track_button_at(ui, place(art, small), id, busy, small)
    }

    pub(super) fn track_button_at(&self, ui: &mut Ui, r: Rect, id: &str, busy: bool, small: Option<CornerRadius>) -> bool {
        let here = self.player.current().is_some_and(|t| t.id == id);
        if !draw(ui, r, here && self.player.is_playing(), busy, small) {
            return false;
        }
        if here {
            self.player.toggle();
        }
        !here
    }

    /// Est-ce cette liste qui est dans le lecteur ?
    fn picked(&self, what: &Screen) -> bool {
        match what {
            Screen::Playlist(id, _) => self.player.plays_playlist(id),
            Screen::Liked => self.player.plays_from(LIKED_LABEL),
            Screen::ForYou(id) => self.week_list(id).is_some_and(|(name, _)| self.player.plays_from(&name)),
            Screen::Genre(id) => genres::genre(id).is_some_and(|g| self.player.plays_from(g.name)),
            Screen::Ready(id) => crate::ready::ready(id).is_some_and(|(r, _)| self.player.plays_from(r.name)),
            // Un album porte parfois le nom de son artiste : on compare les titres.
            Screen::Album(id, _) => self.albums.get(id).and_then(|l| l.get()).is_some_and(|r| r.as_ref().as_ref().is_ok_and(|p| self.player.is_source(&p.tracks))),
            Screen::Artist(id, _) => self.artists.get(id).and_then(|l| l.get()).is_some_and(|r| r.as_ref().as_ref().is_ok_and(|p| self.player.is_source(&p.top_tracks))),
            _ => false,
        }
    }

    fn pick(&mut self, what: &Screen) {
        if self.picked(what) {
            return self.player.toggle();
        }
        if let Screen::Ready(id) = what {
            return self.play_ready(id, false);
        }
        match what {
            Screen::Playlist(id, _) if missing(self.playlist_pages.get(id)) => self.load_playlist(id),
            Screen::Album(id, _) if missing(self.albums.get(id)) => self.load_album(id),
            Screen::Artist(id, _) if missing(self.artists.get(id)) => self.load_artist(id),
            Screen::Liked if missing(self.liked_tracks.as_ref()) => self.reload_liked(),
            Screen::Genre(id) if missing(self.genres.get(id).filter(|(day, _)| *day == crate::reco::today()).map(|(_, l)| l)) => {
                if let Some(g) = genres::genre(id) {
                    self.load_genre(g);
                }
            }
            _ => {}
        }
        self.starting = Some((what.clone(), self.player.origin()));
        self.start_picked();
    }

    /// Lance la liste demandée dès que ses titres sont là.
    pub fn start_picked(&mut self) {
        let Some((what, before)) = self.starting.clone() else { return };
        // Une autre lecture a été demandée entre-temps.
        if self.player.origin() != before {
            self.starting = None;
            return;
        }
        let Some(found) = self.picked_list(&what) else { return };
        self.starting = None;
        let playlist = if let Screen::Playlist(id, _) = &what { Some(id.clone()) } else { None };
        match found {
            Ok((_, tracks)) if tracks.is_empty() => self.toast(if playlist.is_some() { "Cette playlist est vide" } else { "Aucun titre à lire ici" }),
            Ok((label, tracks)) => self.start_list(tracks, &label, playlist),
            Err(e) => self.toast(e),
        }
    }

    /// Le nom que montrera le lecteur et les titres, ou `None` tant qu'ils se chargent.
    fn picked_list(&self, what: &Screen) -> Option<Result<(String, Vec<Track>), String>> {
        /// `None` : la page a été oubliée entre-temps (playlist modifiée ou supprimée).
        fn read<T: Send + Sync + 'static>(l: Option<&Load<T>>, f: impl FnOnce(&T) -> (String, Vec<Track>)) -> Option<Result<(String, Vec<Track>), String>> {
            let Some(l) = l else { return Some(Err("Impossible de lancer la lecture".into())) };
            Some(l.get()?.as_ref().as_ref().map(f).map_err(|e| first_line(e)))
        }
        match what {
            Screen::Playlist(id, _) => read(self.playlist_pages.get(id), |p| (self.playlist_name(id, &p.playlist.name), p.tracks.clone())),
            Screen::Album(id, known) => read(self.albums.get(id), |p| (album_title(&p.album.title, known.as_ref().map(|a| a.title.as_str()), &p.tracks), p.tracks.clone())),
            Screen::Artist(id, _) => read(self.artists.get(id), |p| (p.artist.name.clone(), p.top_tracks.clone())),
            Screen::Liked => read(self.liked_tracks.as_ref(), |l| (LIKED_LABEL.to_string(), l.clone())),
            Screen::Genre(id) => read(self.genres.get(id).map(|(_, l)| l), |p| {
                let no = crate::api::disliked();
                (genres::genre(id).map_or(String::new(), |g| g.name.to_string()), p.tracks.iter().filter(|t| !no.contains(&t.id)).cloned().collect())
            }),
            Screen::ForYou(id) => Some(self.week_list(id).ok_or("Cette playlist n'est plus proposée.".to_string())),
            _ => Some(Err(String::new())),
        }
    }

    /// Nom et titres d'une playlist de la semaine.
    fn week_list(&self, id: &str) -> Option<(String, Vec<Track>)> {
        let res = self.week.as_ref()?.1.get()?;
        let w = res.as_ref().as_ref().ok()?.iter().find(|w| w.id == id)?;
        let no = crate::api::disliked();
        Some((w.name.clone(), w.tracks.iter().filter(|t| !no.contains(&t.id)).cloned().collect()))
    }

    /// Lit une liste depuis le début, ou en aléatoire si la playlist est réglée ainsi.
    pub(super) fn start_list(&self, tracks: Vec<Track>, label: &str, playlist: Option<String>) {
        // « Toujours en aléatoire » : le bouton Lire mélange.
        let mixed = playlist.as_ref().and_then(|id| self.playlist_style(id)).is_some_and(|s| s.shuffle);
        if self.player.shuffle() != mixed {
            self.player.toggle_shuffle();
        }
        let start = if mixed { (crate::auth::now() as usize) % tracks.len() } else { 0 };
        self.play_playlist(tracks, start, label, playlist);
    }
}

/// Place du bouton : la pochette entière si elle est petite, sinon son coin.
fn place(art: Rect, small: Option<CornerRadius>) -> Rect {
    if small.is_some() { art } else { Rect::from_min_size(art.max - vec2(SIZE + INSET, SIZE + INSET), vec2(SIZE, SIZE)) }
}

/// Dessine le bouton ; vrai s'il vient d'être cliqué.
fn draw(ui: &Ui, r: Rect, playing: bool, busy: bool, small: Option<CornerRadius>) -> bool {
    let resp = ui.interact(r, ui.id().with(("pick", r.min.x as i32, r.min.y as i32)), Sense::click());
    let ink = match small {
        Some(corners) => {
            ui.painter().rect_filled(r, corners, Color32::from_black_alpha(if resp.hovered() { 184 } else { 158 }));
            TEXT
        }
        None => {
            ui.painter().rect_filled(r, CornerRadius::same(16), if resp.hovered() { mix(ACCENT, Color32::WHITE, 0.12) } else { ACCENT });
            ON_ACCENT
        }
    };
    if busy {
        egui::Spinner::new().color(ink).paint_at(ui, Rect::from_center_size(r.center(), vec2(20.0, 20.0)));
    } else {
        icon_char(ui, r.center(), play_icon(playing), 22.0, ink, true);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !busy
}

/// Ce que dit le lecteur quand il joue les titres likés.
pub(super) const LIKED_LABEL: &str = "tes titres likés";
