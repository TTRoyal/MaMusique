package com.ttroyal.mamusique.onair

import android.content.Context
import android.content.SharedPreferences
import android.os.SystemClock
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.reco.toJson
import com.ttroyal.mamusique.reco.trackFrom
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.net.URLEncoder
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/*
 * Radios en direct et podcasts, comme pc/src/onair.rs. SB'Music n'en a pas : les radios viennent de
 * l'annuaire public Radio Browser, les podcasts de celui d'Apple. Une station ou un épisode circule
 * comme un titre (Track) dont l'id a un préfixe et qui porte l'adresse du son.
 */

private const val RADIO = "radio:"
private const val PODCAST = "podcast:"

/** Préfixe de l'« album » d'un épisode : son podcast. */
private const val SHOW = "show:"

internal fun isRadioId(id: String?) = id != null && id.startsWith(RADIO)
internal fun isPodcastId(id: String?) = id != null && id.startsWith(PODCAST)

/** Pas un titre SB'Music : ni recommandations, ni transitions, ni playlists. */
internal fun isOnAirId(id: String?) = isRadioId(id) || isPodcastId(id)

val Track.isRadio get() = isRadioId(id)
val Track.isPodcast get() = isPodcastId(id)
val Track.isOnAir get() = isOnAirId(id)

data class Station(
    val id: String,
    val name: String,
    val url: String,
    val image: String? = null,
    /** Style ou pays, sous le nom. */
    val about: String = "",
) {
    // `artist` laisse la place au titre qui passe à l'antenne ; `album` reste.
    val track get() = Track(RADIO + id, name, about, album = about, thumbnail = logo, url = url)

    /** Grand logo si on le connaît. */
    val logo by lazy { Logos.of(name, image) }

    fun toJson() = JSONObject().put("id", id).put("name", name).put("url", url).put("image", image ?: JSONObject.NULL).put("about", about)

    companion object {
        fun of(t: Track): Station? =
            if (!t.isRadio || t.url == null) null else Station(t.id.removePrefix(RADIO), t.title, t.url, t.thumbnail, t.album.orEmpty())

        fun from(o: JSONObject): Station? = Station(o.text("id"), o.text("name"), o.text("url"), o.some("image"), o.text("about")).takeIf { it.id.isNotEmpty() }
    }
}

data class Show(val id: String, val name: String, val author: String = "", val image: String? = null) {
    fun toJson() = JSONObject().put("id", id).put("name", name).put("author", author).put("image", image ?: JSONObject.NULL)

    companion object {
        /** Le podcast d'un épisode. */
        fun of(t: Track): Show? =
            if (!t.isPodcast || t.albumId?.startsWith(SHOW) != true) null else Show(t.albumId.removePrefix(SHOW), t.album.orEmpty(), image = t.thumbnail)

        fun from(o: JSONObject): Show? = Show(o.text("id"), o.text("name"), o.text("author"), o.some("image")).takeIf { it.id.isNotEmpty() }
    }
}

/** [date] : « 2026-12-23 ». */
data class Episode(val track: Track, val date: String, val about: String)

data class ShowPage(val show: Show, val episodes: List<Episode>)

/** Où tu en es dans un épisode, en secondes. [sent] : dernière position connue des autres appareils. */
data class Progress(val track: Track, val position: Double, val duration: Double, val at: Long, val sent: Double? = null) {
    /** Écouté jusqu'au générique. */
    val done get() = duration > 0 && position >= duration - 30
    val fraction get() = if (duration > 0) (position / duration).coerceIn(0.0, 1.0).toFloat() else 0f
}

/** Genres de radios : nom affiché, étiquette de l'annuaire. */
val RADIO_GENRES = listOf(
    "Tout" to "", "Pop" to "pop", "Rock" to "rock", "Rap" to "hip hop", "Électro" to "electro",
    "Jazz" to "jazz", "Classique" to "classical", "Infos" to "news", "Années 80" to "80s",
)

