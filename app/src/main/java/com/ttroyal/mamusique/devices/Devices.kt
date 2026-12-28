package com.ttroyal.mamusique.devices

import android.content.Context
import android.database.ContentObserver
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.widget.Toast
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ShuffleOrder
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.discord.DiscordStatus
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.isRadio
import com.ttroyal.mamusique.onair.isRadioId
import com.ttroyal.mamusique.party.PartyHost
import com.ttroyal.mamusique.party.PartyState
import com.ttroyal.mamusique.player.DjMixer
import com.ttroyal.mamusique.player.PlaybackMemory
import com.ttroyal.mamusique.player.Sleep
import com.ttroyal.mamusique.player.SleepTimer
import com.ttroyal.mamusique.player.choose
import com.ttroyal.mamusique.player.dropCutBefore
import com.ttroyal.mamusique.player.isAuto
import com.ttroyal.mamusique.player.isChosen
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
import kotlinx.coroutines.withTimeoutOrNull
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
    /** Titres lancés un par un : ils passent même si leur style est coupé. */
    val chosen: Set<String> = emptySet(),
    /** D'où vient la file (« Lecture depuis… »). */
    val source: String? = null,
    /** Playlist d'où vient la file, s'il y en a une. */
    val playlist: String? = null,
    /** Dernière fois que la lecture a été lancée là (ms depuis 1970) : le son sort du plus récent de tes appareils. */
    val used: Long = System.currentTimeMillis(),
    /** Minuteur de sommeil. */
    val sleep: Sleep? = null,
) {
    /** La playlist dont on joue un titre (pas la suite automatique). */
    val playingPlaylist: String? get() = playlist?.takeIf { track != null && track.id !in auto }

    val duration: Double get() = track?.duration ?: 0.0

    fun position(): Double {
        val p = position + if (playing) (SystemClock.elapsedRealtime() - at) / 1000.0 else 0.0
        return if (duration > 0) p.coerceAtMost(duration) else p
    }

    /** Ce que sera ce lecteur une fois la commande exécutée : montré, ou joué ici, sans attendre. */
    fun after(cmd: JSONObject): Playback {
        fun List<Track>.place(id: String) = withIndex().firstOrNull { (i, t) -> i > index && t.id == id }?.index
        val s = this
        return when (cmd.optString("action")) {
            "play" -> s.movedTo(position()).copy(playing = true)
            "pause" -> s.movedTo(position()).copy(playing = false)
            "seek" -> s.movedTo(cmd.optDouble("position", 0.0))
            "volume" -> s.copy(volume = cmd.optDouble("value", 1.0).toFloat())
            "shuffle" -> s.copy(shuffle = cmd.optBoolean("value"))
            "repeat" -> s.copy(repeat = repeatMode(cmd.optString("value")))
            "sleep" -> s.copy(sleep = Sleep.parse(cmd.optJSONObject("value"), 0, SystemClock.elapsedRealtime()))
            "next" -> s.at(if (index + 1 >= queue.size && repeat == Player.REPEAT_MODE_ALL) 0 else index + 1)
            "previous" -> if ((position() > 3 && track?.isRadio != true) || index == 0) s.movedTo(0.0) else s.at(index - 1)
            "take", "queue" -> parse(cmd.optJSONObject("state"), 0)?.copy(used = used) ?: s
            "party_remove" -> queue.place(cmd.optString("id"))?.let { s.without(it) } ?: s
            "party_move" -> {
                val from = queue.place(cmd.optString("id")) ?: return s
                val to = if (cmd.isNull("before")) null else queue.filterIndexed { i, _ -> i != from }.place(cmd.optString("before"))
                s.moved(from, to ?: (queue.size - 1))
            }
            else -> s
        }
    }

    /** Joue le titre [i] de la file. */
    fun at(i: Int) = queue.getOrNull(i)?.let { movedTo(0.0).copy(track = it, index = i, playing = true) } ?: this

    /** Le titre en cours a été lancé par toi, un par un. */
    fun choose() = copy(chosen = chosen + setOfNotNull(track?.id))

    fun without(i: Int) = copy(queue = queue.filterIndexed { n, _ -> n != i })

    /** Le titre à la place [from] passe à la place [to]. */
    fun moved(from: Int, to: Int): Playback {
        val rest = queue.toMutableList()
        val t = rest.removeAt(from)
        // Une suggestion remontée parmi les titres choisis en devient un.
        val stays = to > index + 1 && rest[to - 1].id in auto
        rest.add(to, t)
        return copy(queue = rest, auto = if (stays) auto else auto - t.id)
    }

    /** [soiree] : celle qui joue sur cet appareil (PartyHost.share). */
    fun toJson(soiree: JSONObject? = null): JSONObject {
        val from = (index - 50).coerceAtLeast(0)
        val lines = queue.drop(from).take(AROUND).map { t -> t.toJson().apply { if (t.id in auto) put("auto", true); if (t.id in chosen) put("chosen", true) } }.toMutableList()
        var index = index - from
        val max = MAX_BYTES - (soiree?.toString()?.toByteArray()?.size ?: 0).coerceAtMost(MAX_BYTES / 2)
        var size = lines.sumOf { it.toString().toByteArray().size + 1 }
        // Trop long : on retire d'abord la fin, puis les titres déjà passés.
        while (size > max && lines.size > 1) {
            val gone = if (lines.size > index + 1) lines.removeAt(lines.size - 1) else lines.removeAt(0).also { index-- }
            size -= gone.toString().toByteArray().size + 1
        }
        return JSONObject()
            .put("playing", playing)
            .put("position", position())
            .put("volume", volume.toDouble())
            .put("shuffle", shuffle)
            .put("repeat", repeatName(repeat))
            .putOpt("source", source)
            .putOpt("playlist", playlist)
            .put("used", used)
            // Une app d'avant ne le dit pas : le serveur la laisse alors seule à jouer.
            .put("multi", true)
            .put("track", track?.toJson() ?: JSONObject.NULL)
            .put("queue", JSONArray(lines))
            .put("index", index)
            .putOpt("party", soiree)
            .putOpt("sleep", sleep?.toJson(SystemClock.elapsedRealtime()))
    }

    fun movedTo(position: Double) = copy(position = position, at = SystemClock.elapsedRealtime())

    companion object {
        /** Titres publiés autour du titre en cours, et taille maximale (le serveur refuse 64 Ko). */
        private const val AROUND = 200
        private const val MAX_BYTES = 60_000

        /** Un appareil où rien n'a encore joué. */
        val EMPTY = Playback(
            playing = false, position = 0.0, at = 0, volume = 1f, shuffle = false, repeat = Player.REPEAT_MODE_OFF,
            track = null, queue = emptyList(), index = 0, auto = emptySet(), used = 0,
        )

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
                chosen = lines.filter { it.optBoolean("chosen") }.map { it.getString("id") }.toSet(),
                source = if (o.isNull("source")) null else o.optString("source").ifEmpty { null },
                playlist = if (o.isNull("playlist")) null else o.optString("playlist").ifEmpty { null },
                used = o.optLong("used"),
                sleep = Sleep.parse(o.optJSONObject("sleep"), ageMs, SystemClock.elapsedRealtime()),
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

data class Device(val id: String, val name: String, /** « pc », « android » ou « web ». */ val kind: String, val online: Boolean, val state: Playback?, /** La soirée qui joue sur cet appareil (PartyHost.share). */ val party: JSONObject? = null) {
    val playing get() = online && state?.playing == true

    /** Le son sort de lui, ou il tient la soirée. */
    val sounding get() = playing || (online && party != null)
}

/** Ce que fait une action du lecteur. */
enum class Act {
    /** Lancer un titre, ou appuyer sur lecture. */
    START,

    /** Titre suivant ou précédent. */
    SKIP,

    /** Pause, déplacement dans le titre, file, aléatoire, répétition. */
    ADJUST,
}

/**
 * LE choix de ce qui amène le son sur cet appareil quand la musique est sur un autre ; [playing] : elle
 * y joue. À garder identique dans pc/src/deck.rs et web/public/js/playback.js.
 */
fun comesHere(act: Act, playing: Boolean) = when (act) {
    Act.START -> true
    // En pause, changer de titre relance la lecture.
    Act.SKIP -> !playing
    Act.ADJUST -> false
}

/**
 * Lecture partagée : une seule musique pour tous tes appareils (même titre, même file, même endroit), et
 * le son sort d'un seul, le dernier où tu as lancé la lecture ([comesHere]). Publie ce qui joue ici, suit
 * ce qui joue ailleurs et exécute les commandes reçues. Routes : « Lecture partagée » dans
 * server/README.md. Même fonctionnement que pc/src/devices.rs et web/public/js/devices.js. Sans serveur,
 * la lecture d'ici ne change pas.
 * Tout se passe sur le thread principal, sauf le réseau.
 */
@OptIn(UnstableApi::class)
class Devices(private val context: Context, private val server: MaServer, private val party: PartyHost, private val loggedIn: () -> Boolean) {
    private val scope = MainScope()
    private val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private val _list = MutableStateFlow<List<Device>>(emptyList())
    val list: StateFlow<List<Device>> = _list.asStateFlow()

    /** L'autre appareil qui tient la musique, que montre et pilote le lecteur. null : celui-ci. */
    private val _shown = MutableStateFlow<Device?>(null)
    val shown: StateFlow<Device?> = _shown.asStateFlow()

    /** Le journal partagé (Sync) : où ce téléphone en est de ses envois, et de quoi rattraper les autres. */
    var sentTo: () -> Long = { 0 }
    var catchUp: (Long) -> Unit = {}
    fun republish() { changed.trySend(Unit) }

    private var player: ExoPlayer? = null
    private var mixer: DjMixer? = null
    private val memory = PlaybackMemory(context)
    private val prefs = context.getSharedPreferences("lecteur", Context.MODE_PRIVATE)
    private var used = prefs.getLong("used", 0)

    /** La lecture était lancée au dernier changement (même si le titre se charge ou attend le réseau). */
    private var wasWanted = false

    /** Une file vient d'arriver d'un autre appareil : sa provenance est dans PlaybackMemory. */
    private var loaded = false
    fun takeLoaded() = loaded.also { loaded = false }

    /** Commandes à envoyer, dans l'ordre. */
    private val outbox = Channel<JSONObject>(Channel.UNLIMITED)

    /** Commandes envoyées il y a peu : l'état d'avant ne doit pas revenir à l'écran. */
    private val hold = HashMap<String, Long>()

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
            // Lancé d'ici, de la notification, d'un casque ou d'Android Auto : le son sort d'ici.
            val started = player.playWhenReady && !wasWanted
            wasWanted = player.playWhenReady
            if (started) soundHere()
            refresh()
            changed.trySend(Unit)
        }
    }

    init {
        party.send = ::sendParty
        party.shown = { _shown.value?.party != null }
        party.othersOnline = { _list.value.any { it.online } }
        scope.launch {
            party.here.collect {
                refresh()
                changed.trySend(Unit)
            }
        }
        scope.launch { SleepTimer.state.collect { changed.trySend(Unit) } }
        scope.launch { DiscordStatus.shown.collect { changed.trySend(Unit) } }
        scope.launch {
            for (body in outbox) {
                try {
                    server.call("POST", "/v1/player/cmd", body)
                } catch (e: ServerException) {
                    hold.remove(body.optString("to"))
                    val name = _list.value.find { it.id == body.optString("to") }?.name ?: "L'appareil"
                    Toast.makeText(context, "$name n'a pas répondu. Réessaie dans un instant.", Toast.LENGTH_SHORT).show()
                }
            }
        }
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
        wasWanted = player.playWhenReady
        player.addListener(listener)
        refresh()
        changed.trySend(Unit)
    }

    fun detach() {
        player?.let { p ->
            p.removeListener(listener)
            // Tes autres appareils doivent savoir où la lecture s'est arrêtée.
            val last = here(p).copy(playing = false).toJson().put("gone", true).put("journal", sentTo())
            if (loggedIn()) scope.launch { runCatching { server.call("POST", "/v1/player", last) } }
        }
        player = null
        mixer = null
        refresh()
    }

    fun setForeground(on: Boolean) {
        // De retour dans l'app : ce que les autres appareils ont changé entre-temps.
        if (on && !foreground) catchUp(Long.MAX_VALUE)
        foreground = on
        refresh()
    }

    /** À la déconnexion. */
    fun clear() {
        rev = 0
        hold.clear()
        _list.value = emptyList()
        refresh()
    }

    /** Change de titre avec un fondu léger (voir DjMixer). */
    fun leave(go: () -> Unit) = mixer?.leave(go) ?: go()

    /** Le titre [i] de la file d'ici, touché par toi : il passe même si son style est coupé. */
    fun choose(i: Int) { player?.choose(i) }

    /** Avant « Précédent » ici : les titres coupés ne reviennent pas. */
    fun dropCutBefore() { player?.dropCutBefore() }

    private fun running(): Boolean {
        val p = player ?: return false
        return p.playWhenReady && (p.playbackState == Player.STATE_READY || p.playbackState == Player.STATE_BUFFERING)
    }

    private fun refresh() {
        val here = running()
        if (foreground || here || party.active) {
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
        // Le même code sur deux appareils : l'un vient de la reprendre à l'autre.
        val soiree = if (party.here.value.phase != PartyState.Phase.OFF) null
        else _list.value.filter { it.party != null }.maxWithOrNull(compareBy<Device>({ it.online }, { it.party?.optLong("hop") }))
        party.remote.value = soiree
        _shown.value = if (party.active || wanted()) null else {
            val empty = (player?.mediaItemCount ?: 0) == 0
            // La file d'une soirée dont l'hôte est éteint n'est pas ta musique : elle se reprend depuis sa page.
            _list.value.filter { if (it.party != null) it.online else it.state?.track != null }
                .maxWithOrNull(compareBy<Device>({ it.party != null }, { it.playing }, { it.state?.used ?: 0 }))
                // Même éteint, le dernier à avoir joué garde la musique : on la reprend de là.
                ?.takeIf { empty || it.sounding || (it.state?.used ?: 0) > used }
        }
    }

    /** La lecture est lancée ici, même si le titre se charge encore. */
    private fun wanted() = player?.let { it.playWhenReady && it.playbackState != Player.STATE_ENDED && it.mediaItemCount > 0 } == true

    /** La lecture est lancée ici : le son sort de ce téléphone, et les autres appareils se taisent. */
    fun soundHere() {
        // L'horloge d'un autre appareil peut avancer sur la nôtre.
        used = maxOf(System.currentTimeMillis(), (_list.value.maxOfOrNull { it.state?.used ?: 0 } ?: 0) + 1)
        prefs.edit().putLong("used", used).apply()
        if (party.active || _list.value.none { it.sounding && it.party != null }) hush()
        refresh()
    }

    /** `before` : relancé entre-temps, l'autre appareil garde le son. */
    private fun hush() = _list.value.filter { it.playing }.forEach { send(it, command("pause").put("before", used)) }

    /** Un seul appareil à la fois : si un autre joue aussi, le dernier lancé garde le son. Une soirée passe avant tout. */
    private fun onlyOne() {
        if (!wanted()) return
        val order = compareBy<Pair<Boolean, Long>>({ it.first }, { it.second })
        val mine = party.active to used
        if (_list.value.any { it.playing && order.compare((it.party != null) to (it.state?.used ?: 0), mine) > 0 }) player?.pause() else hush()
    }

    /* ---------- Piloter les autres ---------- */

    private fun command(action: String) = JSONObject().put("action", action)

    /** L'appareil à qui envoyer cette action ; null : elle se fait ici. */
    fun remote(act: Act): Device? = _shown.value?.takeIf {
        // Une soirée reste chez son hôte. Un appareil éteint ne reçoit rien.
        it.online && (it.party != null || !comesHere(act, it.playing))
    }

    /** Amène ici la musique d'un autre appareil, avant d'y toucher. */
    fun bring() {
        _shown.value?.state?.let(::load)
    }

    /** Commande du lecteur quand la musique est sur un autre appareil : à distance, ou en l'amenant ici. Faux si elle y est déjà. */
    fun act(act: Act, action: String, args: JSONObject.() -> Unit = {}): Boolean {
        val d = _shown.value ?: return false
        val cmd = command(action).apply(args)
        if (remote(act) != null) send(d, cmd) else load((d.state ?: Playback.EMPTY).after(cmd))
        return true
    }

    /** Change la file de l'appareil qui tient la musique ; faux si c'est celui-ci. */
    fun edit(change: (Playback) -> Playback): Boolean {
        val s = _shown.value?.let { it.state ?: Playback.EMPTY } ?: return false
        return act(Act.ADJUST, "queue") { put("state", change(s).toJson()) }
    }

    /**
     * Avant de relancer la lecture depuis la notification ou un casque : app fermée depuis un moment, ce
     * téléphone ne suit plus les autres. On relit où en est la musique, sans attendre longtemps.
     */
    val asleep get() = !awake.value
    suspend fun catchUpMusic() {
        if (loggedIn()) withTimeoutOrNull(2_000) {
            try { receive(server.call("GET", "/v1/player?rev=0")) } catch (_: ServerException) { /* la musique d'ici */ }
        }
    }

    /** Commande de la soirée, avec son effet attendu. */
    private fun sendParty(d: Device, cmd: JSONObject) {
        val info = d.party?.let { JSONObject(it.toString()) }
        when (cmd.optString("action")) {
            "party_control" -> info?.put("control", cmd.optBoolean("value"))
            "party_fill" -> info?.put("filling", true)
            "party_guest" -> info?.optJSONArray("people").objects().filter { it.optString("id") == cmd.optString("guest") }.forEach { g ->
                for (k in listOf("control", "blocked")) if (cmd.has(k)) g.put(k, cmd.getBoolean(k))
            }
        }
        _list.value = _list.value.map { if (it.id == d.id) it.copy(party = info) else it }
        send(d, cmd)
    }

    /** Envoie une commande et montre tout de suite son effet attendu. */
    private fun send(d: Device, cmd: JSONObject) {
        hold[d.id] = SystemClock.elapsedRealtime()
        _list.value = _list.value.map { if (it.id == d.id) it.copy(state = (it.state ?: Playback.EMPTY).after(cmd)) else it }
        refresh()
        outbox.trySend(JSONObject().put("to", d.id).put("cmd", cmd))
    }

    /** La musique passe sur ce téléphone, à l'endroit où elle en est. */
    private fun load(s: Playback) {
        val p = player ?: return
        if (s.queue.isEmpty()) return
        memory.source = s.source
        loaded = true
        // La place reçue est plus fraîche que celle du journal : OnAirPlayer.follow ne doit pas y revenir.
        s.track?.let { OnAir.takeMoved(it.id) }
        p.repeatMode = s.repeat
        p.shuffleModeEnabled = s.shuffle
        p.setMediaItems(s.queue.map { it.toMediaItem(auto = it.id in s.auto, playlist = s.playlist, chosen = it.id in s.chosen) }, s.index, (s.position() * 1000).toLong())
        // La file reçue est déjà dans l'ordre de lecture.
        if (s.shuffle) p.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(IntArray(s.queue.size) { it }, System.nanoTime()))
        p.prepare()
        p.playWhenReady = s.playing
        SleepTimer.set(s.sleep)
        soundHere()
    }

    /** File changée depuis un autre appareil : le titre en cours continue. */
    private fun replaceQueue(p: ExoPlayer, s: Playback) {
        val current = p.currentMediaItem ?: return
        // Une transition est lancée vers le titre suivant : il reste le suivant.
        val next = p.nextMediaItemIndex.takeIf { it != C.INDEX_UNSET && mixer?.nextCommitted == true }?.let(p::getMediaItemAt)
        // Le titre a pu changer entre-temps.
        val at = if (s.track?.id == current.mediaId) s.index else s.queue.indexOfFirst { it.id == current.mediaId }
        val items = s.queue.map { it.toMediaItem(auto = it.id in s.auto, playlist = s.playlist, chosen = it.id in s.chosen) }
        val before = if (at >= 0) items.take(at) else items.take(s.index)
        val after = (if (at >= 0) items.drop(at + 1) else items.drop(s.index)).toMutableList()
        if (next != null && after.firstOrNull()?.mediaId != next.mediaId) after.add(0, next)
        val i = p.currentMediaItemIndex
        if (i + 1 < p.mediaItemCount) p.removeMediaItems(i + 1, p.mediaItemCount)
        if (i > 0) p.removeMediaItems(0, i)
        p.addMediaItems(after)
        p.addMediaItems(0, before)
        if (p.shuffleModeEnabled) p.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(IntArray(p.mediaItemCount) { it }, System.nanoTime()))
    }

    /* ---------- Publier ce qui joue ici ---------- */

    private fun maxVolume() = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
    private fun volume() = audio.getStreamVolume(AudioManager.STREAM_MUSIC).toDouble() / maxVolume()

    private fun here(p: ExoPlayer): Playback {
        val order = p.playOrder()
        val items = order.map(p::getMediaItemAt)
        return Playback(
            playing = running(),
            position = p.currentPosition / 1000.0,
            at = SystemClock.elapsedRealtime(),
            volume = volume().toFloat(),
            shuffle = p.shuffleModeEnabled,
            repeat = p.repeatMode,
            track = p.currentMediaItem?.toTrack(),
            queue = items.map { it.toTrack() },
            index = order.indexOf(p.currentMediaItemIndex).coerceAtLeast(0),
            auto = items.filter { it.isAuto }.mapTo(HashSet()) { it.mediaId },
            chosen = items.filter { it.isChosen }.mapTo(HashSet()) { it.mediaId },
            playlist = items.firstNotNullOfOrNull { it.playlistId },
            source = memory.source.takeIf { !party.active },
            used = used,
            sleep = SleepTimer.state.value,
        )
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
                server.call("POST", "/v1/player", here(p).toJson(party.share()).put("journal", sentTo()).put("discord", DiscordStatus.shown.value))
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
                receive(r)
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
                _list.value = _list.value.map { it.copy(online = false) }
                refresh()
                delay(if (e.status == 403) REFUSED_MS else wait)
                wait = (wait * 2).coerceAtMost(60_000)
            }
        }
    }

    private suspend fun receive(r: JSONObject) {
        catchUp(r.optJSONArray("devices").objects().maxOfOrNull { it.optJSONObject("state")?.optLong("journal") ?: 0 } ?: 0)
        val fresh = r.optJSONArray("devices").objects().map { d ->
            val state = d.optJSONObject("state")
            val online = d.optBoolean("online") && state?.optBoolean("gone") != true
            val soiree = state?.optJSONObject("party")
            val id = d.optString("id")
            // L'état d'avant la dernière commande ne doit pas revenir à l'écran.
            hold[id]?.let { at ->
                val since = SystemClock.elapsedRealtime() - at
                if (since > HOLD_MS || d.optLong("age_ms") <= since) hold.remove(id)
            }
            Device(
                id = id,
                name = d.optString("name").ifEmpty { "Appareil" },
                kind = d.optString("kind"),
                online = online,
                // Un appareil éteint sans prévenir s'est arrêté : sa position n'avance plus.
                state = Playback.parse(state, if (online) d.optLong("age_ms") else 0)?.let { if (online) it else it.copy(playing = false, sleep = null) },
                party = soiree?.takeIf { online || alive(it) },
            )
        }
        // Lu après [alive], qui a pu attendre : une commande est peut-être partie entre-temps.
        _list.value = fresh.map { d -> if (d.id in hold) _list.value.find { it.id == d.id }?.copy(online = d.online) ?: d else d }
        for (d in _list.value) if (d.online) d.party?.let { party.releaseTo(it.optString("code"), it.optLong("hop")) }
        refresh()
        onlyOne()
        // La musique est partie sur un autre appareil : son minuteur aussi.
        if (_shown.value != null) SleepTimer.set(null)
    }

    /** Une soirée laissée par un appareil éteint existe-t-elle encore ? Il n'a pas pu dire qu'elle est finie. */
    private suspend fun alive(soiree: JSONObject): Boolean = try {
        server.send("GET", "/party/${soiree.optString("code")}")
        true
    } catch (e: ServerException) {
        e.status != 410
    }

    /** Commande d'un autre appareil. Elle n'amène le son ici que si elle y lance la lecture ([listener]). */
    private fun run(c: JSONObject) {
        val p = player ?: return
        val action = c.optString("action")
        if (action == "party_take") {
            _list.value.find { it.id == c.optString("from") }?.let { d ->
                if (d.party != null && d.state != null) {
                    party.adopt(d.party, d.state)
                    soundHere()
                }
            }
        } else if (action.startsWith("party_")) {
            party.run(action, c)
        }
        // La file d'une soirée ne se remplace pas par une autre.
        if ((action == "take" || action == "queue") && party.active) return
        when (action) {
            "play" -> {
                if (p.playbackState == Player.STATE_IDLE) p.prepare()
                p.play()
            }
            "pause" -> if (!c.has("before") || c.optLong("before") > used) p.pause()
            "next" -> leave { if (p.hasNextMediaItem()) p.seekToNextMediaItem() }
            "previous" -> leave { p.dropCutBefore(); if ((p.currentPosition > 3_000 && !isRadioId(p.currentMediaItem?.mediaId)) || !p.hasPreviousMediaItem()) p.seekTo(0) else p.seekToPreviousMediaItem() }
            "seek" -> if (!isRadioId(p.currentMediaItem?.mediaId)) p.seekTo((c.optDouble("position", 0.0).coerceAtLeast(0.0) * 1000).toLong())
            // Refusé par Android en mode Ne pas déranger : sans effet, tant pis.
            "volume" -> runCatching {
                audio.setStreamVolume(AudioManager.STREAM_MUSIC, (c.optDouble("value", 1.0).coerceIn(0.0, 1.0) * maxVolume()).roundToInt(), 0)
            }
            "shuffle" -> p.shuffleModeEnabled = c.optBoolean("value")
            "repeat" -> p.repeatMode = repeatMode(c.optString("value"))
            "sleep" -> SleepTimer.set(Sleep.parse(c.optJSONObject("value"), 0, SystemClock.elapsedRealtime()))
            "take" -> Playback.parse(c.optJSONObject("state"), 0)?.let(::load)
            "queue" -> Playback.parse(c.optJSONObject("state"), 0)?.let { replaceQueue(p, it) }
        }
        changed.trySend(Unit)
    }

    private companion object {
        /** Une commande met un moment à se voir : d'ici là, l'effet attendu reste affiché. */
        const val HOLD_MS = 4_000L

        /** Joignable encore un moment après une pause, app fermée. */
        const val LINGER_MS = 10 * 60_000L

        /** Serveur réservé à un autre compte : inutile d'insister. */
        const val REFUSED_MS = 10 * 60_000L
    }
}
