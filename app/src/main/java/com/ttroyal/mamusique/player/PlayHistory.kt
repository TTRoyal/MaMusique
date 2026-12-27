package com.ttroyal.mamusique.player

import android.content.Context
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.reco.Listen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Historique d'écoute gardé sur le téléphone. L'API SB'Music ne note pas toujours les titres
 * joués via /streams dans /me/player/recently-played : on complète avec cet historique local.
 */
object PlayHistory {
    private const val MAX = 200
    private const val SHOWN = 100
    private var prefs: android.content.SharedPreferences? = null

    private val _version = MutableStateFlow(0)

    /** Change dès qu'un titre démarre ici ou que des écoutes d'un autre appareil arrivent. */
    val version: StateFlow<Int> = _version

    fun changed() = _version.update { it + 1 }

    /**
     * « Récemment écoutés » : ce qui a démarré ici, réuni avec les écoutes du journal, qui contient
     * aussi celles des autres appareils. Mêmes règles sur PC (player/history.rs) et sur le web.
     */
    suspend fun recent(): List<Track> = withContext(Dispatchers.IO) {
        merge(load(), runCatching { EventLog.read().listens }.getOrDefault(emptyList()))
    }

    // Le journal note la fin de l'écoute : on revient à son début.
    internal fun merge(started: List<Pair<Track, Long>>, listens: List<Listen>): List<Track> =
        (started + listens.map { it.track to it.at - (it.played * 1000).toLong() })
            .sortedByDescending { it.second }.map { it.first }
            .filter { it.id.isNotEmpty() }.distinctBy { it.id }.take(SHOWN)

    fun init(context: Context) {
        prefs = context.applicationContext.getSharedPreferences("history", Context.MODE_PRIVATE)
    }

    /** Titres du plus récent au plus ancien, avec l'heure d'écoute (ms). */
    @Synchronized
    fun load(): List<Pair<Track, Long>> = runCatching {
        val arr = JSONArray(prefs?.getString("items", null) ?: return emptyList())
        (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            Track(
                id = o.getString("id"),
                title = o.optString("title"),
                artist = o.optString("artist"),
                artistId = o.optString("artistId").ifEmpty { null },
                album = o.optString("album").ifEmpty { null },
                albumId = o.optString("albumId").ifEmpty { null },
                duration = if (o.has("duration")) o.getDouble("duration") else null,
                thumbnail = o.optString("thumbnail").ifEmpty { null },
            ) to o.optLong("at")
        }
    }.getOrDefault(emptyList())

    @Synchronized
    fun record(t: Track) {
        if (t.id.isEmpty()) return
        val list = load()
        if (list.firstOrNull()?.first?.id == t.id) return
        val next = (listOf(t to System.currentTimeMillis()) + list).take(MAX)
        val arr = JSONArray()
        next.forEach { (tr, at) ->
            arr.put(JSONObject().apply {
                put("id", tr.id); put("title", tr.title); put("artist", tr.artist); put("at", at)
                tr.artistId?.let { put("artistId", it) }
                tr.album?.let { put("album", it) }
                tr.albumId?.let { put("albumId", it) }
                tr.duration?.let { put("duration", it) }
                tr.thumbnail?.let { put("thumbnail", it) }
            })
        }
        prefs?.edit()?.putString("items", arr.toString())?.apply()
        changed()
    }

    /** Oublie que ce titre a démarré ici. */
    @Synchronized
    fun remove(id: String) {
        val arr = JSONArray(prefs?.getString("items", null) ?: return)
        val kept = JSONArray()
        for (i in 0 until arr.length()) arr.getJSONObject(i).let { if (it.optString("id") != id) kept.put(it) }
        prefs?.edit()?.putString("items", kept.toString())?.apply()
        changed()
    }

    fun clear() { prefs?.edit()?.clear()?.apply() }
}
