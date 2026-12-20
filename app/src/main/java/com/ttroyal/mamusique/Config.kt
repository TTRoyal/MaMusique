package com.ttroyal.mamusique

/** Configuration de l'API SB'Music. Doc : https://dev.sb-music.com/docs */
object Config {
    const val API_BASE = "https://sb-music.com/api/v1"
    const val AUTHORIZE_URL = "https://sb-music.com/oauth/authorize"
    const val TOKEN_URL = "https://sb-music.com/oauth/token"

    /** À déclarer telle quelle dans le dashboard dev.sb-music.com. */
    const val REDIRECT_URI = "mamusique://callback"

    /** client_id de l'app créée sur https://dev.sb-music.com/dashboard (voir local.properties). */
    val CLIENT_ID: String = BuildConfig.SB_CLIENT_ID

    val SCOPES = listOf(
        "user-read-profile",
        "user-library-read",
        "user-library-modify",
        "playlist-read-private",
        "user-read-recently-played",
        "streaming",
    )
}
