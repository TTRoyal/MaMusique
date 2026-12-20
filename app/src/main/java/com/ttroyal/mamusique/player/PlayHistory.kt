package com.ttroyal.mamusique.player

import android.content.Context
import com.ttroyal.mamusique.api.Track
import org.json.JSONArray
import org.json.JSONObject

/**
 * Historique d'écoute gardé sur le téléphone. L'API SB'Music ne note pas toujours les titres
 * joués via /streams dans /me/player/recently-played : on complète avec cet historique local.
 */
object PlayHistory {
    private const val MAX = 200
    private var prefs: android.content.SharedPreferences? = null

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
    }

    fun clear() { prefs?.edit()?.clear()?.apply() }
}
