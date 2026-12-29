//! Pages de panne : la vague du lecteur s'arrête. Mêmes textes et mêmes mesures que outage-ui.js,
//! outage.css (site) et OutageScreen.kt (Android).

use super::app::{App, Screen};
use super::theme::*;
use super::widgets::*;
use crate::outage;
use egui::{Color32, CornerRadius, Mesh, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ph;
use std::time::Duration;

const AMBER: Color32 = Color32::from_rgb(0xE9, 0xB4, 0x4C);
const AMBER_LIGHT: Color32 = Color32::from_rgb(0xF6, 0xD9, 0x99);
const BLUE_LIGHT: Color32 = Color32::from_rgb(0x9B, 0xE7, 0xFF);
const GREEN: Color32 = Color32::from_rgb(0x4F, 0xB8, 0x9B);
const CORAL: Color32 = Color32::from_rgb(0xFF, 0x9A, 0x8A);
const WAVE_H: f32 = 190.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Music,
    Party,
}

/// Pages faites avec SB'Music. Radios, podcasts, soirée, bilan et réglages vivent sans lui.
fn needs_music(s: &Screen) -> bool {
    !matches!(s, Screen::Party | Screen::Radios | Screen::Podcasts | Screen::Show(..) | Screen::Bilan(_))
}

