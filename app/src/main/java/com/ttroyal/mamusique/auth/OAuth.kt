package com.ttroyal.mamusique.auth

import android.net.Uri
import android.util.Base64
import com.ttroyal.mamusique.Config
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.Call
import okhttp3.Callback
import okhttp3.FormBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.Response
import java.io.IOException
import java.security.MessageDigest
import java.security.SecureRandom

/** Briques OAuth 2.0 Authorization Code + PKCE (client public, pas de client_secret). */
object OAuth {
    /** Marqueur « le serveur a refusé » (≠ erreur réseau). */
    val REJECTED = Tokens(accessToken = "", expiresAt = 0)

    private val random = SecureRandom()

    private fun b64(bytes: ByteArray) =
        Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)

    fun randomString(bytes: Int = 32): String = ByteArray(bytes).also(random::nextBytes).let(::b64)

    fun codeChallenge(verifier: String): String =
        b64(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.US_ASCII)))

    fun authorizeUri(verifier: String, state: String): Uri =
        Uri.parse(Config.AUTHORIZE_URL).buildUpon()
            .appendQueryParameter("response_type", "code")
            .appendQueryParameter("client_id", Config.CLIENT_ID)
            .appendQueryParameter("redirect_uri", Config.REDIRECT_URI)
            .appendQueryParameter("scope", Config.SCOPES.joinToString(" "))
            .appendQueryParameter("state", state)
            .appendQueryParameter("code_challenge", codeChallenge(verifier))
            .appendQueryParameter("code_challenge_method", "S256")
            .build()

    /** Annule un jeton chez SB'Music, sans attendre la réponse. */
    fun revoke(http: OkHttpClient, token: String) {
        val body = FormBody.Builder().add("token", token).add("client_id", Config.CLIENT_ID).build()
        http.newCall(Request.Builder().url(Config.REVOKE_URL).post(body).build()).enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) = Unit
            override fun onResponse(call: Call, response: Response) = response.close()
        })
    }

    /**
     * POST sur l'endpoint token. Renvoie les tokens, [REJECTED] si le serveur répond 4xx,
     * ou lève une IOException en cas de souci réseau / 5xx.
     */
    fun tokenRequest(http: OkHttpClient, body: RequestBody, previousRefreshToken: String? = null): Tokens {
        val req = Request.Builder()
            .url(Config.TOKEN_URL)
            .header("Accept", "application/json")
            .post(body)
            .build()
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
