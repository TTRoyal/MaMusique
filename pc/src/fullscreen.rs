//! Plein écran du lecteur sous Windows, sans clignotement noir.
//!
//! Une fenêtre OpenGL qui couvre exactement l'écran est passée par Windows en affichage
//! « exclusif » : à chaque changement de focus il bascule entre ce mode et la composition
//! du bureau, d'où un flash noir. On fait donc le plein écran à la main : fenêtre sans
//! bordure, 1 px plus haute que l'écran (invisible), ce qui garde la composition active.

use std::sync::atomic::{AtomicIsize, Ordering};

static HWND: AtomicIsize = AtomicIsize::new(0);

/// Fenêtre principale (donnée au démarrage).
pub fn set_hwnd(h: isize) {
    HWND.store(h, Ordering::Relaxed);
}

/// Passe en plein écran ou en sort. Faux si ce n'est pas géré ici (autre système).
pub fn set(on: bool) -> bool {
    let h = HWND.load(Ordering::Relaxed);
    if h == 0 {
        return false;
    }
    imp::set(h, on)
}

#[cfg(windows)]
mod imp {
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Style et position d'avant, pour revenir à la fenêtre normale.
    static SAVED: Mutex<Option<(isize, WINDOWPLACEMENT)>> = Mutex::new(None);

    pub fn set(h: isize, on: bool) -> bool {
        let hwnd = h as HWND;
        unsafe {
            if on {
                let mut saved = SAVED.lock().unwrap();
                if saved.is_none() {
                    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                    let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
                    wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
                    GetWindowPlacement(hwnd, &mut wp);
                    *saved = Some((style, wp));
                    SetWindowLongPtrW(hwnd, GWL_STYLE, style & !((WS_CAPTION | WS_THICKFRAME) as isize));
                }
                let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(mon, &mut mi);
                let r: RECT = mi.rcMonitor;
                SetWindowPos(hwnd, HWND_TOP, r.left, r.top, r.right - r.left, r.bottom - r.top + 1, SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
            } else if let Some((style, wp)) = SAVED.lock().unwrap().take() {
                SetWindowLongPtrW(hwnd, GWL_STYLE, style);
                SetWindowPlacement(hwnd, &wp);
                SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
            }
        }
        true
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set(_: isize, _: bool) -> bool {
        false
    }
}
