package com.ttroyal.mamusique.player

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.exoplayer.ExoPlayer
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.playlists.PlaylistStyles
import com.ttroyal.mamusique.playlists.Transition
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.sin

/** Réglages de lecture gardés sur le téléphone. */
object PlaybackSettings {
    const val OFF = 0
    const val FADE = 1
    const val DJ = 2
    val LABELS = mapOf(DJ to "DJ", FADE to "Fondu", OFF to "Aucune")

    private fun prefs(c: Context) = c.applicationContext.getSharedPreferences("settings", Context.MODE_PRIVATE)
    fun transition(c: Context): Int = prefs(c).getInt("transition", DJ)
    fun setTransition(c: Context, v: Int) = prefs(c).edit().putInt("transition", v).apply()
    /** DJ → Fondu → Aucune → DJ */
    fun cycle(c: Context): Int = when (transition(c)) { DJ -> FADE; FADE -> OFF; else -> DJ }.also { setTransition(c, it) }

    /** Durée de la transition (DJ et Fondu), en secondes : 2 à 20 s, 8 s par défaut (comme sur PC). */
    val DURATION_RANGE = 2..20
    fun durationSec(c: Context): Int = prefs(c).getInt("transitionSec", 8).coerceIn(DURATION_RANGE)
    fun setDurationSec(c: Context, v: Int) = prefs(c).edit().putInt("transitionSec", v.coerceIn(DURATION_RANGE)).apply()
}

/**
 * Transitions entre les titres, façon Automix :
 * - DJ : le titre suivant démarre sur un temps du titre en cours, à son tempo (accéléré ou
 *   ralenti jusqu'à ±8 %), basses coupées ; à mi-parcours on échange les basses, puis le titre
 *   sortant part dans un filtre passe-haut. Les temps restent alignés en continu (petites
 *   corrections de vitesse), et le tempo revient doucement à la normale après la bascule.
 * - Fondu : simple fondu enchaîné (utilisé aussi quand le tempo n'est pas connu).
 * La durée des deux se règle dans le menu de l'avatar (2 à 20 s) ; une playlist peut avoir ses propres réglages.
 *
 * Le lecteur principal (celui de la MediaSession) reprend le titre suivant à la fin du mix,
 * exactement là où le second lecteur en est.
 */
