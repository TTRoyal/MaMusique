//! Écran de connexion et écrans de l'installeur (maquettes validées).

use super::app::App;
use super::theme::*;
use super::widgets::*;
use crate::auth::LoginProvider;
use crate::installer::{self, Step};
use egui::{Color32, CornerRadius, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ph;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

fn logo(ui: &mut Ui, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    app_logo_at(ui.painter(), r);
}

/// Logo du fournisseur (PNG en 48 px), chargé une fois.
fn provider_logo(ui: &Ui, provider: LoginProvider) -> Option<egui::TextureHandle> {
    let (key, png): (&str, &[u8]) = match provider {
        LoginProvider::Google => ("login-google", include_bytes!("../../assets/login/google.png")),
        LoginProvider::Discord => ("login-discord", include_bytes!("../../assets/login/discord.png")),
        LoginProvider::Email => return None,
    };
    let id = egui::Id::new(key);
    if let Some(t) = ui.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(png).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let tex = ui.ctx().load_texture(key, egui::ColorImage::from_rgba_unmultiplied(size, &img), egui::TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

fn provider_button(ui: &mut Ui, provider: LoginProvider, text: &str, bg: Color32, fg: Color32, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(360.0, 50.0), if enabled { Sense::click() } else { Sense::hover() });
    let fade = if enabled { 1.0 } else { 0.5 };
    let bg = if enabled && resp.hovered() { mix(bg, if bg == Color32::WHITE { Color32::BLACK } else { Color32::WHITE }, 0.1) } else { bg };
    ui.painter().rect_filled(rect, CornerRadius::same(25), bg.gamma_multiply(fade));
    let fg = fg.gamma_multiply(fade);
    let g = galley(ui, text, extrabold(15.0), fg, rect.width() - 80.0);
    let logo = provider_logo(ui, provider);
    let logo_w = if logo.is_some() { 30.0 } else { 0.0 };
    let left = rect.center().x - (logo_w + g.size().x) / 2.0;
    if let Some(t) = logo {
        let r = Rect::from_center_size(pos2(left + 10.0, rect.center().y), vec2(20.0, 20.0));
        egui::Image::new((t.id(), r.size())).tint(Color32::WHITE.gamma_multiply(fade)).paint_at(ui, r);
    }
    ui.painter().galley(pos2(left + logo_w, rect.center().y - g.size().y / 2.0), g, fg);
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

impl App {
    pub fn login_screen(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, CornerRadius::ZERO, WINDOW);
        let busy = self.login_busy.load(Ordering::Relaxed);
        let error = self.login_error.lock().unwrap().clone();
        let needs_client = option_env!("SB_CLIENT_ID").unwrap_or("").trim().is_empty();
        let h = if needs_client { 550.0 } else { 480.0 };
        let card = Rect::from_center_size(rect.center(), vec2(440.0, h));
        ui.painter().rect_filled(card, CornerRadius::same(28), BG);
        ui.scope_builder(UiBuilder::new().max_rect(card.shrink(36.0)), |ui| {
            ui.vertical_centered(|ui| {
                logo(ui, 72.0);
                ui.add_space(14.0);
                ui.label(egui::RichText::new("MaMusique").font(extrabold(30.0)));
                ui.add_space(4.0);
                let g = wrapped(ui, "Connecte ton compte SB'Music pour retrouver ta musique sur ton PC.", regular(14.0), MUTED, 360.0, 3);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, MUTED);
                ui.add_space(16.0);
                if needs_client {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.client_id_input).hint_text("client_id SB'Music").desired_width(360.0).margin(vec2(12.0, 10.0)));
                    if r.changed() {
                        crate::store::settings().set("client_id", self.client_id_input.trim());
                    }
                    ui.add_space(10.0);
                }
                // Couleurs des boutons de la page de connexion de SB'Music.
                let providers = [
                    (LoginProvider::Google, "Continuer avec Google", Color32::WHITE, Color32::from_rgb(0x1F, 0x1F, 0x1F)),
                    (LoginProvider::Discord, "Continuer avec Discord", Color32::from_rgb(0x58, 0x65, 0xF2), Color32::WHITE),
                    (LoginProvider::Email, "E-mail ou clé d'accès", SURFACE2, TEXT),
                ];
                for (provider, text, bg, fg) in providers {
                    if provider_button(ui, provider, text, bg, fg, !busy).clicked() {
                        self.start_login(provider);
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
                if busy {
                    label(ui, "Connecte-toi dans la fenêtre qui vient de s'ouvrir.", regular(12.5), MUTED);
                }
                if let Some(e) = error {
                    let g = wrapped(ui, &e, regular(12.5), DANGER, 360.0, 4);
                    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, DANGER);
                }
            });
        });
    }

    pub fn start_login(&mut self, provider: LoginProvider) {
        if crate::config::client_id().is_empty() {
            *self.login_error.lock().unwrap() = Some("Renseigne d'abord le client_id de ton app SB'Music.".into());
            return;
        }
        *self.login_error.lock().unwrap() = None;
        self.login_busy.store(true, Ordering::Relaxed);
        let verifier = crate::auth::random_string(48);
        let state = crate::auth::random_string(16);
        let url = crate::auth::authorize_url(&verifier, &state);
        // Session déjà ouverte dans la fenêtre de connexion : droit à l'autorisation.
        // Remis si la connexion aboutit ; sinon l'essai suivant repasse par le fournisseur.
        let start_url = {
            let mut settings = crate::store::settings();
            let open = settings.get_bool("sb_session").unwrap_or(false);
            settings.set("sb_session", false);
            if open { url.clone() } else { provider.url() }
        };
        let auth = self.api.auth.clone();
        let busy = self.login_busy.clone();
        let err = self.login_error.clone();
        let done = self.login_done.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            crate::login_window::finish_forget();
            let r = match crate::login_window::run_login(&url, &start_url) {
                crate::login_window::LoginOutcome::Callback(cb) => auth.finish_login(&cb, &verifier, &state),
                crate::login_window::LoginOutcome::Closed => Ok(()),
                crate::login_window::LoginOutcome::Failed(e) => Err(format!("Fenêtre de connexion impossible : {e}")),
            };
            if let Err(e) = r {
                *err.lock().unwrap() = Some(e);
            }
            busy.store(false, Ordering::Relaxed);
            done.store(true, Ordering::Relaxed);
            ctx.request_repaint();
        });
    }
}

