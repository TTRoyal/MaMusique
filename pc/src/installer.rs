//! Installation sans installeur Windows : le .exe téléchargé se copie lui-même dans
//! %LOCALAPPDATA%\Programs\MaMusique, crée ses raccourcis et s'inscrit dans « Applications installées ».

use std::path::PathBuf;

pub fn install_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Programs").join("MaMusique")
}

pub fn installed_exe() -> PathBuf {
    install_dir().join("MaMusique.exe")
}

/// Vrai si l'exe qui tourne n'est pas la copie installée (ex. lancé depuis Téléchargements).
pub fn needs_install() -> bool {
    if !cfg!(windows) || cfg!(debug_assertions) || crate::config::build_number() == 0 {
        return false;
    }
    let Ok(cur) = std::env::current_exe() else { return false };
    let cur = std::fs::canonicalize(&cur).unwrap_or(cur);
    let inst = std::fs::canonicalize(installed_exe()).unwrap_or(installed_exe());
    cur != inst
}

#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Copy,
    Shortcuts,
    Register,
}

/// Étapes de l'installation ; `progress` reçoit l'étape en cours.
pub fn install(desktop_shortcut: bool, autostart: bool, progress: impl Fn(Step)) -> Result<(), String> {
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    progress(Step::Copy);
    let src = std::env::current_exe().map_err(|e| e.to_string())?;
    let dst = installed_exe();
    if dst.exists() {
        // L'ancienne version peut être en cours d'exécution : on la renomme d'abord (Windows le permet).
        let old = dir.join("MaMusique.old.exe");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&dst, &old).map_err(|e| format!("Ferme MaMusique avant d'installer ({e})"))?;
        if let Err(e) = std::fs::copy(&src, &dst) {
            let _ = std::fs::rename(&old, &dst);
            return Err(e.to_string());
        }
    } else {
        std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
    }
    progress(Step::Shortcuts);
    platform::shortcuts(&dst, desktop_shortcut)?;
    progress(Step::Register);
    platform::register(&dst, autostart)?;
    platform::flush_icon_cache();
    let _ = std::fs::write(dir.join(format!("icon-v{ICON_VERSION}")), b"");
    Ok(())
}

/// Version du logo : à augmenter quand l'icône change, pour que Windows oublie l'ancienne.
const ICON_VERSION: u32 = 3;

/// Après une mise à jour, Windows garde l'ancienne icône en cache (raccourcis, barre des tâches).
/// Une fois par version du logo : on recrée les raccourcis et on vide le cache d'icônes.
pub fn refresh_icons_once() {
    if !cfg!(windows) || needs_install() || crate::config::build_number() == 0 {
        return;
    }
    let marker = install_dir().join(format!("icon-v{ICON_VERSION}"));
    if marker.exists() {
        return;
    }
    std::thread::spawn(move || {
        let had_desktop = dirs::desktop_dir().map(|d| d.join("MaMusique.lnk").exists()).unwrap_or(false);
        let _ = platform::shortcuts(&installed_exe(), had_desktop);
        platform::refresh_pinned(&installed_exe());
        platform::flush_icon_cache();
        let _ = std::fs::write(&marker, b"");
    });
}

pub fn launch_installed() {
    let _ = std::process::Command::new(installed_exe()).spawn();
}

/// Désinstallation (depuis « Applications installées ») : raccourcis, inscription, dossier.
pub fn uninstall() {
    platform::unregister();
    let dir = install_dir();
    // L'exe en cours ne peut pas s'effacer lui-même : cmd le fait juste après notre sortie.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd")
            .raw_arg(format!("/C ping 127.0.0.1 -n 3 > nul & rmdir /s /q \"{}\"", dir.display()))
            .creation_flags(0x08000000)
            .spawn();
    }
    let _ = dir;
}

