//! Page Soirée (mode party) : lancer, gérer la file et les invités, affichage télé.

use super::app::App;
use super::shell::{crossfade_art, faded_tint, wave_progress};
use super::theme::*;
use super::widgets::*;
use crate::api::models::Track;
use crate::devices::Device;
use crate::party::{Person, Phase, View};
use crate::reco::log::track_json;
use egui::{Color32, CornerRadius, CursorIcon, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ph;
use serde_json::{Value, json};

pub fn guests_text(n: u64) -> String {
    match n {
        0 => "Aucun invité".into(),
        1 => "1 invité".into(),
        n => format!("{n} invités"),
    }
}

fn party_name(host: &str) -> String {
    if host.is_empty() { "Ta soirée".into() } else { format!("Soirée chez {host}") }
}

fn since_text(secs: u64) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, 0) => "Elle vient de commencer".into(),
        (0, m) => format!("En cours depuis {m} min"),
        (h, m) => format!("En cours depuis {h} h {m:02}"),
    }
}

/// QR code sombre sur blanc, avec la marge de 4 modules qu'attendent les appareils photo.
fn qr_image(text: &str) -> Option<egui::ColorImage> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M).ok()?;
    let n = code.width();
    let side = n + 8;
    let mut pixels = vec![Color32::WHITE; side * side];
    for (i, c) in code.to_colors().into_iter().enumerate() {
        if c == qrcode::Color::Dark {
            pixels[(i / n + 4) * side + i % n + 4] = ON_ACCENT;
        }
    }
    Some(egui::ColorImage::new([side, side], pixels))
}

