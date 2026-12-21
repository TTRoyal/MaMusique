//! Cache disque des flux /streams/:id (.ogg), limité à 500 Mo (les plus anciens partent).

use crate::api::Api;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MAX_BYTES: u64 = 500 * 1024 * 1024;

pub struct StreamCache {
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

fn dir() -> PathBuf {
    let d = crate::store::cache_dir().join("audio");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn file_for(id: &str) -> PathBuf {
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    dir().join(format!("{safe}.audio"))
}

impl StreamCache {
    /// Supprime le fichier d'un titre (illisible) pour forcer un nouveau téléchargement.
    pub fn forget(id: &str) {
        let _ = std::fs::remove_file(file_for(id));
    }

    pub fn new() -> Self {
        // Ancien cache (fichiers parfois illisibles) : on repart de zéro.
        let _ = std::fs::remove_dir_all(crate::store::cache_dir().join("streams"));
        StreamCache { locks: Mutex::new(HashMap::new()) }
    }

    pub fn cached(&self, id: &str) -> Option<PathBuf> {
        let f = file_for(id);
        f.exists().then_some(f)
    }

    /// Chemin du fichier en cache, téléchargé si besoin (bloquant).
    pub fn get(&self, api: &Api, id: &str) -> Result<PathBuf, String> {
        let lock = self.locks.lock().unwrap().entry(id.to_string()).or_default().clone();
        let _g = lock.lock().unwrap();
        let f = file_for(id);
        if f.exists() {
            let _ = filetime_touch(&f);
            return Ok(f);
        }
        let mut retried = false;
        loop {
            let token = api.auth.access_token().ok_or("Non connecté")?;
            let res = api.http.get(Api::stream_url(id)).bearer_auth(&token).send().map_err(|e| format!("Erreur réseau : {e}"))?;
            let code = res.status().as_u16();
            if code == 401 && !retried {
                retried = true;
                api.auth.refresh(&token);
                continue;
            }
            if code == 429 && !retried {
                retried = true;
                std::thread::sleep(std::time::Duration::from_secs(3));
                continue;
            }
            if !(200..300).contains(&code) {
                return Err(format!("Lecture impossible (HTTP {code})"));
            }
            let ctype = res.headers().get("Content-Type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            let mut bytes = Vec::new();
            res.take(200 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            let first = bytes.iter().find(|b| !b.is_ascii_whitespace()).copied();
            // Certaines API renvoient un JSON avec l'adresse du fichier audio au lieu du fichier.
            if matches!(first, Some(b'{') | Some(b'[')) {
                let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| format!("Réponse inattendue du flux ({ctype})"))?;
                let url = find_url(&v).ok_or_else(|| format!("Réponse du flux sans adresse audio : {}", String::from_utf8_lossy(&bytes[..bytes.len().min(200)])))?;
                let mut r = api.http.get(&url).send().map_err(|e| format!("Erreur réseau : {e}"))?;
                if matches!(r.status().as_u16(), 401 | 403) {
                    r = api.http.get(&url).bearer_auth(&token).send().map_err(|e| format!("Erreur réseau : {e}"))?;
                }
                if !r.status().is_success() {
                    return Err(format!("Lecture impossible (HTTP {})", r.status().as_u16()));
                }
                bytes.clear();
                r.take(200 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            } else if first == Some(b'<') {
                return Err(format!("Le flux a renvoyé une page web au lieu de l'audio ({ctype})"));
            }
            if bytes.len() < 64 {
                return Err("Flux audio vide".into());
            }
            let tmp = f.with_extension("part");
            std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &f).map_err(|e| e.to_string())?;
            trim();
            return Ok(f);
        }
    }
}

fn filetime_touch(f: &PathBuf) -> std::io::Result<()> {
    let file = std::fs::OpenOptions::new().append(true).open(f)?;
    file.set_modified(std::time::SystemTime::now())
}

fn trim() {
    let Ok(rd) = std::fs::read_dir(dir()) else { return };
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((e.path(), m.len(), m.modified().ok()?))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.2);
    for (p, len, _) in files {
        if total <= MAX_BYTES {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

/// Première adresse http(s) trouvée dans une réponse JSON (champs « url » d'abord).
fn find_url(v: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    match v {
        Value::Object(m) => {
            for k in ["url", "stream_url", "streamUrl", "href", "location", "src", "file"] {
                if let Some(Value::String(s)) = m.get(k) {
                    if s.starts_with("http") {
                        return Some(s.clone());
                    }
                }
            }
            m.values().find_map(find_url)
        }
        Value::Array(a) => a.iter().find_map(find_url),
        Value::String(s) if s.starts_with("http") => Some(s.clone()),
        _ => None,
    }
}
