package com.ttroyal.mamusique.player

import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Metadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import androidx.media3.exoplayer.ExoPlayer
import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.isPodcastId
import com.ttroyal.mamusique.onair.isRadioId

/**
 * SB'Music par [music] (jeton, cache), le reste par [outside] : le jeton ne part jamais vers une
 * radio ou un podcast, et un direct ne remplit pas le cache.
 */
@OptIn(UnstableApi::class)
internal class StreamDataSource(private val music: DataSource, private val outside: DataSource) : DataSource {
    private var current: DataSource = music

    class Factory(private val music: DataSource.Factory, private val outside: DataSource.Factory) : DataSource.Factory {
        override fun createDataSource() = StreamDataSource(music.createDataSource(), outside.createDataSource())
    }

    override fun addTransferListener(listener: TransferListener) {
        music.addTransferListener(listener)
        outside.addTransferListener(listener)
    }

    override fun open(spec: DataSpec): Long {
        current = if (spec.uri.toString().startsWith("${Config.API_BASE}/")) music else outside
        return current.open(spec)
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int) = current.read(buffer, offset, length)
    override fun getUri(): Uri? = current.uri
    override fun getResponseHeaders(): Map<String, List<String>> = current.responseHeaders
    override fun close() = current.close()
}

/**
 * Ce que les radios et les podcasts ont de particulier : titre à l'antenne, retour au direct après
 * une pause, reconnexion après une coupure, reprise des épisodes. Comme pc/src/player/mod.rs.
 */
@OptIn(UnstableApi::class)
internal class OnAirPlayer(private val player: ExoPlayer) : Player.Listener {
    private val handler = Handler(Looper.getMainLooper())

    /** Radio en pause depuis ce moment, 0 sinon. */
    private var pausedAt = 0L
    private var playingSince = 0L
    private var tries = 0

    private var durationOf: String? = null
    private var durationMs = 0L

    private val reconnect = Runnable { if (radio && player.playWhenReady) rejoin() }

    /** Pendant la lecture, la position dans l'épisode est notée toutes les 10 s. */
    private val tick = object : Runnable {
        override fun run() {
            note(settled = false)
            if (player.isPlaying) handler.postDelayed(this, 10_000)
        }
    }

    private val radio get() = isRadioId(player.currentMediaItem?.mediaId)

    init {
        configure()
        // Reprise au lancement : l'épisode a pu avancer sur un autre appareil entre-temps.
        player.currentMediaItem?.mediaId?.takeIf(::isPodcastId)?.let { id ->
            val at = (OnAir.resumeAt(id) * 1000).toLong()
            if (at > 0 && kotlin.math.abs(at - player.currentPosition) > 15_000) player.seekTo(at)
        }
    }

    /** Un autre appareil a avancé dans l'épisode en pause ici : on se place au même endroit. */
    fun follow() {
        val id = player.currentMediaItem?.mediaId ?: return
        if (OnAir.takeMoved(id) && !player.playWhenReady) player.seekTo((OnAir.resumeAt(id) * 1000).toLong())
    }

    private fun configure() {
        val i = player.nextMediaItemIndex
        val next = if (i == C.INDEX_UNSET) null else player.getMediaItemAt(i).mediaId
        // Une radio préparée d'avance ne serait plus en direct au moment de l'écouter.
        val preload = if (radio || isRadioId(next)) ExoPlayer.PreloadConfiguration.DEFAULT else PRELOAD
        if (player.preloadConfiguration != preload) player.preloadConfiguration = preload
        // Une radio qui coupe ne passe pas à la suivante : on s'y reconnecte.
        if (player.pauseAtEndOfMediaItems != radio) player.pauseAtEndOfMediaItems = radio
    }

    override fun onEvents(p: Player, events: Player.Events) {
        if (events.containsAny(Player.EVENT_TIMELINE_CHANGED, Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_SHUFFLE_MODE_ENABLED_CHANGED, Player.EVENT_REPEAT_MODE_CHANGED)) configure()
        if (p.duration != C.TIME_UNSET) {
            durationOf = p.currentMediaItem?.mediaId
            durationMs = p.duration
        }
    }

    override fun onPositionDiscontinuity(old: Player.PositionInfo, new: Player.PositionInfo, reason: Int) {
        val moved = old.mediaItem?.mediaId == new.mediaItem?.mediaId
        // Quitté en pause : sa place est déjà notée, et un autre appareil a pu avancer depuis.
        if (!moved && player.playWhenReady) old.mediaItem?.let { note(it, old.positionMs, settled = true) }
        if (moved && reason == Player.DISCONTINUITY_REASON_SEEK && !player.playWhenReady) note(settled = true)
    }

