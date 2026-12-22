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

/** Première place de l'ordre de lecture qu'on peut encore changer ; [committed] : transition lancée vers le titre suivant. */
private fun Player.firstFree(order: List<Int>, committed: Boolean): Int {
    val next = order.indexOf(currentMediaItemIndex) + 1
    return if (committed && next < order.size) next + 1 else next
}

/** Impose l'ordre de lecture (en aléatoire, ExoPlayer glisserait les ajouts n'importe où). */
@OptIn(UnstableApi::class)
private fun ExoPlayer.playIn(order: List<Int>) =
    setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(order.toIntArray(), System.nanoTime()))

/**
 * Titre ajouté par un invité (mode party) : après les titres placés par les invités ([guests]) ou
 * par l'hôte, mais avant les suggestions. S'il était à venir plus loin, il avance. [committed] :
 * le titre suivant est déjà engagé dans une transition, on ne passe pas devant.
 * Renvoie sa place (1 = le prochain, 0 = joué tout de suite).
 */
internal fun ExoPlayer.addFromGuest(track: Track, guests: Set<String>, committed: Boolean): Int {
    val item = track.toMediaItem()
    if (mediaItemCount == 0) {
        setMediaItem(item)
        prepare()
        play()
        return 0
    }
    val ended = playbackState == Player.STATE_ENDED
    val order = playOrder()
    val current = order.indexOf(currentMediaItemIndex)
    val from = firstFree(order, committed)
    if (from == current + 2 && getMediaItemAt(order[current + 1]).mediaId == track.id) return 1

    val existing = order.drop(from).firstOrNull { getMediaItemAt(it).mediaId == track.id }
    val rest = order.filter { it != existing }
    val upcoming = rest.drop(from).map(::getMediaItemAt)
    val afterPlaced = upcoming.indexOfLast { it.mediaId in guests || it.isPlaced } + 1
    val beforeAuto = upcoming.indexOfFirst { it.isAuto }.let { if (it < 0) upcoming.size else it }
    val at = from + minOf(afterPlaced, beforeAuto)
    // En aléatoire, seul l'ordre de lecture change ; sinon le titre est placé dans la file.
    val index = when {
        existing != null -> existing.also { replaceMediaItem(it, item) } // n'est plus une suggestion
        shuffleModeEnabled -> mediaItemCount.also { addMediaItem(item) }
        else -> at.also { addMediaItem(it, item) }
    }
    if (shuffleModeEnabled) playIn(rest.take(at) + index + rest.drop(at)) else if (existing != null) moveMediaItem(existing, at)
    if (ended) {
        seekToNextMediaItem()
        play()
        return 0
    }
    return at - current
}

/**
 * L'hôte déplace le titre [id], de la place [from] à la place [to] de l'ordre de lecture.
 * Faux s'il ne peut plus bouger, ou si la file a changé entre-temps.
 */
internal fun ExoPlayer.moveInQueue(from: Int, to: Int, id: String, committed: Boolean): Boolean {
    val order = playOrder()
    val index = order.getOrNull(from)?.takeIf { getMediaItemAt(it).mediaId == id } ?: return false
    val first = firstFree(order, committed)
    if (from < first || from == to) return false
    val at = to.coerceIn(first, order.lastIndex)
    // Une suggestion seulement changée de place parmi les autres reste une suggestion.
    val before = order.filter { it != index }.getOrNull(at - 1)?.takeIf { at > first }
    val stays = getMediaItemAt(index).isAuto && before != null && getMediaItemAt(before).isAuto
    if (!stays) replaceMediaItem(index, getMediaItemAt(index).placed())
    if (shuffleModeEnabled) playIn(order.toMutableList().apply { add(at, removeAt(from)) }) else moveMediaItem(index, at)
    return true
}

/** Retire le titre [id], à la place [at] de l'ordre de lecture ; faux s'il est déjà en train d'arriver. */
internal fun ExoPlayer.removeFromQueue(at: Int, id: String, committed: Boolean): Boolean {
    val order = playOrder()
    val index = order.getOrNull(at)?.takeIf { getMediaItemAt(it).mediaId == id } ?: return false
    if (at < firstFree(order, committed)) return false
    removeMediaItem(index)
    return true
}

/**
 * Lecture lancée depuis une page pendant une soirée : [tracks]`[index]` joue tout de suite, les
 * titres choisis restent, et la suite de [tracks] remplace les suggestions.
 */
