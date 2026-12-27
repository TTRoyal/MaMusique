package com.ttroyal.mamusique.player

import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.reco.Cuts
import com.ttroyal.mamusique.reco.StyleCuts
import kotlinx.coroutines.flow.MutableStateFlow

/** Ce qui se passe quand le titre en cours est d'un style coupé et que rien ne le suit. */
enum class Hold {
    NONE,

    /** Il se tait pendant qu'on cherche une suite. */
    WAITING,

    /** Pas de suite : la lecture s'arrête, un appui sur lecture le fait passer. */
    STOPPED,
}

internal val held = MutableStateFlow(Hold.NONE)

internal const val ALL_CUT = "La suite est d'un style que tu as coupé. Appuie sur lecture pour l'écouter quand même."

/** Une soirée joue tout : ses titres sont choisis par les invités. */
internal fun cutsNow(): Cuts = if (MaMusiqueApp.instance.party.active) Cuts() else StyleCuts.now()

/** Le style coupé de ce titre, sauf si tu l'as lancé toi-même. */
internal fun Cuts.cut(item: MediaItem): String? = if (item.isChosen) null else why(item.mediaId)

/** Marque le titre [i] comme lancé par toi : son style ne le fait plus sauter. */
internal fun Player.choose(i: Int, on: Boolean = true) {
    if (i in 0 until mediaItemCount && getMediaItemAt(i).isChosen != on) replaceMediaItem(i, getMediaItemAt(i).chosen(on))
}

/** Le titre suivant (celui du début si la file se répète), null s'il n'y en a pas d'autre. */
internal fun Player.following(): Int? = nextMediaItemIndex.takeIf { it != C.INDEX_UNSET && it != currentMediaItemIndex }

/** Retire les titres coupés qui suivent celui en cours, jusqu'au premier qui passe. */
internal fun Player.dropCutNext(cuts: Cuts) {
    while (true) {
        val i = following() ?: return
        if (cuts.cut(getMediaItemAt(i)) == null) return
        removeMediaItem(i)
    }
}

/** « Précédent » : retire les titres coupés par-dessus lesquels on revient. */
internal fun Player.dropCutBefore() {
    val cuts = cutsNow()
    while (!cuts.isEmpty) {
        val i = previousMediaItemIndex
        if (i == C.INDEX_UNSET || i == currentMediaItemIndex || cuts.cut(getMediaItemAt(i)) == null) return
        removeMediaItem(i)
    }
}
