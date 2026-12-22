package com.ttroyal.mamusique.devices

import android.content.Context
import android.database.ContentObserver
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import androidx.annotation.OptIn
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ShuffleOrder
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.party.PartyHost
import com.ttroyal.mamusique.player.DjMixer
import com.ttroyal.mamusique.player.isAuto
import com.ttroyal.mamusique.player.playOrder
import com.ttroyal.mamusique.player.playlistId
import com.ttroyal.mamusique.player.toMediaItem
import com.ttroyal.mamusique.player.toTrack
import com.ttroyal.mamusique.reco.toJson
import com.ttroyal.mamusique.reco.trackFrom
import com.ttroyal.mamusique.server.MaServer
import com.ttroyal.mamusique.server.ServerException
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

/** Le lecteur d'un appareil, tel qu'il circule entre les apps. Temps en secondes. */
data class Playback(
    val playing: Boolean,
    private val position: Double,
    /** Moment (horloge du téléphone) où [position] était vraie. */
    private val at: Long,
    val volume: Float,
    val shuffle: Boolean,
    /** Player.REPEAT_MODE_OFF / ALL / ONE */
    val repeat: Int,
    val track: Track?,
    /** Dans l'ordre de lecture ; [index] y désigne le titre en cours. */
    val queue: List<Track>,
    val index: Int,
    val auto: Set<String>,
    /** Playlist d'où vient la file, s'il y en a une. */
    val playlist: String?,
) {
    val duration: Double get() = track?.duration ?: 0.0

    /** La playlist dont un titre joue là-bas (pas la suite automatique). */
    val playingPlaylist: String? get() = playlist?.takeIf { track != null && track.id !in auto }

    fun position(): Double {
        val p = position + if (playing) (SystemClock.elapsedRealtime() - at) / 1000.0 else 0.0
        return if (duration > 0) p.coerceAtMost(duration) else p
    }

    fun movedTo(position: Double) = copy(position = position, at = SystemClock.elapsedRealtime())

    companion object {
        fun parse(o: JSONObject?, ageMs: Long): Playback? {
            if (o == null) return null
            val lines = o.optJSONArray("queue").objects().filter { it.has("id") }
            val track = o.optJSONObject("track")?.takeIf { it.has("id") }?.let(::trackFrom)
            var queue = lines.map(::trackFrom)
            var index = o.optInt("index")
            // File absente ou décalée : au moins le titre en cours.
            if (track != null && queue.getOrNull(index)?.id != track.id) {
                index = queue.indexOfFirst { it.id == track.id }
                if (index < 0) {
                    queue = listOf(track)
                    index = 0
                }
            }
            return Playback(
                playing = o.optBoolean("playing"),
                position = o.optDouble("position", 0.0).coerceAtLeast(0.0),
                at = SystemClock.elapsedRealtime() - ageMs,
                volume = o.optDouble("volume", 1.0).toFloat().coerceIn(0f, 1f),
                shuffle = o.optBoolean("shuffle"),
                repeat = repeatMode(o.optString("repeat")),
                track = track,
                queue = queue,
                index = index,
                auto = lines.filter { it.optBoolean("auto") }.map { it.getString("id") }.toSet(),
                playlist = if (o.isNull("playlist")) null else o.optString("playlist").ifEmpty { null },
            )
        }
    }
}

private fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull(::optJSONObject)

private fun repeatMode(name: String) = when (name) {
    "all" -> Player.REPEAT_MODE_ALL
    "one" -> Player.REPEAT_MODE_ONE
    else -> Player.REPEAT_MODE_OFF
}

private fun repeatName(mode: Int) = when (mode) {
    Player.REPEAT_MODE_ALL -> "all"
    Player.REPEAT_MODE_ONE -> "one"
    else -> "off"
}

data class Device(val id: String, val name: String, val phone: Boolean, val online: Boolean, val state: Playback?) {
    val playing get() = online && state?.playing == true
}

