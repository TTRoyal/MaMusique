package com.ttroyal.mamusique.party

import android.annotation.SuppressLint
import android.content.Context
import android.os.PowerManager
import android.os.SystemClock
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.DjMixer
import com.ttroyal.mamusique.player.PlaybackMemory
import com.ttroyal.mamusique.player.addFromGuest
import com.ttroyal.mamusique.player.appendAuto
import com.ttroyal.mamusique.player.beginParty
import com.ttroyal.mamusique.player.endParty
import com.ttroyal.mamusique.player.moveInQueue
import com.ttroyal.mamusique.player.playOrder
import com.ttroyal.mamusique.player.removeFromQueue
import com.ttroyal.mamusique.player.removeUpcoming
import com.ttroyal.mamusique.player.toTrack
import com.ttroyal.mamusique.reco.Recommender
import com.ttroyal.mamusique.server.MaServer
import com.ttroyal.mamusique.server.ServerException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.abs

/** Un invité, tel que l'hôte le voit. [control] : peut mettre en pause et changer de titre ; [blocked] : retiré ; [waiting] : titres en attente. */
data class Person(val id: String, val name: String, val control: Boolean, val blocked: Boolean, val waiting: Int = 0)

/** Ce que l'interface affiche. */
data class PartyState(
    val phase: Phase = Phase.OFF,
    val url: String = "",
    val host: String = "",
    /** Début de la soirée (horloge SystemClock.elapsedRealtime). */
    val since: Long = 0,
    val guests: Int = 0,
    val people: List<Person> = emptyList(),
    /** Qui a ajouté les titres de la file : id du titre → prénom. */
    val addedBy: Map<String, String> = emptyMap(),
    /** Recherche de suggestions en cours (bouton « Remplir »). */
    val filling: Boolean = false,
    /** Les nouveaux invités peuvent mettre en pause et changer de titre ; le serveur applique ensuite le droit de chacun. */
    val control: Boolean = true,
    /** Pas de nouvelles du serveur depuis la dernière requête. */
    val offline: Boolean = false,
    val error: String? = null,
) {
    enum class Phase { OFF, STARTING, ON }
}

/**
 * Mode party, côté hôte : publie l'état du lecteur sur le serveur MaMusique et exécute les
 * commandes des invités (page web ouverte par QR code). Même fonctionnement que pc/src/party.rs.
 * Tout se passe sur le thread principal, sauf le réseau.
 */
class PartyHost(context: Context, private val api: SbApi, private val server: MaServer, private val reco: Recommender) {
    private class Session(val code: String, val token: String)
    private class Guest(val id: String, val name: String)