internal fun ExoPlayer.playInParty(tracks: List<Track>, index: Int) {
    val chosen = tracks.getOrNull(index) ?: return
    val at = if (mediaItemCount == 0) 0 else currentMediaItemIndex + 1
    val known = hashSetOf(chosen.id)
    val gone = (at until mediaItemCount).filterNot { i -> getMediaItemAt(i).let { !it.isAuto && known.add(it.mediaId) } }
    gone.sortedDescending().forEach(::removeMediaItem)
    addMediaItem(at, chosen.toMediaItem())
    addMediaItems(tracks.drop(index + 1).take(100).filter { known.add(it.id) }.map { it.toMediaItem(auto = true) })
    seekTo(at, 0L)
    prepare()
    play()
}

/** Retire tous ces titres à venir (invité retiré de la soirée). */
internal fun ExoPlayer.removeUpcoming(ids: Set<String>, committed: Boolean) {
    val order = playOrder()
    order.drop(firstFree(order, committed)).filter { getMediaItemAt(it).mediaId in ids }.sortedDescending().forEach(::removeMediaItem)
}

/** Ajoute des suggestions en fin de file ; démarre s'il n'y avait plus rien à jouer. */
internal fun ExoPlayer.appendAuto(tracks: List<Track>) {
    val items = tracks.map { it.toMediaItem(auto = true) }
    if (mediaItemCount == 0) {
        setMediaItems(items)
        prepare()
        play()
        return
    }
    val before = playOrder()
    val start = mediaItemCount
    val ended = playbackState == Player.STATE_ENDED
    addMediaItems(items)
    if (shuffleModeEnabled) playIn(before + items.indices.map { start + it })
    if (ended) { seekToNextMediaItem(); play() }
}

/** Ne garde que le titre en cours. */
private fun ExoPlayer.keepCurrent() {
    val i = currentMediaItemIndex
    if (i + 1 < mediaItemCount) removeMediaItems(i + 1, mediaItemCount)
    if (i > 0) removeMediaItems(0, i)
}

/** Début de soirée : la file est mise de côté dans [aside] et vidée. Le titre en cours finit s'il joue. */
internal fun ExoPlayer.beginParty(aside: PlaybackMemory, playing: Boolean) {
    aside.save((0 until mediaItemCount).map { getMediaItemAt(it).toTrack() }, currentMediaItemIndex, currentPosition, shuffleModeEnabled, repeatMode)
    // Ni aléatoire ni répétition : les titres passent dans l'ordre que voient les invités.
    shuffleModeEnabled = false
    repeatMode = Player.REPEAT_MODE_OFF
    if (playing) keepCurrent() else {
        pause()
        stop()
        clearMediaItems()
    }
}

/**
 * Reprend la soirée d'un autre de tes appareils, après [beginParty] ; [tracks] est dans l'ordre de lecture.
 * Ce qui n'est pas une suggestion a été choisi : les prochains ajouts passent après.
 */
internal fun ExoPlayer.joinParty(tracks: List<Track>, index: Int, positionMs: Long, playing: Boolean, auto: Set<String>) {
    val items = tracks.mapIndexed { i, t ->
        val item = t.toMediaItem(auto = t.id in auto)
        if (i > index && t.id !in auto) item.placed() else item
    }
    setMediaItems(items, index, positionMs)
    prepare()
    playWhenReady = playing
}

/** La soirée continue sur un autre de tes appareils : silence ici, et la file d'avant revient. */
internal fun ExoPlayer.leaveParty(aside: PlaybackMemory) {
    pause()
    stop()
    clearMediaItems()
    endParty(aside, playing = false)
}

/** Fin de soirée : la file d'avant revient, après le titre en cours s'il joue, sinon en pause. */
internal fun ExoPlayer.endParty(aside: PlaybackMemory, playing: Boolean) {
    val old = aside.load()
    aside.clear()
    old ?: return
    val items = old.tracks.map { it.toMediaItem() }
    val current = currentMediaItem
    if (playing && current != null) {
        keepCurrent()
        addMediaItems(items.drop(if (old.tracks[old.index].id == current.mediaId) old.index + 1 else old.index))
        addMediaItems(0, items.take(old.index))
    } else {
        pause()
        setMediaItems(items, old.index, old.positionMs)
    }
    shuffleModeEnabled = old.shuffle
    repeatMode = old.repeatMode
}
