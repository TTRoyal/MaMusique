//! Mises à jour automatiques : releases GitHub « pc-rust-N » (prod, branche main) ou
//! « pc-beta-N » (Bêta, branche dev) selon le canal choisi, asset MaMusique.exe.
//! Le nouvel .exe est téléchargé à côté, vérifié, puis remplace l'ancien d'un coup
//! (à la fermeture, ou tout de suite avec « Redémarrer » qui reprend la lecture).
//! Si quoi que ce soit échoue, l'ancien .exe reste en place.

use crate::config;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub enum State {
    Idle,
    Checking,
    Downloading { build: u32, done: u64, total: u64 },
    Ready { build: u32, file: PathBuf },
    Failed(String),
}

pub struct Updater {
    state: Mutex<State>,
    http: reqwest::blocking::Client,
    wake: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    ctx: Mutex<Option<egui::Context>>,
    /// Nouveautés de la mise à jour trouvée, une phrase par modification.
    notes: Mutex<Vec<String>>,
    /// Nouveautés de la version installée, si sa release existe encore.
    installed_notes: Mutex<Vec<String>>,
    /// Dernière liste de releases et son ETag : GitHub répond 304 (sans la liste) tant que rien ne change.
    cache: Mutex<Option<(String, serde_json::Value)>>,
    /// Délai entre deux vérifications (allongé si GitHub limite).
    interval: Mutex<Duration>,
}

/// Sans jeton, GitHub accepte 60 requêtes par heure et par connexion internet, partagées avec
/// l'app Android, et compte aussi les réponses 304 : une vérification toutes les 5 minutes.
const FAST: Duration = Duration::from_secs(5 * 60);
const SLOWEST: Duration = Duration::from_secs(15 * 60);

