//! Réglages communs à tous les appareils, partagés par le journal (événement `setting`, le plus
//! récent gagne). Mêmes noms et mêmes règles que `SharedSettings.kt` et `web/public/js/shared.js`.

use crate::store::settings;
use serde_json::{Value, json};

pub const KEYS: [&str; 16] = [
    "transition", "transition_secs", "party_control", "show_audio_quality", "show_quota", "discord_status", "party_tv_qr", "discovery_share",
    crate::reco::pause::KEY, crate::reco::cuts::STYLES, crate::reco::cuts::UNTIL, crate::reco::cuts::SHOW,
    crate::home_rows::PODCASTS,
    // Profil (profile.rs) : vide, c'est celui de SB'Music.
    "profile_name", "profile_photo", "profile_color",
];

/// La valeur à garder, si une app a le droit de l'écrire.
fn valid(key: &str, v: &Value) -> Option<Value> {
    match key {
        "transition" => v.as_str().filter(|s| matches!(*s, "dj" | "fade" | "off")).map(|s| json!(s)),
        "transition_secs" => v.as_f64().map(|s| json!(s.clamp(2.0, 20.0).round())),
        "discovery_share" => v.as_f64().map(|s| json!(s.clamp(0.0, 100.0).round())),
        crate::reco::pause::KEY | crate::reco::cuts::UNTIL => v.as_i64().filter(|t| *t >= 0).map(|t| json!(t)),
        crate::reco::cuts::STYLES => v.as_str().filter(|s| s.len() <= 2000).map(|s| json!(s)),
        crate::reco::cuts::SHOW | crate::home_rows::PODCASTS | "party_control" | "show_audio_quality" | "show_quota" | "discord_status" | "party_tv_qr" => v.as_bool().map(|b| json!(b)),
        "profile_name" => v.as_str().map(|s| json!(crate::profile::clean_name(s))),
        "profile_photo" => v.as_str().filter(|s| crate::profile::is_photo(s)).map(|s| json!(s)),
        "profile_color" => v.as_str().filter(|s| crate::profile::is_color(s)).map(|s| json!(s)),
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
        assert_eq!(valid("reco_pause_until", &json!(1_798_344_000_000_i64)), Some(json!(1_798_344_000_000_i64)));
        assert_eq!(valid("reco_pause_until", &json!(0)), Some(json!(0)));
        assert_eq!(valid("reco_pause_until", &json!(true)), None);
        assert_eq!(valid("muted_styles", &json!("Hard techno|Techno")), Some(json!("Hard techno|Techno")));
        assert_eq!(valid("muted_styles", &json!(3)), None);
        assert_eq!(valid("styles_pause_until", &json!(true)), None);
        assert_eq!(valid("party_control", &json!("non")), None);
        assert_eq!(valid("show_quota", &json!(false)), Some(json!(false)));
        assert_eq!(valid("home_podcasts", &json!(true)), Some(json!(true)));
        assert_eq!(valid("profile_name", &json!("  DJ \n Test  ")), Some(json!("DJ Test")));
        assert_eq!(valid("profile_name", &json!("")), Some(json!("")));
        assert_eq!(valid("profile_name", &json!("🎧".repeat(40))), Some(json!("🎧".repeat(30))));
        assert_eq!(valid("profile_photo", &json!("/9j/4AAQ")), Some(json!("/9j/4AAQ")));
        assert_eq!(valid("profile_photo", &json!("pas une image")), None);
        assert_eq!(valid("profile_photo", &json!(format!("/9j/{}", "A".repeat(8000)))), None);
        assert_eq!(valid("profile_color", &json!("#B5562B")), Some(json!("#B5562B")));
        assert_eq!(valid("profile_color", &json!("rouge")), None);
        // Le canal change la version installée : il reste propre à chaque appareil.
        assert_eq!(valid("update_channel", &json!("prod")), None);
        assert_eq!(valid("client_id", &json!("x")), None);
    }
}
