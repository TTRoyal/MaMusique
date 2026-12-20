package com.ttroyal.mamusique.player

import android.content.ComponentName
import android.content.Context
import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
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
) {
    val current: Track? get() = queue.getOrNull(index)
    val next: Track? get() = queue.getOrNull(nextIndex)
}

/**
 * Côté interface : se connecte au [PlaybackService] via un MediaController et expose
 * l'état du lecteur sous forme de StateFlow pour Compose.
 */
class PlayerConnection(context: Context) {
    private val scope = MainScope()
    private var controller: MediaController? = null
    private var pending: (MediaController.() -> Unit)? = null

    /** La file de lecture garde nos objets Track (le controller ne connaît que des MediaItem). */
    private var tracks: List<Track> = emptyList()

    private val _state = MutableStateFlow(PlayerUiState())
    val state: StateFlow<PlayerUiState> = _state.asStateFlow()

    init {
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        scope.launch {
            val c = MediaController.Builder(context, token).buildAsync().await()
            controller = c
            c.addListener(object : Player.Listener {
                override fun onEvents(player: Player, events: Player.Events) = sync()
                override fun onPlayerError(error: PlaybackException) {
                    _state.value = _state.value.copy(error = "Lecture impossible (${error.errorCodeName})")
                }
            })
            // Si le service jouait déjà (app rouverte), on reprend sa file.
            if (tracks.isEmpty() && c.mediaItemCount > 0) {
                tracks = (0 until c.mediaItemCount).map { c.getMediaItemAt(it).toTrack() }
            }
            pending?.invoke(c)
            pending = null
            sync()
        }
    }

    private fun sync() {
        val c = controller ?: return
        _state.value = _state.value.copy(
            queue = tracks,
            index = if (tracks.isEmpty()) -1 else c.currentMediaItemIndex,
            isPlaying = c.isPlaying,
            isBuffering = c.playbackState == Player.STATE_BUFFERING,
            hasNext = c.hasNextMediaItem(),
            shuffle = c.shuffleModeEnabled,
            repeatMode = c.repeatMode,
            nextIndex = if (tracks.isEmpty()) -1 else c.nextMediaItemIndex,
            error = if (c.playerError == null) null else _state.value.error,
        )
    }

    private fun withController(block: MediaController.() -> Unit) {
        val c = controller
        if (c != null) block(c) else pending = block
    }

    /** Position et durée (ms) à lire régulièrement depuis l'écran du lecteur. */
    fun positionMs(): Long = controller?.currentPosition ?: 0L
    fun durationMs(): Long = controller?.duration?.takeIf { it > 0 } ?: 0L

    fun playQueue(list: List<Track>, startIndex: Int = 0, source: String? = null, shuffle: Boolean = false) {
        tracks = list
        val start = if (shuffle && list.isNotEmpty()) list.indices.random() else startIndex
        _state.value = _state.value.copy(queue = list, index = start, error = null, source = source)
        withController {
            shuffleModeEnabled = shuffle
            setMediaItems(list.map { it.toMediaItem() }, start, 0L)
            prepare()
            play()
        }
    }

    fun toggle() = withController { if (isPlaying) pause() else { if (playbackState == Player.STATE_IDLE) prepare(); play() } }
    fun next() = withController { if (hasNextMediaItem()) seekToNextMediaItem() }
    fun previous() = withController {
        if (currentPosition > 3000 || !hasPreviousMediaItem()) seekTo(0) else seekToPreviousMediaItem()
    }
    fun seekTo(ms: Long) = withController { seekTo(ms) }
    fun playIndex(i: Int) = withController { seekTo(i, 0L); play() }
    fun toggleShuffle() = withController { shuffleModeEnabled = !shuffleModeEnabled }
    /** Répéter : désactivé → toute la file → le titre en cours → désactivé. */
    fun cycleRepeat() = withController {
        repeatMode = when (repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
    }

    /** À la déconnexion : on coupe tout et on vide la file. */
    fun stopAndClear() {
        tracks = emptyList()
        _state.value = PlayerUiState()
        withController { stop(); clearMediaItems() }
    }

    fun release() {
        controller?.release()
        controller = null
    }
}

private const val EXTRA_ARTIST_ID = "artistId"
private const val EXTRA_ALBUM_ID = "albumId"

private fun Track.toMediaItem(): MediaItem =
    MediaItem.Builder()
        .setMediaId(id)
        .setUri(SbApi.streamUrl(id))
        .setMimeType("audio/ogg")
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(title)
                .setArtist(artist)
                .setAlbumTitle(album)
                .setArtworkUri(thumbnail?.let(Uri::parse))
                .setExtras(android.os.Bundle().apply {
                    putString(EXTRA_ARTIST_ID, artistId)
                    putString(EXTRA_ALBUM_ID, albumId)
                })
                .build(),
        )
        .build()

private fun MediaItem.toTrack(): Track = Track(
    id = mediaId,
    title = mediaMetadata.title?.toString() ?: "",
    artist = mediaMetadata.artist?.toString() ?: "",
    artistId = mediaMetadata.extras?.getString(EXTRA_ARTIST_ID),
    album = mediaMetadata.albumTitle?.toString(),
    albumId = mediaMetadata.extras?.getString(EXTRA_ALBUM_ID),
    thumbnail = mediaMetadata.artworkUri?.toString(),
)
