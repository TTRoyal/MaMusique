package com.ttroyal.mamusique.api

import android.content.Context
import android.content.SharedPreferences
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.onair.niceDate
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull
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
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONArray
import org.json.JSONObject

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

    /** Deezer accepte 50 demandes toutes les 5 s : on part tout de suite, et on n'attend qu'au bout de 40 (le reste sert aux photos). */
    private const val BURST = 40
    private const val WINDOW_MS = 5_000L
    private val sent = ArrayDeque<Long>()
    private val gate = Mutex()

    /** Titres cherchés en même temps, et attente après une panne. */
    private const val TOGETHER = 8
    private const val AFTER_FAIL_MS = 5_000L
    private val doors = Semaphore(TOGETHER)

    /** Les lignes affichées en même temps partent dans une seule demande au serveur. */
    private const val GROUP_MS = 60L
    private const val SHARE_MS = 1_500L
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val asking = ConcurrentHashMap<String, Deferred<Unit>>()
    private var group: Pair<MutableSet<String>, Deferred<Unit>>? = null

    /** Dates trouvées ici, pas encore envoyées au serveur. */
    private val fresh = ConcurrentHashMap<String, String>()
    private val sharing = AtomicBoolean()

    fun init(context: Context) {
        prefs = context.getSharedPreferences("released", Context.MODE_PRIVATE).also { p ->
            p.all.forEach { (id, date) -> if (date is String) cache[id] = date }
        }
    }

    /** La date déjà trouvée pour ce titre, ou null. */
    fun known(t: Track): String? = cache[t.id]

    /** « 2011-10-28 », ou "" si le titre est introuvable. Lance une exception si le réseau ou Deezer est en panne. */
    suspend fun on(t: Track): String = cache[t.id] ?: withContext(Dispatchers.IO) { fetch(t) }.also {
        keep(t.id, it)
        if (it.isNotEmpty()) { fresh[t.id] = it; shareSoon() }
    }

    private fun keep(id: String, date: String) {
        if (cache.size >= KEPT) { cache.clear(); prefs?.edit()?.clear()?.apply() }
        cache[id] = date
        if (date.isNotEmpty()) prefs?.edit()?.putString(id, date)?.apply()
    }

    /** La même, pour une ligne de liste : le serveur d'abord, puis Deezer, jusqu'à la réponse. À annuler quand la ligne quitte l'écran. */
    suspend fun forRow(t: Track): String {
        askServer(t.id).await()
        while (true) {
            known(t)?.let { return it }
            try {
                return doors.withPermit { on(t) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                delay(AFTER_FAIL_MS) // réseau ou Deezer en panne
            }
        }
    }

    /** Dates communes à tes appareils. Chaque titre n'est demandé qu'une fois ; sans serveur, le téléphone cherche seul. */
    private fun askServer(id: String): Deferred<Unit> = synchronized(asking) {
        asking[id]?.let { return it }
        val open = group ?: run {
            val ids = mutableSetOf<String>()
            val job = scope.async {
                delay(GROUP_MS)
                val ask = synchronized(asking) { group = null; ids.toList() }
                val dates = share(JSONObject().put("ask", JSONArray(ask)))?.optJSONObject("dates") ?: return@async
                for (k in dates.keys()) keep(k, dates.getString(k))
            }
            (ids to job).also { group = it }
        }
        open.first += id
        asking[id] = open.second
        open.second
    }

    private fun shareSoon() {
        if (!sharing.compareAndSet(false, true)) return
        scope.launch {
            delay(SHARE_MS)
            sharing.set(false)
            val found = JSONObject()
            for (id in fresh.keys.toList()) fresh.remove(id)?.let { found.put(id, it) }
            if (found.length() > 0) share(JSONObject().put("found", found))
        }
    }

    private suspend fun share(body: JSONObject): JSONObject? = try {
        withTimeoutOrNull(3_000) { MaMusiqueApp.instance.server.call("POST", "/v1/released", body) }
    } catch (_: IOException) {
        null // hors ligne ou pas encore connecté
    }

    /** Attend que Deezer accepte une demande de plus. */
    private suspend fun turn() = gate.withLock {
        val now = { System.nanoTime() / 1_000_000 }
        if (sent.size >= BURST) { delay(sent.first() + WINDOW_MS - now()); sent.removeFirst() }
        sent.addLast(now())
    }

    /** « 2014 », ou « 12 déc. 2026 » s'il est sorti cette année. Null sans date. */
    fun text(date: String, year: Int = LocalDate.now().year): String? = when {
        date.isEmpty() -> null
        date.take(4).toInt() < year -> date.take(4)
        else -> niceDate(date)
    }

    private suspend fun fetch(t: Track): String = coroutineScope {
        val query = "${ArtistNames.split(t.artist).first()} ${LyricsApi.cleanTitle(t.title)}"
        val url = "$BASE/search/track".toHttpUrl().newBuilder().addQueryParameter("q", query).addQueryParameter("limit", "25").build()
        // Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data ».
        val list = get(url.toString())["data"] as? JsonArray ?: throw IOException("Deezer n’a pas répondu")
        earliest(versions(list.filterIsInstance<JsonObject>(), t).map { id ->
            async {
                val song = get("$BASE/track/$id")
                song.text("id") ?: throw IOException("Deezer n’a pas répondu")
                song.text("release_date").orEmpty()
            }
        }.awaitAll())
    }

    private suspend fun get(url: String): JsonObject {
        turn()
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