/**
 * Lecture partagée entre tes appareils : publie ce qui joue ici, montre ce qui joue ailleurs, le
 * pilote et le reprend. Routes : « Lecture partagée » dans server/README.md. Même fonctionnement
 * que pc/src/devices.rs. Sans serveur, la lecture d'ici ne change pas.
 * Tout se passe sur le thread principal, sauf le réseau.
 */
@OptIn(UnstableApi::class)
class Devices(private val context: Context, private val server: MaServer, private val party: PartyHost, private val loggedIn: () -> Boolean) {
    private val scope = MainScope()
    private val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private val _list = MutableStateFlow<List<Device>>(emptyList())
    val list: StateFlow<List<Device>> = _list.asStateFlow()

    /** L'appareil à montrer dans le mini-lecteur, quand rien ne joue ici. */
    private val _followed = MutableStateFlow<Device?>(null)
    val followed: StateFlow<Device?> = _followed.asStateFlow()

    /** Pourquoi les autres appareils n'apparaissent pas, s'il y a une raison. */
    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    /** La feuille « Tes appareils » est ouverte. */
    val sheet = MutableStateFlow(false)

    private var player: ExoPlayer? = null
    private var mixer: DjMixer? = null
    private var follow: String? = null

    /** « Cet appareil » choisi pendant que celui-là jouait : on ne le remontre pas tout seul. */
    private var dismissed: String? = null

    /** À publier : un signal suffit pour plusieurs changements rapprochés. */
    private val changed = Channel<Unit>(Channel.CONFLATED)
    private var rev = 0L
    private var seen = 0L
    private var offline = false

