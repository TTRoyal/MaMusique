package com.ttroyal.mamusique.player

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.playlists.PlaylistStyles
import com.ttroyal.mamusique.playlists.Transition
import com.ttroyal.mamusique.reco.SharedSettings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/** Réglages de lecture gardés sur le téléphone. */
object PlaybackSettings {
    const val OFF = 0
    const val FADE = 1
    const val DJ = 2
    val LABELS = mapOf(DJ to "DJ", FADE to "Fondu", OFF to "Aucune")

    private fun prefs(c: Context) = c.applicationContext.getSharedPreferences("settings", Context.MODE_PRIVATE)
    fun transition(c: Context): Int = prefs(c).getInt("transition", DJ)
    fun setTransition(v: Int) = SharedSettings.setTransition(v)

    /** Durée de la transition, en secondes : 2 à 20 s ; par défaut 16 en DJ, 8 en Fondu (comme sur PC). */
    val DURATION_RANGE = 2..20
    fun durationSec(c: Context): Int = prefs(c).getInt("transitionSec", if (transition(c) == DJ) 16 else 8).coerceIn(DURATION_RANGE)
    fun setDurationSec(v: Int) = SharedSettings.setTransitionSecs(v.coerceIn(DURATION_RANGE))

    /** Numéro de la prochaine transition DJ : fait tourner les gestes, même après un redémarrage. */
    fun djTurn(c: Context): Int = prefs(c).getInt("djTurn", 0)
    fun nextDjTurn(c: Context) = prefs(c).edit().putInt("djTurn", djTurn(c) + 1).apply()
}

/** La transition telle qu'on l'entend, pour l'animation à l'écran. */
class MixView(val plan: DjPlan, val from: Track, val to: Track, private val clock: () -> Double?) {
    /** Fin de l'animation : le titre sortant est fini, et le suivant est tombé depuis une mesure. */
    val end = maxOf(plan.over, plan.drop + 4 * plan.beat)

    /** Où en est le mix (s) ; au-delà de la fin s'il est coupé. */
    fun at(): Double = clock() ?: end
}

/** Le geste de DJ qu'on entend en ce moment, lisible partout dans l'interface. */
object DjStage {
    internal val current = MutableStateFlow<MixView?>(null)
    val view: StateFlow<MixView?> = current
}

/**
 * Transitions entre les titres (même règles que mixer.rs sur PC) : le geste est choisi et le son du
 * mix fabriqué à l'avance ([planMix], [renderMix]), puis [DjSink] le glisse à la place des deux
 * titres. Ici on décide quand s'y prendre. S'occupe aussi du fondu léger quand on passe un titre.
 */
