//! Fenêtre de connexion intégrée (WebView2 sous Windows), lancée dans un sous-processus
//! `MaMusique.exe --login <autorisation> [départ]` : elle affiche la page SB'Music habillée en Bleu nuit
//! et capte elle-même com.mamusique.app://callback, puis l'écrit sur la sortie standard.

use crate::config;
use base64::Engine;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, WindowBuilder};
use wry::{WebContext, WebViewBuilder};

enum Msg {
    Callback(String),
    Reload,
}

pub enum LoginOutcome {
    Callback(String),
    Closed,
    Failed(String),
}

/// Lance la fenêtre de connexion et attend son résultat (à appeler depuis un thread).
/// Elle s'ouvre sur `start_url` (le fournisseur choisi), puis passe à `auth_url` une fois la session ouverte.
pub fn run_login(auth_url: &str, start_url: &str) -> LoginOutcome {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return LoginOutcome::Failed(e.to_string()),
    };
    let mut child = match Command::new(exe).arg("--login").arg(auth_url).arg(start_url).stdout(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return LoginOutcome::Failed(e.to_string()),
    };
    let mut outcome = LoginOutcome::Closed;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(u) = line.strip_prefix("CALLBACK ") {
                outcome = LoginOutcome::Callback(u.trim().to_string());
            } else if let Some(e) = line.strip_prefix("ERROR ") {
                outcome = LoginOutcome::Failed(e.to_string());
            }
        }
    }
    let _ = child.wait();
    outcome
}

/// Cookies de la fenêtre de connexion : compte SB, Google, Discord.
const PROFILE: &str = "webview";
/// Profil mis de côté par une déconnexion, en cours de suppression.
const OLD_PROFILE: &str = "webview-old";

/// Déconnexion demandée : vide la fenêtre de connexion, qui n'appartient qu'à MaMusique.
pub fn forget_session() {
    crate::store::settings().set("forget_webview", true);
    std::thread::spawn(finish_forget);
}

/// Termine une déconnexion en attente. Windows peut garder les fichiers quelques instants
/// après la fermeture de la fenêtre : ce qui reste est repris avant la connexion suivante.
pub fn finish_forget() {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !crate::store::settings().get_bool("forget_webview").unwrap_or(false) {
        return;
    }
    let dir = crate::store::data_dir();
    for _ in 0..20 {
        if forget_profile(&dir) {
            crate::store::settings().set("forget_webview", false);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Vrai quand il ne reste plus rien du profil.
fn forget_profile(dir: &std::path::Path) -> bool {
    let (profile, old) = (dir.join(PROFILE), dir.join(OLD_PROFILE));
    let _ = std::fs::remove_dir_all(&old);
    if profile.exists() && std::fs::rename(&profile, &old).is_err() {
        let _ = std::fs::remove_dir_all(&profile);
    }
    let _ = std::fs::remove_dir_all(&old);
    !profile.exists() && !old.exists()
}

fn is_sb_music(url: &str) -> bool {
    host_of(url).is_some_and(|h| h == "sb-music.com" || h.ends_with(".sb-music.com"))
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    Some(host.rsplit('@').next()?.split(':').next()?.to_lowercase())
}

fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map(|x| x.1).unwrap_or(url);
    let p = rest.find('/').map(|i| &rest[i..]).unwrap_or("/");
    p.split(['?', '#']).next().unwrap_or("/").to_lowercase()
}

fn is_login_or_authorize(url: &str) -> bool {
    let p = path_of(url);
    ["oauth", "login", "signin", "sign-in", "connexion", "auth", "register", "signup", "callback", "password", "verify", "2fa", "mfa", "consent"]
        .iter()
        .any(|k| p.contains(k))
}

fn script(auth_url: &str) -> String {
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let css = include_str!("../assets/login/style.css")
        .replace("__F400__", &b64(include_bytes!("../assets/fonts/Manrope-Regular.ttf")))
        .replace("__F700__", &b64(include_bytes!("../assets/fonts/Manrope-Bold.ttf")))
        .replace("__F800__", &b64(include_bytes!("../assets/fonts/Manrope-ExtraBold.ttf")));
    let inject = include_str!("../assets/login/inject.js").replace("__CSS__", &serde_json::to_string(&css).unwrap())
        .replace("__AUTH_URL__", &serde_json::to_string(auth_url).unwrap());
    format!(
        r#"(function () {{
  if (!/(^|\.)sb-music\.com$/.test(location.hostname)) return;
  var hide = document.createElement('style');
  hide.textContent = 'html{{visibility:hidden !important;background:#0B1018 !important}}';
  (document.head || document.documentElement).appendChild(hide);
  var shown = false;
  function show() {{ if (!shown) {{ shown = true; hide.remove(); }} }}
  function mm() {{ try {{ {inject} }} catch (e) {{}} }}
  function run() {{ mm(); show(); }}
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', run); else run();
  window.addEventListener('load', mm);
  setTimeout(show, 4000);
}})();"#
    )
}

fn icon() -> Option<Icon> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

/// Point d'entrée du sous-processus `--login <autorisation> [départ]`.
pub fn login_main(auth_url: String, start_url: String) {
    let event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Connexion à SB'Music")
        .with_inner_size(tao::dpi::LogicalSize::new(560.0, 800.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(420.0, 560.0))
        .with_window_icon(icon())
        .build(&event_loop)
        .expect("fenêtre de connexion");

    let mut ctx = WebContext::new(Some(crate::store::data_dir().join(PROFILE)));
    let reloads = std::cell::Cell::new(0u32);
    let nav_proxy = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(&start_url)
        .with_background_color((11, 16, 24, 255))
        .with_initialization_script(script(&auth_url))
        .with_navigation_handler(move |url: String| {
            if url.starts_with(&format!("{}:", config::REDIRECT_SCHEME)) {
                let _ = nav_proxy.send_event(Msg::Callback(url));
                return false;
            }
            // Après une connexion (Google…), SB'Music renvoie parfois sur son site :
            // on relance l'autorisation, la session étant maintenant ouverte.
            if is_sb_music(&url) && !is_login_or_authorize(&url) && reloads.get() < 3 {
                reloads.set(reloads.get() + 1);
                let _ = nav_proxy.send_event(Msg::Reload);
                return false;
            }
            true
        });

    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window);
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap())
    };
    let webview = match webview {
        Ok(w) => w,
        Err(e) => {
            println!("ERROR {e}");
            let _ = std::io::stdout().flush();
            return;
        }
    };

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Msg::Callback(url)) => {
                println!("CALLBACK {url}");
                let _ = std::io::stdout().flush();
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Msg::Reload) => {
                let _ = webview.load_url(&auth_url);
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deconnexion_vide_la_fenetre_de_connexion() {
        let dir = std::env::temp_dir().join(format!("mamusique-webview-{}", std::process::id()));
        for d in [PROFILE, OLD_PROFILE] {
            std::fs::create_dir_all(dir.join(d).join("EBWebView")).unwrap();
            std::fs::write(dir.join(d).join("EBWebView/Cookies"), "x").unwrap();
        }
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        assert!(forget_profile(&dir));
        assert!(forget_profile(&dir), "sans profil, rien à faire");
        assert!(dir.join("settings.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
