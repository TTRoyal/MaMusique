package com.ttroyal.mamusique.player

import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.system.AppDirs
import com.ttroyal.mamusique.system.Settings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import java.io.File

enum class Repeat { OFF, ALL, ONE }

data class PlayerState(
    val queue: List<Track> = emptyList(),
    /** Ordre de lecture (indices de [queue]) : mélangé quand l'aléatoire est actif. */
    val order: List<Int> = emptyList(),
    /** Position dans [order]. */
    val pos: Int = -1,
    val isPlaying: Boolean = false,
    val isBuffering: Boolean = false,
    val positionMs: Long = 0,
    val durationMs: Long = 0,
    val shuffle: Boolean = false,
    val repeat: Repeat = Repeat.OFF,
    val volume: Float = 0.8f,
    val source: String? = null,
    val error: String? = null,
) {
    val index: Int get() = order.getOrNull(pos) ?: -1
    val current: Track? get() = queue.getOrNull(index)
    /** Titres à venir, dans l'ordre de lecture. */
    val upNext: List<Track> get() = if (pos < 0) emptyList() else order.drop(pos + 1).mapNotNull { queue.getOrNull(it) }
}

@Serializable
private data class Memory(
    val queue: List<StoredTrack>, val order: List<Int>, val pos: Int, val positionMs: Long,
    val shuffle: Boolean, val repeat: String, val source: String? = null,
)

