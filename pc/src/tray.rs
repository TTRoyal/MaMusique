//! Zone de notification Windows : la croix cache la fenêtre (la musique continue),
//! l'icône près de l'horloge la rouvre, « Quitter » ferme vraiment l'app.
//! Une seule instance : relancer MaMusique réaffiche la fenêtre déjà ouverte.

#[cfg(windows)]
mod imp {
    use crate::player::Player;
    use crate::update::Updater;
    use std::sync::Arc;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    pub struct Tray {
        _icon: TrayIcon,
        hwnd: isize,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn show_window(hwnd: isize) {
        let h = hwnd as *mut core::ffi::c_void;
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            } else {
                ShowWindow(h, SW_SHOW);
            }
            SetForegroundWindow(h);
        }
    }

    /// Vrai si une autre instance tourne déjà (on lui demande alors de se montrer).
    /// Après une mise à jour (`--resume`), on attend que l'ancienne se ferme.
    pub fn another_instance(wait: bool) -> bool {
        let name = wide("Local\\MaMusique.App");
        let tries = if wait { 50 } else { 1 };
        for i in 0..tries {
            unsafe {
                let m = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
                if !m.is_null() && GetLastError() != ERROR_ALREADY_EXISTS {
                    // Mutex gardé jusqu'à la fin du processus.
                    return false;
                }
                if !m.is_null() {
                    windows_sys::Win32::Foundation::CloseHandle(m);
                }
            }
            if i + 1 < tries {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        let title = wide("MaMusique");
        let h = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
        if !h.is_null() {
            show_window(h as isize);
        }
        true
    }

    impl Tray {
        pub fn create(
            hwnd: isize,
            icon: &egui::IconData,
            ctx: egui::Context,
            player: Arc<Player>,
            updater: Arc<Updater>,
        ) -> Option<Tray> {
            let play = MenuItem::with_id("play", "Lecture / Pause", true, None);
            let next = MenuItem::with_id("next", "Titre suivant", true, None);
            let prev = MenuItem::with_id("prev", "Titre précédent", true, None);
            let open = MenuItem::with_id("open", "Ouvrir MaMusique", true, None);
            let quit = MenuItem::with_id("quit", "Quitter", true, None);
            let menu = Menu::new();
            menu.append_items(&[
                &open,
                &PredefinedMenuItem::separator(),
                &play,
                &next,
                &prev,
                &PredefinedMenuItem::separator(),
                &quit,
            ])
            .ok()?;
            let img = tray_icon::Icon::from_rgba(icon.rgba.clone(), icon.width, icon.height).ok()?;
            let tray = TrayIconBuilder::new()
                .with_icon(img)
                .with_tooltip("MaMusique")
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .ok()?;

            let c = ctx.clone();
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| match e {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => {
                    show_window(hwnd);
                    c.request_repaint();
                }
                _ => {}
            }));
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                match e.id.as_ref() {
                    "open" => show_window(hwnd),
                    "play" => player.toggle(),
                    "next" => player.next(),
                    "prev" => player.previous(),
                    "quit" => {
                        player.shutdown();
                        updater.apply_on_exit();
                        std::process::exit(0);
                    }
                    _ => {}
                }
                ctx.request_repaint();
            })));
            Some(Tray { _icon: tray, hwnd })
        }

        pub fn hide(&self) {
            unsafe { ShowWindow(self.hwnd as *mut core::ffi::c_void, SW_HIDE) };
        }
    }
}

#[cfg(windows)]
pub use imp::{Tray, another_instance};

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn hide(&self) {}
}

#[cfg(not(windows))]
pub fn another_instance(_wait: bool) -> bool {
    false
}
