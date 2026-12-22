package com.ttroyal.mamusique.player

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ShuffleOrder
import com.ttroyal.mamusique.reco.End
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.reco.Listen
import com.ttroyal.mamusique.reco.Recommender
import com.ttroyal.mamusique.reco.mainArtist
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Note chaque écoute (finie, passée, arrêtée) dans [EventLog], et continue la musique :
 * quand le dernier titre de la file commence, on ajoute des titres proches à la suite.
 * Deux titres ajoutés passés d'affilée : on remplace la suite par une autre direction.
 */
@OptIn(UnstableApi::class)
class SmartQueue(private val player: ExoPlayer, private val reco: Recommender, private val scope: CoroutineScope) : Player.Listener {
    /* Titre en cours : temps réellement écouté, par morceaux entre deux déplacements. */
    private var item: MediaItem? = player.currentMediaItem
    private var from = player.currentPosition
    private var played = 0L
    private var durationMs = 0L

    /** Artistes des titres ajoutés par l'app et passés d'affilée. */
    private val skipped = ArrayList<String>()
    private var job: Job? = null
    private var triedFor: String? = null
    private var triedAt = 0L

    override fun onPositionDiscontinuity(old: Player.PositionInfo, new: Player.PositionInfo, reason: Int) {
        played += (old.positionMs - from).coerceAtLeast(0)
        val changed = old.mediaItemIndex != new.mediaItemIndex || reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION ||
            reason == Player.DISCONTINUITY_REASON_REMOVE || item?.mediaId != new.mediaItem?.mediaId
        if (changed) {
            val next = player.currentTimeline.takeIf { old.mediaItemIndex < it.windowCount }
                ?.getNextWindowIndex(old.mediaItemIndex, Player.REPEAT_MODE_ALL, player.shuffleModeEnabled)
            finish(
                when {
                    reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION -> End.DONE
                    reason == Player.DISCONTINUITY_REASON_SEEK && new.mediaItemIndex == next -> End.SKIP
                    else -> End.STOP
                },
            )
            item = new.mediaItem
            durationMs = 0
        }
        from = new.positionMs
    }

    private fun finish(end: End) {
        val added = item?.isAuto == true
        val t = item?.toTrack()
        val secs = played / 1000.0
        played = 0
        if (t == null || t.id.isEmpty() || secs < 0.5) return
        val duration = if (durationMs > 0) durationMs / 1000.0 else t.duration ?: 0.0
        // La fin d'une transition DJ passe au titre suivant un peu avant la fin : c'est une écoute complète.
        val l = Listen(t, System.currentTimeMillis(), secs, duration, if (end == End.SKIP && duration > 0 && secs >= duration * 0.8) End.DONE else end)
        EventLog.listen(l)
        if (l.earlySkip && added) skipped += mainArtist(t) else if (l.weight > 0) skipped.clear()
    }

    override fun onEvents(p: Player, events: Player.Events) {
        if (item == null) { item = p.currentMediaItem; from = p.currentPosition }
        if (p.duration != C.TIME_UNSET && p.currentMediaItem?.mediaId == item?.mediaId) durationMs = p.duration
        if (events.contains(Player.EVENT_PLAYBACK_STATE_CHANGED) && p.playbackState == Player.STATE_ENDED) {
            played += (p.currentPosition - from).coerceAtLeast(0)
            from = p.currentPosition
            finish(End.DONE)
        }
        continueIfNeeded()
    }

    private fun continueIfNeeded() {
        if (job?.isActive == true || !player.playWhenReady || player.repeatMode != Player.REPEAT_MODE_OFF) return
        val current = player.currentMediaItem?.mediaId ?: return
        val turn = skipped.size >= 2 && player.currentMediaItem?.isAuto == true
        if (!turn) {
            if (player.nextMediaItemIndex != C.INDEX_UNSET) return
            // Un seul essai par minute pour un même titre (hors ligne…).
            if (triedFor == current && System.currentTimeMillis() - triedAt < 60_000) return
        }
        triedFor = current
        triedAt = System.currentTimeMillis()
        val avoid = if (turn) skipped.toSet() else emptySet()
        if (turn) skipped.clear()
        val items = (0 until player.mediaItemCount).map { player.getMediaItemAt(it) }
        val heard = items.take(player.currentMediaItemIndex + 1).map { it.toTrack() }
        val inQueue = items.map { it.mediaId }.toSet()
        job = scope.launch {
            val tracks = runCatching { reco.next(heard, inQueue, avoid) }.getOrDefault(emptyList())
            // Entre-temps tu as pu lancer autre chose.
            val now = player.currentMediaItem
            val valid = if (turn) now?.isAuto == true else now?.mediaId == current && player.nextMediaItemIndex == C.INDEX_UNSET
            if (tracks.isNotEmpty() && valid) {
                if (turn) upcoming().filter { player.getMediaItemAt(it).isAuto }.sortedDescending().forEach(player::removeMediaItem)
                append(tracks.map { it.toMediaItem(auto = true) })
            }
        }
    }

    /** Positions des titres à venir, dans l'ordre de lecture. */
    private fun upcoming(): List<Int> = order().let { it.drop(it.indexOf(player.currentMediaItemIndex) + 1) }

    private fun order(): List<Int> {
        val t = player.currentTimeline
        if (t.isEmpty) return emptyList()
        return generateSequence(t.getFirstWindowIndex(player.shuffleModeEnabled)) { i ->
            t.getNextWindowIndex(i, Player.REPEAT_MODE_OFF, player.shuffleModeEnabled).takeIf { it != C.INDEX_UNSET }
        }.toList()
    }

    private fun append(items: List<MediaItem>) {
        val before = order()
        val start = player.mediaItemCount
        val ended = player.playbackState == Player.STATE_ENDED
        player.addMediaItems(items)
        // En aléatoire, ExoPlayer glisserait les ajouts n'importe où, même avant le titre en cours.
        if (player.shuffleModeEnabled) {
            player.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder((before + items.indices.map { start + it }).toIntArray(), System.nanoTime()))
        }
        if (ended) { player.seekToNextMediaItem(); player.play() }
    }

    fun release() {
        job?.cancel()
        played += (player.currentPosition - from).coerceAtLeast(0)
        finish(End.STOP)
        player.removeListener(this)
    }
}
