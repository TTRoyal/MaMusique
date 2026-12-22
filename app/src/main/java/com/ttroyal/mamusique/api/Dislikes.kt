package com.ttroyal.mamusique.api

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * Titres « Je n'aime pas » : SB'Music n'a pas de route pour ça, on les garde sur le téléphone.
 * Ils sont exclus de « Ton mix du jour » et des recommandations, mais restent visibles dans les
 * playlists et albums (même règle que sur PC).
 */
object Dislikes {
    private lateinit var prefs: SharedPreferences
    private val _ids = MutableStateFlow<Set<String>>(emptySet())
    val ids: StateFlow<Set<String>> = _ids

    fun init(context: Context) {
        prefs = context.getSharedPreferences("dislikes", Context.MODE_PRIVATE)
        _ids.value = prefs.getStringSet("ids", emptySet()).orEmpty().toSet()
    }

    fun contains(id: String) = id in _ids.value

    @Synchronized
    fun set(track: Track, disliked: Boolean) {
        val id = track.id
        com.ttroyal.mamusique.reco.EventLog.dislike(track, disliked)
        val next = if (disliked) _ids.value + id else _ids.value - id
        _ids.value = next
        if (::prefs.isInitialized) prefs.edit().putStringSet("ids", next).apply()
    }

    /** Choix faits sur l'autre appareil (déjà dans le journal). */
    @Synchronized
    fun receive(states: Map<String, Boolean>) {
        if (states.isEmpty()) return
        val next = _ids.value - states.filterValues { !it }.keys + states.filterValues { it }.keys
        _ids.value = next
        if (::prefs.isInitialized) prefs.edit().putStringSet("ids", next).apply()
    }

    fun filter(tracks: List<Track>): List<Track> = tracks.filter { it.id !in _ids.value }
}
