package com.ttroyal.mamusique.outage

import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.server.MaServer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import org.json.JSONObject
import java.io.IOException
import java.io.InterruptedIOException
import java.net.SocketTimeoutException
import java.util.concurrent.TimeUnit

/** Ce qui répond. Sans connexion, rien ne dit que les serveurs sont en panne. [closed] : le message de SB'Music, fermé au public. */
data class Up(val net: Boolean = true, val sb: Boolean = true, val ma: Boolean = true, val closed: String? = null) {
    val anyDown get() = !sb || !ma
}

/** [nextAt] : heure du prochain essai. [failed] : l'essai d'avant n'a rien donné non plus. [hidden] : bandeau fermé. */
data class OutageState(
    val up: Up = Up(), val trying: Boolean = false, val failed: Boolean = false, val hidden: Boolean = false, val nextAt: Long = 0,
)

/**
 * Pannes de SB'Music ou du serveur MaMusique. Les requêtes qui échouent les signalent ([watch]), mais
 * c'est une vérification qui décide, deux fois de suite : une coupure d'une seconde n'affiche rien.
 * Mêmes règles que outage.js (site) et outage.rs (PC).
 */
object Outage {
    private const val AGAIN = 30_000L
    private const val CONFIRM = 3_000L

    /** Écart minimum entre deux vérifications demandées par des requêtes qui échouent. */
    private const val CALM = 10_000L

    private val _state = MutableStateFlow(OutageState())
    val state: StateFlow<OutageState> = _state.asStateFlow()

    /** App à l'écran : dans une poche, on ne demande rien toutes les 30 s. */
    private val foreground = MutableStateFlow(false)
    private val wake = Channel<Boolean>(Channel.CONFLATED)

    fun setForeground(on: Boolean) { foreground.value = on }
    fun hide() = _state.update { it.copy(hidden = true) }

    /** « Réessayer ». */
    fun retry() { wake.trySend(true) }

    /** Une réponse de serveur qui n'arrive pas à répondre. Une erreur 500 isolée n'est pas une panne. */
    fun isOutage(code: Int) = code == 0 || code in 502..504 || code in 520..524

    /** À poser sur le client HTTP partagé : voit passer l'API, la musique, la synchro et les soirées. */
    val watch = Interceptor { chain ->
        val url = chain.request().url
        val ours = url.host == SB_HOST || url.host == MA_HOST
        try {
            chain.proceed(chain.request()).also {
                // Serveur arrêté : DevHub peut répondre 404 à sa place.
                if (ours && (isOutage(it.code) || (it.code == 404 && url.encodedPath == "/v1/sync"))) wake.trySend(false)
            }
        } catch (e: IOException) {
            // Une attente abandonnée par l'app n'est pas un échec ; un délai dépassé, si.
            val dropped = chain.call().isCanceled() || (e is InterruptedIOException && e !is SocketTimeoutException && e.message != "timeout")
            if (ours && !dropped) wake.trySend(false)
            throw e
        }
    }

    /** [token] : jeton du compte. [onReturn] : SB'Music remarche, ce qui a été lu pendant la panne est à relire. */
    fun start(http: OkHttpClient, token: suspend () -> String?, onReturn: () -> Unit) {
        val probe = http.newBuilder().apply { interceptors().clear() }.callTimeout(10, TimeUnit.SECONDS).build()
        CoroutineScope(Dispatchers.IO).launch {
            var checked = 0L
            while (true) {
                val down = _state.value.up.anyDown
                if (down) {
                    // En panne, un essai est déjà prévu : seul « Réessayer » l'avance.
                    withTimeoutOrNull(AGAIN) { while (!wake.receive()) Unit }
                } else if (!wake.receive()) {
                    delay((checked + CALM - System.currentTimeMillis()).coerceIn(0, CALM))
                }
                foreground.first { it }
                val before = _state.value.up
                _state.update { it.copy(trying = true) }
                val up = settle(before, { look(probe, token) }) { delay(CONFIRM) }
                // Les échecs arrivés pendant la vérification sont ceux qu'elle vient de juger.
                while (wake.tryReceive().isSuccess) Unit
                checked = System.currentTimeMillis()
                if (!before.sb && up.sb) onReturn()
                _state.update {
                    OutageState(up, failed = (!before.sb && !up.sb) || (!before.ma && !up.ma), hidden = it.hidden && up.anyDown, nextAt = checked + AGAIN)
                }
            }
        }
    }

    /** Regarde, et confirme une nouvelle panne avant d'y croire. */
    internal suspend fun settle(before: Up, look: suspend () -> Up, wait: suspend () -> Unit): Up {
        // Rien ne répond du tout : c'est la connexion.
        suspend fun fair() = look().let { if (it.net) it else Up(net = false) }
        val up = fair()
        if ((before.sb && !up.sb) || (before.ma && !up.ma)) {
            wait()
            return fair()
        }
        return up
    }

    /** Le message de SB'Music quand il est fermé au public (`{"closed":true,"message":…}`). */
    internal fun closedMessage(text: String): String? {
        val v = runCatching { JSONObject(text) }.getOrNull() ?: return null
        if (v.opt("closed") != true) return null
        return (v.opt("message") as? String).orEmpty().trim().take(300).ifEmpty { "SB'Music est fermé au public." }
    }

    /** Code et message de fermeture. Fermé au public, SB'Music reste ouvert aux comptes débloqués par un code. */
    internal suspend fun lookSb(get: (String?) -> Pair<Int, String>, token: suspend () -> String?): Pair<Int, String?> {
        // Sans jeton, SB'Music en état de marche répond « non connecté ».
        var r = get(null)
        if (isOutage(r.first) && closedMessage(r.second) != null) token()?.let { r = get(it) }
        return r.first to if (isOutage(r.first)) closedMessage(r.second) else null
    }

    private suspend fun look(http: OkHttpClient, token: suspend () -> String?): Up = coroutineScope {
        fun get(url: String, bearer: String? = null): Pair<Int, String> = try {
            http.newCall(Request.Builder().url(url).apply { if (bearer != null) header("Authorization", "Bearer $bearer") }.build()).execute().use { r: Response -> r.code to r.body.string() }
        } catch (_: IOException) {
            0 to ""
        }
        val sb = async(Dispatchers.IO) { lookSb({ get(Config.API_BASE + "/me", it) }, token) }
        val ma = async(Dispatchers.IO) { get(MaServer.BASE + "/health") }
        val (code, text) = ma.await()
        val (sbCode, closed) = sb.await()
        Up(net = sbCode != 0 || code != 0, sb = !isOutage(sbCode), ma = text.trim() == "ok", closed = closed)
    }

    private val SB_HOST = Config.API_BASE.substringAfter("://").substringBefore('/')
    private val MA_HOST = MaServer.BASE.substringAfter("://").substringBefore('/')
}