class DjMixer(
    private val context: Context,
    private val main: ExoPlayer,
    private val sink: DjSink,
    private val analyzer: DjAnalyzer,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val handler = Handler(Looper.getMainLooper())
    private var making: Job? = null
    /** Prêt : la sortie le lancera toute seule. */
    private var armed: DjJob? = null

    /** Essais ratés pour ce titre : on n'insiste pas. */
    private var triedFor: String? = null
    private var tries = 0
    /** Lu aussi par l'animation, depuis n'importe quel fil. */
    @Volatile private var playing = main.isPlaying

    /** Temps qu'il faut pour fabriquer un mix sur ce téléphone, au pire (s). */
    private var needed = 8.0

    /** La transition vers le titre suivant a commencé (ou presque) : il ne peut plus changer. */
    val nextCommitted get() = armed?.let { main.currentMediaItem?.mediaId == it.fromId && main.currentPosition / 1000.0 >= it.plan.start - 1.0 } == true

    private val tick = object : Runnable {
        override fun run() {
            runCatching { step() }.onFailure { Log.w(TAG, "mix", it); disarm() }
            val soon = armed?.let { it.plan.start - main.currentPosition / 1000.0 < 1.5 } == true || DjStage.current.value != null
            handler.postDelayed(this, if (soon) 50 else 250)
        }
    }

    private val listener = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            playing = isPlaying
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            // Revenir sur un titre lui redonne toutes ses chances d'être mixé.
            tries = 0
            val job = armed
            if (job != null && reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO && mediaItem?.mediaId == job.toId) {
                // Le titre suivant a pris le dessus.
                armed = null
                if (job.plan.gesture != Gesture.Fade) PlaybackSettings.nextDjTurn(context)
            } else {
                disarm()
            }
        }

        override fun onPositionDiscontinuity(old: Player.PositionInfo, new: Player.PositionInfo, reason: Int) {
            // Tu t'es déplacé dans le titre : le mix prévu est à refaire.
            if (reason == Player.DISCONTINUITY_REASON_SEEK) tries = 0
        }
    }

    init {
        main.addListener(listener)
        handler.post(tick)
    }

    private fun mediaId(index: Int) =
        if (index == C.INDEX_UNSET || index >= main.mediaItemCount) null else main.getMediaItemAt(index).mediaId

    /** Transition et durée (s) du moment : celles de la playlist en cours, sinon celles de l'app. */
    private fun transition(): Pair<Int, Int> {
        val s = PlaylistStyles.get(main.currentMediaItem?.playlistId)
        return when (s?.transition) {
            null, Transition.APP -> PlaybackSettings.transition(context) to PlaybackSettings.durationSec(context)
            Transition.DJ -> PlaybackSettings.DJ to s.transitionSecs
            Transition.FADE -> PlaybackSettings.FADE to s.transitionSecs
            Transition.OFF -> PlaybackSettings.OFF to s.transitionSecs
        }
    }

    private fun step() {
        show()
        val job = armed ?: return prepare()
        // La file ou le réglage a changé avant le départ, ou le mix a été coupé : on refait.
        val same = mediaId(main.currentMediaItemIndex) == job.fromId && mediaId(main.nextMediaItemIndex) == job.toId &&
            main.repeatMode != Player.REPEAT_MODE_ONE && (nextCommitted || transition().first != PlaybackSettings.OFF)
        if (!same || !sink.holds(job)) disarm()
    }

    /**
     * Minuteur à la fin du titre : rien ne le suivra, le mix prévu est annulé, même commencé. Faux si le
     * suivant a déjà pris le dessus : c'est lui le dernier, dès que le lecteur y passe.
     */
    fun lastTitle(): Boolean {
        val job = armed
        val at = job?.let { j -> sink.clock?.takeIf { it.job === j }?.now(playing) }
        if (job != null && at != null && at >= job.plan.drop) return false
        // Déjà dans la sortie : se replacer dans le titre l'en retire.
        val back = if (at != null) ((job.plan.start + at) * 1000).toLong() else main.currentPosition.takeIf { nextCommitted }
        disarm()
        if (back != null) main.seekTo(back)
        return true
    }

    private fun prepare() {
        if (SleepTimer.state.value == Sleep.End) return
        val (mode, seconds) = transition()
        if (making?.isActive == true || mode == PlaybackSettings.OFF || !main.isPlaying || main.repeatMode == Player.REPEAT_MODE_ONE) return
        val duration = main.duration
        if (duration == C.TIME_UNSET || duration < 30_000) return
        val from = mediaId(main.currentMediaItemIndex) ?: return
        val to = mediaId(main.nextMediaItemIndex) ?: return
        // Pas de mix avec une radio ou un podcast.
        if (isOnAirId(from) || isOnAirId(to)) return
        val pos = main.currentPosition / 1000.0
        // Lecture bien lancée d'abord : passer des titres à la suite ne télécharge pas tout pour rien.
        if (pos < 3 && duration / 1000.0 - pos > 60) return
        analyzer.request(from)
        analyzer.request(to)
        // Aucun mix ne commence plus de deux minutes avant la fin.
        if (duration / 1000.0 - pos > 120.0) return
        if (triedFor != from) { triedFor = from; tries = 0 }
        if (tries >= 3) return
        val a = analyzer.get(from) ?: return
        val b = analyzer.get(to) ?: return
        val plan = planMix(a, b, mode == PlaybackSettings.DJ, seconds.toDouble(), PlaybackSettings.djTurn(context), pos + needed) ?: return
        if (plan.start - pos > needed + 30.0) return
        tries++
        making = scope.launch {
            val t = SystemClock.elapsedRealtime()
            val job = try {
                analyzer.make(plan, from, to, a.duration)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Throwable) { // mémoire pleine comprise : la lecture continue sans mix
                Log.w(TAG, "mix impossible", e)
                null
            } ?: return@launch
            val took = (SystemClock.elapsedRealtime() - t) / 1000.0
            needed = (took * 1.5 + 2.0).coerceIn(5.0, 25.0)
            Log.d(TAG, "${plan.gesture} prévu à ${plan.start} s, prêt en $took s")
            if (mediaId(main.currentMediaItemIndex) == from && mediaId(main.nextMediaItemIndex) == to && sink.arm(job)) armed = job
        }
    }

    private fun disarm() {
        making?.cancel()
        making = null
        if (armed != null) sink.arm(null)
        armed = null
    }

    /** Montre à l'écran le geste qu'on entend. */
    private fun show() {
        val clock = sink.clock
        val shown = DjStage.current.value
        if (clock == null || clock.job.plan.gesture == Gesture.Fade) {
            if (shown != null) DjStage.current.value = null
            return
        }
        val plan = clock.job.plan
        if (shown != null && shown.plan === plan) {
            if (shown.at() >= shown.end) DjStage.current.value = null
            return
        }
        val from = track(clock.job.fromId) ?: return
        val to = track(clock.job.toId) ?: return
        val view = MixView(plan, from, to) { sink.clock?.takeIf { it.job.plan === plan }?.now(playing) }
        if (view.at() < view.end) DjStage.current.value = view
    }

    private fun track(id: String): Track? = (0 until main.mediaItemCount).firstOrNull { main.getMediaItemAt(it).mediaId == id }?.let { main.getMediaItemAt(it).toTrack() }

    /* ---------- Fondu léger quand on passe un titre ---------- */

    /** Volume du fondu, et baisse du minuteur de sommeil (0 à 1). */
    private var gain = 1f
        set(v) { field = v; sound() }
    var dim = 1f
        set(v) { if (field != v) { field = v; sound() } }

    /** Titre d'un style coupé qui se tait en attendant la suite (SmartQueue). */
    var hush = false
        set(v) { if (field != v) { field = v; sound() } }

    private fun sound() { main.volume = if (hush) 0f else gain * dim }

    private var leaving: Job? = null
    private var pending: (() -> Unit)? = null

    /** Baisse le son en douceur, fait `go` (changer de titre), puis le remonte dès que ça rejoue. */
    fun leave(go: () -> Unit) {
        // Appuis répétés : le précédent passe tout de suite.
        pending?.let { pending = null; it() }
        leaving?.cancel()
        // En pause, son déjà baissé, radio ou podcast : rien à adoucir.
        if (!main.isPlaying || gain < 0.05f || isOnAirId(mediaId(main.currentMediaItemIndex)) || isOnAirId(mediaId(main.nextMediaItemIndex))) {
            go()
            leaving = scope.launch { comeBack() }
            return
        }
        pending = go
        leaving = scope.launch {
            ramp(gain, 0f, (LEAVE_MS * gain).toLong())
            pending = null
            go()
            comeBack()
        }
    }

    private suspend fun comeBack() {
        if (gain >= 1f) return
        // Le nouveau titre met un instant à arriver : on ne remonte qu'à ce moment-là.
        kotlinx.coroutines.delay(60)
        val limit = SystemClock.elapsedRealtime() + 5_000
        while (!main.isPlaying && main.playWhenReady && SystemClock.elapsedRealtime() < limit) kotlinx.coroutines.delay(15)
        ramp(gain, 1f, RISE_MS)
    }

    private suspend fun ramp(from: Float, to: Float, ms: Long) {
        val t0 = SystemClock.elapsedRealtime()
        while (true) {
            val x = ((SystemClock.elapsedRealtime() - t0).toFloat() / ms).coerceIn(0f, 1f)
            gain = from + (to - from) * smoothstep(0.0, 1.0, x.toDouble()).toFloat()
            if (x >= 1f) return
            kotlinx.coroutines.delay(12)
        }
    }

    /** Le lecteur donné au système (notification, casque, Android Auto) : ses boutons passent par le fondu. */
    @OptIn(UnstableApi::class)
    fun forSession(): Player = object : ForwardingPlayer(main) {
        override fun seekToNext() = leave { super.seekToNext() }
        override fun seekToNextMediaItem() = leave { super.seekToNextMediaItem() }
        override fun seekToPrevious() = leave { super.seekToPrevious() }
        override fun seekToPreviousMediaItem() = leave { super.seekToPreviousMediaItem() }
    }

    fun release() {
        handler.removeCallbacksAndMessages(null)
        main.removeListener(listener)
        scope.cancel()
        analyzer.release()
        DjStage.current.value = null
    }

    private companion object {
        const val TAG = "DjMixer"
        /** Fondu quand on passe un titre. Plus court, on n'entend qu'une coupure. Pareil dans player.js. */
        const val LEAVE_MS = 450L
        const val RISE_MS = 600L
    }
}
