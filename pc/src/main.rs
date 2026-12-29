#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod aurora;
mod auth;
mod config;
mod deck;
mod devices;
mod discord;
mod fullscreen;
mod genres;
mod home_rows;
mod images;
mod installer;
mod login_window;
mod onair;
mod outage;
mod party;
mod player;
mod playlists;
mod profile;
mod ready;
mod reco;
mod server;
mod shared;
mod tray;
mod store;
mod ui;
mod update;

use std::sync::Arc;

fn http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
        // Une connexion coupée par la veille se voit en 20 s, au lieu d'une minute.
        .tcp_keepalive(std::time::Duration::from_secs(10))
        .tcp_keepalive_interval(std::time::Duration::from_secs(3))
        .user_agent(concat!("MaMusique/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("client http")
}

fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png")).expect("icône").into_rgba8();
    let (w, h) = img.dimensions();
    egui::IconData { rgba: img.into_raw(), width: w, height: h }
}

struct MainApp {
    app: ui::app::App,
    focused: bool,
    tray: Option<tray::Tray>,
}

impl eframe::App for MainApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let app = &mut self.app;
        let ctx = ui.ctx().clone();
        // La croix cache la fenêtre dans la zone de notification ; la musique continue.
        if let Some(t) = &self.tray {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                t.hide();
            }
        }
        // Retour dans l'app : on recharge les playlists (créées ailleurs, sur le téléphone…).
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.focused && app.api.auth.logged_in() {
            app.reload_playlists();
            reco::sync::wake();
        }
        self.focused = focused;
        app.images.pump(&ctx);
        app.poll_pending();
        if app.player.is_playing() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        // Raccourcis clavier (hors saisie de texte).
        let typing = ctx.egui_wants_keyboard_input();
        let pl = app.player.clone();
        let mut toggle_fs = false;
        ctx.input(|i| {
            for e in &i.events {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                    match key {
                        egui::Key::Space if !typing || modifiers.ctrl => pl.toggle(),
                        egui::Key::ArrowRight if modifiers.ctrl => pl.next(),
                        egui::Key::ArrowLeft if modifiers.ctrl => pl.previous(),
                        egui::Key::ArrowRight if modifiers.alt => app.go_forward_later = true,
                        egui::Key::ArrowLeft if modifiers.alt => app.go_back_later = true,
                        egui::Key::F if modifiers.ctrl => app.search_later = true,
                        egui::Key::Escape if app.bilan.escape() => {}
                        egui::Key::ArrowRight if app.bilan.recap_on() => app.bilan.step(1),
                        egui::Key::ArrowLeft if app.bilan.recap_on() => app.bilan.step(-1),
                        // La fenêtre ouverte se ferme elle-même, le lecteur reste.
                        egui::Key::Escape if app.dialog.is_some() => {}
                        egui::Key::Escape => {
                            app.full_player = false;
                            app.party_tv = false;
                        }
                        egui::Key::F11 => toggle_fs = true,
                        _ => {}
                    }
                }
            }
        });
        app.apply_later();
        app.party_tv &= app.party_on();
        if let Some(e) = app.devices.take_failed() {
            app.toast(e);
        }
        if toggle_fs && app.party_tv {
            app.party_tv = false;
        } else if toggle_fs {
            let on = !app.os_fullscreen;
            app.full_player = on || app.full_player;
            app.set_os_fullscreen(&ctx, on);
        }
        // Le lecteur se ferme (Échap, flèche…) : on quitte aussi le plein écran.
        if app.os_fullscreen && !app.full_player && !app.party_tv {
            app.set_os_fullscreen(&ctx, false);
        }
        if !app.logged_in {
            app.login_screen(ui);
        } else if app.party_tv {
            app.party_tv_ui(ui);
        } else if app.bilan.recap_on() {
            app.recap_ui(ui);
            app.bilan_share_dialog(&ctx);
            app.player_bar_overlay_toast(ui);
        } else {
            // Lecteur plein écran : monte du bas en fondu à l'ouverture, redescend à la fermeture.
            let t = ui.ctx().animate_bool_with_time(egui::Id::new("full_player_anim"), app.full_player, 0.32);
            let t = if t > 0.0 && t < 1.0 { ui::shell::ease_out(t) } else { t };
            if t < 1.0 {
                ui.painter().rect_filled(ui.max_rect(), egui::CornerRadius::ZERO, ui::theme::WINDOW);
                app.shell(ui);
            }
            if t > 0.0 {
                let full = ui.max_rect();
                let rect = full.translate(egui::vec2(0.0, (1.0 - t) * full.height() * 0.18));
                let mut b = egui::UiBuilder::new().max_rect(rect);
                if t < 1.0 {
                    // Au-dessus de la page pendant l'animation.
                    b = b.layer_id(egui::LayerId::new(egui::Order::Middle, egui::Id::new("full_player_layer")));
                }
                ui.scope_builder(b, |ui| {
                    ui.set_clip_rect(full);
                    ui.multiply_opacity(t);
                    app.full_player_ui(ui);
                });
                if t >= 1.0 {
                    app.name_dialog(&ctx);
                    app.player_bar_overlay_toast(ui);
                }
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Un autre de tes appareils peut reprendre la soirée.
        self.app.party.shutdown(self.app.devices.list().iter().any(|d| d.online));
        self.app.player.shutdown();
        self.app.updater.apply_on_exit();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--login") => {
            let auth_url = args.get(2).cloned().unwrap_or_default();
            let start_url = args.get(3).cloned().unwrap_or_else(|| auth_url.clone());
            login_window::login_main(auth_url, start_url);
            return;
        }
        Some("--uninstall") => {
            installer::uninstall();
            return;
        }
        _ => {}
    }

    if installer::needs_install() {
        let opts = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Installation de MaMusique")
                .with_inner_size([560.0, 440.0])
                .with_resizable(false)
                .with_maximize_button(false)
                .with_icon(icon()),
            centered: true,
            ..Default::default()
        };
        let _ = eframe::run_native("MaMusique-installation", opts, Box::new(|cc| Ok(Box::new(ui::login::InstallerApp::new(cc)))));
        return;
    }

    let resume = args.iter().any(|a| a == "--resume");
    if tray::another_instance(resume) {
        return;
    }
    installer::refresh_icons_once();
    let client = http();
    let auth = auth::Auth::new(client.clone());
    let api = Arc::new(api::Api::new(client.clone(), auth.clone()));
    if auth.require_current_scopes() {
        eprintln!("autorisations changées : reconnexion");
    }
    playlists::init();
    onair::init();
    reco::sync::start(client.clone(), api.clone());
    genres::ask_heard(api.clone());
    let player = player::Player::new(api.clone(), resume);
    let images = Arc::new(images::Images::new(api.clone()));
    let updater = update::Updater::new(client);
    // Le lecteur avance tout seul, même fenêtre cachée.
    {
        let p = player.clone();
        std::thread::spawn(move || loop {
            p.tick();
            std::thread::sleep(std::time::Duration::from_millis(40));
        });
    }

    let s = store::settings();
    let w = s.get_f64("width").unwrap_or(1440.0) as f32;
    let h = s.get_f64("height").unwrap_or(900.0) as f32;
    let maximized = s.get_bool("maximized").unwrap_or(false);
    drop(s);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MaMusique")
            .with_inner_size([w.max(1100.0), h.max(700.0)])
            .with_min_inner_size([1100.0, 700.0])
            .with_maximized(maximized)
            .with_icon(icon()),
        centered: true,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "MaMusique",
        opts,
        Box::new(move |cc| {
            ui::theme::install(&cc.egui_ctx);
            updater.start(&cc.egui_ctx);
            let app = ui::app::App::new(&cc.egui_ctx, api, player, images, updater.clone());
            discord::start(app.player.clone());
            let tray = make_tray(cc, &app.player, &updater);
            Ok(Box::new(MainApp { app, tray, focused: true }))
        }),
    );
}

#[cfg(windows)]
fn make_tray(cc: &eframe::CreationContext<'_>, player: &Arc<deck::Deck>, updater: &Arc<update::Updater>) -> Option<tray::Tray> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let hwnd = match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => w.hwnd.get(),
        _ => return None,
    };
    fullscreen::set_hwnd(hwnd);
    tray::Tray::create(hwnd, &icon(), cc.egui_ctx.clone(), player.clone(), updater.clone())
}

#[cfg(not(windows))]
fn make_tray(_cc: &eframe::CreationContext<'_>, _player: &Arc<deck::Deck>, _updater: &Arc<update::Updater>) -> Option<tray::Tray> {
    None
}
