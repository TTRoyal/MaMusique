package com.ttroyal.mamusique.api

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject

/**
 * Artistes suivis sans identifiant SB'Music (pages construites par le nom) : l'API ne
 * permet pas de les suivre, on les garde sur le téléphone. Ils apparaissent dans la
 * bibliothèque avec les artistes suivis côté SB'Music.
 */
object LocalFollows {
    private lateinit var prefs: SharedPreferences

    fun init(context: Context) {
        prefs = context.getSharedPreferences("local_follows", Context.MODE_PRIVATE)
    }

    fun all(): List<Artist> {
        if (!::prefs.isInitialized) return emptyList()
        val arr = runCatching { JSONArray(prefs.getString("artists", "[]")) }.getOrNull() ?: return emptyList()
        return (0 until arr.length()).mapNotNull { i ->
            arr.optJSONObject(i)?.let { o ->
                // Nettoie les anciens enregistrements (virgule ou « & » restés collés au nom).
                val rawId = o.optString("id")
                val id = if (ArtistNames.isByName(rawId)) ArtistNames.id(ArtistNames.nameOf(rawId)) else rawId
                Artist(id, ArtistNames.clean(o.optString("name")), o.optString("image").takeIf { it.isNotBlank() })
            }
        }.filter { it.id.isNotBlank() && it.id != ArtistNames.PREFIX }.distinctBy { it.id }
    }

    fun contains(id: String) = all().any { it.id == id }

    fun set(artist: Artist, follow: Boolean) {
        com.ttroyal.mamusique.reco.EventLog.follow(artist, follow)
        receive(artist, follow)
    }

    /** Choix fait sur l'autre appareil (déjà dans le journal), qui peut écrire le nom autrement. */
    @Synchronized
    fun receive(artist: Artist, follow: Boolean) {
        val (same, others) = all().partition { ArtistNames.same(it.name, artist.name) }
        val kept = artist.copy(image = artist.image ?: same.firstOrNull()?.image)
        val list = others + if (follow) listOf(kept) else emptyList()
        val arr = JSONArray()
        list.forEach { a -> arr.put(JSONObject().put("id", a.id).put("name", a.name).put("image", a.image ?: "")) }
        prefs.edit().putString("artists", arr.toString()).apply()
    }
}