/** Catégories de podcasts : nom affiché, numéro chez Apple. */
val PODCAST_GENRES = listOf(
    "Tout" to 0, "Humour" to 1303, "Infos" to 1489, "Société" to 1324, "Histoire" to 1487,
    "True crime" to 1488, "Sport" to 1545, "Science" to 1533, "Tech" to 1318,
)

private fun JSONObject.text(k: String) = if (isNull(k)) "" else optString(k).trim()
private fun JSONObject.some(k: String) = text(k).ifEmpty { null }
private fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull(::optJSONObject)
private fun enc(s: String) = URLEncoder.encode(s, "UTF-8").replace("+", "%20")

/** Les annuaires publics : jamais le jeton SB'Music. */
object Directory {
    private const val COUNTRY = "FR"
    private val HOSTS = listOf("all", "de1", "de2", "fi1")
    @Volatile private var host = 0

    /** Aussi pour écouter : une radio ne finit pas, donc pas de durée limite pour toute la réponse. */
    val http: OkHttpClient by lazy {
        MaMusiqueApp.instance.http.newBuilder()
            .connectTimeout(8, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .addInterceptor { it.proceed(it.request().newBuilder().header("User-Agent", "RadioPodcastPlayer/1.0").build()) }
            .build()
    }
    private val pages by lazy { http.newBuilder().callTimeout(12, TimeUnit.SECONDS).build() }

    private fun get(url: String): String {
        val (code, body) = try {
            pages.newCall(Request.Builder().url(url).build()).execute().use { it.code to it.body.string() }
        } catch (_: IOException) {
            throw IOException("Pas de réponse. Vérifie ta connexion.")
        }
        if (code !in 200..299) throw IOException("L'annuaire a répondu une erreur ($code).")
        return body
    }

    private suspend fun <T> read(url: String, parse: (String) -> T): T = withContext(Dispatchers.IO) {
        val body = get(url)
        try {
            parse(body)
        } catch (_: JSONException) {
            throw IOException("Réponse illisible de l'annuaire.")
        }
    }

    /** L'annuaire des radios a plusieurs serveurs : on passe au suivant quand l'un ne répond pas. */
    private suspend fun directory(query: String): List<Station> {
        val first = host
        var error: IOException? = null
        for (i in HOSTS.indices) {
            val n = (first + i) % HOSTS.size
            try {
                val list = read("https://${HOSTS[n]}.api.radio-browser.info/json/stations/search?$query&order=clickcount&reverse=true&hidebroken=true") { stationsFrom(JSONArray(it)) }
                host = n
                return list
            } catch (e: IOException) {
                error = e
            }
        }
        throw error!!
    }

    /** Les radios les plus écoutées en France, d'un genre ou non ; complétées par celles d'ailleurs. */
    suspend fun stations(tag: String): List<Station> {
        val tagged = if (tag.isEmpty()) "" else "&tag=${enc(tag)}"
        val list = directory("countrycode=$COUNTRY$tagged&limit=150")
        if (list.size >= 12) return list
        val more = try {
            directory("limit=60$tagged")
        } catch (_: IOException) {
            emptyList()
        }
        return (list + more).distinctBy { it.id }
    }

    suspend fun searchStations(q: String) = directory("name=${enc(q)}&limit=80")

    suspend fun searchShows(q: String): List<Show> =
        read("https://itunes.apple.com/search?media=podcast&entity=podcast&country=$COUNTRY&limit=50&term=${enc(q)}") {
            JSONObject(it).optJSONArray("results").objects().mapNotNull(::showFrom).distinctBy { s -> s.id }
        }

    /** Les podcasts les plus écoutés en France. */
    suspend fun topShows(genre: Int): List<Show> =
        read("https://itunes.apple.com/${COUNTRY.lowercase()}/rss/toppodcasts/limit=60${if (genre == 0) "" else "/genre=$genre"}/json") { topFrom(JSONObject(it)) }

    /** Un podcast et ses 200 derniers épisodes au plus. */
    suspend fun show(id: String): ShowPage =
        read("https://itunes.apple.com/lookup?id=${enc(id)}&country=$COUNTRY&media=podcast&entity=podcastEpisode&limit=200") { pageFrom(JSONObject(it)) }
            ?: throw IOException("Ce podcast n'est plus disponible.")
}

/** Stations lisibles par les deux apps, une seule par nom. */
internal fun stationsFrom(all: JSONArray): List<Station> {
    // Par nom ; AAC+ : le PC n'en décode que la moitié grave, on préfère l'autre flux de la même radio.
    val out = LinkedHashMap<String, Pair<Boolean, Station>>()
    for (s in all.objects()) {
        val url = s.some("url_resolved") ?: s.text("url")
        val codec = s.text("codec").uppercase()
        val id = s.text("stationuuid")
        val name = s.text("name")
        // HLS : une liste de fichiers, pas un flux.
        if (id.isEmpty() || name.isEmpty() || !url.startsWith("http") || s.optInt("hls") == 1 || codec !in listOf("MP3", "AAC", "AAC+")) continue
        val good = codec != "AAC+"
        val about = s.text("tags").split(',').map { it.trim() }.filter { it.isNotEmpty() && it.length < 20 }.take(2)
            .joinToString(", ") { t -> t.replaceFirstChar { it.uppercase() } }
            .ifEmpty { s.some("country") ?: "Radio" }
        val station = Station(id, name, url, s.some("favicon")?.takeIf { it.startsWith("http") }, about)
        val key = name.lowercase().filter { it.isLetterOrDigit() }
        val known = out[key]
        if (known == null || (good && !known.first)) out[key] = good to station
    }
    return out.values.map { it.second }
}

private fun showFrom(o: JSONObject): Show? {
    val id = o.optLong("collectionId")
    val name = o.text("collectionName")
    if (id == 0L || name.isEmpty()) return null
    return Show(id.toString(), name, o.text("artistName"), o.some("artworkUrl600") ?: o.some("artworkUrl100"))
}

internal fun topFrom(o: JSONObject): List<Show> {
    fun JSONObject.label(k: String) = optJSONObject(k)?.text("label").orEmpty()
    val feed = o.optJSONObject("feed") ?: return emptyList()
    // Un seul résultat : pas de liste.
    val entries = feed.optJSONArray("entry")?.objects() ?: listOfNotNull(feed.optJSONObject("entry"))
    return entries.mapNotNull { e ->
        val id = e.optJSONObject("id")?.optJSONObject("attributes")?.text("im:id").orEmpty()
        val name = e.label("im:name")
        if (id.isEmpty() || name.isEmpty()) null
        else Show(id, name, e.label("im:artist"), e.optJSONArray("im:image").objects().lastOrNull()?.some("label")?.let(::large))
    }.distinctBy { it.id }
}

/** Apple met la taille dans le nom de l'image : « …/170x170bb.png » devient 600. */
private fun large(url: String): String {
    val file = url.substringAfterLast('/')
    return if ("bb." in file) "${url.substringBeforeLast('/')}/600x600bb.${file.substringAfterLast('.')}" else url
}

internal fun pageFrom(o: JSONObject): ShowPage? {
    val results = o.optJSONArray("results").objects()
    val show = (results.firstOrNull { it.text("kind") == "podcast" } ?: results.firstOrNull())?.let(::showFrom) ?: return null
    val episodes = results.filter { it.text("kind") == "podcast-episode" && it.text("episodeContentType").let { t -> t.isEmpty() || t == "audio" } }.mapNotNull { r ->
        val id = r.optLong("trackId")
        val url = r.some("episodeUrl")
        if (id == 0L || url == null) return@mapNotNull null
        Episode(
            Track(
                PODCAST + id, r.text("trackName"), show.name, album = show.name, albumId = SHOW + show.id,
                duration = r.optDouble("trackTimeMillis", 0.0).takeIf { it > 0 }?.div(1000), thumbnail = r.some("artworkUrl600") ?: show.image, url = url,
            ),
            r.text("releaseDate").take(10),
            (r.some("shortDescription") ?: r.text("description")).replace(Regex("\\s+"), " ").trim().take(300),
        )
    }
    return ShowPage(show, episodes.distinctBy { it.track.id }.sortedByDescending { it.date })
}

/** « 23 déc. 2026 » */
internal fun niceDate(iso: String): String {
    val months = listOf("janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.")
    val (y, m, d) = iso.split('-').mapNotNull { it.toIntOrNull() }.takeIf { it.size == 3 } ?: return ""
    return months.getOrNull(m - 1)?.let { "$d $it $y" }.orEmpty()
}

/** Tes radios et podcasts, partagés entre tes appareils par le journal, et où tu en es dans chaque épisode (ici). */
object OnAir {
    private const val MAX_PROGRESS = 300

