package com.ttroyal.mamusique.player

import android.os.Handler
import android.os.Looper
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import com.ttroyal.mamusique.onair.isOnAirId

private val HTTP_CODE = Regex("Response code: (\\d+)")

/** Code HTTP de l'erreur : l'interface n'en reçoit que le message. */
private val PlaybackException.httpCode: Int?
    get() = generateSequence(cause) { it.cause }.take(5).firstNotNullOfOrNull { HTTP_CODE.find(it.message.orEmpty())?.groupValues?.get(1)?.toInt() }

/** La sortie audio du téléphone a lâché, ou la lecture est figée (ExoPlayer le voit après 10 s). */
private val PlaybackException.soundLost: Boolean
    get() = errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED ||
        errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED ||
        errorCode == PlaybackException.ERROR_CODE_TIMEOUT

/** Coupure, limite de SB'Music ou panne chez eux : réessayer plus tard a un sens. */
private val PlaybackException.passing: Boolean
    get() = when (errorCode) {
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED, PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT -> true
        PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS -> httpCode.let { it == 408 || it == 429 || it != null && it >= 500 }
        else -> soundLost
    }

/** Ce qu'on affiche. [trying] : la lecture est toujours demandée, on réessaie tout seul. */
internal fun PlaybackException.shown(trying: Boolean): String {
    val code = httpCode
    val why = when {
        code == 429 -> "SB'Music demande de patienter"
        code == 401 -> "SB'Music refuse la connexion"
        code == 404 -> "Ce titre n'est plus chez SB'Music"
        code != null && code >= 500 -> "SB'Music est en panne"
        code != null -> "SB'Music refuse ce titre"
        soundLost -> "Le son s'est arrêté"
        passing -> "La connexion est coupée"
        else -> return "Lecture impossible ($errorCodeName)"
    }
    return why + (if (trying && passing) ". La musique reprend toute seule." else ".") + (code?.let { " ($it)" } ?: "")
}

/** Relance la musique après une erreur passagère. Les radios ont leur propre reconnexion (OnAirPlayer). */
internal class Recovery(private val player: Player) : Player.Listener {
    private val handler = Handler(Looper.getMainLooper())
    private var tries = 0
    private val again = Runnable { if (player.playWhenReady && player.playerError != null) player.prepare() }

    override fun onPlayerError(error: PlaybackException) {
        if (!error.passing || !player.playWhenReady || isOnAirId(player.currentMediaItem?.mediaId)) return
        handler.removeCallbacks(again)
        // Environ 4 minutes en tout, puis on s'arrête pour de bon.
        if (tries >= 10) { tries = 0; return player.pause() }
        handler.postDelayed(again, (2_000L shl tries++).coerceAtMost(30_000))
    }

    override fun onIsPlayingChanged(playing: Boolean) {
        if (playing) reset()
    }

    override fun onMediaItemTransition(item: androidx.media3.common.MediaItem?, reason: Int) {
        reset()
        // Titre suivant choisi pendant l'attente : on l'essaie tout de suite.
        if (player.playerError != null && player.playWhenReady) handler.post(again)
    }

    private fun reset() {
        tries = 0
        handler.removeCallbacks(again)
    }

    fun release() {
        handler.removeCallbacksAndMessages(null)
        player.removeListener(this)
    }
}