    /* Réseau seulement app ouverte, en lecture, ou peu après : la batterie d'abord. */
    private val awake = MutableStateFlow(false)
    private var foreground = false
    private var sleep: Job? = null

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            refresh()
            changed.trySend(Unit)
        }
    }

    init {
        scope.launch {
            awake.collectLatest { on ->
                if (on) coroutineScope {
                    launch { publish() }
                    launch { listen() }
                }
            }
        }
        var last = volume()
        context.contentResolver.registerContentObserver(
            Settings.System.CONTENT_URI, true,
            object : ContentObserver(Handler(Looper.getMainLooper())) {
                override fun onChange(selfChange: Boolean) {
                    val v = volume()
                    if (v != last) {
                        last = v
                        changed.trySend(Unit)
                    }
                }
            },
        )
    }

    /** Le service de lecture prête son lecteur. */
    fun attach(player: ExoPlayer, mixer: DjMixer?) {
        this.player = player
        this.mixer = mixer
        player.addListener(listener)
        refresh()
        changed.trySend(Unit)
    }

    fun detach() {
        player?.removeListener(listener)
        player = null
        mixer = null
        refresh()
    }

    fun setForeground(on: Boolean) {
        foreground = on
        refresh()
    }

    /** À la déconnexion. */
    fun clear() {
        rev = 0
        follow = null
        _list.value = emptyList()
        _error.value = null
        refresh()
    }

    private fun running(): Boolean {
        val p = player ?: return false
        return mixer?.handingOff == true || (p.playWhenReady && (p.playbackState == Player.STATE_READY || p.playbackState == Player.STATE_BUFFERING))
    }

    private fun refresh() {
        val here = running()
        if (foreground || here) {
            sleep?.cancel()
            sleep = null
            awake.value = true
        } else if (awake.value && sleep == null) {
            sleep = scope.launch {
                delay(LINGER_MS)
                sleep = null
                awake.value = false
            }
        }
        val usable = _list.value.filter { it.online && it.state?.track != null }
        if (here || usable.none { it.id == dismissed && it.playing }) dismissed = null
        // Celui qui joue passe devant celui qu'on suivait, s'il est en pause.
        val next = if (here) null else usable.firstOrNull { it.playing && it.id != dismissed } ?: usable.firstOrNull { it.id == follow }
        follow = next?.id
        _followed.value = next
    }

    /** Montre cet appareil-là dans le mini-lecteur (null : celui-ci). */
    fun follow(id: String?) {
        dismissed = if (id == null) follow else null
        follow = id
        refresh()
    }

    /* ---------- Piloter les autres ---------- */

    private fun command(action: String) = JSONObject().put("action", action)
    fun play(d: Device, on: Boolean) = send(d, command(if (on) "play" else "pause")) { it.movedTo(it.position()).copy(playing = on) }
    fun next(d: Device) = send(d, command("next"))
    fun previous(d: Device) = send(d, command("previous"))
    fun seek(d: Device, seconds: Double) = send(d, command("seek").put("position", seconds)) { it.movedTo(seconds) }
    fun volume(d: Device, v: Float) = send(d, command("volume").put("value", v.toDouble())) { it.copy(volume = v) }

    /** « Écouter ici » : reprend la lecture de l'autre appareil, que le serveur met alors en pause. */
    fun take(d: Device) {
        d.state?.let(::load)
    }

    /** « Envoyer » : l'autre appareil reprend la lecture d'ici. */
    fun give(d: Device) {
        val p = player ?: return
        send(d, command("take").put("state", snapshot(p)))
    }

    /** Envoie une commande et montre tout de suite son effet attendu. */
    private fun send(d: Device, cmd: JSONObject, effect: (Playback) -> Playback = { it }) {
        _list.value = _list.value.map { if (it.id == d.id) it.copy(state = it.state?.let(effect)) else it }
        refresh()
        scope.launch {
            try {
                server.call("POST", "/v1/player/cmd", JSONObject().put("to", d.id).put("cmd", cmd))
            } catch (e: ServerException) {
                _error.value = "L'appareil n'a pas répondu. Réessaie dans un instant."
            }
        }
    }

    private fun load(s: Playback) {
        val p = player ?: return
        if (s.queue.isEmpty()) return
        p.repeatMode = s.repeat
        p.shuffleModeEnabled = s.shuffle
        p.setMediaItems(s.queue.map { it.toMediaItem(auto = it.id in s.auto, playlist = s.playlist) }, s.index, (s.position() * 1000).toLong())
        // La file reçue est déjà dans l'ordre de lecture.
        if (s.shuffle) p.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(IntArray(s.queue.size) { it }, System.nanoTime()))
        p.prepare()
        p.play()
    }

    /* ---------- Publier ce qui joue ici ---------- */

    private fun maxVolume() = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
    private fun volume() = audio.getStreamVolume(AudioManager.STREAM_MUSIC).toDouble() / maxVolume()

    private fun snapshot(p: ExoPlayer): JSONObject {
        val order = p.playOrder()
        val pos = order.indexOf(p.currentMediaItemIndex).coerceAtLeast(0)
        val from = (pos - 50).coerceAtLeast(0)
        val lines = order.drop(from).take(AROUND).map { i ->
            val item = p.getMediaItemAt(i)
            item.toTrack().toJson().apply { if (item.isAuto) put("auto", true) }
        }.toMutableList()
        var index = pos - from
        var size = lines.sumOf { it.toString().toByteArray().size + 1 }
        // Trop long : on retire d'abord la fin, puis les titres déjà passés.
        while (size > MAX_BYTES && lines.size > 1) {
            val gone = if (lines.size > index + 1) lines.removeAt(lines.size - 1) else lines.removeAt(0).also { index-- }
            size -= gone.toString().toByteArray().size + 1
        }
        return JSONObject()
            .put("playing", running())
            .put("position", p.currentPosition / 1000.0)
            .put("volume", volume())
            .put("shuffle", p.shuffleModeEnabled)
            .put("repeat", repeatName(p.repeatMode))
            .put("track", p.currentMediaItem?.toTrack()?.toJson() ?: JSONObject.NULL)
            .put("queue", JSONArray(lines))
            .put("index", index)
            .put("playlist", order.firstNotNullOfOrNull { p.getMediaItemAt(it).playlistId } ?: JSONObject.NULL)
    }

    private suspend fun publish() {
        changed.trySend(Unit)
        while (true) {
            changed.receive()
            // Un changement de titre fait plusieurs événements : on attend le dernier.
            delay(250)
            changed.tryReceive()
            val p = player ?: continue
            if (!loggedIn()) continue
            try {
                server.call("POST", "/v1/player", snapshot(p))
            } catch (e: ServerException) {
                delay(if (e.status == 403) REFUSED_MS else 5_000)
                changed.trySend(Unit)
            }
        }
    }

    /* ---------- Écouter les autres ---------- */

    private suspend fun listen() {
        var wait = 3_000L
        while (true) {
            if (!loggedIn()) {
                delay(2_000)
                continue
            }
            try {
                val r = server.call("GET", "/v1/player?rev=$rev")
                wait = 3_000
                rev = r.optLong("rev")
                _error.value = null
                _list.value = r.optJSONArray("devices").objects().map { d ->
                    Device(
                        id = d.optString("id"),
                        name = d.optString("name").ifEmpty { "Appareil" },
                        phone = d.optString("kind") == "android",
                        online = d.optBoolean("online"),
                        state = Playback.parse(d.optJSONObject("state"), d.optLong("age_ms")),
                    )
                }
                refresh()
                // Le serveur a pu redémarrer entre-temps, et oublier ce qui joue ici.
                if (offline) changed.trySend(Unit)
                offline = false
                for (c in r.optJSONArray("commands").objects()) {
                    val seq = c.optLong("seq")
                    if (seq <= seen) continue
                    seen = seq
                    c.optJSONObject("cmd")?.let(::run)
                }
            } catch (e: ServerException) {
                offline = true
                _error.value = e.message
                _list.value = _list.value.map { it.copy(online = false) }
                refresh()
                delay(if (e.status == 403) REFUSED_MS else wait)
                wait = (wait * 2).coerceAtMost(60_000)
            }
        }
    }

    private fun run(c: JSONObject) {
        val p = player ?: return
        // Pendant une soirée, l'hôte garde la main sur son lecteur.
        if (party.active) return
        when (c.optString("action")) {
            "play" -> {
                if (p.playbackState == Player.STATE_IDLE) p.prepare()
                p.play()
            }
            "pause" -> p.pause()
            "next" -> if (p.hasNextMediaItem()) p.seekToNextMediaItem()
            "previous" -> if (p.currentPosition > 3_000 || !p.hasPreviousMediaItem()) p.seekTo(0) else p.seekToPreviousMediaItem()
            "seek" -> p.seekTo((c.optDouble("position", 0.0).coerceAtLeast(0.0) * 1000).toLong())
            // Refusé par Android en mode Ne pas déranger : sans effet, tant pis.
            "volume" -> runCatching {
                audio.setStreamVolume(AudioManager.STREAM_MUSIC, (c.optDouble("value", 1.0).coerceIn(0.0, 1.0) * maxVolume()).roundToInt(), 0)
            }
            "shuffle" -> p.shuffleModeEnabled = c.optBoolean("value")
            "repeat" -> p.repeatMode = repeatMode(c.optString("value"))
            "take" -> Playback.parse(c.optJSONObject("state"), 0)?.let(::load)
        }
        changed.trySend(Unit)
    }

    private companion object {
        /** Titres publiés autour du titre en cours, et taille maximale (le serveur refuse 64 Ko). */
        const val AROUND = 200
        const val MAX_BYTES = 60_000

        /** Joignable encore un moment après une pause, app fermée. */
        const val LINGER_MS = 10 * 60_000L

        /** Serveur réservé à un autre compte : inutile d'insister. */
        const val REFUSED_MS = 10 * 60_000L
    }
}
