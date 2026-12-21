package com.ttroyal.mamusique.auth

import com.ttroyal.mamusique.Config
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import java.io.IOException
import java.net.URLEncoder
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

@Serializable
data class Tokens(
    val accessToken: String,
    val refreshToken: String? = null,
    /** Expiration en ms (epoch). */
    val expiresAt: Long,
)

/** Briques OAuth 2.0 Authorization Code + PKCE (client public, pas de client_secret). */
object OAuth {
    /** Marqueur « le serveur a refusé » (≠ erreur réseau). */
    val REJECTED = Tokens(accessToken = "", expiresAt = 0)

    private val random = SecureRandom()
    private val b64 = Base64.getUrlEncoder().withoutPadding()

    fun randomString(bytes: Int = 32): String = b64.encodeToString(ByteArray(bytes).also(random::nextBytes))

    fun codeChallenge(verifier: String): String =
        b64.encodeToString(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.US_ASCII)))

    private fun enc(s: String) = URLEncoder.encode(s, "UTF-8").replace("+", "%20")

    fun authorizeUri(verifier: String, state: String): String = Config.AUTHORIZE_URL + "?" + listOf(
        "response_type" to "code",
        "client_id" to Config.CLIENT_ID,
        "redirect_uri" to Config.REDIRECT_URI,
        "scope" to Config.SCOPES.joinToString(" "),
        "state" to state,
        "code_challenge" to codeChallenge(verifier),
        "code_challenge_method" to "S256",
    ).joinToString("&") { (k, v) -> "$k=${enc(v)}" }

    /** Paramètres d'une URL de retour (com.mamusique.app://callback?code=…&state=…). */
    fun queryParams(url: String): Map<String, String> =
        url.substringAfter('?', "").substringBefore('#').split('&').filter { '=' in it }.associate {
            val (k, v) = it.split('=', limit = 2)
            java.net.URLDecoder.decode(k, "UTF-8") to java.net.URLDecoder.decode(v, "UTF-8")
        }

    /**
     * POST sur l'endpoint token. Renvoie les tokens, [REJECTED] si le serveur répond 4xx,
     * ou lève une IOException en cas de souci réseau / 5xx.
     */
    fun tokenRequest(http: OkHttpClient, body: RequestBody, previousRefreshToken: String? = null): Tokens {
        val req = Request.Builder().url(Config.TOKEN_URL).header("Accept", "application/json").post(body).build()
        http.newCall(req).execute().use { res ->
            val text = res.body.string()
            if (res.code in 400..499) return REJECTED
            if (!res.isSuccessful) throw IOException("Erreur ${res.code}")
            val o: JsonObject = Json.parseToJsonElement(text).jsonObject
            val access = o["access_token"]?.jsonPrimitive?.content ?: throw IOException("Réponse sans access_token")
            val refresh = o["refresh_token"]?.jsonPrimitive?.content ?: previousRefreshToken
            val expiresIn = o["expires_in"]?.jsonPrimitive?.longOrNull ?: 3600L
            return Tokens(access, refresh, System.currentTimeMillis() + expiresIn * 1000)
        }
    }
}
