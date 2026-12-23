package com.ttroyal.mamusique.reco

import com.ttroyal.mamusique.server.MaServer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException

/**
 * Partage du journal avec l'app PC par le serveur MaMusique (server/README.md). Tout reste
 * utilisable sans lui : ce qui n'a pas pu partir attend dans outbox.jsonl.
 */
class Sync(
    private val http: OkHttpClient,
    private val store: Store,
    private val deviceName: String,
    private val base: String = "https://mamusique.dev.tweastly.com",
    /** Jeton SB'Music, envoyé une seule fois pour que le serveur sache à qui est l'appareil. */
    private val sbToken: suspend () -> String?,
) {
    /** Jeton de l'appareil (chiffré) et curseur. */
    interface Store {
        var token: String?
        var cursor: Long
    }

    /** 401 : se reconnecter. 403 : serveur réservé à un autre compte. */
    private class Refused(val status: Int) : IOException("HTTP $status")

    private val wake = Channel<Unit>(Channel.CONFLATED)

    fun wake() { wake.trySend(Unit) }

    /**
     * Dernière position du journal où ce téléphone a envoyé quelque chose. Publiée avec le lecteur
     * (`journal`) : un appareil moins avancé se synchronise tout de suite, sans attendre 5 min.
     */
    @Volatile var sent = 0L
        private set
    @Volatile var onSent: () -> Unit = {}

    /** Un autre appareil a envoyé des événements jusqu'à [journal]. */
    fun catchUp(journal: Long) { if (journal > store.cursor) wake() }

    /** Fait avant chaque synchro : ce qui doit arriver au serveur avant les événements. */
    @Volatile var before: suspend () -> Unit = {}

    /** Synchronise au lancement, après chaque écoute, dès qu'un autre appareil a du nouveau, et toutes les 5 min par sécurité. */
    fun start(loggedIn: () -> Boolean) {
        EventLog.onNew = ::wake
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            while (true) {
                if (loggedIn()) {
                    try {
                        before()
                        sync()
                    } catch (e: Refused) {
                        if (e.status == 403) return@launch
                        delay(PAUSE)
                    } catch (e: Exception) {
                        delay(PAUSE)
                    }
                }
                withTimeoutOrNull(PAUSE) { wake.receive() }
            }
        }
    }

    suspend fun sync() {
        val old = store.token
        if (old != null) {
            try {
                return exchange(old)
            } catch (e: Refused) {
                if (e.status != 401) throw e
            }
        }
        // Le mode party et la lecture partagée ont pu renouveler le jeton entre-temps.
        exchange(MaServer.LOGIN.withLock { store.token?.takeIf { it != old } ?: login() })
    }

    private suspend fun login(): String {
        val sb = sbToken() ?: throw IOException("Non connecté")
        val device = JSONObject().put("id", EventLog.deviceId).put("name", deviceName).put("kind", "android")
        val token = post("/v1/session", null, JSONObject().put("sb_access_token", sb).put("device", device)).getString("token")
        store.token = token
        return token
    }

    /** Envoie ce qui attend et reçoit le reste, jusqu'à être à jour. */
    private fun exchange(token: String) {
        while (true) {
            val lines = EventLog.pending(BATCH)
            // Une ligne abîmée part vide : le serveur la refuse et elle sort de la liste.
            val events = JSONArray(lines.map { l -> runCatching { JSONObject(l) }.getOrDefault(JSONObject()) })
            val res = post("/v1/sync", token, JSONObject().put("cursor", store.cursor).put("events", events))
            val received = res.getJSONArray("events").let { a -> (0 until a.length()).mapNotNull(a::optJSONObject) }
            val next = res.getLong("cursor")
            EventLog.apply(EventLog.commit(lines.size, received))
            // Seulement une fois les événements écrits.
            store.cursor = next
            if (lines.isNotEmpty()) {
                sent = next
                onSent()
            }
            if (!res.optBoolean("more") && lines.size < BATCH) return
        }
    }

    private fun post(path: String, token: String?, body: JSONObject): JSONObject {
        val req = Request.Builder().url(base + path)
            .apply { if (token != null) header("Authorization", "Bearer $token") }
            .post(body.toString().toRequestBody("application/json; charset=utf-8".toMediaType()))
            .build()
        http.newCall(req).execute().use { r ->
            if (r.code == 401 || r.code == 403) throw Refused(r.code)
            if (!r.isSuccessful) throw IOException("HTTP ${r.code}")
            return JSONObject(r.body.string())
        }
    }

    private companion object {
        const val BATCH = 200
        const val PAUSE = 5 * 60_000L
    }
}