    /** Pendant la lecture, les autres appareils sont prévenus à ce rythme (et à chaque pause). */
    private const val SHARE_EVERY = 120_000L
    private lateinit var prefs: SharedPreferences

    private val _stations = MutableStateFlow<List<Station>>(emptyList())
    val stations: StateFlow<List<Station>> = _stations.asStateFlow()

    private val _shows = MutableStateFlow<List<Show>>(emptyList())
    val shows: StateFlow<List<Show>> = _shows.asStateFlow()

    private val _progress = MutableStateFlow<Map<String, Progress>>(emptyMap())
    val progress: StateFlow<Map<String, Progress>> = _progress.asStateFlow()

    /** Épisodes avancés par un autre appareil, à rattraper par le lecteur s'il y est en pause. */
    private val _moved = MutableStateFlow<Set<String>>(emptySet())
    val moved: StateFlow<Set<String>> = _moved.asStateFlow()

    private var lastShared: Pair<String, Long>? = null

    fun init(context: Context) {
        prefs = context.getSharedPreferences("onair", Context.MODE_PRIVATE)
        _stations.value = saved("stations").mapNotNull(Station::from)
        _shows.value = saved("shows").mapNotNull(Show::from)
        _progress.value = saved("episodes").mapNotNull { o ->
            runCatching { Progress(trackFrom(o.getJSONObject("track")), o.getDouble("position"), o.getDouble("duration"), o.getLong("at"), if (o.has("sent")) o.getDouble("sent") else null) }.getOrNull()
        }.associateBy { it.track.id }
        // Au premier lancement avec les radios : ce que l'autre appareil a déjà envoyé est dans le journal.
        thread {
            if (!prefs.getBoolean("ready", false)) {
                runCatching { EventLog.apply(EventLog.onAirChoices()) }.onSuccess { prefs.edit().putBoolean("ready", true).apply() }
            }
            // Une fois : les épisodes envoyés par les autres appareils quand cette app ne les comprenait pas.
            if (!prefs.getBoolean("episodesShared", false)) {
                runCatching { EventLog.apply(EventLog.episodes()) }.onSuccess { prefs.edit().putBoolean("episodesShared", true).apply() }
            }
            // Ce qui n'est pas parti : épisodes d'avant le partage, ou app fermée brutalement.
            _progress.value.keys.forEach { share(it) }
        }
    }

