//! Fichiers de l'app : réglages (JSON), secrets chiffrés (DPAPI sous Windows), cache.

use serde_json::{Map, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn data_dir() -> PathBuf {
    let d = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("MaMusique");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn cache_dir() -> PathBuf {
    let d = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("MaMusique");
    let _ = fs::create_dir_all(&d);
    d
}

pub struct Settings {
    map: Map<String, Value>,
}

impl Settings {
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.map.get(k)
    }
    pub fn get_str(&self, k: &str) -> Option<String> {
        self.map.get(k).and_then(|v| v.as_str()).map(str::to_string)
    }
    pub fn get_f64(&self, k: &str) -> Option<f64> {
        self.map.get(k).and_then(|v| v.as_f64())
    }
    pub fn get_bool(&self, k: &str) -> Option<bool> {
        self.map.get(k).and_then(|v| v.as_bool())
    }
    pub fn set(&mut self, k: &str, v: impl Into<Value>) {
        let v = v.into();
        if v.is_null() {
            self.map.remove(k);
        } else {
            self.map.insert(k.to_string(), v);
        }
        let _ = fs::write(path("settings.json"), serde_json::to_vec_pretty(&self.map).unwrap_or_default());
    }
}

fn path(name: &str) -> PathBuf {
    data_dir().join(name)
}

static SETTINGS: OnceLock<Mutex<Settings>> = OnceLock::new();

pub fn settings() -> MutexGuard<'static, Settings> {
    SETTINGS
        .get_or_init(|| {
            let map = fs::read(path("settings.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<Map<String, Value>>(&b).ok())
                .unwrap_or_default();
            Mutex::new(Settings { map })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub fn delete(name: &str) {
    let _ = fs::remove_file(path(name));
}

/// Lit un fichier JSON de l'app (historique, file de lecture…).
pub fn read_json<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    fs::read(path(name)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

pub fn write_json<T: serde::Serialize>(name: &str, v: &T) {
    if let Ok(b) = serde_json::to_vec(v) {
        let tmp = path(&format!("{name}.tmp"));
        if fs::write(&tmp, b).is_ok() {
            let _ = fs::rename(tmp, path(name));
        }
    }
}

/* ---------- Secrets ---------- */

pub fn secret_get(name: &str) -> Option<String> {
    let raw = fs::read(path(&format!("{name}.bin"))).ok()?;
    let plain = unprotect(&raw)?;
    String::from_utf8(plain).ok()
}

pub fn secret_put(name: &str, value: Option<&str>) {
    let p = path(&format!("{name}.bin"));
    match value {
        None => {
            let _ = fs::remove_file(p);
        }
        Some(v) => {
            if let Some(enc) = protect(v.as_bytes()) {
                let _ = fs::write(p, enc);
            }
        }
    }
}

#[cfg(windows)]
fn protect(data: &[u8]) -> Option<Vec<u8>> {
    dpapi(data, true)
}
#[cfg(windows)]
fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    dpapi(data, false)
}

#[cfg(windows)]
fn dpapi(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        if encrypt {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
    };
    if ok == 0 || out.pbData.is_null() {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe { LocalFree(out.pbData as _) };
    Some(v)
}

// Hors Windows (tests en local) : simple encodage, pas de chiffrement.
#[cfg(not(windows))]
fn protect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}
#[cfg(not(windows))]
fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}
