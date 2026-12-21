package com.ttroyal.mamusique

import com.ttroyal.mamusique.system.Settings

/** Configuration de l'API SB'Music. Doc : https://dev.sb-music.com/docs */
object Config {
    const val API_BASE = "https://sb-music.com/api/v1"
    const val AUTHORIZE_URL = "https://sb-music.com/oauth/authorize"
    const val TOKEN_URL = "https://sb-music.com/oauth/token"

    /** Même schéma que l'app Android : Windows le renvoie à MaMusique.exe (voir UrlProtocol). */
    const val REDIRECT_SCHEME = "com.mamusique.app"
    const val REDIRECT_URI = "com.mamusique.app://callback"

    /** client_id : celui du build (secret SB_CLIENT_ID), sinon celui saisi dans l'app. */
    val CLIENT_ID: String
        get() = BuildInfo.SB_CLIENT_ID.ifBlank { Settings.get("client_id").orEmpty() }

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
        "streaming",
    )
}
