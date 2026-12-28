package com.ttroyal.mamusique.api

import android.content.Context
import android.content.SharedPreferences
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.onair.niceDate
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Request
import java.io.IOException
import java.time.LocalDate
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

/**
 * Date de sortie d'un titre. SB'Music n'en donne pas : elle vient du catalogue public Deezer.
 * Mêmes règles que pc/src/api/released.rs et web/public/js/released.js : les modifier ensemble.
 */
object Released {
    private const val BASE = "https://api.deezer.com"

    /** Un titre ressort sur des compilations : on lit la date de quelques versions et on garde la première. */
    private const val VERSIONS = 4

    /** Dates gardées d'une ouverture à l'autre ; "" = introuvable, redemandé à la prochaine (Deezer peut l'ajouter). */
    private const val KEPT = 3000
    private val cache = ConcurrentHashMap<String, String>()
    private var prefs: SharedPreferences? = null

    /**
     * Deezer limite les demandes (50 toutes les 5 s, un titre en coûte 5 au plus) : dans une liste,
     * un titre à la fois, avec une pause ; bien plus longue après une panne.
     */
    private const val PAUSE_MS = 700L
    private const val AFTER_FAIL_MS = 20_000L
    private val turn = Mutex()
    private var nextAt = Long.MIN_VALUE / 2

    fun init(context: Context) {
        prefs = context.getSharedPreferences("released", Context.MODE_PRIVATE).also { p ->
            p.all.forEach { (id, date) -> if (date is String) cache[id] = date }
        }
    }

    /** La date déjà trouvée pour ce titre, ou null. */
    fun known(t: Track): String? = cache[t.id]

    /** « 2011-10-28 », ou "" si le titre est introuvable. Lance une exception si le réseau ou Deezer est en panne. */
    suspend fun on(t: Track): String = cache[t.id] ?: withContext(Dispatchers.IO) { fetch(t) }.also {
        if (cache.size >= KEPT) { cache.clear(); prefs?.edit()?.clear()?.apply() }
        cache[t.id] = it
        if (it.isNotEmpty()) prefs?.edit()?.putString(t.id, it)?.apply()
    }

    /** La même, pour une ligne de liste : chacune son tour, jusqu'à la réponse. À annuler quand la ligne quitte l'écran. */
    suspend fun inTurn(t: Track): String {
        while (true) {
            turn.withLock {
                known(t)?.let { return it }
                delay(nextAt - System.nanoTime() / 1_000_000)
                var pause = AFTER_FAIL_MS
                try {
                    return on(t).also { pause = PAUSE_MS }
                } catch (e: CancellationException) {
                    pause = PAUSE_MS
                    throw e
                } catch (e: Exception) {
                    // Réseau ou Deezer en panne : on réessaie plus tard.
                } finally {
                    nextAt = System.nanoTime() / 1_000_000 + pause
                }
            }
        }
    }

    /** « 2014 », ou « 12 déc. 2026 » s'il est sorti cette année. Null sans date. */
    fun text(date: String, year: Int = LocalDate.now().year): String? = when {
        date.isEmpty() -> null
        date.take(4).toInt() < year -> date.take(4)
        else -> niceDate(date)
    }

    private fun fetch(t: Track): String {
        val query = "${ArtistNames.split(t.artist).first()} ${LyricsApi.cleanTitle(t.title)}"
        val url = "$BASE/search/track".toHttpUrl().newBuilder().addQueryParameter("q", query).addQueryParameter("limit", "25").build()
        // Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data ».
        val list = get(url.toString())["data"] as? JsonArray ?: throw IOException("Deezer n’a pas répondu")
        return earliest(versions(list.filterIsInstance<JsonObject>(), t).map { id ->
            val song = get("$BASE/track/$id")
            song.text("id") ?: throw IOException("Deezer n’a pas répondu")
            song.text("release_date").orEmpty()
        })
    }

    private fun get(url: String): JsonObject {
        val call = MaMusiqueApp.instance.http.newCall(Request.Builder().url(url).build())
        call.timeout().timeout(6, TimeUnit.SECONDS)
        return call.execute().use { Json.parseToJsonElement(it.body.string()) as? JsonObject } ?: throw IOException("Deezer n’a pas répondu")
    }

    private fun JsonObject.text(k: String) = (this[k] as? JsonPrimitive)?.contentOrNull
    private fun JsonObject.child(k: String) = this[k] as? JsonObject

    /** Les numéros Deezer de ce titre : même titre, même artiste, un seul par album. Un remix n'est pas l'original. */
    internal fun versions(list: List<JsonObject>, t: Track): List<String> {
        val title = LyricsApi.norm(LyricsApi.cleanTitle(t.title))
        val artists = ArtistNames.split(t.artist).map(LyricsApi::norm)
        return list
            .filter { LyricsApi.norm(LyricsApi.cleanTitle(it.text("title").orEmpty())) == title }
            .filter { x -> ArtistNames.split(x.child("artist")?.text("name").orEmpty()).any { LyricsApi.norm(it) in artists } }
            .distinctBy { it.child("album")?.text("id") }
            .mapNotNull { it.text("id") }.take(VERSIONS)
    }

    /** La plus ancienne des dates, sans celles que Deezer ne connaît pas (« 0000-00-00 »). */
    internal fun earliest(dates: List<String>): String =
        dates.filter { d -> runCatching { LocalDate.parse(d).year >= 1900 }.getOrDefault(false) }.minOrNull().orEmpty()
}
