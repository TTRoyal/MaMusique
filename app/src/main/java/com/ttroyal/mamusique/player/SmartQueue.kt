package com.ttroyal.mamusique.player

import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.auto.CarLink
import com.ttroyal.mamusique.onair.isOnAir
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.playlists.PlaylistStyles
import com.ttroyal.mamusique.reco.Cuts
import com.ttroyal.mamusique.reco.End
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.reco.Listen
import com.ttroyal.mamusique.reco.Recommender
import com.ttroyal.mamusique.reco.SharedSettings
import com.ttroyal.mamusique.reco.StyleCuts
import com.ttroyal.mamusique.reco.mainArtist
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import org.json.JSONObject

/**
 * Note chaque écoute (finie, passée, arrêtée) dans [EventLog], et continue la musique :
 * quand le dernier titre de la file commence, on ajoute des titres proches à la suite.
 * Deux titres ajoutés passés d'affilée : on remplace la suite par une autre direction.
 * Saute aussi les titres d'un style coupé ([StyleCuts]), comme pc/src/player/smart.rs.
 */
class SmartQueue(private val player: ExoPlayer, private val reco: Recommender, private val scope: CoroutineScope, private val mixer: DjMixer?) : Player.Listener {
    /* Titre en cours : temps réellement écouté, par morceaux entre deux déplacements. */
    private var item: MediaItem? = player.currentMediaItem
    private var from = player.currentPosition
    private var played = 0L
    private var durationMs = 0L
    /** Où en était le titre au dernier passage (ms). */
    private var to = 0L
    /** Quand et comment l'écoute a commencé ; rien tant que le son n'est pas parti. */
    private var how: JSONObject? = null
    /** Relié à Android Auto pendant ce titre, même s'il a été débranché avant la fin. */
    private var inCar = false
    /** Recommandations en pause pendant ce titre, même un moment : il ne sera pas noté. */
    private var unnoted = false

    /** Artistes des titres ajoutés par l'app et passés d'affilée. */
    private val skipped = ArrayList<String>()
    private var job: Job? = null
    private var triedFor: String? = null
    private var triedAt = 0L

    /** Styles coupés au dernier passage de [cutStep]. */
    private var cuts: Cuts? = null
    /** On quitte un titre coupé : ce n'est pas toi qui le passes. */
    private var leaving = false
    /** Titre coupé qui se tait en attendant la suite automatique, et où il en était. */
    private var quiet: String? = null
    private var quietAt = 0L
    /** Titre coupé où la lecture s'est arrêtée, faute de suite. */
    private var stopped: String? = null
    /** Dernier titre qui a cherché une suite sans en trouver. */
    private var alone: String? = null
    private var learning: Job? = null

    /** D'où vient la file (nom de la liste lancée). */
    private val memory = PlaybackMemory(MaMusiqueApp.instance)

    private val handler = Handler(Looper.getMainLooper())
    private val tick = object : Runnable {
        override fun run() {
            handler.removeCallbacks(this)
            runCatching { cutStep() }.onFailure { Log.w("SmartQueue", "styles coupés", it) }
            handler.postDelayed(this, 1_000)
        }
    }

    init { handler.post(tick) }

    /** Repasse par [cutStep] dès que le lecteur a fini son changement. */
    private fun soon() { handler.removeCallbacks(tick); handler.post(tick) }

