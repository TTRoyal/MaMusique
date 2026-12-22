#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod auth;
mod config;
mod devices;
mod fullscreen;
mod images;
mod installer;
mod login_window;
mod party;
mod player;
mod playlists;
mod reco;
mod server;
mod tray;
mod store;
mod ui;
mod update;

use std::sync::Arc;

fn http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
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
        // Quand un autre appareil est montré dans la barre de lecture, c'est lui qu'on pilote.
        let remote = app.devices.followed();
        if remote.is_some() {
            // Le lecteur plein écran montre la lecture d'ici.
            app.full_player = false;
        }
        if remote.as_ref().is_some_and(|d| d.playing()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        let mut toggle_fs = false;
        ctx.input(|i| {
            for e in &i.events {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                    match key {
                        egui::Key::Space if !typing || modifiers.ctrl => match &remote {
                            Some(d) => app.devices.send(&d.id, serde_json::json!({ "action": if d.playing() { "pause" } else { "play" } })),
                            None => pl.toggle(),
                        },
                        egui::Key::ArrowRight if modifiers.ctrl => match &remote {
                            Some(d) => app.devices.send(&d.id, serde_json::json!({ "action": "next" })),
                            None => pl.next(),
                        },
                        egui::Key::ArrowLeft if modifiers.ctrl => match &remote {
                            Some(d) => app.devices.send(&d.id, serde_json::json!({ "action": "previous" })),
                            None => pl.previous(),
                        },
                        egui::Key::ArrowRight if modifiers.alt => app.go_forward_later = true,
                        egui::Key::ArrowLeft if modifiers.alt => app.go_back_later = true,
                        egui::Key::F if modifiers.ctrl => app.search_later = true,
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
        } else if app.full_player {
            app.full_player_ui(ui);
            app.player_bar_overlay_toast(ui);
        } else {
            ui.painter().rect_filled(ui.max_rect(), egui::CornerRadius::ZERO, ui::theme::WINDOW);
            app.shell(ui);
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
            login_window::login_main(args.get(2).cloned().unwrap_or_default());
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
    reco::sync::start(client.clone(), api.clone());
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
            let tray = make_tray(cc, &player, &updater);
            let app = ui::app::App::new(&cc.egui_ctx, api, player, images, updater);
            Ok(Box::new(MainApp { app, tray, focused: true }))
        }),
    );
}

#[cfg(windows)]
fn make_tray(cc: &eframe::CreationContext<'_>, player: &Arc<player::Player>, updater: &Arc<update::Updater>) -> Option<tray::Tray> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let hwnd = match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => w.hwnd.get(),
        _ => return None,
    };
    fullscreen::set_hwnd(hwnd);
    tray::Tray::create(hwnd, &icon(), cc.egui_ctx.clone(), player.clone(), updater.clone())
}

#[cfg(not(windows))]
fn make_tray(_cc: &eframe::CreationContext<'_>, _player: &Arc<player::Player>, _updater: &Arc<update::Updater>) -> Option<tray::Tray> {
    None
}