#[cfg(windows)]
mod platform {
    use std::path::Path;
    use windows_sys::Win32::System::Registry::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn set_str(key: HKEY, name: &str, value: &str) {
        let v = wide(value);
        unsafe {
            RegSetValueExW(key, wide(name).as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
        }
    }

    fn set_dword(key: HKEY, name: &str, value: u32) {
        unsafe {
            RegSetValueExW(key, wide(name).as_ptr(), 0, REG_DWORD, &value as *const u32 as *const u8, 4);
        }
    }

    fn open(path: &str) -> Option<HKEY> {
        let mut key: HKEY = std::ptr::null_mut();
        let r = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, std::ptr::null(), 0, KEY_ALL_ACCESS, std::ptr::null(), &mut key, std::ptr::null_mut()) };
        (r == 0).then_some(key)
    }

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MaMusique";
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn register(exe: &Path, autostart: bool) -> Result<(), String> {
        let exe_s = exe.display().to_string();
        let key = open(UNINSTALL).ok_or("Inscription impossible")?;
        set_str(key, "DisplayName", "MaMusique");
        set_str(key, "DisplayIcon", &exe_s);
        set_str(key, "DisplayVersion", &format!("1.0.{}", crate::config::build_number()));
        set_str(key, "Publisher", "MaMusique");
        set_str(key, "InstallLocation", &exe.parent().map(|p| p.display().to_string()).unwrap_or_default());
        set_str(key, "UninstallString", &format!("\"{exe_s}\" --uninstall"));
        set_dword(key, "NoModify", 1);
        set_dword(key, "NoRepair", 1);
        let size_kb = std::fs::metadata(exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
        set_dword(key, "EstimatedSize", size_kb);
        unsafe { RegCloseKey(key) };
        if let Some(run) = open(RUN) {
            if autostart {
                set_str(run, "MaMusique", &format!("\"{exe_s}\""));
            } else {
                unsafe { RegDeleteValueW(run, wide("MaMusique").as_ptr()) };
            }
            unsafe { RegCloseKey(run) };
        }
        Ok(())
    }

    pub fn unregister() {
        unsafe {
            RegDeleteTreeW(HKEY_CURRENT_USER, wide(UNINSTALL).as_ptr());
        }
        if let Some(run) = open(RUN) {
            unsafe {
                RegDeleteValueW(run, wide("MaMusique").as_ptr());
                RegCloseKey(run);
            }
        }
        for p in shortcut_paths(true) {
            let _ = std::fs::remove_file(p);
        }
    }

    fn shortcut_paths(desktop: bool) -> Vec<std::path::PathBuf> {
        let mut v = vec![];
        if let Some(d) = dirs::data_dir() {
            v.push(d.join(r"Microsoft\Windows\Start Menu\Programs\MaMusique.lnk"));
        }
        if desktop {
            if let Some(d) = dirs::desktop_dir() {
                v.push(d.join("MaMusique.lnk"));
            }
        }
        v
    }

    /// Raccourcis épinglés (barre des tâches, menu Démarrer) vers MaMusique : on leur
    /// redonne l'icône de l'exe pour que Windows oublie l'ancienne image.
    pub fn refresh_pinned(exe: &Path) {
        use std::os::windows::process::CommandExt;
        let target = exe.display().to_string().replace('\'', "''");
        let script = format!(
            "$s = New-Object -ComObject WScript.Shell; \
             $dirs = @(\"$env:APPDATA\\Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar\", \"$env:APPDATA\\Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\StartMenu\", \"$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs\", [Environment]::GetFolderPath('Desktop')); \
             foreach ($d in $dirs) {{ if (Test-Path $d) {{ Get-ChildItem -Path $d -Filter '*.lnk' -Recurse -ErrorAction SilentlyContinue | ForEach-Object {{ \
               $l = $s.CreateShortcut($_.FullName); \
               if ($l.TargetPath -like '*MaMusique*') {{ $l.TargetPath = '{target}'; $l.IconLocation = '{target},0'; $l.Save(); (Get-Item $_.FullName).LastWriteTime = Get-Date }} }} }} }}"
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .creation_flags(0x08000000)
            .status();
    }

    pub fn flush_icon_cache() {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("ie4uinit.exe").arg("-show").creation_flags(0x08000000).status();
        unsafe {
            windows_sys::Win32::UI::Shell::SHChangeNotify(
                windows_sys::Win32::UI::Shell::SHCNE_ASSOCCHANGED as i32,
                windows_sys::Win32::UI::Shell::SHCNF_IDLIST,
                std::ptr::null(),
                std::ptr::null(),
            );
        }
    }

    /// Raccourcis .lnk via PowerShell (WScript.Shell), sans fenêtre.
    pub fn shortcuts(exe: &Path, desktop: bool) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        let mut script = String::from("$s = New-Object -ComObject WScript.Shell; ");
        for p in shortcut_paths(desktop) {
            let lnk = p.display().to_string().replace('\'', "''");
            let target = exe.display().to_string().replace('\'', "''");
            script.push_str(&format!("$l = $s.CreateShortcut('{lnk}'); $l.TargetPath = '{target}'; $l.IconLocation = '{target},0'; $l.Description = 'MaMusique'; $l.Save(); "));
        }
        if !desktop {
            if let Some(d) = dirs::desktop_dir() {
                let _ = std::fs::remove_file(d.join("MaMusique.lnk"));
            }
        }
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .creation_flags(0x08000000)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() { Ok(()) } else { Err("Création des raccourcis impossible".into()) }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::path::Path;
    pub fn register(_: &Path, _: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn unregister() {}
    pub fn flush_icon_cache() {}
    pub fn refresh_pinned(_: &Path) {}
    pub fn shortcuts(_: &Path, _: bool) -> Result<(), String> {
        Ok(())
    }
}
