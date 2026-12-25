package com.ttroyal.mamusique.player

import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.reco.SharedSettings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Request
import java.util.concurrent.ConcurrentHashMap

/** « Opus · 48 kHz · 140 kb/s » sous l'artiste dans le lecteur, comme sur PC et sur le site (player.js). */
object AudioQuality {
    private val known = ConcurrentHashMap<String, String>()
    private val http by lazy { MaMusiqueApp.instance.run { http.newBuilder().addInterceptor(MusicRequests(tokenStore)).build() } }

    /** Réglage commun à tous les appareils. */
    val shown: Boolean get() = SharedSettings.flag(SharedSettings.AUDIO_QUALITY)
    fun show(value: Boolean) = SharedSettings.setFlag(SharedSettings.AUDIO_QUALITY, value)

    fun known(track: Track): String? = known[track.id]

    /** Lit les premiers octets du titre ; null si on ne sait pas les reconnaître. */
    suspend fun of(track: Track): String? = known[track.id] ?: withContext(Dispatchers.IO) {
        val req = Request.Builder().url(SbApi.streamUrl(track.id)).header("Range", "bytes=0-63").build()
        http.newCall(req).execute().use { res ->
            if (res.code != 206) return@use null
            val size = res.header("Content-Range")?.substringAfter('/')?.toLongOrNull()
            val base = format(res.body.bytes()) ?: return@use null
            val secs = track.duration?.takeIf { it > 0 }
            if (size == null || secs == null) base else "$base · ${Math.round(size * 8 / secs / 1000)} kb/s"
        }?.also { known[track.id] = it }
    }

    internal fun format(b: ByteArray): String? {
        val text = String(b, Charsets.ISO_8859_1)
        fun at(i: Int) = b.getOrElse(i) { 0 }.toInt() and 0xFF
        fun khz(hz: Int) = (if (hz % 1000 == 0) "${hz / 1000}" else "${hz / 1000.0}") + " kHz"
        val vorbis = text.indexOf("\u0001vorbis")
        return when {
            "OpusHead" in text -> "Opus · 48 kHz"
            vorbis >= 0 -> "Vorbis · " + khz(at(vorbis + 12) or (at(vorbis + 13) shl 8) or (at(vorbis + 14) shl 16))
            text.startsWith("fLaC") -> "FLAC · " + khz((at(18) shl 12) or (at(19) shl 4) or (at(20) shr 4))
            text.startsWith("ID3") || (at(0) == 0xFF && (at(1) and 0xE0) == 0xE0) -> "MP3"
            text.drop(4).startsWith("ftyp") -> "AAC"
            else -> null
        }
    }
}
