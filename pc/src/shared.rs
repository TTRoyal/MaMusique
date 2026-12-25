//! Réglages communs à tous les appareils, partagés par le journal (événement `setting`, le plus
//! récent gagne). Mêmes noms et mêmes règles que `SharedSettings.kt` et `web/public/js/shared.js`.

use crate::store::settings;
use serde_json::{Value, json};

pub const KEYS: [&str; 8] =
    ["transition", "transition_secs", "party_control", "show_audio_quality", "show_quota", "discord_status", "party_tv_qr", "discovery_share"];

/// La valeur à garder, si une app a le droit de l'écrire.
fn valid(key: &str, v: &Value) -> Option<Value> {
    match key {
        "transition" => v.as_str().filter(|s| matches!(*s, "dj" | "fade" | "off")).map(|s| json!(s)),
        "transition_secs" => v.as_f64().map(|s| json!(s.clamp(2.0, 20.0).round())),
        "discovery_share" => v.as_f64().map(|s| json!(s.clamp(0.0, 100.0).round())),
        "party_control" | "show_audio_quality" | "show_quota" | "discord_status" | "party_tv_qr" => v.as_bool().map(|b| json!(b)),
        _ => None,
    }
}

/// Réglage changé ici : gardé, puis envoyé aux autres appareils.
pub fn set(key: &str, v: impl Into<Value>) {
    let v = v.into();
    settings().set(key, v.clone());
    crate::reco::log::setting(key, v);
}

/// Réglage changé sur un autre appareil.
pub fn receive(key: &str, v: &Value) {
    if let Some(v) = valid(key, v) {
        settings().set(key, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_known_values() {
        assert_eq!(valid("transition", &json!("fade")), Some(json!("fade")));
        assert_eq!(valid("transition", &json!("autre")), None);
        assert_eq!(valid("transition_secs", &json!(55)), Some(json!(20.0)));
        assert_eq!(valid("discovery_share", &json!(-5)), Some(json!(0.0)));
        assert_eq!(valid("party_control", &json!("non")), None);
        assert_eq!(valid("show_quota", &json!(false)), Some(json!(false)));
        // Le canal change la version installée : il reste propre à chaque appareil.
        assert_eq!(valid("update_channel", &json!("prod")), None);
        assert_eq!(valid("client_id", &json!("x")), None);
    }
}
