package com.ttroyal.mamusique.player

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ShuffleOrder
import com.ttroyal.mamusique.api.Track

/** Index des titres de la file, dans l'ordre où ils sont joués (aléatoire compris). */
internal fun Player.playOrder(): List<Int> {
    val t = currentTimeline
    if (t.isEmpty) return emptyList()
    return generateSequence(t.getFirstWindowIndex(shuffleModeEnabled)) { i ->
        t.getNextWindowIndex(i, Player.REPEAT_MODE_OFF, shuffleModeEnabled).takeIf { it != C.INDEX_UNSET }
    }.toList()
}

/**
 * Titre ajouté par un invité (mode party) : passe avant la suite de la file, mais après les titres
 * déjà ajoutés par les invités ([guests]). S'il était à venir plus loin, il avance. [committed] :
 * le titre suivant est déjà engagé dans une transition, on ne passe pas devant.
 * Renvoie sa place (1 = le prochain, 0 = joué tout de suite).
 */
@OptIn(UnstableApi::class)
internal fun ExoPlayer.addFromGuest(track: Track, guests: Set<String>, committed: Boolean): Int {
    val item = track.toMediaItem()
    if (mediaItemCount == 0) {
        setMediaItem(item)
        prepare()
        play()
        return 0
    }
    fun id(i: Int) = getMediaItemAt(i).mediaId
    val ended = playbackState == Player.STATE_ENDED
    val order = playOrder()
    val next = order.indexOf(currentMediaItemIndex) + 1
    val skip = if (committed && next < order.size) 1 else 0
    if (skip == 1 && id(order[next]) == track.id) return 1

    val existing = order.drop(next + skip).firstOrNull { id(it) == track.id }
    val rest = order.filter { it != existing }
    val ahead = rest.drop(next + skip).takeWhile { id(it) in guests }.size
    val at = next + skip + ahead
    // En aléatoire, seul l'ordre de lecture change ; sinon le titre est placé dans la file.
    val index = when {
        existing != null -> existing.also { replaceMediaItem(it, item) } // n'est plus un titre automatique
        shuffleModeEnabled -> mediaItemCount.also { addMediaItem(item) }
        else -> at.also { addMediaItem(it, item) }
    }
    if (shuffleModeEnabled) {
        setShuffleOrder(ShuffleOrder.DefaultShuffleOrder((rest.take(at) + index + rest.drop(at)).toIntArray(), System.nanoTime()))
    } else if (existing != null) {
        moveMediaItem(existing, at)
    }
    if (ended) {
        seekToNextMediaItem()
        play()
        return 0
    }
    return skip + ahead + 1
}
