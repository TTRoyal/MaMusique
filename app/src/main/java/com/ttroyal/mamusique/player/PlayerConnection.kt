package com.ttroyal.mamusique.player

import android.content.ComponentName
import android.content.Context
import android.os.SystemClock
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.devices.Act
import com.ttroyal.mamusique.devices.Playback
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.onair.isRadio
import com.ttroyal.mamusique.onair.isRadioId
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.guava.await
import kotlinx.coroutines.launch

data class PlayerUiState(
    val queue: List<Track> = emptyList(),
    val index: Int = -1,
    val isPlaying: Boolean = false,
    val isBuffering: Boolean = false,
    val error: String? = null,
    val hasNext: Boolean = false,
    val shuffle: Boolean = false,
    /** Player.REPEAT_MODE_OFF / ALL / ONE */
    val repeatMode: Int = Player.REPEAT_MODE_OFF,
    /** Index du titre suivant (tient compte de l'aléatoire), -1 s'il n'y en a pas. */
    val nextIndex: Int = -1,
    /** D'où vient la lecture (« l'album X »), affiché en haut du lecteur. */
    val source: String? = null,
    /** Index des titres dans l'ordre où ils sont joués (aléatoire compris). */
    val order: List<Int> = emptyList(),
    /** Index des titres ajoutés par la suite automatique ou par « Remplir ». */
    val auto: Set<Int> = emptySet(),
    /** Index des titres lancés un par un : ils passent même si leur style est coupé. */
    val chosen: Set<Int> = emptySet(),
    /** La playlist dont on joue un titre ; plus aucune une fois dans la suite automatique. */
    val playlist: String? = null,
    /** Minuteur de sommeil. */
    val sleep: Sleep? = null,
) {
    val current: Track? get() = queue.getOrNull(index)
    val next: Track? get() = queue.getOrNull(nextIndex)
}

/**
 * Côté interface : se connecte au [PlaybackService] via un MediaController et expose
 * l'état du lecteur sous forme de StateFlow pour Compose. La musique est la même sur tous tes
 * appareils : si elle est sur un autre, montre et pilote son lecteur (voir Devices), comme pc/src/deck.rs.
 */
class PlayerConnection(context: Context) {
    private val scope = MainScope()
    private val memory = PlaybackMemory(context)
    private var controller: MediaController? = null
    private var pending: (MediaController.() -> Unit)? = null

    /** La file de lecture garde nos objets Track (le controller ne connaît que des MediaItem). */
    private var tracks: List<Track> = emptyList()

    private val devices get() = MaMusiqueApp.instance.devices
    private val party get() = MaMusiqueApp.instance.party

    /** Le lecteur d'ici seulement. */
    private val _state = MutableStateFlow(PlayerUiState())

    /** Le lecteur montré : celui d'ici, ou celui de l'appareil qui tient la musique. */
    val state: StateFlow<PlayerUiState> = combine(_state, devices.shown, SleepTimer.state) { here, d, sleep -> if (d == null) here.copy(sleep = sleep) else mirror(d.state ?: Playback.EMPTY) }
        .stateIn(scope, SharingStarted.Eagerly, _state.value)

    private fun mirror(s: Playback) = PlayerUiState(
        queue = s.queue,
        index = if (s.track == null) -1 else s.index,
        isPlaying = s.playing,
        hasNext = s.index + 1 < s.queue.size || s.repeat == Player.REPEAT_MODE_ALL,
        shuffle = s.shuffle,
        repeatMode = s.repeat,
        nextIndex = if (s.index + 1 < s.queue.size) s.index + 1 else -1,
        source = s.source,
        playlist = s.playingPlaylist,
        sleep = s.sleep,
        order = s.queue.indices.toList(),
        auto = s.queue.indices.filterTo(HashSet()) { s.queue[it].id in s.auto },
        chosen = s.queue.indices.filterTo(HashSet()) { s.queue[it].id in s.chosen },
    )

    init {
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        scope.launch {
            val c = MediaController.Builder(context, token).buildAsync().await()
            controller = c
            c.addListener(object : Player.Listener {
                override fun onEvents(player: Player, events: Player.Events) {
                    if (events.contains(Player.EVENT_TIMELINE_CHANGED)) followQueue(c)
                    sync()
                }
            })
            // Si le service jouait déjà (app rouverte), on reprend sa file.
            if (tracks.isEmpty() && c.mediaItemCount > 0) {
                tracks = (0 until c.mediaItemCount).map { c.getMediaItemAt(it).toTrack() }
                _state.value = _state.value.copy(source = memory.source)
            }
            pending?.invoke(c)
            pending = null
            sync()
        }
        scope.launch { held.collect { sync() } }
    }

