package com.ttroyal.mamusique.api

import android.content.Context
import android.content.SharedPreferences
import com.ttroyal.mamusique.server.MaServer
import org.json.JSONArray
import java.io.IOException

/** Styles du plus au moins écouté, donnés par le serveur ; la dernière réponse est gardée ici. */
object HeardStyles {
    private const val KEY = "names"
    private const val EVERY = "all"
    private const val EVERY_MS = 600_000L
    private var prefs: SharedPreferences? = null
    @Volatile private var askedAt = 0L

    fun init(context: Context) { prefs = context.getSharedPreferences("heard_styles", Context.MODE_PRIVATE) }

    fun names(): List<String> = read(KEY)

    /** Tous les styles connus, les plus écoutés devant. */
    fun all(): List<String> = read(EVERY)

    private fun read(key: String): List<String> = runCatching { JSONArray(prefs?.getString(key, null) ?: "[]").let { a -> List(a.length()) { a.getString(it) } } }.getOrDefault(emptyList())

    /** Les redemande, au plus toutes les dix minutes : l'ordre sert à la prochaine ouverture de la page. */
    suspend fun ask(server: MaServer) {
        val now = System.nanoTime() / 1_000_000
        if (askedAt != 0L && now - askedAt < EVERY_MS) return
        askedAt = now
        var ok = false
        try {
            val r = server.call("GET", "/v1/styles")
            val styles = r.optJSONArray("styles") ?: return
            prefs?.edit()?.putString(KEY, styles.toString())?.apply { r.optJSONArray("all")?.let { putString(EVERY, it.toString()) } }?.apply()
            ok = true
        } catch (e: IOException) {
            // Hors ligne ou pas encore connecté : l'ordre déjà connu reste.
        } finally {
            if (!ok) askedAt = 0 // page quittée avant la réponse comprise
        }
    }

    /** À la déconnexion. */
    fun forget() { prefs?.edit()?.clear()?.apply(); askedAt = 0 }
}