/// Bouton de 44 px, avec une icône devant le texte.
fn action(ui: &mut Ui, icon: Option<&str>, text: &str, width: Option<f32>, bg: Color32, fg: Color32) -> Response {
    let g = galley(ui, text, extrabold(14.0), fg, 260.0);
    let iw = if icon.is_some() { 28.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(width.unwrap_or(g.size().x + iw + 40.0), 44.0), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(16), if resp.hovered() { mix(bg, Color32::WHITE, 0.1) } else { bg });
    let x = r.center().x - (g.size().x + iw) / 2.0;
    if let Some(i) = icon {
        icon_char(ui, pos2(x + 9.0, r.center().y), i, 18.0, fg, false);
    }
    ui.painter().galley(pos2(x + iw, r.center().y - g.size().y / 2.0), g, fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Texte et interrupteur ; vrai quand on vient de le changer.
fn switch_row(ui: &mut Ui, text: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let g = wrapped(ui, text, semibold(14.0), TEXT, r.width() - 60.0, 2);
    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, TEXT);
    let t = Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), vec2(44.0, 26.0));
    let k = ui.ctx().animate_bool_with_time(resp.id, on, 0.12);
    ui.painter().rect_filled(t, CornerRadius::same(13), mix(TRACK, ACCENT, k));
    ui.painter().circle_filled(pos2(t.left() + 13.0 + 18.0 * k, t.center().y), 10.0, mix(MUTED, ON_ACCENT, k));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, text));
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl App {
    /* ---------- La soirée d'ici, ou celle d'un autre de tes appareils ---------- */

    /// La soirée en cours et l'appareil qui la joue (`None` : celui-ci).
    pub fn party_view(&self) -> (View, Option<Device>) {
        let here = self.party.view();
        if here.phase != Phase::Off {
            return (here, None);
        }
        match self.devices.party() {
            Some(d) => (View::shared(d.party.as_ref().unwrap_or(&Value::Null), d.track().map(|t| t.id.as_str())), Some(d)),
            None => (here, None),
        }
    }

    /// Le lecteur montré est-il celui d'une soirée ?
    pub fn party_on(&self) -> bool {
        crate::party::active() || self.devices.shown().is_some_and(|d| d.party.is_some())
    }

    /// Nombre d'invités pendant une soirée.
    pub fn party_guests_count(&self) -> Option<u64> {
        let (v, _) = self.party_view();
        (v.phase == Phase::On).then_some(v.guests)
    }

    fn party_set_control(&self, on: bool) {
        match self.party_view().1 {
            Some(d) => self.devices.send_party(&d, json!({ "action": "party_control", "value": on })),
            None => self.party.set_control(on),
        }
    }

    fn party_set_guest(&self, id: &str, control: Option<bool>, blocked: Option<bool>) {
        match self.party_view().1 {
            Some(d) => self.devices.send_party(&d, json!({ "action": "party_guest", "guest": id, "control": control, "blocked": blocked })),
            None => self.party.set_guest(id, control, blocked),
        }
    }

    /// Lance une lecture depuis une page : dans la soirée si c'est elle qu'on contrôle, sinon dans le lecteur montré.
    pub fn starter(&self) -> impl Fn(Vec<Track>, usize, &str) + Send + 'static {
        self.starter_from(None, false)
    }

    /// Comme `starter`, en disant de quelle playlist viennent les titres.
    fn starter_from(&self, playlist: Option<String>, chosen: bool) -> impl Fn(Vec<Track>, usize, &str) + Send + 'static {
        let (devices, player) = (self.devices.clone(), self.player.clone());
        move |tracks, index, label| match devices.shown().filter(|d| d.party.is_some()) {
            Some(d) => {
                // Une commande est limitée en taille : les titres autour de celui choisi.
                let from = index.saturating_sub(10).min(tracks.len());
                let near: Vec<Value> = tracks[from..].iter().take(100).map(track_json).collect();
                devices.send_party(&d, json!({ "action": "party_play", "tracks": near, "index": index - from }));
            }
            None if crate::party::active() => player.play_in_party(tracks, index),
            None => player.play_from(tracks, index, label, playlist.as_deref(), chosen),
        }
    }

    pub fn play_tracks(&self, tracks: Vec<Track>, index: usize, label: &str) {
        self.starter()(tracks, index, label);
    }

    pub fn play_playlist(&self, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<String>) {
        self.starter_from(playlist, false)(tracks, index, label);
    }

    /// Une ligne touchée : ce titre-là passe même si son style est coupé.
    pub fn play_row_of(&self, tracks: Vec<Track>, index: usize, label: &str, playlist: Option<String>) {
        self.starter_from(playlist, true)(tracks, index, label);
    }

    /// Titre à lire juste après celui en cours.
    pub fn play_after(&self, t: Track) {
        self.queuer()(t, true);
    }

    /// Titre ajouté à la file, avant les suggestions.
    pub fn play_later(&self, t: Track) {
        self.queuer()(t, false);
    }

    /// Ajoute un titre à la file : juste après celui en cours si `next`, sinon à la fin. Utilisable depuis un autre fil.
    pub fn queuer(&self) -> impl Fn(Track, bool) + Send + 'static {
        let (devices, player) = (self.devices.clone(), self.player.clone());
        move |t, next| match devices.shown().filter(|d| d.party.is_some()) {
            Some(d) => devices.send_party(&d, json!({ "action": if next { "party_next" } else { "party_add" }, "tracks": [track_json(&t)] })),
            None if next => player.play_next(t),
            None => player.enqueue(t),
        }
    }

    /// Place de la première suggestion parmi les titres à venir.
    pub fn first_auto(&self, up_next: &[(usize, Track)], remote: Option<&Device>) -> usize {
        let at = match remote.and_then(|d| d.state.as_ref()) {
            Some(s) => up_next.iter().position(|(_, t)| s.is_auto(&t.id)),
            None => self.player.with_queue(|q| up_next.iter().position(|(_, t)| q.auto.contains(&t.id))),
        };
        at.unwrap_or(up_next.len())
    }

    pub fn party_page(&mut self, ui: &mut Ui) {
        let (v, remote) = self.party_view();
        if v.phase == Phase::On { self.party_live(ui, &v, remote.as_ref()) } else { self.party_launch(ui, &v) }
    }

    /// Panneau de droite de la page Soirée.
    pub fn party_panel(&mut self, ui: &mut Ui, rect: Rect) {
        let v = self.party_view().0;
        let on = v.phase == Phase::On;
        ui.painter().rect_filled(rect, CornerRadius::same(24), if on { BG } else { HEADER });
        ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(if on { 18.0 } else { 28.0 })), |ui| {
            if on { self.party_guests(ui, &v) } else { launch_steps(ui) }
        });
    }

    /* ---------- Lancer ---------- */

    fn party_launch(&mut self, ui: &mut Ui, v: &View) {
        let room = ui.clip_rect().height();
        ui.add_space(((room - 520.0) / 2.0).clamp(16.0, 160.0));
        ui.set_max_width(ui.available_width().min(620.0));
        let w = ui.available_width();
        label(ui, "Lancer une soirée", extrabold(44.0), TEXT);
        ui.add_space(4.0);
        ui.label(RichText::new("Tes invités choisissent la musique depuis leur téléphone, sans appli ni compte.").font(regular(16.0)).color(MUTED));
        ui.add_space(24.0);
        label(ui, "Ce qu'ils peuvent faire", extrabold(14.0), TEXT);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let cards = [
                (false, "Ajouter des titres", "Tu gardes la pause et le titre suivant."),
                (true, "Ajouter et piloter", "Ils peuvent aussi mettre en pause et changer de titre."),
            ];
            for (control, title, text) in cards {
                let (r, resp) = ui.allocate_exact_size(vec2((w - 12.0) / 2.0, 100.0), Sense::click());
                let chosen = v.control == control;
                ui.painter().rect_filled(r, CornerRadius::same(18), SURFACE);
                let ring = if chosen { ACCENT } else if resp.hovered() { TRACK } else { SURFACE2 };
                ui.painter().rect_stroke(r, CornerRadius::same(18), Stroke::new(2.0, ring), StrokeKind::Inside);
                text_at(ui, r.min + vec2(18.0, 16.0), title, extrabold(15.0), TEXT, r.width() - 36.0);
                let g = wrapped(ui, text, semibold(13.0), MUTED, r.width() - 36.0, 2);
                ui.painter().galley(r.min + vec2(18.0, 42.0), g, MUTED);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, title));
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.party.set_control(control);
                }
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Tu pourras changer d'avis pour chaque invité pendant la soirée.").font(regular(13.0)).color(MUTED));
        ui.add_space(24.0);
        let starting = v.phase == Phase::Starting;
        if pill_button(ui, if starting { "Ouverture…" } else { "Lancer la soirée" }, 220.0, true, !starting).clicked() {
            self.party.start(self.user_name());
        }
        if let Some(e) = &v.error {
            ui.add_space(8.0);
            ui.label(RichText::new(e).font(semibold(14.0)).color(DANGER));
        }
    }

    /* ---------- Soirée en cours ---------- */

    fn party_live(&mut self, ui: &mut Ui, v: &View, remote: Option<&Device>) {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let mut left = head.right();
        ui.scope_builder(UiBuilder::new().max_rect(head).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if action(ui, None, "Terminer", None, SURFACE, TEXT).clicked() {
                self.party_end = true;
            }
            let tv = action(ui, Some(ph::CORNERS_OUT), if head.width() < if remote.is_some() { 800.0 } else { 620.0 } { "Télé" } else { "Afficher sur la télé" }, None, SURFACE2, TEXT);
            left = tv.rect.left() - 16.0;
            if tv.on_hover_text("Le titre en cours et le QR code en grand, en plein écran").clicked() {
                self.party_tv = true;
                self.set_os_fullscreen(ui.ctx(), true);
            }
            if let Some(d) = remote {
                let here = action(ui, None, "Écouter ici", None, ACCENT, ON_ACCENT);
                left = here.rect.left() - 16.0;
                if here.on_hover_text("La musique continue sur ce PC. Le QR code et le lien ne changent pas.").clicked() {
                    self.devices.take_party(d);
                }
            }
        });
        text_at(ui, head.min, &party_name(&v.host), extrabold(26.0), TEXT, left - head.left());
        let since = since_text(v.elapsed);
        let (status, color) = match remote {
            Some(d) if !d.online => (format!("{} ne répond plus. Continue la soirée avec « Écouter ici ».", d.name), DANGER),
            _ if v.offline => ("Connexion au serveur perdue, nouvel essai…".to_string(), DANGER),
            Some(d) => (format!("Sur {} · {since}", d.name), MUTED),
            None => (since, MUTED),
        };
        text_at(ui, head.min + vec2(0.0, 36.0), &status, regular(14.0), color, left - head.left());
        if let Some(e) = &v.error {
            ui.label(RichText::new(e).font(semibold(13.0)).color(DANGER));
        }
        ui.add_space(12.0);
        self.party_current(ui, v, remote);
        ui.add_space(16.0);

        let up_next = self.up_next(remote);
        let chosen = self.first_auto(&up_next, remote);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        text_at(ui, r.min + vec2(0.0, 5.0), "À suivre", extrabold(18.0), TEXT, r.width() - 160.0);
        if chosen > 0 {
            let g = galley(ui, &format!("{chosen} titre{0} choisi{0}", if chosen > 1 { "s" } else { "" }), regular(13.0), MUTED, 160.0);
            ui.painter().galley(pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0), g, MUTED);
        } else {
            label(ui, "Personne n'a encore choisi de titre. Tu peux aussi en ajouter avec la recherche.", regular(14.0), MUTED);
            ui.add_space(8.0);
        }
        self.queue_rows(ui, &up_next, true);
    }

    fn up_next(&self, remote: Option<&Device>) -> Vec<(usize, Track)> {
        match remote {
            Some(d) => d.state.iter().flat_map(|s| s.queue.iter().cloned().enumerate().skip(s.index + 1)).collect(),
            None => self.player.with_queue(|q| q.up_next().into_iter().map(|(p, t)| (p, t.clone())).collect()),
        }
    }

    fn party_track(&self, remote: Option<&Device>) -> Option<Track> {
        match remote {
            Some(d) => d.track().cloned(),
            None => self.player.current(),
        }
    }

    fn party_current(&mut self, ui: &mut Ui, v: &View, remote: Option<&Device>) {
        let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), 124.0), Sense::hover());
        let Some(cur) = self.party_track(remote) else {
            ui.painter().rect_filled(card, CornerRadius::same(24), HEADER);
            let x = card.left() + 24.0;
            text_at(ui, pos2(x, card.center().y - 26.0), "La file est vide", extrabold(22.0), TEXT, card.width() - 48.0);
            text_at(ui, pos2(x, card.center().y + 8.0), "Le premier titre ajouté démarre tout de suite.", regular(14.0), ON_HEADER_MUTED, card.width() - 48.0);
            return;
        };
        let key = cur.album_id.clone().unwrap_or(cur.id.clone());
        let tint = faded_tint(ui, "party_tint", self.tint_for(cur.thumbnail.as_deref(), &key));
        ui.painter().rect_filled(card, CornerRadius::same(24), tint);
        let art = Rect::from_min_size(card.min + vec2(16.0, 16.0), vec2(92.0, 92.0));
        crossfade_art(ui, &self.images, "party_art", art, cur.thumbnail.as_deref(), &key, 18.0, false);
        let x = art.right() + 18.0;
        let w = card.right() - 16.0 - x;
        self.chosen_by(ui, v, &cur, pos2(x, art.top() + 4.0), 1.0, w);
        text_at(ui, pos2(x, art.top() + 32.0), &cur.title, extrabold(24.0), TEXT, w);
        text_at(ui, pos2(x, art.top() + 66.0), &cur.artist, regular(14.0), ON_HEADER_MUTED, w);
    }

    /// « Choisi par Léa », avec son rond de couleur ; `k` : agrandissement.
    fn chosen_by(&self, ui: &Ui, v: &View, t: &Track, at: egui::Pos2, k: f32, w: f32) {
        let Some((guest, name)) = v.added.get(&t.id) else {
            text_at(ui, at + vec2(0.0, 3.0 * k), "En ce moment", bold(13.0 * k), ON_HEADER_MUTED, w);
            return;
        };
        let face = Rect::from_min_size(at, vec2(24.0 * k, 24.0 * k));
        avatar_at(ui, &self.images, face, None, guest, name);
        let g = galley(ui, &format!("Choisi par {name}"), bold(13.0 * k), ON_HEADER_MUTED, w - 32.0 * k);
        ui.painter().galley(pos2(face.right() + 8.0 * k, face.center().y - g.size().y / 2.0), g, ON_HEADER_MUTED);
    }

    /// Titre de la seconde partie de la file, avec « Remplir ».
    pub fn suggestions_title(&mut self, ui: &mut Ui) {
        ui.add_space(14.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
        let mut left = r.right();
        ui.scope_builder(UiBuilder::new().max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            left = self.fill_button(ui) - 12.0;
        });
        text_at(ui, r.min + vec2(0.0, 2.0), "Ensuite, tes suggestions", extrabold(18.0), TEXT, left - r.left());
        text_at(ui, r.min + vec2(0.0, 28.0), "Elles jouent quand plus personne n'a de titre en attente.", regular(13.0), MUTED, left - r.left());
        ui.add_space(6.0);
    }

    /// « Remplir » : complète la file avec des suggestions de ton compte. Renvoie son bord gauche.
    pub fn fill_button(&mut self, ui: &mut Ui) -> f32 {
        let (v, remote) = self.party_view();
        if v.filling {
            return action(ui, None, "Recherche…", None, SURFACE2, TEXT).rect.left();
        }
        let r = action(ui, Some(ph::SPARKLE), "Remplir", None, ACCENT, ON_ACCENT);
        let left = r.rect.left();
        if r.on_hover_text("Ajoute 20 suggestions de ton compte, après les titres des invités").clicked() {
            match remote {
                Some(d) => self.devices.send_party(&d, json!({ "action": "party_fill" })),
                None => self.party.fill(),
            }
        }
        left
    }

    /* ---------- QR code et invités ---------- */

    fn party_guests(&mut self, ui: &mut Ui, v: &View) {
        let w = ui.available_width();
        // Le code rétrécit sur un petit écran pour laisser voir les invités.
        let qr = (ui.available_height() * 0.3).clamp(150.0, 210.0);
        let (card, _) = ui.allocate_exact_size(vec2(w, qr + 118.0), Sense::hover());
        ui.painter().rect_filled(card, CornerRadius::same(24), HEADER);
        self.party_code(ui, &v.url, Rect::from_center_size(pos2(card.center().x, card.top() + 16.0 + qr / 2.0), vec2(qr, qr)), 18.0);
        let g = galley(ui, "Scanne pour choisir la musique", bold(14.0), ON_HEADER_MUTED, w - 24.0);
        ui.painter().galley(pos2(card.center().x - g.size().x / 2.0, card.top() + qr + 26.0), g, ON_HEADER_MUTED);
        let b = Rect::from_min_max(pos2(card.left() + 16.0, card.bottom() - 60.0), pos2(card.right() - 16.0, card.bottom() - 16.0));
        ui.scope_builder(UiBuilder::new().max_rect(b), |ui| {
            if action(ui, Some(ph::LINK), "Copier le lien", Some(b.width()), MINI, TEXT).clicked() {
                ui.ctx().copy_text(v.url.clone());
                self.toast("Lien copié");
            }
        });
        ui.add_space(24.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
        text_at(ui, r.min, "Invités", extrabold(18.0), TEXT, w - 90.0);
        let g = galley(ui, &format!("{} en ligne", v.guests), regular(13.0), MUTED, 90.0);
        ui.painter().galley(pos2(r.right() - g.size().x, r.top() + 5.0), g, MUTED);
        ui.add_space(4.0);
        let list = (ui.available_height() - 58.0).max(60.0);
        egui::ScrollArea::vertical().id_salt("party_people").max_height(list).min_scrolled_height(list).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if v.people.is_empty() {
                ui.label(RichText::new("Tes invités apparaîtront ici. Clique sur l'un d'eux pour le limiter ou le retirer.").font(regular(14.0)).color(MUTED));
            }
            for p in &v.people {
                self.guest_row(ui, p);
            }
        });
        ui.add_space(6.0);
        if switch_row(ui, "Les nouveaux invités peuvent piloter la lecture", v.control) {
            self.party_set_control(!v.control);
        }
    }

    fn guest_row(&mut self, ui: &mut Ui, p: &Person) {
        let open = self.party_guest.as_ref() == Some(&p.id);
        egui::Frame::new().fill(if open { SURFACE } else { Color32::TRANSPARENT }).corner_radius(CornerRadius::same(18)).show(ui, |ui| {
            let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 52.0), Sense::click());
            if resp.hovered() && !open {
                ui.painter().rect_filled(row, CornerRadius::same(18), SURFACE);
            }
            let face = Rect::from_center_size(row.left_center() + vec2(26.0, 0.0), vec2(36.0, 36.0));
            avatar_at(ui, &self.images, face, None, &p.id, &p.name);
            let x = face.right() + 12.0;
            let tw = row.right() - 34.0 - x;
            text_at(ui, pos2(x, row.top() + 7.0), &p.name, extrabold(14.0), if p.blocked { MUTED } else { TEXT }, tw);
            text_at(ui, pos2(x, row.top() + 27.0), &guest_line(p), regular(13.0), MUTED, tw);
            icon_char(ui, pos2(row.right() - 20.0, row.center().y), if open { ph::CARET_UP } else { ph::CARET_DOWN }, 16.0, MUTED, false);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.party_guest = (!open).then(|| p.id.clone());
            }
            if !open {
                return;
            }
            egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 0, bottom: 14 }).show(ui, |ui| {
                let w = ui.available_width() - 6.0;
                ui.set_max_width(w);
                if p.blocked {
                    if action(ui, None, "Reprendre dans la soirée", Some(w), SURFACE2, TEXT).clicked() {
                        self.party_set_guest(&p.id, None, Some(false));
                    }
                    return;
                }
                if switch_row(ui, "Peut piloter la lecture", p.control) {
                    self.party_set_guest(&p.id, Some(!p.control), None);
                }
                if action(ui, None, "Retirer de la soirée", Some(w), Color32::from_rgb(0x3A, 0x22, 0x30), Color32::from_rgb(0xFF, 0xB3, 0xB3)).on_hover_text("Ses titres en attente partent avec lui. Tu pourras le reprendre.").clicked() {
                    self.party_set_guest(&p.id, None, Some(true));
                }
            });
        });
    }

    fn party_code(&mut self, ui: &Ui, url: &str, rect: Rect, radius: f32) {
        if self.party_qr.as_ref().is_none_or(|(u, _)| u != url) {
            self.party_qr = qr_image(url).map(|img| (url.to_string(), ui.ctx().load_texture("party_qr", img, egui::TextureOptions::NEAREST)));
        }
        if let Some((_, tex)) = &self.party_qr {
            egui::Image::new((tex.id(), rect.size())).corner_radius(CornerRadius::same(radius as u8)).paint_at(ui, rect);
        }
    }

    pub fn party_end_dialog(&mut self, ctx: &egui::Context) {
        if !self.party_end {
            return;
        }
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("party_end")).frame(card_frame(SURFACE, 24, 24)).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("Terminer la soirée ?").font(extrabold(20.0)));
            ui.label(RichText::new("Le lien de tes invités ne marchera plus. Ta file d'avant revient.").font(regular(14.0)).color(MUTED));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                close = pill_button(ui, "Annuler", 130.0, false, true).clicked();
                if pill_button(ui, "Terminer", ui.available_width(), true, true).clicked() {
                    match self.party_view().1 {
                        Some(d) if d.online => self.devices.send_party(&d, json!({ "action": "party_end" })),
                        // Il ne répond plus : on la reprend, le temps de la terminer.
                        Some(d) => {
                            self.devices.take_party(&d);
                            self.party.stop();
                        }
                        None => self.party.stop(),
                    }
                    self.party_guest = None;
                    self.toast("Soirée terminée");
                    close = true;
                }
            });
        });
        if close || modal.should_close() {
            self.party_end = false;
        }
    }

    /* ---------- Affichage télé ---------- */

    /// Plein écran lisible de loin : le titre en cours, les suivants et le QR code.
    pub fn party_tv_ui(&mut self, ui: &mut Ui) {
        let (v, remote) = self.party_view();
        let full = ui.max_rect();
        let k = (full.width() / 1440.0).min(full.height() / 900.0).max(0.6);
        ui.painter().rect_filled(full, CornerRadius::ZERO, HEADER);
        let area = full.shrink2(vec2(64.0, 56.0) * k);
        let side = Rect::from_min_max(pos2(area.right() - 360.0 * k, area.top()), area.max);
        let code = crate::store::settings().get_bool("party_tv_qr").unwrap_or(true);
        let main = Rect::from_min_max(area.min, pos2(if code { side.left() - 64.0 * k } else { area.right() }, area.bottom()));

        let logo = Rect::from_min_size(main.min, vec2(40.0, 40.0) * k);
        app_logo_at(ui.painter(), logo);
        let g = galley(ui, &party_name(&v.host), extrabold(22.0 * k), TEXT, main.width() - 60.0 * k - 60.0);
        ui.painter().galley(pos2(logo.right() + 12.0 * k, logo.center().y - g.size().y / 2.0), g, TEXT);

        // Les trois prochains titres.
        let next: Vec<Track> = self.up_next(remote.as_ref()).into_iter().take(3).map(|(_, t)| t).collect();
        let foot = main.bottom() - 102.0 * k;
        if !next.is_empty() {
            text_at(ui, pos2(main.left(), foot), "À suivre", extrabold(16.0 * k), ON_HEADER_MUTED, main.width());
            let w = (main.width() - 56.0 * k) / 3.0;
            for (i, t) in next.iter().enumerate() {
                let art = Rect::from_min_size(pos2(main.left() + i as f32 * (w + 28.0 * k), main.bottom() - 64.0 * k), vec2(64.0, 64.0) * k);
                artwork_at(ui, &self.images, art, t.thumbnail.as_deref(), t.album_id.as_deref().unwrap_or(&t.id), 16.0 * k, false, ph::MUSIC_NOTES);
                let (x, tw) = (art.right() + 14.0 * k, w - 78.0 * k);
                text_at(ui, pos2(x, art.top() + 8.0 * k), &t.title, extrabold(18.0 * k), TEXT, tw);
                let sub = v.added.get(&t.id).map_or(t.artist.clone(), |(_, name)| format!("{} · {name}", t.artist));
                text_at(ui, pos2(x, art.top() + 35.0 * k), &sub, regular(15.0 * k), ON_HEADER_MUTED, tw);
            }
        }

        let center = Rect::from_min_max(pos2(main.left(), logo.bottom()), pos2(main.right(), foot));
        match self.party_track(remote.as_ref()) {
            Some(cur) => self.tv_current(ui, &v, remote.as_ref(), &cur, center, k),
            None => {
                let g = headline(ui, if code { "Scanne le code pour lancer la musique" } else { "La file est vide" }, 64.0 * k, center.width() * 0.85, 3);
                ui.painter().galley(pos2(center.left(), center.center().y - g.size().y / 2.0), g, TEXT);
            }
        }

        self.tv_menu(ui, Rect::from_center_size(pos2(main.right() - 22.0, logo.center().y), vec2(44.0, 44.0)), code);
        if !code {
            return;
        }
        // Invitation à scanner.
        ui.painter().rect_filled(side, CornerRadius::same((36.0 * k) as u8), BG);
        let inner = side.shrink(32.0 * k);
        let title = headline(ui, "Choisis le prochain titre", 32.0 * k, inner.width(), 2);
        let text = wrapped(ui, "Scanne avec l'appareil photo de ton téléphone. Sans appli, sans compte.", regular(18.0 * k), ON_HEADER_MUTED, inner.width(), 4);
        let gap = 28.0 * k;
        let height = title.size().y + inner.width() + text.size().y + 50.0 * k + gap * 3.0;
        let mut y = inner.center().y - height / 2.0;
        ui.painter().galley(pos2(inner.left(), y), title.clone(), TEXT);
        y += title.size().y + gap;
        self.party_code(ui, &v.url, Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), inner.width())), 28.0 * k);
        y += inner.width() + gap;
        ui.painter().galley(pos2(inner.left(), y), text.clone(), ON_HEADER_MUTED);
        y += text.size().y + gap;
        let present: Vec<&Person> = v.people.iter().filter(|p| !p.blocked).collect();
        let mut x = inner.left();
        for p in present.iter().take(4) {
            let face = Rect::from_min_size(pos2(x, y), vec2(50.0, 50.0) * k);
            ui.painter().circle_filled(face.center(), 25.0 * k, BG);
            avatar_at(ui, &self.images, face.shrink(3.0 * k), None, &p.id, &p.name);
            x += 38.0 * k;
        }
        let g = galley(ui, &guests_text(v.guests), bold(16.0 * k), TEXT, 160.0 * k);
        let x = if present.is_empty() { x } else { x + 26.0 * k };
        ui.painter().galley(pos2(x, y + 25.0 * k - g.size().y / 2.0), g, TEXT);
    }

    /// Flèche discrète qui ouvre les actions de l'affichage télé.
    fn tv_menu(&mut self, ui: &mut Ui, rect: Rect, code: bool) {
        let resp = ui.interact(rect, ui.id().with("tv_menu"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(16), SURFACE2);
        }
        icon_char(ui, rect.center(), ph::CARET_DOWN, 22.0, ON_HEADER_MUTED, false);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Options d'affichage"));
        egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            ui.set_min_width(230.0);
            ui.style_mut().override_font_id = Some(bold(16.0));
            ui.spacing_mut().button_padding = vec2(14.0, 11.0);
            if ui.button(format!("{}  {}", ph::QR_CODE, if code { "Masquer le QR code" } else { "Afficher le QR code" })).clicked() {
                crate::shared::set("party_tv_qr", !code);
            }
            if ui.button(format!("{}  Quitter", ph::CORNERS_IN)).clicked() {
                self.party_tv = false;
            }
        });
    }

    fn tv_current(&self, ui: &mut Ui, v: &View, remote: Option<&Device>, cur: &Track, area: Rect, k: f32) {
        let side = (380.0 * k).min(area.height() - 48.0 * k);
        let art = Rect::from_min_size(pos2(area.left(), area.center().y - side / 2.0), vec2(side, side));
        let hi = cur.thumbnail.as_deref().map(|u| self.images.hi(u));
        crossfade_art(ui, &self.images, "tv_art", art, hi.as_deref().or(cur.thumbnail.as_deref()), cur.album_id.as_deref().unwrap_or(&cur.id), 36.0 * k, false);
        let x = art.right() + 48.0 * k;
        let w = area.right() - x;
        // Le titre rétrécit jusqu'à tenir sur trois lignes sans couper un mot.
        let longest = |size: f32| cur.title.split_whitespace().map(|m| galley(ui, m, extrabold(size), TEXT, f32::INFINITY).size().x).fold(0.0, f32::max);
        let mut size = 72.0 * k;
        while size > 32.0 * k && (longest(size) > w || headline(ui, &cur.title, size, w, 9).rows.len() > 3) {
            size -= 4.0 * k;
        }
        let title = headline(ui, &cur.title, size, w, 3);
        let height = 40.0 * k + 16.0 * k + title.size().y + 44.0 * k + 40.0 * k;
        let mut y = area.center().y - height / 2.0;
        self.chosen_by(ui, v, cur, pos2(x, y), 1.55, w);
        y += 56.0 * k;
        ui.painter().galley(pos2(x, y), title.clone(), TEXT);
        y += title.size().y + 6.0 * k;
        text_at(ui, pos2(x, y), &cur.artist, semibold(28.0 * k), ON_HEADER_MUTED, w);
        y += 66.0 * k;
        let (pos, dur, playing) = match remote.and_then(|d| d.state.as_ref()) {
            Some(s) => (s.position(), s.duration(), s.playing),
            None => (self.player.position(), self.player.duration(), self.player.is_playing()),
        };
        let f = if cur.is_radio() { 1.0 } else if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        // La vague du lecteur, agrandie pour se voir de loin.
        let z = 1.6 * k;
        let base = y + 10.0 * z;
        wave_progress(ui, x, x + w * f, base, playing, 2.4 * k, 0.7 * k, ACCENT);
        let bar = Rect::from_min_size(pos2(x, base - 3.0 * z), vec2(w, 6.0 * z));
        let round = CornerRadius::same((3.0 * z) as u8);
        ui.painter().rect_filled(bar, round, TRACK);
        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(w * f, bar.height())), round, ACCENT);
    }
}