/// La vague du lecteur, qui retombe à plat à 60 % de la largeur.
fn stopped_wave(ui: &Ui, rect: Rect, dark: Color32, light: Color32) {
    let base = rect.bottom() - 14.0;
    let end = rect.left() + rect.width() * 0.6;
    let feather = 1.0 / ui.ctx().pixels_per_point();
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for (length, height, color, alpha, shift) in [(64.0, 7.0, dark, 0.75, 0.2), (96.0, 10.0, light, 0.45, 0.55), (140.0, 8.0, TEXT, 0.3, 0.1f32)] {
        let (length, height): (f32, f32) = (length * 3.6, height * 3.6);
        let ink = color.gamma_multiply(alpha);
        let mut mesh = Mesh::default();
        let steps = ((end - rect.left()) / 2.0).ceil() as u32;
        for i in 0..=steps {
            let x = (rect.left() + i as f32 * 2.0).min(end);
            let u = ((x - end + shift * length) / length).rem_euclid(1.0);
            let y = base - 12.0 * height * u * (1.0 - u) * smooth((end - x) / 380.0);
            mesh.colored_vertex(pos2(x, y - feather), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(x, y), ink);
            mesh.colored_vertex(pos2(x, base), ink);
            if i > 0 {
                let p = 3 * (i - 1);
                for (a, b, c) in [(0, 1, 3), (1, 3, 4), (1, 2, 4), (2, 4, 5)] {
                    mesh.add_triangle(p + a, p + b, p + c);
                }
            }
        }
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    ui.painter().hline(rect.x_range(), base, Stroke::new(6.0, TRACK));
    ui.painter().hline(rect.left()..=end, base, Stroke::new(6.0, dark));
    ui.painter().circle(pos2(end, base), 9.5, BG, Stroke::new(3.0, TEXT));
}

fn rows(ui: &Ui, at: egui::Pos2, width: f32, s: &outage::State) {
    let r = Rect::from_min_size(at, vec2(width, 152.0));
    ui.painter().rect_filled(r, CornerRadius::same(20), SURFACE);
    for (i, (name, up)) in [("Ta connexion", s.net), ("Serveur MaMusique", s.ma), ("SB'Music", s.sb)].into_iter().enumerate() {
        let line = Rect::from_min_size(pos2(r.left() + 18.0, r.top() + 4.0 + 48.0 * i as f32), vec2(width - 36.0, 48.0));
        if i > 0 {
            ui.painter().hline(line.x_range(), line.top(), Stroke::new(1.0, SURFACE2));
        }
        let (icon, ink, word) = if up { (ph::CHECK, GREEN, "Répond") } else { (ph::X, CORAL, if i == 2 && s.closed.is_some() { "Fermé" } else { "En panne" }) };
        let mid = line.center().y;
        icon_char(ui, pos2(line.left() + 9.0, mid), icon, 18.0, ink, false);
        let g = galley(ui, word, semibold(13.0), if up { MUTED } else { CORAL }, 120.0);
        let from = line.right() - g.size().x;
        ui.painter().galley(pos2(from, mid - g.size().y / 2.0), g, MUTED);
        let g = galley(ui, name, bold(14.0), TEXT, from - line.left() - 42.0);
        ui.painter().galley(pos2(line.left() + 30.0, mid - g.size().y / 2.0), g, TEXT);
    }
}

/// Le site de SB'Music : un code d'accès ne s'entre que là-bas.
const SITE: &str = "https://sb-music.com";

/// Ouvre une adresse dans le navigateur.
pub(super) fn open_url(url: &str) {
    #[cfg(windows)]
    unsafe {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, site) = (wide("open"), wide(url));
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(), verb.as_ptr(), site.as_ptr(), std::ptr::null(), std::ptr::null(),
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

impl App {
    /// La page de panne à montrer à la place de la page demandée.
    pub fn outage_kind(&self) -> Option<Kind> {
        let s = outage::view().state;
        if !s.sb && needs_music(&self.screen) {
            return Some(Kind::Music);
        }
        // Une soirée en cours garde sa page : elle reprend toute seule.
        (!s.ma && self.screen == Screen::Party && self.party_view().0.phase == crate::party::Phase::Off).then_some(Kind::Party)
    }

    /// SB'Music remarche : tout ce qui a été lu pendant la panne est à relire.
    pub fn after_outage(&mut self) {
        let n = outage::view().returns;
        if self.outage_returns == n {
            return;
        }
        self.outage_returns = n;
        self.load_library();
        self.home = None;
        self.mix = None;
        self.recent = None;
        self.week = None;
        self.albums.clear();
        self.artists.clear();
        self.artist_all.clear();
        self.playlist_pages.clear();
        self.genres.clear();
        self.rows = Default::default();
        self.search = None;
        self.search_edited = Some(std::time::Instant::now());
    }

    pub fn outage_page(&mut self, ui: &mut Ui, kind: Kind) {
        let v = outage::view();
        // Le compte à rebours avance tout seul.
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let (title, text, second, colors) = match kind {
            Kind::Music => ("SB'Music ne répond pas", "La panne vient de chez eux, pas de ta connexion. Tes titres reviendront tout seuls dès que SB'Music remarchera.", "Écouter la radio", (ACCENT, BLUE_LIGHT)),
            Kind::Party => ("Pas de soirée pour l'instant", "Le serveur MaMusique ne répond pas, et les invités passent par lui. Le reste de ta musique marche normalement.", "Retour à l'accueil", (AMBER, AMBER_LIGHT)),
        };
        let closed = v.state.closed.as_ref().filter(|_| kind == Kind::Music);
        let (title, text, second) = if closed.is_some() {
            ("SB'Music est fermé au public", "Si un administrateur de SB'Music t'a donné un code d'accès, entre-le sur leur site. Ta musique reviendra ensuite ici toute seule.", "Ouvrir SB'Music")
        } else {
            (title, text, second)
        };
        // Toute la largeur du panneau, au-delà des marges de la page.
        let pane = ui.max_rect().x_range().expand(28.0);
        let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0 + WAVE_H), Sense::hover());
        stopped_wave(ui, Rect::from_x_y_ranges(pane, top.bottom() - WAVE_H..=top.bottom()), colors.0, colors.1);

        // Panneau « En cours » ouvert : il reste moins de place.
        let tight = pane.span() < 916.0;
        let (pad, gap, size, card) = if tight { (40.0, 32.0, 34.0, 264.0) } else { (64.0, 56.0, 40.0, 320.0) };
        let beside = pane.span() - 2.0 * pad - gap - card >= 300.0;
        let left = pane.min + pad;
        let width = if beside { pane.span() - 2.0 * pad - gap - card } else { pane.span() - 2.0 * pad }.min(620.0);
        let y = top.bottom() + 48.0;
        let area = Rect::from_min_size(pos2(left, y), vec2(width, 1000.0));
        let used = ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let g = wrapped(ui, title, extrabold(size), TEXT, width, 3);
            let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            ui.painter().galley(r.min, g, TEXT);
            ui.add_space(12.0);
            let say = |ui: &mut Ui, text: &str| ui.add(egui::Label::new(RichText::new(text).font(regular(17.0)).line_height(Some(26.0)).color(ON_HEADER_MUTED)).wrap());
            if let Some(message) = closed {
                say(ui, &format!("« {message} »"));
                ui.add_space(16.0);
            }
            say(ui, text);
            ui.add_space(28.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if pill_button(ui, if v.trying { "Essai…" } else { "Réessayer" }, 128.0, true, !v.trying).clicked() {
                    outage::retry();
                }
                if pill_button(ui, second, 176.0, false, true).clicked() {
                    if closed.is_some() {
                        open_url(SITE);
                    } else {
                        self.open(if kind == Kind::Music { Screen::Radios } else { Screen::Home });
                    }
                }
            });
            ui.add_space(18.0);
            let line = if v.trying { "On vérifie…".into() } else { format!("{}Nouvel essai dans {} s", if !v.failed { "" } else if v.state.closed.is_some() { "Toujours fermé. " } else { "Toujours rien. " }, v.left()) };
            ui.label(RichText::new(line).font(regular(14.0)).color(MUTED));
        });
        let end = used.response.rect.bottom();
        let at = if beside { pos2(pane.max - pad - card, y + 4.0) } else { pos2(left, end + 32.0) };
        rows(ui, at, card, &v.state);
        ui.advance_cursor_after_rect(Rect::from_min_max(pos2(top.left(), y), pos2(top.right(), end.max(at.y + 152.0))));
    }

    /// Le reste marche sans le serveur MaMusique : un simple bandeau sur l'accueil.
    pub fn outage_notice(&mut self, ui: &mut Ui) {
        let v = outage::view();
        if v.state.ma || v.hidden {
            return;
        }
        let w = ui.available_width();
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = w - 90.0;
        for (text, font, color) in [("Le serveur MaMusique ne répond pas. ", bold(14.0), TEXT), ("Ta musique marche normalement. Les soirées et la synchro entre appareils reprendront à son retour.", regular(14.0), MUTED)] {
            job.append(text, 0.0, egui::TextFormat { font_id: font, color, line_height: Some(20.0), ..Default::default() });
        }
        let g = ui.ctx().fonts_mut(|f| f.layout_job(job));
        let (r, _) = ui.allocate_exact_size(vec2(w, (g.size().y + 14.0).max(52.0)), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(16), SURFACE);
        ui.painter().circle_filled(pos2(r.left() + 23.0, r.center().y), 5.0, AMBER);
        ui.painter().galley(pos2(r.left() + 40.0, r.center().y - g.size().y / 2.0), g, TEXT);
        let close = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), vec2(36.0, 36.0));
        ui.scope_builder(UiBuilder::new().max_rect(close), |ui| {
            if icon_button(ui, ph::X, 36.0, 16.0, None, MUTED, false).on_hover_text("Masquer ce message").clicked() {
                outage::hide();
            }
        });
        ui.add_space(16.0);
    }
}
