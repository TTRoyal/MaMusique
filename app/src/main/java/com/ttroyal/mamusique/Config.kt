package com.ttroyal.mamusique

/** Configuration de l'API SB'Music. Doc : https://dev.sb-music.com/docs */
object Config {
    const val API_BASE = "https://sb-music.com/api/v1"
    const val AUTHORIZE_URL = "https://sb-music.com/oauth/authorize"
    /** Ouvre la session SB'Music ; `?idp=google|discord` va droit au fournisseur. */
    const val PROVIDER_LOGIN_URL = "https://sb-music.com/auth/oidc/login"
    const val TOKEN_URL = "https://sb-music.com/oauth/token"

    const val REVOKE_URL = "https://sb-music.com/oauth/revoke"

    /** Ferme la session du compte SB dans le navigateur (adresse publiée par id.sblow.fr). */
    const val SIGN_OUT_URL = "https://id.sblow.fr/logout"

    /** Schéma natif en domaine inversé, exigé par le dashboard SB'Music. */
    const val REDIRECT_SCHEME = "com.mamusique.app"

    /** À déclarer telle quelle dans le dashboard dev.sb-music.com. */
    const val REDIRECT_URI = "com.mamusique.app://callback"

    /** client_id de l'app créée sur https://dev.sb-music.com/dashboard (voir local.properties). */
    val CLIENT_ID: String = BuildConfig.SB_CLIENT_ID

    val SCOPES = listOf(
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
    )
}