fn dir() -> PathBuf {
    let d = crate::store::data_dir().join("update");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Updater {
    pub fn new(http: reqwest::blocking::Client) -> Arc<Self> {
        Arc::new(Updater { state: Mutex::new(State::Idle), http, wake: Mutex::new(None), ctx: Mutex::new(None), notes: Mutex::new(Vec::new()), installed_notes: Mutex::new(Vec::new()), cache: Mutex::new(None), interval: Mutex::new(FAST) })
    }

    pub fn start(self: &Arc<Self>, ctx: &egui::Context) {
        *self.ctx.lock().unwrap() = Some(ctx.clone());
        // Le dépôt est public : le jeton GitHub des anciennes versions ne sert plus, on l'oublie.
        crate::store::secret_put("gh_token", None);
        // Restes d'une ancienne mise à jour.
        if let Ok(rd) = std::fs::read_dir(dir()) {
            for e in rd.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        if config::build_number() == 0 {
            return; // build local : pas de mises à jour
        }
        let (tx, rx) = std::sync::mpsc::channel();
        *self.wake.lock().unwrap() = Some(tx);
        let me = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            loop {
                me.check();
                let wait = *me.interval.lock().unwrap();
                let _ = rx.recv_timeout(wait);
            }
        });
    }

    pub fn check_now(&self) {
        if let Some(tx) = self.wake.lock().unwrap().as_ref() {
            let mut st = self.state.lock().unwrap();
            if matches!(*st, State::Idle | State::Failed(_)) {
                *st = State::Checking;
            }
            drop(st);
            let _ = tx.send(());
        }
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    /// Change de canal : oublie une mise à jour déjà prête et cherche tout de suite.
    pub fn set_channel(&self, c: config::Channel) {
        if config::channel() == c {
            return;
        }
        config::set_channel(c);
        let mut st = self.state.lock().unwrap();
        if let State::Ready { file, .. } = &*st {
            let _ = std::fs::remove_file(file);
            *st = State::Idle;
        }
        drop(st);
        self.check_now();
    }

    fn set(&self, s: State) {
        *self.state.lock().unwrap() = s;
        if let Some(c) = self.ctx.lock().unwrap().as_ref() {
            c.request_repaint();
        }
    }

    fn check(&self) {
        // Déjà prête : on regarde quand même s'il y a plus récent (sinon on resterait bloqué dessus).
        let ready = match &*self.state.lock().unwrap() {
            State::Downloading { .. } => return,
            State::Ready { build, file } => Some((*build, file.clone())),
            _ => None,
        };
        if let Some((rb, _)) = &ready {
            if let Ok(Some((build, asset, size))) = self.latest() {
                if build != *rb {
                    if let Ok(file) = self.download(build, asset, size) {
                        let old = ready.as_ref().map(|r| r.1.clone());
                        self.set(State::Ready { build, file });
                        if let Some(o) = old {
                            let _ = std::fs::remove_file(o);
                        }
                        return;
                    }
                }
            }
            if let Some((build, file)) = ready {
                self.set(State::Ready { build, file });
            }
            return;
        }
        match self.latest() {
            Ok(Some((build, asset, size))) => match self.download(build, asset, size) {
                Ok(file) => self.set(State::Ready { build, file }),
                Err(e) => self.set(State::Failed(e)),
            },
            Ok(None) => {
                if !matches!(*self.state.lock().unwrap(), State::Idle) {
                    self.set(State::Idle);
                }
            }
            Err(e) if e == LIMITED => {
                if matches!(*self.state.lock().unwrap(), State::Checking) {
                    self.set(State::Failed("GitHub limite les vérifications, réessaie plus tard".into()));
                }
            }
            Err(e) => self.set(State::Failed(e)),
        }
    }

    fn latest(&self) -> Result<Option<(u32, u64, u64)>, String> {
        let etag = self.cache.lock().unwrap().as_ref().map(|c| c.0.clone());
        let mut req = self
            .http
            .get(format!("https://api.github.com/repos/{}/releases?per_page=100", config::UPDATE_REPO))
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "MaMusique")
            .timeout(Duration::from_secs(20));
        if let Some(e) = &etag {
            req = req.header("If-None-Match", e.as_str());
        }
        let res = req.send().map_err(|e| e.to_string())?;
        let code = res.status().as_u16();
        let limited = code == 429 || (code == 403 && res.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0")) || (code == 403 && res.headers().contains_key("retry-after"));
        if limited {
            // Limite GitHub : on ralentit (10 min, puis 15).
            let mut i = self.interval.lock().unwrap();
            *i = (*i * 2).clamp(Duration::from_secs(60), SLOWEST);
            return Err(LIMITED.into());
        }
        *self.interval.lock().unwrap() = FAST;
        if code == 404 {
            return Err("le dépôt GitHub n'est pas encore public".into());
        }
        let list: serde_json::Value = if code == 304 {
            match self.cache.lock().unwrap().as_ref() {
                Some((_, v)) => v.clone(),
                None => return Ok(None),
            }
        } else {
            if !res.status().is_success() {
                return Err(format!("GitHub {code}"));
            }
            let tag = res.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
            let v: serde_json::Value = res.json().map_err(|e| e.to_string())?;
            *self.cache.lock().unwrap() = tag.map(|t| (t, v.clone()));
            v
        };
        let channel = config::channel();
        let mut best: Option<(u32, u64, u64)> = None;
        let mut best_notes = Vec::new();
        for r in list.as_array().into_iter().flatten() {
            // Canal décidé par le drapeau « pre-release » de GitHub, pas par le nom du tag :
            // Prod = releases normales, Bêta = toutes. Numéro = chiffres en fin de tag.
            if r["draft"].as_bool() == Some(true) {
                continue;
            }
            let number = r["tag_name"].as_str().and_then(trailing_number);
            if number == Some(config::build_number()) {
                *self.installed_notes.lock().unwrap() = release_notes(r["body"].as_str().unwrap_or(""), "PC", config::build_number() - 1);
            }
            if channel == config::Channel::Prod && r["prerelease"].as_bool() == Some(true) {
                continue;
            }
            let Some(build) = number else { continue };
            let Some(asset) = r["assets"].as_array().into_iter().flatten().find(|a| a["name"].as_str() == Some("MaMusique.exe")) else { continue };
            let (Some(id), Some(size)) = (asset["id"].as_u64(), asset["size"].as_u64()) else { continue };
            if best.map(|b| build > b.0).unwrap_or(true) {
                best = Some((build, id, size));
                best_notes = release_notes(r["body"].as_str().unwrap_or(""), "PC", config::build_number());
            }
        }
        // Même canal que ce build : seulement plus récent. Canal changé : la dernière de
        // l'autre canal, même si son numéro est plus petit (l'exe se remplace sans contrainte).
        *self.notes.lock().unwrap() = best_notes;
        if channel == config::built_channel() {
            Ok(best.filter(|b| b.0 > config::build_number()))
        } else {
            Ok(best)
        }
    }

    fn download(&self, build: u32, asset: u64, size: u64) -> Result<PathBuf, String> {
        let file = dir().join(format!("MaMusique-{build}.exe"));
        let part = file.with_extension("part");
        self.set(State::Downloading { build, done: 0, total: size });
        let mut res = self
            .http
            .get(format!("https://api.github.com/repos/{}/releases/assets/{asset}", config::UPDATE_REPO))
            .header("Accept", "application/octet-stream")
            .header("User-Agent", "MaMusique")
            .timeout(Duration::from_secs(600))
            .send()
            .map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("Téléchargement : HTTP {}", res.status().as_u16()));
        }
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut done = 0u64;
        loop {
            let n = res.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            if done % (4 * 1024 * 1024) < n as u64 {
                self.set(State::Downloading { build, done, total: size });
            }
        }
        out.flush().map_err(|e| e.to_string())?;
        drop(out);
        // Vérifications : taille exacte et en-tête d'exécutable Windows.
        let bytes_ok = std::fs::metadata(&part).map(|m| m.len() == size).unwrap_or(false);
        let mut head = [0u8; 2];
        let mz = std::fs::File::open(&part).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"MZ";
        if !bytes_ok || !mz {
            let _ = std::fs::remove_file(&part);
            return Err("Fichier de mise à jour incomplet".into());
        }
        std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
        Ok(file)
    }

    /// Nouveautés de la mise à jour trouvée, une phrase par modification.
    pub fn notes(&self) -> Vec<String> {
        self.notes.lock().unwrap().clone()
    }

    pub fn installed_notes(&self) -> Vec<String> {
        self.installed_notes.lock().unwrap().clone()
    }

    /// Mise à jour trouvée, pour le bandeau de l'accueil : (build, progression du téléchargement
    /// en %, ou None quand elle est prête à installer).
    pub fn offer(&self) -> Option<(u32, Option<u64>)> {
        match &*self.state.lock().unwrap() {
            State::Downloading { build, done, total } => Some((*build, Some(if *total > 0 { done * 100 / total } else { 0 }))),
            State::Ready { build, .. } => Some((*build, None)),
            _ => None,
        }
    }

    /// Texte du bandeau (texte, cliquable).
    pub fn banner(&self) -> Option<(String, bool)> {
        match &*self.state.lock().unwrap() {
            State::Downloading { done, total, .. } if *total > 0 => {
                Some((format!("Téléchargement de la mise à jour… {} %", done * 100 / total), false))
            }
            State::Ready { .. } => Some(("Mise à jour prête. Clique pour redémarrer (la musique reprend).".into(), true)),
            _ => None,
        }
    }

    /// Remplace l'exe en cours par le nouveau (l'ancien reste si ça échoue).
    fn swap(&self) -> bool {
        let file = match &*self.state.lock().unwrap() {
            State::Ready { file, .. } => file.clone(),
            _ => return false,
        };
        match self_replace::self_replace(&file) {
            Ok(()) => {
                let _ = std::fs::remove_file(&file);
                true
            }
            Err(e) => {
                eprintln!("mise à jour : {e}");
                false
            }
        }
    }

    /// À la fermeture : installe en silence si une mise à jour est prête.
    pub fn apply_on_exit(&self) {
        self.swap();
    }

    /// Installe tout de suite puis relance l'app, qui reprend la lecture.
    pub fn apply_and_restart(&self) {
        if self.swap() {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).arg("--resume").spawn();
                std::process::exit(0);
            }
        }
    }
}

