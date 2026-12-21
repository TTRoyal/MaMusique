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
                Artist(o.optString("id"), o.optString("name"), o.optString("image").takeIf { it.isNotBlank() })
            }
        }.filter { it.id.isNotBlank() }
    }

    fun contains(id: String) = all().any { it.id == id }

    fun set(artist: Artist, follow: Boolean) {
        val list = all().filter { it.id != artist.id } + if (follow) listOf(artist) else emptyList()
        val arr = JSONArray()
        list.forEach { a -> arr.put(JSONObject().put("id", a.id).put("name", a.name).put("image", a.image ?: "")) }
        prefs.edit().putString("artists", arr.toString()).apply()
    }
}
