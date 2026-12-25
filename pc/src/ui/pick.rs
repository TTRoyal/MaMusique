//! Bouton lecture posé sur la pochette d'une playlist quand la souris passe dessus.
//! Une playlist est désignée par l'écran qu'elle ouvre.

use super::app::{App, Screen};
use super::pages::play_icon;
use super::shell::first_line;
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use egui::{vec2, Color32, CornerRadius, Rect, Sense, Ui};

/// Nom de la liste et playlist d'où vient la file.
pub type Origin = (String, Option<String>);

/// Marge entre le bouton et le coin de la pochette d'une carte.
const INSET: f32 = 10.0;
const SIZE: f32 = 48.0;

impl App {
    /// Le bouton, si `over` (la souris est sur la carte ou la ligne). `small` : il couvre toute la petite pochette.
    pub(super) fn pick_button(&mut self, ui: &mut Ui, art: Rect, what: &Screen, over: bool, small: Option<CornerRadius>) {
        let busy = self.starting.as_ref().is_some_and(|s| s.0 == *what);
        if !over && !busy {
            return;
        }
        let r = if small.is_some() { art } else { Rect::from_min_size(art.max - vec2(SIZE + INSET, SIZE + INSET), vec2(SIZE, SIZE)) };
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
            icon_char(ui, r.center(), play_icon(self.picked(what) && self.player.is_playing()), 22.0, ink, true);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !busy {
            self.pick(what);
        }
    }

    /// Est-ce cette liste qui est dans le lecteur ?
    fn picked(&self, what: &Screen) -> bool {
        match what {
            Screen::Playlist(id, _) => self.player.plays_playlist(id),
            Screen::Liked => self.player.plays_from(LIKED_LABEL),
            Screen::ForYou(id) => self.week_list(id).is_some_and(|(name, _)| self.player.plays_from(&name)),
            _ => false,
        }
    }

    fn pick(&mut self, what: &Screen) {
        if self.picked(what) {
            return self.player.toggle();
        }
        match what {
            // Une lecture ratée est retentée.
            Screen::Playlist(id, _) if self.playlist_pages.get(id).is_none_or(|l| l.get().is_some_and(|r| r.is_err())) => self.load_playlist(id),
            Screen::Liked if self.liked_tracks.as_ref().is_none_or(|l| l.get().is_some_and(|r| r.is_err())) => self.reload_liked(),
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
        let (found, playlist) = match &what {
            Screen::Playlist(id, _) => {
                let page = self.playlist_pages.get(id).map(|l| l.get());
                let found = match page {
                    Some(None) => return,
                    Some(Some(r)) => r.as_ref().as_ref().map(|p| (self.playlist_name(id, &p.playlist.name), p.tracks.clone())).map_err(|e| first_line(e)),
                    // La page a été oubliée entre-temps (playlist modifiée ou supprimée).
                    None => Err("Impossible de lire cette playlist".into()),
                };
                (found, Some(id.clone()))
            }
            Screen::Liked => match self.liked_tracks.as_ref().map(|l| l.get()) {
                Some(None) => return,
                Some(Some(r)) => (r.as_ref().as_ref().map(|l| (LIKED_LABEL.to_string(), l.clone())).map_err(|e| first_line(e)), None),
                None => (Err("Impossible de lire tes titres likés".into()), None),
            },
            Screen::ForYou(id) => (self.week_list(id).ok_or("Cette playlist n'est plus proposée.".to_string()), None),
            _ => (Err(String::new()), None),
        };
        self.starting = None;
        match found {
            Ok((_, tracks)) if tracks.is_empty() => self.toast("Cette playlist est vide"),
            Ok((label, tracks)) => self.start_list(tracks, &label, playlist),
            Err(e) => self.toast(e),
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

/// Ce que dit le lecteur quand il joue les titres likés.
pub(super) const LIKED_LABEL: &str = "tes titres likés";
