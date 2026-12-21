//! Configuration de l'API SB'Music. Doc : https://dev.sb-music.com/docs

pub const API_BASE: &str = "https://sb-music.com/api/v1";
pub const AUTHORIZE_URL: &str = "https://sb-music.com/oauth/authorize";
pub const TOKEN_URL: &str = "https://sb-music.com/oauth/token";
pub const REDIRECT_SCHEME: &str = "com.mamusique.app";
pub const REDIRECT_URI: &str = "com.mamusique.app://callback";

/// Dépôt des releases (mises à jour automatiques).
pub const UPDATE_REPO: &str = "TTRoyal/MaMusique";

/// Canal de mises à jour : « prod » (branche main, releases pc-rust-N)
/// ou « dev » = Bêta (branche dev, pré-releases beta-N), communes avec l'APK Android.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    Prod,
    Dev,
}

impl Channel {
    pub fn tag_prefixes(self) -> &'static [&'static str] {
        match self {
            // Releases communes PC + Android (build-N / beta-N), puis anciennes releases PC seules.
            Channel::Prod => &["build-", "pc-rust-"],
            Channel::Dev => &["beta-", "pc-beta-", "pc-dev-"],
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Channel::Prod => "prod",
            Channel::Dev => "dev",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Channel::Prod => "Prod",
            Channel::Dev => "Bêta",
        }
    }
    fn parse(s: &str) -> Option<Channel> {
        match s.trim() {
            "prod" => Some(Channel::Prod),
            "dev" => Some(Channel::Dev),
            _ => None,
        }
    }
}

/// Canal de ce build (CI : variable PC_CHANNEL), prod par défaut.
pub fn built_channel() -> Channel {
    option_env!("PC_CHANNEL").and_then(Channel::parse).unwrap_or(Channel::Prod)
}

/// Canal choisi dans les réglages, sinon celui du build.
pub fn channel() -> Channel {
    crate::store::settings().get_str("update_channel").as_deref().and_then(Channel::parse).unwrap_or_else(built_channel)
}

pub fn set_channel(c: Channel) {
    crate::store::settings().set("update_channel", c.key());
}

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