    /** Le service a pu changer la file de lui-même (suite automatique, Android Auto) : on la relit. */
    private fun followQueue(c: MediaController) {
        val loaded = devices.takeLoaded()
        if (loaded) _state.value = _state.value.copy(source = memory.source)
        val n = c.mediaItemCount
        if (n == tracks.size && (0 until n).all { c.getMediaItemAt(it).mediaId == tracks[it].id }) return
        val known = tracks.associateBy { it.id }
        tracks = (0 until n).map { i -> c.getMediaItemAt(i).let { known[it.mediaId] ?: it.toTrack() } }
        // File entièrement nouvelle (Android Auto) : elle ne vient plus de la page d'avant.
        if (!loaded && known.isNotEmpty() && tracks.none { it.id in known }) {
            memory.source = null
            _state.value = _state.value.copy(source = memory.source)
        }
    }

    private fun sync() {
        val c = controller ?: return
        // Radio : le titre à l'antenne a pu changer.
        c.currentMediaItem?.takeIf { isRadioId(it.mediaId) }?.toTrack()?.let { t ->
            val i = c.currentMediaItemIndex
            if (tracks.getOrNull(i)?.let { it.id == t.id && it != t } == true) tracks = tracks.toMutableList().apply { set(i, t) }
        }
        _state.value = _state.value.copy(
            queue = tracks,
            index = if (tracks.isEmpty()) -1 else c.currentMediaItemIndex,
            isPlaying = c.isPlaying,
            isBuffering = c.playbackState == Player.STATE_BUFFERING || held.value == Hold.WAITING,
            hasNext = c.hasNextMediaItem(),
            shuffle = c.shuffleModeEnabled,
            repeatMode = c.repeatMode,
            order = c.playOrder(),
            auto = (0 until c.mediaItemCount).filterTo(HashSet()) { c.getMediaItemAt(it).isAuto },
            chosen = (0 until c.mediaItemCount).filterTo(HashSet()) { c.getMediaItemAt(it).isChosen },
            playlist = c.currentMediaItem?.playlistId,
            nextIndex = if (tracks.isEmpty()) -1 else c.nextMediaItemIndex,
            error = c.playerError?.shown(trying = c.playWhenReady && !isOnAirId(c.currentMediaItem?.mediaId))
                ?: ALL_CUT.takeIf { held.value == Hold.STOPPED },
        )
    }

    private fun withController(block: MediaController.() -> Unit) {
        val c = controller
        if (c != null) block(c) else pending = block
    }

    /** Position et durée (ms) à lire régulièrement depuis l'écran du lecteur. */
    fun positionMs(): Long = devices.shown.value?.let { ((it.state?.position() ?: 0.0) * 1000).toLong() } ?: controller?.currentPosition ?: 0L
    fun durationMs(): Long = devices.shown.value?.let { ((it.state?.duration ?: 0.0) * 1000).toLong() } ?: controller?.duration?.takeIf { it > 0 } ?: 0L

    /** [chosen] : tu as touché ce titre-là, et non le bouton lecture de la liste ; il passe même si son style est coupé. */
    fun playQueue(list: List<Track>, startIndex: Int = 0, source: String? = null, shuffle: Boolean = false, playlist: String? = null, chosen: Boolean = list.size == 1) {
        if (if (shuffle) party.play(list.shuffled(), 0) else party.play(list, startIndex)) return
        val start = if (shuffle && list.isNotEmpty()) list.indices.random() else startIndex
        if (list.isEmpty()) return
        val d = devices.remote(Act.START)
        if (d != null) {
            val queue = if (shuffle) listOf(list[start]) + (list.take(start) + list.drop(start + 1)).shuffled() else list
            val i = if (shuffle) 0 else start.coerceIn(list.indices)
            val s = (d.state ?: Playback.EMPTY).movedTo(0.0).copy(playing = true, shuffle = shuffle, track = queue[i], queue = queue, index = i, auto = emptySet(), chosen = if (chosen) setOf(queue[i].id) else emptySet(), source = source, playlist = playlist)
            devices.act(Act.START, "take") { put("state", s.toJson()) }
            return
        }
        // La répétition et le minuteur suivent la musique.
        val from = devices.shown.value?.state
        // Le même épisode, lancé d'ici : il continue où il en est là-bas.
        from?.track?.let { OnAir.live(it, from.position(), from.duration) }
        devices.soundHere()
        // Le titre en cours s'efface en douceur avant de laisser la place.
        devices.leave {
            tracks = list
            _state.value = _state.value.copy(queue = list, index = start, error = null, source = source, playlist = playlist)
            memory.source = source
            withController {
                shuffleModeEnabled = shuffle
                if (from != null) repeatMode = from.repeat
                setMediaItems(list.mapIndexed { i, t -> t.toMediaItem(playlist = playlist, chosen = chosen && i == start) }, start, 0L)
                prepare()
                play()
                if (from != null) SleepTimer.set(from.sleep)
            }
        }
    }