class DjMixer(
    private val context: Context,
    private val main: ExoPlayer,
    private val mainFx: DjAudioProcessor,
    private val aux: ExoPlayer,
    private val auxFx: DjAudioProcessor,
    private val analyzer: BeatAnalyzer,
) {
    private enum class Phase { IDLE, PREP, MIX, HANDOFF, RAMP }

    private class Plan(
        val nextIndex: Int,
        val start: Long, // position du titre en cours où le mix commence
        val length: Long,
        val entry: Long, // position d'entrée dans le titre suivant
        val rate: Float, // vitesse du titre suivant pour caler son tempo
        val a: BeatGrid?, val b: BeatGrid?,
    ) { val dj get() = a != null && b != null }

    private val handler = Handler(Looper.getMainLooper())
    private var phase = Phase.IDLE
    private var plan: Plan? = null

    /** Une transition vers le titre suivant est prête ou en cours : il ne peut plus changer. */
    val nextCommitted get() = phase == Phase.PREP || phase == Phase.MIX

    /** Bascule en cours : le lecteur principal est en pause un instant, mais la musique joue. */
    val handingOff get() = phase == Phase.HANDOFF
    private var handoffTarget = 0L
    private var handoffStart = 0L
    private var rampStart = 0L
    private var rampFrom = 1f
    private var internalSeek = false
    private var speed = 1f
    private var lastSpeedChange = 0L

    /** Change la vitesse rarement et par paliers : chaque changement coûte au moteur audio. */
    private fun setSpeed(p: ExoPlayer, s: Float, force: Boolean = false): Boolean {
        val now = SystemClock.elapsedRealtime()
        if (!force && (now - lastSpeedChange < 400 || abs(p.playbackParameters.speed - s) < 0.004f)) return false
        lastSpeedChange = now
        p.playbackParameters = PlaybackParameters(s)
        return true
    }

    private val tick = object : Runnable {
        override fun run() {
            runCatching { step() }.onFailure { Log.w(TAG, "mix", it); cancel() }
            handler.postDelayed(this, if (phase == Phase.IDLE) 250 else 40)
        }
    }

    init {
        main.addListener(object : Player.Listener {
            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
                requestAnalysis()
                if (internalSeek) return
                when {
                    phase == Phase.MIX && reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO -> handoff()
                    phase == Phase.PREP || phase == Phase.MIX || phase == Phase.RAMP -> cancel()
                }
            }

            override fun onTimelineChanged(timeline: Timeline, reason: Int) {
                requestAnalysis()
                val p = plan ?: return
                if ((phase == Phase.PREP || phase == Phase.MIX) && p.nextIndex != main.nextMediaItemIndex) cancel()
            }

            override fun onPositionDiscontinuity(old: Player.PositionInfo, new: Player.PositionInfo, reason: Int) {
                if (!internalSeek && reason == Player.DISCONTINUITY_REASON_SEEK && (phase == Phase.PREP || phase == Phase.MIX)) cancel()
            }
        })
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

    private fun requestAnalysis() {
        if (transition().first == PlaybackSettings.OFF) return
        for (i in listOf(main.currentMediaItemIndex, main.nextMediaItemIndex)) mediaId(i)?.takeIf { !isOnAirId(it) }?.let(analyzer::request)
    }

    private fun step() {
        when (phase) {
            Phase.IDLE -> planIfNeeded()
            Phase.PREP -> prep()
            Phase.MIX -> mix()
            Phase.HANDOFF -> finishHandoff()
            Phase.RAMP -> ramp()
        }
    }

    /* ---------- Préparation ---------- */

    private fun planIfNeeded() {
        val (mode, seconds) = transition()
        if (mode == PlaybackSettings.OFF || !main.isPlaying || main.repeatMode == Player.REPEAT_MODE_ONE) return
        val duration = main.duration
        val next = main.nextMediaItemIndex
        if (duration == C.TIME_UNSET || next == C.INDEX_UNSET || duration < 30_000) return
        // Pas de fondu avec une radio ou un podcast.
        if (isOnAirId(mediaId(main.currentMediaItemIndex)) || isOnAirId(mediaId(next))) return
        val pos = main.currentPosition
        // Fondu de sortie ou silence final rogné : la transition se termine là où la musique
        // devient presque muette (analyse sur le téléphone), pas à la toute fin du fichier.
        val musicEnd = mediaId(main.currentMediaItemIndex)?.let(analyzer::musicEnd)
            ?.takeIf { duration - it > 1_000 }?.coerceIn(duration / 2, duration) ?: duration
        if (musicEnd - pos > 32_000) { requestAnalysis(); return }
        // Durée choisie, limitée au tiers du titre.
        val wanted = (seconds * 1000L).coerceAtMost(musicEnd / 3)

        val a = if (mode == PlaybackSettings.DJ) mediaId(main.currentMediaItemIndex)?.let(analyzer::get) else null
        val b = if (mode == PlaybackSettings.DJ) mediaId(next)?.let(analyzer::get) else null
        val rate = if (a != null && b != null) (a.bpm / b.bpm).toFloat() else 1f
        val p = if (a != null && b != null && abs(1 - rate) <= 0.08f) {
            // Mix d'un nombre entier de mesures (4 temps) proche de la durée choisie, commencé sur un début de mesure.
            val beats = (Math.round(wanted / (a.periodMs * 4)).toInt() * 4).coerceAtLeast(4)
            val length = (a.periodMs * beats).toLong()
            val latest = musicEnd - length - 400
            var k = floor((latest - a.offsetMs) / a.periodMs).toInt()
            k -= ((k % 4) + 4) % 4
            val start = (a.offsetMs + k * a.periodMs).toLong()
            // Entrée : premier temps après le silence du début du titre suivant.
            val lead = mediaId(next)?.let(analyzer::musicStart) ?: 0L
            val firstBeat = b.offsetMs + kotlin.math.ceil(((lead - b.offsetMs) / b.periodMs).coerceAtLeast(0.0)) * b.periodMs
            Plan(next, start, length, firstBeat.toLong(), rate, a, b)
        } else {
            val lead = mediaId(next)?.let(analyzer::musicStart) ?: 0L
            Plan(next, musicEnd - wanted - 400, wanted, lead, 1f, null, null)
        }
        if (p.start <= pos + 300) return // trop tard pour ce titre
        if (p.start - pos > 8_000) return // on préparera plus tard (8 s d'avance : le temps de remplir le tampon)
        plan = p
        aux.setMediaItem(main.getMediaItemAt(next), p.entry)
        aux.playbackParameters = PlaybackParameters(p.rate)
        speed = p.rate
        aux.volume = 0f
        auxFx.bassDb = if (p.dj) -26f else 0f
        auxFx.highPassHz = 0f
        aux.playWhenReady = false
        aux.prepare()
        phase = Phase.PREP
        Log.d(TAG, "mix prévu à ${p.start} ms, ${p.length} ms, vitesse ${p.rate}, dj=${p.dj}")
    }

    private fun prep() {
        val p = plan ?: return cancel()
        val pos = main.currentPosition
        if (pos >= p.start - 45) { // ~ latence de démarrage du second lecteur
            if (aux.playbackState != Player.STATE_READY) {
                // Le titre suivant n'est pas prêt : on retarde d'un temps (ou on abandonne).
                if (pos > p.start + 2_000) cancel()
                return
            }
            aux.play()
            phase = Phase.MIX
        }
    }

    /* ---------- Mix ---------- */

    private fun smooth(e0: Float, e1: Float, x: Float): Float {
        val t = ((x - e0) / (e1 - e0)).coerceIn(0f, 1f)
        return t * t * (3 - 2 * t)
    }

    private fun mix() {
        val p = plan ?: return cancel()
        if (aux.playWhenReady != main.playWhenReady) aux.playWhenReady = main.playWhenReady
        val pos = main.currentPosition
        val x = ((pos - p.start).toFloat() / p.length).coerceIn(0f, 1f)

        if (p.dj) {
            aux.volume = smooth(0f, 0.3f, x)
            main.volume = 1f - smooth(0.6f, 1f, x)
            // Échange des basses à mi-parcours.
            val swapped = x >= 0.5f
            auxFx.bassDb = if (swapped) 0f else -26f
            mainFx.bassDb = if (swapped) -26f else 0f
            mainFx.highPassHz = if (x > 0.55f) 40f + 900f * smooth(0.55f, 1f, x) else 0f
            syncBeats(p)
        } else {
            main.volume = cos(x * PI / 2).toFloat()
            aux.volume = sin(x * PI / 2).toFloat()
        }
        if (x >= 1f || main.duration - pos < 250) handoff()
    }

    /** Garde les temps du titre suivant alignés sur ceux du titre en cours (petites variations de vitesse). */
    private fun syncBeats(p: Plan) {
        val a = p.a ?: return
        val b = p.b ?: return
        if (!aux.isPlaying) return
        val mainBeat = (main.currentPosition - a.offsetMs) / a.periodMs
        val auxBeat = (aux.currentPosition - b.offsetMs) / b.periodMs
        var err = (auxBeat - floor(auxBeat)) - (mainBeat - floor(mainBeat))
        if (err > 0.5) err -= 1.0
        if (err < -0.5) err += 1.0
        // Près d'un demi-temps d'écart, le sens de la correction est ambigu : on ne touche à rien
        // (sinon la vitesse fait des allers-retours audibles). Correction douce, bornée à ±1,5 %
        // (même règle que sur PC).
        if (abs(err) > 0.4) return
        // err > 0 : le titre suivant est en avance, on le ralentit un peu.
        val target = (p.rate * (1 - 0.03 * err)).toFloat().coerceIn(p.rate * 0.985f, p.rate * 1.015f)
        if (setSpeed(aux, target)) speed = target
    }

    /* ---------- Bascule vers le lecteur principal ---------- */

    private fun handoff() {
        val p = plan ?: return cancel()
        aux.volume = 1f
        auxFx.bassDb = 0f
        main.volume = 0f
        mainFx.neutral()
        handoffTarget = aux.currentPosition + 700
        handoffStart = SystemClock.elapsedRealtime()
        internalSeek = true
        try {
            if (main.currentMediaItemIndex != p.nextIndex) main.seekTo(p.nextIndex, handoffTarget) else main.seekTo(handoffTarget)
            main.playbackParameters = PlaybackParameters(p.rate)
        } finally {
            internalSeek = false
        }
        main.pause()
        phase = Phase.HANDOFF
    }

    private fun finishHandoff() {
        val p = plan
        val ready = main.playbackState == Player.STATE_READY
        val timeout = SystemClock.elapsedRealtime() - handoffStart > 5_000
        if ((ready && aux.currentPosition >= handoffTarget - 15) || timeout || !aux.isPlaying) {
            main.volume = 1f
            main.play()
            stopAux()
            rampFrom = p?.rate ?: 1f
            rampStart = SystemClock.elapsedRealtime()
            phase = if (abs(rampFrom - 1f) > 0.001f) Phase.RAMP else Phase.IDLE
            plan = null
        }
    }

    /** Retour progressif au tempo d'origine du titre (8 s). */
    private fun ramp() {
        val t = ((SystemClock.elapsedRealtime() - rampStart) / 8_000f).coerceIn(0f, 1f)
        val s = rampFrom + (1f - rampFrom) * smooth(0f, 1f, t)
        setSpeed(main, s, force = t >= 1f)
        if (t >= 1f) phase = Phase.IDLE
    }

    fun cancel() {
        stopAux()
        main.volume = 1f
        mainFx.neutral()
        if (main.playbackParameters.speed != 1f) main.playbackParameters = PlaybackParameters.DEFAULT
        plan = null
        phase = Phase.IDLE
    }

    private fun stopAux() {
        aux.stop()
        aux.clearMediaItems()
        aux.volume = 0f
        auxFx.neutral()
    }

    fun release() {
        handler.removeCallbacksAndMessages(null)
        aux.release()
        analyzer.release()
    }

    companion object { const val TAG = "DjMixer" }
}
