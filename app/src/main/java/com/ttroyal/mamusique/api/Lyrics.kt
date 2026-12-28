package com.ttroyal.mamusique.api

import com.ttroyal.mamusique.MaMusiqueApp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Request
import java.io.IOException
import java.text.Normalizer
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.abs

data class LyricLine(val atMs: Long, val text: String)

sealed interface Lyrics {
    /** Lignes datées ; une ligne vide est un passage sans voix. */
    data class Synced(val lines: List<LyricLine>) : Lyrics
    data class Plain(val lines: List<String>) : Lyrics
    data object Instrumental : Lyrics
    data object NotFound : Lyrics
}

/**
 * Paroles. SB'Music n'en donne pas : elles viennent de LRCLIB (base libre, sans compte ni clé).
 * Mêmes règles que sur PC (pc/src/api/lyrics.rs).
 */
object LyricsApi {
    private const val BASE = "https://lrclib.net/api/search"

    /** Au-delà de cet écart de durée (s), c'est une autre version : ses temps ne tomberaient pas juste. */
    private const val SYNC_GAP = 3.0

    private val cache = ConcurrentHashMap<String, Lyrics>()

    /** Lance une exception si le réseau ou le service est en panne (différent d'« introuvable »). */
    suspend fun of(t: Track): Lyrics = cache[t.id] ?: withContext(Dispatchers.IO) { fetch(t) }.also {
        if (cache.size >= 50) cache.clear()
        cache[t.id] = it
    }

    private fun fetch(t: Track): Lyrics {
        val title = cleanTitle(t.title)
        val artist = ArtistNames.split(t.artist).first()
        var best: Lyrics = Lyrics.NotFound
        for (params in listOf(listOf("track_name" to title, "artist_name" to artist), listOf("q" to "$title $artist"))) {
            val found = try {
                pick(search(params), t)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // Le premier essai a déjà donné quelque chose : on le garde.
                if (best != Lyrics.NotFound) break
                throw e
            }
            if (rank(found) > rank(best)) best = found
            if (best is Lyrics.Synced) break
        }
        return best
    }

    private fun search(params: List<Pair<String, String>>): List<JsonObject> {
        val url = BASE.toHttpUrl().newBuilder().apply { params.forEach { (k, v) -> addQueryParameter(k, v) } }.build()
        val req = Request.Builder().url(url).header("User-Agent", "MaMusique").build()
        return MaMusiqueApp.instance.http.newCall(req).execute().use { res ->
            if (!res.isSuccessful) throw IOException("HTTP ${res.code}")
            (Json.parseToJsonElement(res.body.string()) as? JsonArray).orEmpty().filterIsInstance<JsonObject>()
        }
    }

    private fun rank(l: Lyrics) = when (l) {
        Lyrics.NotFound -> 0
        Lyrics.Instrumental -> 1
        is Lyrics.Plain -> 2
        is Lyrics.Synced -> 3
    }

    /** Meilleure réponse pour ce titre : même titre, même artiste, durée la plus proche. */
    private fun pick(list: List<JsonObject>, t: Track): Lyrics {
        fun JsonObject.s(k: String) = (this[k] as? JsonPrimitive)?.contentOrNull.orEmpty()
        val title = norm(cleanTitle(t.title))
        val artists = ArtistNames.split(t.artist).map(::norm).toSet()
        val ok = list
            .filter { norm(cleanTitle(it.s("trackName"))) == title }
            .filter { o -> ArtistNames.split(o.s("artistName")).any { norm(it) in artists } }
            .map { o ->
                val d = (o["duration"] as? JsonPrimitive)?.doubleOrNull
                (if (d != null && t.duration != null) abs(d - t.duration) else 0.0) to o
            }
            .sortedBy { it.first }
        for ((gap, o) in ok) {
            if (gap > SYNC_GAP) break
            parseLrc(o.s("syncedLyrics")).takeIf { it.isNotEmpty() }?.let { return Lyrics.Synced(it) }
        }
        for ((_, o) in ok) {
            val text = o.s("plainLyrics").ifBlank { parseLrc(o.s("syncedLyrics")).joinToString("\n") { it.text } }
            if (text.isNotBlank()) return Lyrics.Plain(text.trim().lines().map { it.trim() })
        }
        if (ok.any { (_, o) -> (o["instrumental"] as? JsonPrimitive)?.booleanOrNull == true }) return Lyrics.Instrumental
        return Lyrics.NotFound
    }

    private val TIME = Regex("""^\[(\d+):(\d+(?:\.\d+)?)\]\s*""")

    /** « [01:23.45] texte » ; plusieurs temps possibles sur une ligne. */
    private fun parseLrc(s: String): List<LyricLine> = s.lines().flatMap { line ->
        var rest = line.trim()
        val at = mutableListOf<Long>()
        while (true) {
            val m = TIME.find(rest) ?: break
            at += m.groupValues[1].toLong() * 60_000 + (m.groupValues[2].toDouble() * 1000).toLong()
            rest = rest.substring(m.range.last + 1)
        }
        at.map { LyricLine(it, rest.trim()) }
    }.sortedBy { it.atMs }

    private const val NOISE = """\b(feat|ft|featuring|official|officiel|video|audio|lyrics|remaster|remastered|clip)\b"""
    private val NOISY_PART = Regex("""\([^)]*$NOISE[^)]*\)|\[[^\]]*$NOISE[^\]]*\]""", RegexOption.IGNORE_CASE)
    private val NOISY_END = Regex(""" - (?:(?! - ).)*$NOISE.*$""", RegexOption.IGNORE_CASE)
    private val FEAT = Regex(""" (feat|ft)\.? .*$""", RegexOption.IGNORE_CASE)
    private val SPACES = Regex("""\s+""")

    /**
     * Retire ce qui ne change pas les paroles : « (feat. X) », « [Official Video] », « - Remastered 2011 ».
     * « Remix », « Live » ou « Acoustic » restent : ce sont d'autres versions.
     */
    internal fun cleanTitle(s: String): String =
        s.replace(NOISY_PART, "").replace(NOISY_END, "").replace(FEAT, "").replace(SPACES, " ").trim().ifEmpty { s.trim() }

    private val MARKS = Regex("""\p{M}+""")
    private val SIGNS = Regex("""[^\p{L}\p{N}]+""")

    /** Pour comparer : minuscules, sans accents ni ponctuation. */
    internal fun norm(s: String): String =
        Normalizer.normalize(s.lowercase(), Normalizer.Form.NFD).replace(MARKS, "").replace(SIGNS, "").ifEmpty { s.trim().lowercase() }
}
