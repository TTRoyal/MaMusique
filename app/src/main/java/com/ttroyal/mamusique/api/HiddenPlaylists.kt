package com.ttroyal.mamusique.api

import android.content.Context
import android.content.SharedPreferences

/**
 * La doc SB'Music n'a aucune route pour supprimer une playlist. Si toutes nos tentatives
 * échouent, la playlist est masquée dans l'app (et vidée), pour qu'elle disparaisse quand même.
 */
object HiddenPlaylists {
    private lateinit var prefs: SharedPreferences

    fun init(context: Context) {
        prefs = context.getSharedPreferences("hidden_playlists", Context.MODE_PRIVATE)
    }

    fun ids(): Set<String> = if (::prefs.isInitialized) prefs.getStringSet("ids", emptySet()).orEmpty() else emptySet()

    fun hide(id: String) {
        com.ttroyal.mamusique.reco.EventLog.hide(id)
        receive(id, true)
    }

    /** Choix fait sur l'autre appareil (déjà dans le journal). */
    @Synchronized
    fun receive(id: String, hidden: Boolean) {
        prefs.edit().putStringSet("ids", if (hidden) ids() + id else ids() - id).apply()
    }
}