/* ---------- Installeur ---------- */

#[derive(Clone, PartialEq)]
enum IState {
    Welcome,
    Running(Option<Step>),
    Done,
    Failed(String),
}

pub struct InstallerApp {
    state: Arc<Mutex<IState>>,
    desktop: bool,
    autostart: bool,
}

impl InstallerApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        install(&cc.egui_ctx);
        InstallerApp { state: Arc::new(Mutex::new(IState::Welcome)), desktop: true, autostart: false }
    }
}

impl eframe::App for InstallerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, CornerRadius::ZERO, BG);
        let state = self.state.lock().unwrap().clone();
        ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(36.0, 28.0))), |ui| match state {
            IState::Welcome => {
                ui.horizontal(|ui| {
                    logo(ui, 64.0);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("MaMusique").font(extrabold(24.0)));
                        let size = std::env::current_exe().ok().and_then(|e| std::fs::metadata(e).ok()).map(|m| m.len() / 1_000_000).unwrap_or(0);
                        ui.label(egui::RichText::new(format!("Version 1.0.{} · {size} Mo", crate::config::build_number())).font(regular(13.0)).color(MUTED));
                    });
                });
                ui.add_space(14.0);
                let g = wrapped(ui, "Ta musique SB'Music sur ton PC. L'installation prend quelques secondes et les mises à jour se feront toutes seules.", regular(14.0), MUTED, ui.available_width(), 3);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, MUTED);
                ui.add_space(14.0);
                check_row(ui, "Créer un raccourci sur le bureau", &mut self.desktop);
                check_row(ui, "Lancer MaMusique au démarrage de Windows", &mut self.autostart);
                let bottom = ui.max_rect().bottom();
                ui.add_space((bottom - ui.cursor().top() - 50.0).max(0.0));
                ui.horizontal(|ui| {
                    if pill_button(ui, "Annuler", 150.0, false, true).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if pill_button(ui, "Installer", ui.available_width(), true, true).clicked() {
                        let st = self.state.clone();
                        let ctx = ui.ctx().clone();
                        let (d, a) = (self.desktop, self.autostart);
                        *st.lock().unwrap() = IState::Running(None);
                        std::thread::spawn(move || {
                            let st2 = st.clone();
                            let c2 = ctx.clone();
                            let r = installer::install(d, a, move |s| {
                                *st2.lock().unwrap() = IState::Running(Some(s));
                                c2.request_repaint();
                                std::thread::sleep(std::time::Duration::from_millis(250));
                            });
                            *st.lock().unwrap() = match r {
                                Ok(()) => IState::Done,
                                Err(e) => IState::Failed(e),
                            };
                            ctx.request_repaint();
                        });
                    }
                });
            }
            IState::Running(step) => {
                ui.horizontal(|ui| {
                    logo(ui, 64.0);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Installation…").font(extrabold(24.0)));
                        ui.label(egui::RichText::new("Copie des fichiers").font(regular(13.0)).color(MUTED));
                    });
                });
                ui.add_space(28.0);
                let steps = [(Step::Copy, "Copie de MaMusique"), (Step::Shortcuts, "Raccourcis menu Démarrer et bureau"), (Step::Register, "Inscription dans « Applications installées »")];
                let idx = steps.iter().position(|(s, _)| Some(*s) == step).unwrap_or(0);
                let frac = (idx as f32 + 0.5) / steps.len() as f32;
                let w = ui.available_width();
                let (bar, _) = ui.allocate_exact_size(vec2(w, 6.0), Sense::hover());
                ui.painter().rect_filled(bar, CornerRadius::same(3), TRACK);
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(w * frac, 6.0)), CornerRadius::same(3), ACCENT);
                ui.horizontal(|ui| {
                    label(ui, steps[idx].1, regular(12.0), MUTED);
                });
                ui.add_space(12.0);
                for (i, (_, name)) in steps.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        if i < idx {
                            icon_char(ui, r.center(), ph::CHECK, 15.0, ACCENT, false);
                        } else if i == idx {
                            egui::Spinner::new().size(14.0).color(ACCENT).paint_at(ui, r);
                        } else {
                            ui.painter().circle_stroke(r.center(), 7.0, egui::Stroke::new(2.0, TRACK));
                        }
                        label(ui, name, regular(13.0), if i <= idx { TEXT } else { MUTED });
                    });
                }
                ui.ctx().request_repaint();
            }
            IState::Done => {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 36.0, HEADER);
                    icon_char(ui, r.center(), ph::CHECK, 36.0, ACCENT, false);
                    ui.add_space(14.0);
                    ui.label(egui::RichText::new("C'est installé !").font(extrabold(24.0)));
                    ui.add_space(6.0);
                    let g = wrapped(ui, "MaMusique est dans le menu Démarrer et sur ton bureau. Tu peux supprimer le fichier téléchargé.", regular(14.0), MUTED, 380.0, 3);
                    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, MUTED);
                });
                let bottom = ui.max_rect().bottom();
                ui.add_space((bottom - ui.cursor().top() - 50.0).max(0.0));
                if pill_button(ui, "Lancer MaMusique", ui.available_width(), true, true).clicked() {
                    installer::launch_installed();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            IState::Failed(e) => {
                ui.add_space(30.0);
                ui.label(egui::RichText::new("L'installation a échoué").font(extrabold(22.0)));
                ui.add_space(8.0);
                let g = wrapped(ui, &e, regular(14.0), DANGER, ui.available_width(), 5);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, DANGER);
                let bottom = ui.max_rect().bottom();
                ui.add_space((bottom - ui.cursor().top() - 50.0).max(0.0));
                if pill_button(ui, "Réessayer", ui.available_width(), true, true).clicked() {
                    *self.state.lock().unwrap() = IState::Welcome;
                }
            }
        });
    }
}

fn check_row(ui: &mut Ui, text: &str, value: &mut bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(14), if resp.hovered() { SURFACE2 } else { SURFACE });
    let b = Rect::from_center_size(pos2(r.left() + 25.0, r.center().y), vec2(22.0, 22.0));
    if *value {
        ui.painter().rect_filled(b, CornerRadius::same(7), ACCENT);
        icon_char(ui, b.center(), ph::CHECK, 14.0, ON_ACCENT, false);
    } else {
        ui.painter().rect_filled(b, CornerRadius::same(7), SURFACE2);
    }
    text_at(ui, pos2(b.right() + 12.0, r.center().y - 9.0), text, bold(14.0), TEXT, r.width() - 60.0);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *value = !*value;
    }
    ui.add_space(2.0);
}