fn guest_line(p: &Person) -> String {
    if p.blocked {
        return "Retiré de la soirée".into();
    }
    let waiting = match p.waiting {
        0 => "Rien en attente".to_string(),
        1 => "1 titre en attente".to_string(),
        n => format!("{n} titres en attente"),
    };
    if p.control { waiting } else { format!("{waiting} · ajouts seulement") }
}

/// Grand titre, lignes serrées.
fn headline(ui: &Ui, text: &str, size: f32, w: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), extrabold(size), TEXT, w.max(1.0));
    for s in &mut job.sections {
        s.format.line_height = Some(size * 1.1);
    }
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    ui.ctx().fonts_mut(|f| f.layout_job(job))
}

/// Ce qui va se passer, à côté de « Lancer ».
fn launch_steps(ui: &mut Ui) {
    let steps = [
        ("La file démarre vide", "Ta file actuelle est mise de côté et revient à la fin de la soirée."),
        ("Tu montres le QR code", "Sur ton PC, sur la télé du salon ou avec un lien."),
        ("La musique ne s'arrête pas", "« Remplir » complète la file avec des suggestions de ton compte. Les titres des invités passent toujours avant."),
        ("Tes goûts restent les tiens", "Ce qui passe pendant la soirée ne change pas tes recommandations."),
    ];
    let w = ui.available_width() - 50.0;
    let texts = steps.map(|(title, text)| (title, wrapped(ui, text, regular(14.0), ON_HEADER_MUTED, w, 6)));
    let height: f32 = texts.iter().map(|(_, g)| g.size().y + 38.0).sum::<f32>() + 28.0 * 3.0;
    let r = ui.max_rect();
    let mut y = (r.center().y - height / 2.0).max(r.top());
    for (i, (title, g)) in texts.into_iter().enumerate() {
        let n = Rect::from_min_size(pos2(r.left(), y), vec2(34.0, 34.0));
        ui.painter().rect_filled(n, CornerRadius::same(12), SURFACE2);
        ui.painter().text(n.center(), egui::Align2::CENTER_CENTER, i + 1, extrabold(15.0), ACCENT);
        text_at(ui, pos2(n.right() + 16.0, y + 6.0), title, extrabold(16.0), TEXT, w);
        let h = g.size().y;
        ui.painter().galley(pos2(n.right() + 16.0, y + 36.0), g, ON_HEADER_MUTED);
        y += h + 38.0 + 28.0;
    }
}