    override fun onPositionDiscontinuity(old: Player.PositionInfo, new: Player.PositionInfo, reason: Int) {
        count(old.positionMs)
        val changed = old.mediaItemIndex != new.mediaItemIndex || reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION ||
            reason == Player.DISCONTINUITY_REASON_REMOVE || item?.mediaId != new.mediaItem?.mediaId
        if (changed) {
            val next = player.currentTimeline.takeIf { old.mediaItemIndex < it.windowCount }
                ?.getNextWindowIndex(old.mediaItemIndex, Player.REPEAT_MODE_ALL, player.shuffleModeEnabled)
            finish(
                when {
                    leaving -> End.STOP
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

    /** Ajoute ce qui a été écouté jusqu'à [position]. */
    private fun count(position: Long) {
        played += (position - from).coerceAtLeast(0)
        from = position
        to = position
    }

    /** Les circonstances d'une écoute qui commence : gardées pour plus tard, voir server/README.md. */
    private fun begin(p: Player) = JSONObject().apply {
        put("start", System.currentTimeMillis())
        put("from", tenths(p.currentPosition))
        memory.source?.let { put("source", it) }
        if (p.currentMediaItem?.isAuto == true) put("auto", true)
        if (p.shuffleModeEnabled) put("shuffle", true)
        if (p.repeatMode != Player.REPEAT_MODE_OFF) put("repeat", if (p.repeatMode == Player.REPEAT_MODE_ONE) "one" else "all")
        runCatching { AudioOut.describe(MaMusiqueApp.instance, this) }.onFailure { Log.w("SmartQueue", "sortie audio", it) }
    }

    private fun tenths(ms: Long) = Math.round(ms / 100.0) / 10.0

    private fun finish(end: End) {
        val added = item?.isAuto == true
        val t = item?.toTrack()
        val secs = played / 1000.0
        val car = inCar || CarLink.connected
        val skipLog = unnoted || SharedSettings.recoPaused
        val how = (this.how ?: JSONObject()).put("to", tenths(to))
        this.how = null
        played = 0
        inCar = false
        unnoted = false
        // Un titre coupé qui se tait n'est pas écouté.
        if (quiet != null) return
        if (t == null || t.id.isEmpty()) return
        // Radios et podcasts ne disent rien de tes goûts musicaux : leur temps est noté à part, pour le bilan seulement.
        if (t.isOnAir) {
            if (secs >= 1 && !skipLog && !MaMusiqueApp.instance.party.active) EventLog.air(t, secs)
            return
        }
        if (secs < 0.5) return
        val duration = if (durationMs > 0) durationMs / 1000.0 else t.duration ?: 0.0
        // La fin d'une transition DJ passe au titre suivant un peu avant la fin : c'est une écoute complète.
        val l = Listen(t, System.currentTimeMillis(), secs, duration, if (end == End.SKIP && duration > 0 && secs >= duration * 0.8) End.DONE else end, car, item?.playlistId)
        // Pendant une soirée, ce sont aussi les goûts des invités.
        if (skipLog) PlayHistory.remove(t.id) else if (!MaMusiqueApp.instance.party.active) EventLog.listen(l, how)
        if (l.earlySkip && added) skipped += mainArtist(t) else if (l.weight > 0) skipped.clear()
    }

    override fun onEvents(p: Player, events: Player.Events) {
        if (item == null) { item = p.currentMediaItem; from = p.currentPosition }
        if (p.isPlaying && how == null) how = begin(p)
        if (p.isPlaying && CarLink.connected) inCar = true
        if (p.isPlaying && SharedSettings.recoPaused) unnoted = true
        if (p.duration != C.TIME_UNSET && p.currentMediaItem?.mediaId == item?.mediaId) durationMs = p.duration
        // Une radio n'a pas de fin : son temps est noté à chaque pause, pour ne rien perdre.
        if (events.contains(Player.EVENT_IS_PLAYING_CHANGED) && !p.isPlaying && isOnAirId(item?.mediaId) && p.currentMediaItem?.mediaId == item?.mediaId) {
            count(p.currentPosition)
            finish(End.STOP)
        }
        if (events.contains(Player.EVENT_PLAYBACK_STATE_CHANGED) && p.playbackState == Player.STATE_ENDED) {
            count(p.currentPosition)
            finish(End.DONE)
        }
        continueIfNeeded()
        soon()
    }

    /** Écarte le titre suivant s'il est d'un style coupé, et quitte le titre en cours s'il l'est. */
    private fun cutStep() {
        val now = cutsNow()
        val changed = cuts != null && cuts != now
        cuts = now
        if (changed) {
            // Un titre lancé avant de couper son style ne passe plus.
            triedFor = null
            alone = null
            for (i in 0 until player.mediaItemCount) player.choose(i, false)
        }
        val id = player.currentMediaItem?.mediaId
        if (stopped != null && (stopped != id || player.playWhenReady)) {
            // Appui sur lecture : il passe quand même.
            if (stopped == id) player.choose(player.currentMediaItemIndex)
            stopped = null
            held.value = Hold.NONE
        }
        if (quiet != null && quiet != id) speak()
        if (id == null || now.isEmpty && quiet == null) return
        val ahead = (listOf(player.currentMediaItemIndex) + upcoming()).take(StyleCuts.AHEAD).map { player.getMediaItemAt(it).toTrack() }
        if (!now.isEmpty && learning?.isActive != true && StyleCuts.unknown(ahead)) {
            learning = scope.launch { StyleCuts.learn(MaMusiqueApp.instance.server, ahead); soon() }
        }
        val cut = player.currentMediaItem?.let(now::cut) != null
        // Une transition déjà commencée va au bout.
        if (cut || mixer?.nextCommitted != true) player.dropCutNext(now)
        if (!cut) {
            // Le style n'est plus coupé pendant qu'on cherchait une suite : le titre reprend.
            if (quiet != null) resumeQuiet()
            return
        }
        if (!player.playWhenReady) return
        val next = player.following()
        if (next != null) {
            leaving = true
            player.seekTo(next, 0L)
            leaving = false
            speak()
            if (player.playbackState == Player.STATE_IDLE) player.prepare()
            return
        }
        val follows = player.repeatMode == Player.REPEAT_MODE_OFF && PlaylistStyles.get(player.currentMediaItem?.playlistId)?.goOn != false
        if (follows && alone != id) {
            // On se tait le temps de trouver une suite.
            if (quiet == null) {
                endListen()
                quiet = id
                quietAt = if (player.playbackState == Player.STATE_ENDED) 0L else player.currentPosition
                triedFor = null
                mixer?.hush = true
                held.value = Hold.WAITING
            }
            return continueIfNeeded()
        }
        if (quiet == null) endListen()
        player.pause()
        if (quiet != null) resumeQuiet() else if (player.playbackState == Player.STATE_ENDED) player.seekTo(0L)
        stopped = id
        held.value = Hold.STOPPED
    }

    /** L'écoute du titre en cours s'arrête là. */
    private fun endListen() {
        count(player.currentPosition)
        finish(End.STOP)
    }

    /** Le titre qui se taisait revient où il en était. */
    private fun resumeQuiet() {
        player.seekTo(quietAt)
        played = 0
        from = quietAt
        how = null
        speak()
    }

    private fun speak() {
        if (quiet == null) return
        quiet = null
        mixer?.hush = false
        held.value = Hold.NONE
    }

    private fun continueIfNeeded() {
        if (MaMusiqueApp.instance.party.active) return // en soirée, c'est l'hôte qui remplit la file
        if (PlaylistStyles.get(player.currentMediaItem?.playlistId)?.goOn == false) return
        if (job?.isActive == true || !player.playWhenReady || player.repeatMode != Player.REPEAT_MODE_OFF) return
        val current = player.currentMediaItem?.mediaId ?: return
        if (isOnAirId(current)) return
        // Une playlist toute prête continue avec ses propres titres, même si tu en passes.
        val fed = SongFeed.has(memory.source, current)
        val turn = !fed && skipped.size >= 2 && player.currentMediaItem?.isAuto == true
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
        val heard = items.take(player.currentMediaItemIndex + 1).map { it.toTrack() }.filter { !it.isOnAir }
        val inQueue = items.map { it.mediaId }.toSet()
        job = scope.launch {
            var tracks = if (fed) runCatching { SongFeed.more(MaMusiqueApp.instance.api, inQueue) }.getOrDefault(emptyList()) else emptyList()
            if (tracks.isEmpty()) tracks = runCatching { reco.next(heard, inQueue, avoid) }.getOrDefault(emptyList())
            if (tracks.isEmpty()) alone = current
            soon()
            // Entre-temps tu as pu lancer autre chose.
            val now = player.currentMediaItem
            val valid = if (turn) now?.isAuto == true else now?.mediaId == current && player.nextMediaItemIndex == C.INDEX_UNSET
            if (tracks.isNotEmpty() && valid) {
                if (turn) upcoming().filter { player.getMediaItemAt(it).isAuto }.sortedDescending().forEach(player::removeMediaItem)
                player.appendAuto(tracks)
            }
        }
    }

    /** Positions des titres à venir, dans l'ordre de lecture. */
    private fun upcoming(): List<Int> = player.playOrder().let { it.drop(it.indexOf(player.currentMediaItemIndex) + 1) }

    fun release() {
        job?.cancel()
        learning?.cancel()
        handler.removeCallbacksAndMessages(null)
        held.value = Hold.NONE
        count(player.currentPosition)
        finish(End.STOP)
        player.removeListener(this)
    }
}