const LIMITED: &str = "limite GitHub";

/// Numéro de build en fin de tag (« beta-203 » → 203).
fn trailing_number(tag: &str) -> Option<u32> {
    let digits: String = tag.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok()
}

/// Nouveautés d'une release commune : la section « ## <titre> », une phrase par modification,
/// jusqu'à la version installée (« ### Version N », voir .github/notes.mjs).
pub fn release_notes(body: &str, title: &str, installed: u32) -> Vec<String> {
    let head = format!("## {title}");
    let mut out: Vec<String> = Vec::new();
    let mut nothing = None;
    for line in body.lines().map(str::trim).skip_while(|l| *l != head).skip(1).take_while(|l| !l.starts_with("## ")) {
        if line.starts_with("### ") {
            if trailing_number(line).is_some_and(|n| n <= installed) {
                break;
            }
        } else if let Some(text) = line.strip_prefix('•') {
            let text = text.trim().to_string();
            if !out.contains(&text) {
                out.push(text);
            }
        } else if !line.is_empty() {
            nothing.get_or_insert(line.to_string());
        }
    }
    if out.is_empty() {
        out.extend(nothing);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nouveautes_depuis_la_version_installee() {
        let body = "## Android\n• Non\n\n## PC\r\n• Trois\r\n• Trois bis\n\n### Version 10\n• Deux\n• Trois\n\n### Version 9\n• Un\n\n## Web\n• Non";
        assert_eq!(release_notes(body, "PC", 9), ["Trois", "Trois bis", "Deux"]);
        assert_eq!(release_notes(body, "PC", 10), ["Trois", "Trois bis"]);
        assert_eq!(release_notes(body, "PC", 3), ["Trois", "Trois bis", "Deux", "Un"]);
        let calm = "## PC\nRien de nouveau.\n\n### Version 10\n• Deux";
        assert_eq!(release_notes(calm, "PC", 10), ["Rien de nouveau."]);
        assert_eq!(release_notes(calm, "PC", 9), ["Deux"]);
        assert!(release_notes("texte libre", "PC", 1).is_empty());
    }
}