    private fun saved(key: String) = runCatching { JSONArray(prefs.getString(key, "[]")) }.getOrNull().objects()
    private fun save(key: String, list: List<JSONObject>) = prefs.edit().putString(key, JSONArray(list).toString()).apply()

    fun keep(s: Station, on: Boolean) {
        receive(s, on)
        EventLog.onAir("station", s.toJson(), on)
    }

    fun follow(s: Show, on: Boolean) {
        receive(s, on)
        EventLog.onAir("show", s.toJson(), on)
    }

    @Synchronized
    fun receive(s: Station, on: Boolean) {
        _stations.value = (if (on) listOf(s) else emptyList()) + _stations.value.filter { it.id != s.id }
        save("stations", _stations.value.map { it.toJson() })
    }

    @Synchronized
    fun receive(s: Show, on: Boolean) {
        _shows.value = (if (on) listOf(s) else emptyList()) + _shows.value.filter { it.id != s.id }
        save("shows", _shows.value.map { it.toJson() })
    }

    /** Le cœur du lecteur : radio gardée, ou podcast de l'épisode suivi. */
    fun isLiked(t: Track, stations: List<Station> = this.stations.value, shows: List<Show> = this.shows.value): Boolean =
        if (t.isRadio) stations.any { it.track.id == t.id } else Show.of(t)?.let { s -> shows.any { it.id == s.id } } == true