/** File de lecture, aléatoire / répéter, et pilotage de l'[AudioEngine]. */
class Player(private val cache: StreamCache) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val _state = MutableStateFlow(PlayerState(volume = Settings.float("volume", 0.8f)))
    val state: StateFlow<PlayerState> = _state.asStateFlow()

    private var loadJob: Job? = null
    private var loadedId: String? = null
    private val memoryFile get() = File(AppDirs.data, "playback.json")

    private val engine = AudioEngine(
        onPosition = { p, d -> _state.update { it.copy(positionMs = p, durationMs = if (d > 0) d else it.durationMs) } },
        onEnded = { scope.launch { onTrackEnded() } },
        onError = { msg -> _state.update { it.copy(isPlaying = false, isBuffering = false, error = "Lecture impossible : $msg") } },
    ).also { it.volume = _state.value.volume }

    init { restore() }

    /** Joue [tracks] à partir de [start]. [source] s'affiche en haut du lecteur. */
    fun playQueue(tracks: List<Track>, start: Int = 0, source: String? = null) {
        val list = tracks.filter { it.id.isNotEmpty() }
        if (list.isEmpty()) return
        val startTrack = tracks.getOrNull(start)
        val startIdx = list.indexOfFirst { it === startTrack }.coerceAtLeast(0)
        val shuffle = _state.value.shuffle
        val (order, pos) = buildOrder(list.size, startIdx, shuffle)
        _state.update { it.copy(queue = list, order = order, pos = pos, source = source, error = null) }
        loadCurrent(autoplay = true)
    }

    fun playTrack(t: Track, source: String? = null) = playQueue(listOf(t), 0, source)

    /** Ajoute après le titre en cours (« Lire ensuite ») ou à la fin. */
    fun enqueue(t: Track, next: Boolean = false) {
        val s = _state.value
        if (s.current == null) return playTrack(t)
        val idx = s.queue.size
        val order = s.order.toMutableList().apply { if (next) add(s.pos + 1, idx) else add(idx) }
        _state.value = s.copy(queue = s.queue + t, order = order)
        save()
    }

    /** Saute directement au n-ième titre à venir. */
    fun jumpToUpNext(n: Int) {
        val s = _state.value
        val target = s.pos + 1 + n
        if (target !in s.order.indices) return
        _state.value = s.copy(pos = target)
        loadCurrent(autoplay = true)
    }

    fun removeUpNext(n: Int) {
        val s = _state.value
        val target = s.pos + 1 + n
        if (target !in s.order.indices) return
        _state.value = s.copy(order = s.order.toMutableList().apply { removeAt(target) })
        save()
    }

    fun toggle() {
        val s = _state.value
        if (s.current == null) return
        if (loadedId != s.current?.id) return loadCurrent(autoplay = true, startMs = s.positionMs)
        val playing = !s.isPlaying
        engine.setPaused(!playing)
        _state.value = s.copy(isPlaying = playing)
        if (!playing) save()
    }

    fun next() {
        val s = _state.value
        when {
            s.pos + 1 < s.order.size -> _state.value = s.copy(pos = s.pos + 1)
            s.repeat != Repeat.OFF && s.order.isNotEmpty() -> _state.value = s.copy(pos = 0)
            else -> return
        }
        loadCurrent(autoplay = true)
    }

    fun previous() {
        val s = _state.value
        if (s.positionMs > 3000 || s.pos <= 0) return seek(0)
        _state.value = s.copy(pos = s.pos - 1)
        loadCurrent(autoplay = true)
    }

    fun seek(ms: Long) {
        _state.update { it.copy(positionMs = ms) }
        if (loadedId == _state.value.current?.id) engine.seek(ms)
    }

    fun setVolume(v: Float) {
        val vol = v.coerceIn(0f, 1f)
        engine.volume = vol
        _state.update { it.copy(volume = vol) }
        Settings.put("volume", vol.toString())
    }

    fun toggleShuffle() {
        val s = _state.value
        val shuffle = !s.shuffle
        val (order, pos) = if (s.index >= 0) buildOrder(s.queue.size, s.index, shuffle) else s.order to s.pos
        _state.value = s.copy(shuffle = shuffle, order = order, pos = pos)
        save()
    }

    fun cycleRepeat() {
        _state.update { it.copy(repeat = Repeat.entries[(it.repeat.ordinal + 1) % Repeat.entries.size]) }
        save()
    }

    fun clearError() = _state.update { it.copy(error = null) }

    /** Ordre de lecture et position de départ : liste normale, ou titre choisi puis le reste mélangé. */
    private fun buildOrder(size: Int, startIdx: Int, shuffle: Boolean): Pair<List<Int>, Int> =
        if (!shuffle) (0 until size).toList() to startIdx
        else (listOf(startIdx) + (0 until size).filter { it != startIdx }.shuffled()) to 0

    private suspend fun onTrackEnded() {
        val s = _state.value
        if (s.repeat == Repeat.ONE) return loadCurrent(autoplay = true)
        if (s.pos + 1 < s.order.size || s.repeat == Repeat.ALL) next()
        else {
            _state.value = s.copy(isPlaying = false, positionMs = 0)
            loadedId = null
            save()
        }
    }

    private fun loadCurrent(autoplay: Boolean, startMs: Long = 0) {
        val t = _state.value.current ?: return
        loadJob?.cancel()
        engine.stop()
        loadedId = null
        _state.update { it.copy(isBuffering = true, isPlaying = autoplay, positionMs = startMs, durationMs = ((t.duration ?: 0.0) * 1000).toLong(), error = null) }
        loadJob = scope.launch {
            try {
                val file = cache.get(t.id)
                if (_state.value.current?.id != t.id) return@launch
                loadedId = t.id
                engine.play(file, startMs, startPaused = !autoplay)
                _state.update { it.copy(isBuffering = false) }
                if (autoplay) PlayHistory.record(t)
                save()
                prefetchNext()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(isBuffering = false, isPlaying = false, error = "Lecture impossible : ${e.message}") }
            }
        }
    }

    private fun prefetchNext() {
        val s = _state.value
        val next = s.order.getOrNull(s.pos + 1)?.let { s.queue.getOrNull(it) } ?: return
        scope.launch { runCatching { cache.get(next.id) } }
    }

    /** Mémorise la file pour la retrouver au prochain lancement. */
    fun save() {
        val s = _state.value
        if (s.queue.isEmpty()) return
        val m = Memory(s.queue.takeLast(500).map { StoredTrack.of(it) }, s.order, s.pos, s.positionMs, s.shuffle, s.repeat.name, s.source)
        runCatching { memoryFile.writeText(storeJson.encodeToString(Memory.serializer(), m)) }
    }

    private fun restore() {
        val m = runCatching { storeJson.decodeFromString(Memory.serializer(), memoryFile.readText()) }.getOrNull() ?: return
        val queue = m.queue.map { it.toTrack() }
        if (queue.isEmpty() || m.order.any { it !in queue.indices }) return
        _state.update {
            it.copy(
                queue = queue, order = m.order, pos = m.pos.coerceIn(0, m.order.lastIndex), positionMs = m.positionMs,
                durationMs = ((queue.getOrNull(m.order.getOrElse(m.pos) { 0 })?.duration ?: 0.0) * 1000).toLong(),
                shuffle = m.shuffle, repeat = runCatching { Repeat.valueOf(m.repeat) }.getOrDefault(Repeat.OFF), source = m.source,
            )
        }
    }

    fun shutdown() {
        save()
        engine.stop()
    }
}
