//! Configuration de l'API SB'Music. Doc : https://dev.sb-music.com/docs

pub const API_BASE: &str = "https://sb-music.com/api/v1";
pub const AUTHORIZE_URL: &str = "https://sb-music.com/oauth/authorize";
pub const TOKEN_URL: &str = "https://sb-music.com/oauth/token";
pub const REDIRECT_SCHEME: &str = "com.mamusique.app";
pub const REDIRECT_URI: &str = "com.mamusique.app://callback";

/// Dépôt des releases (mises à jour automatiques).
pub const UPDATE_REPO: &str = "TTRoyal/MaMusique";
pub const TAG_PREFIX: &str = "pc-rust-";

pub const SCOPES: &[&str] = &[
    "user-read-profile",
    "user-library-read",
    "user-library-modify",
    "playlist-read-private",
    "playlist-read-collaborative",
    "playlist-modify",
    "playlist-modify-public",
    "user-read-recently-played",
    "user-top-read",
    "user-follow-read",
    "user-follow-modify",
    "streaming",
];

/// Numéro de build (CI : variable PC_BUILD), 0 en local.
pub fn build_number() -> u32 {
    option_env!("PC_BUILD").and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// client_id : celui du build (secret SB_CLIENT_ID), sinon celui saisi dans l'app.
pub fn client_id() -> String {
    let built = option_env!("SB_CLIENT_ID").unwrap_or("").trim();
    if !built.is_empty() {
        return built.to_string();
    }
    crate::store::settings().get_str("client_id").unwrap_or_default()
}

/// Token GitHub lecture seule pour les mises à jour : celui du build, sinon celui des réglages.
pub fn update_token() -> Option<String> {
    let built = option_env!("UPDATE_TOKEN").unwrap_or("").trim();
    if !built.is_empty() {
        return Some(built.to_string());
    }
    crate::store::secret_get("gh_token").filter(|s| !s.is_empty())
}
