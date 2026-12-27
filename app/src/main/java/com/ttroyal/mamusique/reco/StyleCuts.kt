package com.ttroyal.mamusique.reco

import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.server.MaServer
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

/** Ce qui est coupé en ce moment ; vide quand rien ne l'est. */
data class Cuts(val styles: List<String> = emptyList()) {
    val isEmpty get() = styles.isEmpty()

    /** Le style coupé de ce titre, ou null s'il passe (style pas trouvé compris). */
    fun why(id: String): String? = if (isEmpty || isOnAirId(id)) null else StyleCuts.of(id)?.firstOrNull { it in styles }
}

/**
 * Styles coupés : leurs titres sont sautés jusqu'au prochain 5 h du matin, comme la pause des
 * recommandations. Mêmes règles que pc/src/reco/cuts.rs et web/public/js/cuts.js.
 */
object StyleCuts {
    /** Titres à venir dont on demande les styles d'avance. */
    const val AHEAD = 60

    /** Le serveur cherche un style inconnu en quelques secondes : on redemande ensuite. */
    private const val AGAIN_MS = 45_000L
    private const val TOGETHER_MS = 150L

    private val known = ConcurrentHashMap<String, List<String>>()
    private val asked = ConcurrentHashMap<String, Long>()

    private val _learned = MutableStateFlow(0)

    /** Change quand des styles arrivent du serveur. */
    val learned: StateFlow<Int> = _learned.asStateFlow()

    fun now() = if (SharedSettings.stylesCut) Cuts(SharedSettings.mutedStyles) else Cuts()

    internal fun of(id: String): List<String>? = known[id]

    /** Montre-t-on le style des titres ? Réglage partagé, suivi par Compose. */
    val shown: Boolean get() = SharedSettings.flag(SharedSettings.STYLE)
    fun show(value: Boolean) = SharedSettings.setFlag(SharedSettings.STYLE, value)

    /** Le style de ce titre, à montrer : le plus précis d'abord. Null s'il n'est pas trouvé. */
    fun style(id: String): String? = known[id]?.firstOrNull()

    private val waiting = ConcurrentHashMap<String, Track>()

    /**
     * Demande le style de ce titre jusqu'à ce que le serveur réponde : il met parfois un moment à le trouver.
     * Les titres affichés en même temps partent dans une seule demande, qui va au bout même si l'un d'eux disparaît.
     */
    suspend fun find(server: MaServer, track: Track) {
        while (!isOnAirId(track.id) && !known.containsKey(track.id)) {
            waiting[track.id] = track
            delay(TOGETHER_MS)
            val all = waiting.values.toList()
            all.forEach { waiting.remove(it.id) }
            withContext(NonCancellable) { learn(server, all) }
            if (!known.containsKey(track.id)) delay(AGAIN_MS + 1_000)
        }
    }

    fun toggle(style: String) {
        val list = SharedSettings.mutedStyles
        SharedSettings.setMutedStyles(if (style in list) list - style else list + style)
    }

    private fun toAsk(id: String) =
        !isOnAirId(id) && !known.containsKey(id) && asked[id].let { it == null || System.nanoTime() / 1_000_000 - it > AGAIN_MS }

    /** Y a-t-il des styles à demander pour ces titres ? */
    fun unknown(tracks: List<Track>) = tracks.any { toAsk(it.id) }

    /** Demande au serveur les styles pas encore connus de ces titres, et attend. Sans réponse, ils passent. */
    suspend fun learn(server: MaServer, tracks: List<Track>) {
        val ask = tracks.filter { toAsk(it.id) }.distinctBy { it.id }.take(1500)
        if (ask.isEmpty()) return
        val now = System.nanoTime() / 1_000_000
        ask.forEach { asked[it.id] = now }
        val body = JSONObject().put("tracks", JSONArray(ask.map { JSONObject().put("id", it.id).put("title", it.title).put("artist", it.artist) }))
        try {
            withTimeoutOrNull(15_000) { server.call("POST", "/v1/styles", body) }?.optJSONObject("tracks")?.let(::remember)
        } catch (_: IOException) {
            // Hors ligne ou pas encore connecté : ils passent.
        }
    }

    private fun remember(styles: JSONObject) {
        for (id in styles.keys()) styles.optJSONArray(id)?.let { a -> known[id] = List(a.length()) { a.getString(it) } }
        _learned.update { it + 1 }
    }

    /** Les styles à proposer : les plus écoutés et ceux déjà choisis, ou tous. */
    fun offer(all: List<String>, every: Boolean, picked: List<String>, few: Int): List<String> =
        (all + picked.filter { it !in all }).filterIndexed { i, s -> every || i < minOf(few, all.size) || s in picked }
}
