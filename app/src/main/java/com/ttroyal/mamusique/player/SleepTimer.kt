package com.ttroyal.mamusique.player

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import com.ttroyal.mamusique.onair.isRadioId
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * Le minuteur de sommeil de ce téléphone ([Sleep]) : baisse le son, puis arrête la musique. Tourne dans
 * le service de lecture, qui garde le téléphone éveillé : il marche écran éteint. Fil principal seulement.
 */
@OptIn(UnstableApi::class)
object SleepTimer {
    private val _state = MutableStateFlow<Sleep?>(null)
    val state: StateFlow<Sleep?> = _state

    private val handler = Handler(Looper.getMainLooper())
    private var player: ExoPlayer? = null
    private var mixer: DjMixer? = null

    private fun now() = SystemClock.elapsedRealtime()

    private val tick = object : Runnable {
        override fun run() {
            step()
            val s = _state.value ?: return
            // Pendant la baisse : par petites marches, qu'on n'entend pas.
            handler.postDelayed(this, if (s.level(rest(), now()) < 1f) 50 else 250)
        }
    }

    private val listener = object : Player.Listener {
        override fun onPlayWhenReadyChanged(on: Boolean, reason: Int) {
            val s = _state.value
            // L'heure est passée pendant une pause : relancer la musique ne doit pas la couper aussitôt.
            if (on && s is Sleep.At && s.until <= now()) set(null)
            if (!on && s == Sleep.End && reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM) titleOver()
        }
    }

    fun attach(player: ExoPlayer, mixer: DjMixer?) {
        this.player = player
        this.mixer = mixer
        player.addListener(listener)
    }

    fun release() {
        set(null)
        player?.removeListener(listener)
        player = null
        mixer = null
    }

    fun set(s: Sleep?) {
        _state.value = s
        handler.removeCallbacks(tick)
        if (s != Sleep.End) player?.pauseAtEndOfMediaItems = false
        if (s == null) mixer?.dim = 1f else tick.run()
    }

    /** Ce qu'il reste du titre (s), si on le sait. */
    private fun rest(): Double? {
        val p = player ?: return null
        // Le titre suivant a pris le dessus dans un mix : la fin du précédent ne compte plus.
        if (p.duration == C.TIME_UNSET || !p.pauseAtEndOfMediaItems) return null
        return (p.duration - p.currentPosition) / 1000.0
    }

    private fun step() {
        val p = player ?: return
        val s = _state.value ?: return
        if (s is Sleep.At && s.until <= now()) {
            p.pause()
            return set(null)
        }
        if (s == Sleep.End) {
            // Une radio n'a pas de fin.
            val id = p.currentMediaItem?.mediaId
            if (id == null || isRadioId(id)) return set(null)
            val last = mixer?.lastTitle() ?: true
            if (p.pauseAtEndOfMediaItems != last) p.pauseAtEndOfMediaItems = last
        }
        mixer?.dim = s.level(rest(), now())
    }

    /** Le titre est arrivé au bout, et le lecteur s'est mis en pause : le suivant attend, au début. */
    private fun titleOver() {
        val p = player ?: return
        val next = if (p.repeatMode == Player.REPEAT_MODE_ONE) C.INDEX_UNSET else p.nextMediaItemIndex
        if (next == C.INDEX_UNSET) p.seekTo(0) else p.seekTo(next, 0)
        set(null)
    }
}
