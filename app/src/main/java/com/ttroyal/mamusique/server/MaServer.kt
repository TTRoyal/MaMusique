package com.ttroyal.mamusique.server

import android.content.Context
import android.os.Build
import android.provider.Settings
import com.ttroyal.mamusique.auth.SecurePrefs
import com.ttroyal.mamusique.auth.TokenStore
import com.ttroyal.mamusique.playlists.coverPath
import com.ttroyal.mamusique.reco.EventLog
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.io.IOException
import java.util.concurrent.TimeUnit

/** Réponse d'erreur du serveur MaMusique ; [status] 0 = pas de réseau. */
class ServerException(val status: Int, message: String) : IOException(message)

/** Serveur MaMusique (dossier server/) : adresse et connexion de ce téléphone. */
class MaServer(context: Context, http: OkHttpClient, private val tokens: TokenStore) {
    private val prefs = SecurePrefs(context, "server")

    /** Le nom que tu as donné au téléphone (« Galaxy S24 »), sinon son modèle (« SM-S921B »). */
    val deviceName: String = Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL

    init {
        // Les premières bêtas se connectaient sous le nom de modèle : on se reconnecte une fois.
        val plain = context.getSharedPreferences("server", Context.MODE_PRIVATE)
        if (!plain.getBoolean("named", false)) plain.edit().remove(TOKEN).putBoolean("named", true).apply()
    }

    // Au-delà des 25 s d'une attente longue.
    private val http = http.newBuilder().readTimeout(40, TimeUnit.SECONDS).build()

    /** Requête JSON, annulable. */
    suspend fun send(method: String, path: String, token: String? = null, body: JSONObject? = null): JSONObject {
        val req = Request.Builder().url((if (path == CLAUDE) SITE else BASE) + path)
            .method(method, body?.toString()?.toRequestBody("application/json; charset=utf-8".toMediaType()))
            .apply { if (token != null) header("Authorization", "Bearer $token") }
            .build()
        val (code, text) = try {
            runInterruptible(Dispatchers.IO) { http.newCall(req).execute().use { it.code to it.body.string() } }
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            throw ServerException(0, "Serveur MaMusique injoignable. Vérifie ta connexion.")
        }
        val json = runCatching { JSONObject(text) }.getOrDefault(JSONObject())
        if (code !in 200..299) throw ServerException(code, json.optString("error").ifEmpty { "Le serveur MaMusique a répondu $code." })
        return json
    }

    /** Appel au nom de ce téléphone : le connecte au serveur la première fois, ou s'il a été oublié. */
    suspend fun call(method: String, path: String, body: JSONObject? = null): JSONObject = signed { send(method, path, it, body) }

    /** Claude relié à ce compte (GET), ou à couper (DELETE). C'est le site qui le sait, et il veut le jeton SB'Music. */
    suspend fun claude(method: String): JSONObject = send(method, CLAUDE, tokens.validAccessToken() ?: throw ServerException(401, "Connecte-toi d'abord à SB'Music."))

    /** Photo d'une playlist : PUT ([jpeg]), GET (null si le serveur n'en a pas) ou DELETE. */
    suspend fun cover(method: String, playlistId: String, jpeg: ByteArray? = null): ByteArray? = signed { token ->
        val req = Request.Builder().url(BASE + coverPath(playlistId)).header("Authorization", "Bearer $token")
            .method(method, jpeg?.toRequestBody("image/jpeg".toMediaType())).build()
        val (code, bytes) = try {
            runInterruptible(Dispatchers.IO) { http.newCall(req).execute().use { it.code to it.body.bytes() } }
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            throw ServerException(0, "Serveur MaMusique injoignable. Vérifie ta connexion.")
        }
        if (code == 404) return@signed null
        if (code !in 200..299) throw ServerException(code, "Le serveur MaMusique a répondu $code.")
        bytes
    }

    /** Une image PNG (la carte à partager du bilan). */
    suspend fun image(path: String): ByteArray = signed { token ->
        val req = Request.Builder().url(BASE + path).header("Authorization", "Bearer $token").build()
        val (code, bytes) = try {
            runInterruptible(Dispatchers.IO) { http.newCall(req).execute().use { it.code to it.body.bytes() } }
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            throw ServerException(0, "Serveur MaMusique injoignable. Vérifie ta connexion.")
        }
        if (code !in 200..299) throw ServerException(code, "Le serveur MaMusique a répondu $code.")
        bytes
    }

    private suspend fun <T> signed(block: suspend (token: String) -> T): T {
        val old = prefs.getString(TOKEN)
        old?.let { t ->
            try {
                return block(t)
            } catch (e: ServerException) {
                if (e.status != 401) throw e
            }
        }
        // Un autre appel a pu renouveler le jeton entre-temps.
        val token = LOGIN.withLock { prefs.getString(TOKEN)?.takeIf { it != old } ?: login() }
        return block(token)
    }

    private suspend fun login(): String {
        suspend fun attempt(sb: String) = send(
            "POST", "/v1/session",
            body = JSONObject().put("sb_access_token", sb)
                .put("device", JSONObject().put("id", EventLog.deviceId).put("name", deviceName).put("kind", "android")),
        )
        val sb = tokens.validAccessToken() ?: throw ServerException(401, "Connecte-toi d'abord à SB'Music.")
        val r = try {
            attempt(sb)
        } catch (e: ServerException) {
            val fresh = if (e.status == 401) tokens.refresh(sb)?.accessToken else null
            attempt(fresh ?: throw e)
        }
        return r.getString("token").also { prefs.putString(TOKEN, it) }
    }

    /** À la déconnexion : un autre compte pourrait se connecter ensuite. */
    fun forget() = prefs.putString(TOKEN, null)

    companion object {
        const val BASE = "https://mamusique.dev.tweastly.com"

        /** Le site : le lien des invités d'une soirée y mène (il relaie leurs demandes au serveur). */
        const val SITE = "https://mamusique-web.dev.tweastly.com"
        private const val TOKEN = "token"
        private const val CLAUDE = "/claude/status"

        /** Une seule connexion à la fois (synchro comprise) : chacune annule le jeton de la précédente. */
        val LOGIN = Mutex()
    }
}