    /** Ajoute un titre juste après celui en cours (ou lance la lecture si rien ne joue). */
    fun playNext(track: Track) {
        if (party.playNext(track)) return
        if (devices.edit { it.copy(queue = it.queue.toMutableList().apply { add(it.index + 1, track) }, chosen = it.chosen + track.id) }) return
        val c = controller
        if (c == null || tracks.isEmpty()) return playQueue(listOf(track))
        val at = (c.currentMediaItemIndex + 1).coerceAtMost(tracks.size)
        tracks = tracks.toMutableList().apply { add(at, track) }
        c.addMediaItem(at, track.toMediaItem(playlist = c.currentMediaItem?.playlistId, chosen = true))
    }

    /** La file en cours vient-elle de [source] (playlist, album, artiste, mix…) ? */
    fun isFrom(source: String?): Boolean = source != null && state.value.source == source && state.value.queue.isNotEmpty()

    /** Bouton lecture d'une page : pause/reprise si la file vient déjà de cette page, sinon [start]. */
    fun playOrToggle(source: String?, start: () -> Unit) { if (isFrom(source) && !party.shown()) toggle() else start() }

    fun toggle() {
        if (if (state.value.isPlaying) devices.act(Act.ADJUST, "pause") else devices.act(Act.START, "play")) return
        withController { if (isPlaying) pause() else { if (playbackState == Player.STATE_IDLE) prepare(); play() } }
    }

    fun next() {
        if (!devices.act(Act.SKIP, "next")) devices.leave { withController { if (hasNextMediaItem()) seekToNextMediaItem() } }
    }

    fun previous() {
        // Choisi dans `leave` : deux appuis de suite vont bien au titre d'avant.
        if (!devices.act(Act.SKIP, "previous")) devices.leave {
            withController { if ((currentPosition > 3000 && !isRadioId(currentMediaItem?.mediaId)) || !hasPreviousMediaItem()) seekTo(0) else seekToPreviousMediaItem() }
        }
    }

    fun seekTo(ms: Long) {
        if (state.value.current?.isRadio == true) return
        if (!devices.act(Act.ADJUST, "seek") { put("position", ms / 1000.0) }) withController { seekTo(ms) }
    }

    fun playIndex(i: Int) {
        if (party.shown()) {
            state.value.queue.getOrNull(i)?.let { party.jump(it.id) }
            return
        }
        if (devices.act(Act.START, "take") { devices.shown.value?.state?.let { put("state", it.at(i).choose().toJson()) } }) return
        devices.leave { devices.choose(i); withController { seekTo(i, 0L); play() } }
    }

    /** Déplace un titre de la file (places dans l'ordre de lecture) ; faux s'il ne peut plus bouger. */
    fun moveInQueue(from: Int, to: Int, id: String): Boolean = when {
        party.shown() -> party.moveShown(from, to, id)
        devices.edit { if (it.queue.getOrNull(from)?.id == id && to in it.index + 1..it.queue.lastIndex) it.moved(from, to) else it } -> true
        else -> party.move(from, to, id)
    }

    fun removeFromQueue(at: Int, id: String): Boolean = when {
        party.shown() -> party.removeShown(at, id)
        devices.edit { if (it.queue.getOrNull(at)?.id == id) it.without(at) else it } -> true
        else -> party.remove(at, id)
    }

    fun toggleShuffle() {
        val on = !state.value.shuffle
        if (devices.remote(Act.ADJUST) != null) {
            devices.act(Act.ADJUST, "shuffle") { put("value", on) }
        } else {
            devices.bring()
            withController { shuffleModeEnabled = on }
        }
    }

    /** Répéter : désactivé → toute la file → le titre en cours → désactivé. */
    fun cycleRepeat() {
        val (mode, name) = when (state.value.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL to "all"
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE to "one"
            else -> Player.REPEAT_MODE_OFF to "off"
        }
        if (!devices.act(Act.ADJUST, "repeat") { put("value", name) }) withController { repeatMode = mode }
    }

    /** Minuteur de sommeil, ou null pour l'enlever : il arrête l'appareil d'où sort le son. */
    fun setSleep(s: Sleep?) {
        if (!devices.act(Act.ADJUST, "sleep") { putOpt("value", s?.toJson(SystemClock.elapsedRealtime())) }) SleepTimer.set(s)
    }

    /** À la déconnexion : on coupe tout et on vide la file. */
    fun stopAndClear() {
        tracks = emptyList()
        _state.value = PlayerUiState()
        memory.clear()
        PlayHistory.clear()
        SleepTimer.set(null)
        withController { stop(); clearMediaItems() }
    }

    fun release() {
        controller?.release()
        controller = null
    }
}