    private val prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val aside = PlaybackMemory(context, PlaybackMemory.PARTY)
    private val scope = MainScope()
    private val wakeLock = (context.getSystemService(Context.POWER_SERVICE) as PowerManager)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "mamusique:party").apply { setReferenceCounted(false) }

    private val _state = MutableStateFlow(PartyState(control = prefs.getBoolean("partyControl", true)))
    val state: StateFlow<PartyState> = _state.asStateFlow()

    /** L'écran Soirée est ouvert. */
    val screen = MutableStateFlow(false)

    /** Pendant une soirée, les écoutes ne comptent pas dans tes goûts. */
    val active get() = session != null

    private var player: ExoPlayer? = null
    private var mixer: DjMixer? = null
    private var session: Session? = null
    private var job: Job? = null
    private var host = ""

    /** Titres trouvés par les invités : ils n'envoient que l'id. */
    private val found = HashMap<String, Track>()

    /** Titres ajoutés, encore à jouer ou en cours. */
    private val added = HashMap<String, Guest>()

    /** Le service de lecture prête son lecteur ; sans lui, la soirée s'arrête. */
    fun attach(player: ExoPlayer, mixer: DjMixer?) {
        this.player = player
        this.mixer = mixer
    }

    fun detach() {
        stop()
        player = null
        mixer = null
    }

    fun setControl(on: Boolean) {
        prefs.edit().putBoolean("partyControl", on).apply()
        _state.update { it.copy(control = on) }
    }

    // Le verrou garde le téléphone joignable écran éteint, même en pause ; relâché à la fin.
    @SuppressLint("WakelockTimeout")
    fun start() {
        if (_state.value.phase != PartyState.Phase.OFF) return
        _state.update { it.copy(phase = PartyState.Phase.STARTING, error = null, offline = false, guests = 0, people = emptyList(), addedBy = emptyMap(), filling = false) }
        job = scope.launch {
            try {
                host = runCatching { api.me().name }.getOrDefault("")
                val r = server.call("POST", "/party", JSONObject())
                val s = Session(r.getString("code"), r.getString("token"))
                found.clear()
                added.clear()
                player?.let { it.beginParty(aside, it.running()) }
                session = s
                wakeLock.acquire(MAX_MS)
                _state.update { it.copy(phase = PartyState.Phase.ON, url = MaServer.BASE + r.getString("path"), host = host, since = SystemClock.elapsedRealtime()) }
                launch { publish(s) }
                listen(s)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(phase = PartyState.Phase.OFF, error = (e as? ServerException)?.message ?: "Impossible de lancer la soirée.") }
            }
        }
    }

    /** Termine la soirée : le lien des invités cesse de marcher. */
    fun stop() {
        val s = close(null) ?: return
        scope.launch {
            repeat(3) {
                try {
                    server.send("DELETE", "/party/${s.code}", s.token)
                    return@launch
                } catch (e: ServerException) {
                    if (e.status != 0) return@launch
                    delay(2_000)
                }
            }
        }
    }

    private fun close(error: String?): Session? {
        val s = session
        if (s != null) player?.let { it.endParty(aside, it.running()) }
        session = null
        job?.cancel()
        job = null
        if (wakeLock.isHeld) wakeLock.release()
        _state.update { it.copy(phase = PartyState.Phase.OFF, error = error, url = "", guests = 0, people = emptyList(), addedBy = emptyMap(), filling = false) }
        return s
    }

    /** Requête de la soirée ; null si elle a échoué (réseau : on réessaiera ; soirée finie : on ferme). */
    private suspend fun request(s: Session, method: String, path: String, body: JSONObject? = null): JSONObject? = try {
        server.send(method, "/party/${s.code}$path", s.token, body).also { _state.update { it.copy(offline = false) } }
    } catch (e: ServerException) {
        if (session === s) {
            if (e.status == 401 || e.status == 410) close("La soirée s'est terminée côté serveur. Tu peux en relancer une.")
            else _state.update { it.copy(offline = true) }
        }
        null
    }

    /* ---------- L'hôte gère ses invités et la file ---------- */

    /** Titres en attente et prénoms, d'après [added]. */
    private fun refresh() {
        val current = player?.currentMediaItem?.mediaId
        val waiting = added.filterKeys { it != current }.values.groupingBy { it.id }.eachCount()
        _state.update { s -> s.copy(addedBy = added.mapValues { it.value.name }, people = s.people.map { it.copy(waiting = waiting[it.id] ?: 0) }) }
    }

    /** Change les droits d'un invité, le retire de la soirée (avec ses titres en attente) ou le reprend. */
    fun setGuest(id: String, control: Boolean? = null, blocked: Boolean? = null) {
        val s = session ?: return
        _state.update { st ->
            st.copy(people = st.people.map { if (it.id == id) it.copy(control = control ?: it.control, blocked = blocked ?: it.blocked) else it })
        }
        if (blocked == true) player?.removeUpcoming(added.filterValues { it.id == id }.keys.toSet(), mixer?.nextCommitted == true)
        refresh()
        scope.launch {
            try {
                server.send("POST", "/party/${s.code}/guest", s.token, JSONObject().put("guest", id).putOpt("control", control).putOpt("blocked", blocked))
            } catch (e: ServerException) {
                if (session === s) _state.update { it.copy(error = "Le changement n'est pas passé : ${e.message}") }
            }
        }
    }

    /** Déplace un titre de la file (places dans l'ordre de lecture) ; faux s'il ne peut plus bouger. */
    fun move(from: Int, to: Int, id: String) = player?.moveInQueue(from, to, id, mixer?.nextCommitted == true) == true

    fun remove(at: Int, id: String) = player?.removeFromQueue(at, id, mixer?.nextCommitted == true) == true

    /** « Remplir » : ajoute des suggestions de ton compte en fin de file. */
    fun fill() {
        val s = session ?: return
        if (_state.value.filling) return
        _state.update { it.copy(filling = true, error = null) }
        scope.launch {
            val tracks = try {
                suggestions()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                emptyList()
            }
            if (session !== s) return@launch
            if (tracks.isNotEmpty()) player?.appendAuto(tracks)
            _state.update { it.copy(filling = false, error = if (tracks.isEmpty()) "Pas de suggestions pour l'instant, réessaie dans un moment." else it.error) }
        }
    }

    /** Les titres du mix du jour pas encore passés dans la soirée, puis d'autres dans le même esprit. */
    private suspend fun suggestions(): List<Track> {
        fun known() = player?.let { p -> (0 until p.mediaItemCount).map { p.getMediaItemAt(it).toTrack() } }.orEmpty()
        val queue = known()
        val seen = queue.mapTo(HashSet()) { it.id }
        val out = reco.mix().tracks.filterTo(ArrayList()) { seen.add(it.id) }
        if (out.size < FILL) out += reco.next(queue + out, seen)
        // Un invité a pu ajouter un de ces titres entre-temps.
        val now = known().mapTo(HashSet()) { it.id }
        return out.take(FILL).filter { it.id !in now }
    }

    /* ---------- État envoyé aux invités ---------- */

    private fun ExoPlayer.running() =
        mixer?.handingOff == true || (playWhenReady && (playbackState == Player.STATE_READY || playbackState == Player.STATE_BUFFERING))

    private fun json(t: Track) = JSONObject().put("id", t.id).put("title", t.title).put("artist", t.artist)
        .putOpt("duration", t.duration).putOpt("cover", t.thumbnail)

    /** État du lecteur sans la position (qui avance toute seule chez les invités). */
    private fun snapshot(p: ExoPlayer): JSONObject {
        val order = p.playOrder()
        val next = order.drop(order.indexOf(p.currentMediaItemIndex) + 1).map { p.getMediaItemAt(it) }
        // Les titres d'invités déjà passés libèrent leur place.
        added.keys.retainAll((listOfNotNull(p.currentMediaItem) + next).map { it.mediaId }.toSet())
        refresh()
        fun line(t: Track) = json(t).putOpt("by", added[t.id]?.name).putOpt("guest", added[t.id]?.id)
        return JSONObject()
            .put("host", host)
            .put("control", true)
            .put("join_control", _state.value.control)
            .put("playing", p.running())
            .put("track", p.currentMediaItem?.let { line(it.toTrack()) } ?: JSONObject.NULL)
            .put("queue", JSONArray(next.take(30).map { line(it.toTrack()) }))
    }

    private suspend fun publish(s: Session) {
        val started = SystemClock.elapsedRealtime()
        var sent = ""
        var sentPosition = 0.0
        var sentAt = 0L
        while (session === s) {
            val now = SystemClock.elapsedRealtime()
            if (now - started > MAX_MS) return stop()
            val p = player ?: return stop()
            val body = snapshot(p)
            val state = body.toString()
            val position = p.currentPosition / 1000.0
            val expected = sentPosition + if (p.running()) (now - sentAt) / 1000.0 else 0.0
            if (state != sent || abs(position - expected) >= 1.5 || now - sentAt >= 20_000) {
                if (request(s, "POST", "/state", body.put("position", position)) != null) {
                    sent = state
                    sentPosition = position
                    sentAt = now
                } else {
                    delay(3_000)
                }
            }
            delay(300)
        }
    }

    /* ---------- Commandes des invités ---------- */

    private suspend fun CoroutineScope.listen(s: Session) {
        var after = 0L
        var peopleRev = 0L
        while (session === s) {
            val r = request(s, "GET", "/commands?after=$after&people=$peopleRev")
            if (r == null) {
                delay(3_000)
                continue
            }
            peopleRev = r.optLong("people_rev")
            val people = r.optJSONArray("people") ?: JSONArray()
            _state.update { st ->
                st.copy(
                    guests = r.optInt("guests"),
                    people = (0 until people.length()).map { i ->
                        val o = people.getJSONObject(i)
                        Person(o.getString("id"), o.optString("name").ifEmpty { "Invité" }, o.optBoolean("control", true), o.optBoolean("blocked"))
                    },
                )
            }
            refresh()
            val list = r.optJSONArray("commands") ?: continue
            for (i in 0 until list.length()) {
                val c = list.getJSONObject(i)
                val seq = c.getLong("seq")
                if (seq <= after) continue
                after = seq
                // Une recherche peut être lente : elle ne doit pas retarder un « pause ».
                launch {
                    val result = try {
                        run(c)
                    } catch (e: Refused) {
                        JSONObject().put("error", e.message)
                    }
                    runCatching { server.send("POST", "/party/${s.code}/reply", s.token, JSONObject().put("seq", seq).put("result", result)) }
                        .onFailure { if (it is CancellationException) throw it }
                }
            }
        }
    }

    /** Refus expliqué à l'invité. */
    private class Refused(message: String) : Exception(message)

    private suspend fun run(c: JSONObject): JSONObject {
        val p = player ?: throw Refused("La musique est arrêtée chez l'hôte.")
        when (val action = c.optString("action")) {
            "search" -> return search(c.optString("q"))
            "add" -> return add(p, c.optString("id"), Guest(c.optString("guest"), c.optString("name").ifEmpty { "un invité" }))
            else -> {
                when (action) {
                    "play" -> {
                        if (p.playbackState == Player.STATE_IDLE) p.prepare()
                        p.play()
                    }
                    "pause" -> p.pause()
                    "next" -> if (p.hasNextMediaItem()) p.seekToNextMediaItem() else throw Refused("Il n'y a pas de titre après celui-ci.")
                    "previous" -> if (p.currentPosition > 3_000 || !p.hasPreviousMediaItem()) p.seekTo(0) else p.seekToPreviousMediaItem()
                    else -> throw Refused("Commande inconnue.")
                }
            }
        }
        return JSONObject().put("ok", true)
    }

    private suspend fun search(q: String): JSONObject {
        val tracks = try {
            api.search(q).tracks.take(20)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            throw Refused("SB'Music ne répond pas, réessaie dans un instant.")
        }
        if (found.size > 2_000) found.clear()
        tracks.associateByTo(found) { it.id }
        return JSONObject().put("tracks", JSONArray(tracks.map(::json)))
    }

    private fun add(p: ExoPlayer, id: String, guest: Guest): JSONObject {
        val track = found[id] ?: throw Refused("Titre introuvable, refais ta recherche.")
        if (_state.value.people.any { it.id == guest.id && it.blocked }) throw Refused("L'hôte t'a retiré de la soirée.")
        if (id in added) throw Refused("Ce titre est déjà dans la file.")
        if (added.values.count { it.id == guest.id } >= PER_GUEST) {
            throw Refused("Tu as déjà $PER_GUEST titres en attente. Laisse passer les premiers !")
        }
        val place = p.addFromGuest(track, added.keys.toSet(), committed = mixer?.nextCommitted == true)
        added[id] = guest
        refresh()
        return JSONObject().put(
            "message",
            when (place) {
                0 -> "C'est parti !"
                1 -> "Ajouté, c'est le prochain titre"
                else -> "Ajouté, passe dans $place titres"
            },
        )
    }

    private companion object {
        /** Titres en attente par invité, pour que chacun ait sa place. */
        const val PER_GUEST = 10
        /** Titres ajoutés par « Remplir ». */
        const val FILL = 20
        const val MAX_MS = 12 * 3_600_000L
    }
}