    fun like(t: Track, on: Boolean) {
        Station.of(t)?.let { keep(it, on) }
        Show.of(t)?.let { follow(it, on) }
    }

    /** L'épisode [t] en est à [position] secondes. [settled] : pause ou changement, à partager tout de suite. */
    @Synchronized
    fun note(t: Track, position: Double, duration: Double, settled: Boolean) {
        if (!t.isPodcast || position < 5 || t.id in _moved.value) return
        val old = _progress.value[t.id]
        if (old == null || kotlin.math.abs(old.position - position) >= if (settled) 0.5 else 3.0) store(Progress(t, position, duration, System.currentTimeMillis(), old?.sent))
        val now = SystemClock.elapsedRealtime()
        if (settled || lastShared?.let { (id, at) -> id != t.id || now - at >= SHARE_EVERY } != false) {
            lastShared = t.id to now
            share(t.id, if (settled) 0.5 else 5.0)
        }
    }

    /** Un autre appareil joue l'épisode [t] et en est là maintenant : plus frais que le journal, qui ne le dit pas en continu. */
    @Synchronized
    fun live(t: Track, position: Double, duration: Double) {
        if (t.isPodcast && position > 0) store(Progress(t, position, duration, System.currentTimeMillis(), _progress.value[t.id]?.sent))
    }

    /** Envoie aux autres appareils où tu en es, s'ils ne le savent pas déjà à [least] secondes près. */
    @Synchronized
    private fun share(id: String, least: Double = 5.0) {
        val p = _progress.value[id] ?: return
        if (p.sent != null && kotlin.math.abs(p.sent - p.position) < least) return
        store(p.copy(sent = p.position))
        EventLog.episode(p)
    }

    /** Position venue d'un autre appareil : la plus récente gagne. */
    @Synchronized
    fun receive(p: Progress) {
        if (!p.track.isPodcast || (_progress.value[p.track.id]?.at ?: 0) >= p.at) return
        _moved.value += p.track.id
        store(p.copy(sent = p.position))
    }

    /** Vrai si un autre appareil a avancé dans cet épisode depuis le dernier appel. */
    @Synchronized
    fun takeMoved(id: String): Boolean = (id in _moved.value).also { if (it) _moved.value -= id }

    private fun store(p: Progress) {
        var all = _progress.value + (p.track.id to p)
        if (all.size > MAX_PROGRESS) all = all - all.values.minBy { it.at }.track.id
        _progress.value = all
        save("episodes", all.values.map {
            JSONObject().put("track", it.track.toJson()).put("position", it.position).put("duration", it.duration).put("at", it.at).apply { it.sent?.let { s -> put("sent", s) } }
        })
    }

    /** Où reprendre un épisode : là où tu l'as laissé, ou au début s'il est fini. */
    fun resumeAt(id: String): Double = _progress.value[id]?.takeIf { !it.done }?.position ?: 0.0
}

/** Épisodes commencés, le plus récent d'abord. */
fun Map<String, Progress>.started(): List<Progress> = values.filter { !it.done }.sortedByDescending { it.at }.take(12)