    override fun onMediaItemTransition(item: MediaItem?, reason: Int) {
        handler.removeCallbacks(reconnect)
        tries = 0
        follow()
        pausedAt = if (player.playWhenReady) 0 else SystemClock.elapsedRealtime()
        // Les radios qu'on n'écoute plus : leur titre à l'antenne n'est plus le bon.
        for (i in 0 until player.mediaItemCount) if (i != player.currentMediaItemIndex) onAir(i, null)
        if (item != null && isPodcastId(item.mediaId) && player.currentPosition < 1_000) {
            val at = (OnAir.resumeAt(item.mediaId) * 1000).toLong()
            if (at > 0) player.seekTo(at)
        }
    }

    override fun onIsPlayingChanged(playing: Boolean) {
        handler.removeCallbacks(tick)
        if (playing) {
            playingSince = SystemClock.elapsedRealtime()
            handler.postDelayed(tick, 10_000)
        } else note(settled = true)
    }

    private fun note(settled: Boolean) {
        player.currentMediaItem?.let { note(it, player.currentPosition, settled) }
    }

    private fun note(item: MediaItem, positionMs: Long, settled: Boolean) {
        if (!isPodcastId(item.mediaId)) return
        val t = item.toTrack()
        OnAir.note(t, positionMs / 1000.0, if (durationOf == t.id) durationMs / 1000.0 else t.duration ?: 0.0, settled)
    }

    /* ---------- Direct ---------- */

    override fun onMetadata(metadata: Metadata) {
        if (!radio) return
        val read = MediaMetadata.Builder()
        for (i in 0 until metadata.length()) metadata.get(i).populateMediaMetadata(read)
        val title = read.build().title ?: return
        onAir(player.currentMediaItemIndex, title.toString().trim().trim('-').trim())
    }

    /** Montre [title] sous le nom de la radio, ou son style s'il n'y en a pas. */
    private fun onAir(index: Int, title: String?) {
        val item = player.getMediaItemAt(index)
        if (!isRadioId(item.mediaId)) return
        val m = item.mediaMetadata
        val shown = title?.takeIf { it.isNotEmpty() && !it.equals(m.title?.toString(), ignoreCase = true) } ?: m.albumTitle?.toString().orEmpty()
        if (m.artist?.toString() != shown) player.replaceMediaItem(index, item.withArtist(shown))
    }

    override fun onPlayWhenReadyChanged(play: Boolean, reason: Int) {
        if (!radio) return
        if (!play && reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM) {
            // Arrêtée d'abord : sinon la lecture passerait à la radio suivante.
            player.stop()
            player.seekToDefaultPosition()
            player.play()
            retry()
        } else if (!play) {
            handler.removeCallbacks(reconnect)
            pausedAt = SystemClock.elapsedRealtime()
        } else {
            // Après une pause, on reprend le direct, pas ce qui restait en mémoire.
            val stale = pausedAt > 0 && SystemClock.elapsedRealtime() - pausedAt > 3_000
            pausedAt = 0
            if (stale && player.playbackState != Player.STATE_IDLE) rejoin()
        }
    }

    override fun onPlayerError(error: PlaybackException) {
        val network = error.errorCode in listOf(
            PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
            PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
            PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        )
        if (radio && network && player.playWhenReady) retry()
    }

    /** Tout de suite, puis de moins en moins souvent, pendant 3 minutes environ. */
    private fun retry() {
        val now = SystemClock.elapsedRealtime()
        if (playingSince > 0 && now - playingSince > 20_000) tries = 0
        playingSince = 0
        if (tries >= 10) return player.stop()
        handler.removeCallbacks(reconnect)
        handler.postDelayed(reconnect, if (tries == 0) 0 else (1_000L shl tries).coerceAtMost(30_000))
        tries++
    }

    private fun rejoin() {
        player.stop()
        player.seekToDefaultPosition()
        player.prepare()
    }

    fun release() {
        note(settled = true)
        handler.removeCallbacksAndMessages(null)
        player.removeListener(this)
    }

    private companion object {
        /** Précharge le début du titre suivant de la file : il démarre instantanément. */
        val PRELOAD = ExoPlayer.PreloadConfiguration(10_000_000L)
    }
}
