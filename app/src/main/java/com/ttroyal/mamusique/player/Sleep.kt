package com.ttroyal.mamusique.player

import org.json.JSONObject

/**
 * Minuteur de sommeil : règles communes aux trois apps. Mêmes règles que web/public/js/sleep.js et
 * pc/src/player/sleep.rs : les modifier ensemble. Il suit la musique (Devices) : réglé d'un appareil,
 * il arrête celui d'où sort le son ([SleepTimer]). `now` : SystemClock.elapsedRealtime().
 */
sealed interface Sleep {
    data class At(val until: Long) : Sleep

    /** À la fin du titre. */
    data object End : Sleep

    /** Volume à appliquer (0 à 1). [rest] : ce qu'il reste du titre (s), null si on ne sait pas. */
    fun level(rest: Double?, now: Long): Float {
        val x = when (this) {
            is At -> (until - now) / 1000.0 / FADE
            End -> if (rest == null) 1.0 else rest / FADE_END
        }.coerceIn(0.0, 1.0)
        return (x * x).toFloat()
    }

    /** « 12 min », « Fin » : à côté de la lune. */
    fun short(now: Long): String = when (this) {
        is At -> "${((until - now + 59_999) / 60_000).coerceAtLeast(1)} min"
        End -> "Fin"
    }

    /** Tel qu'il circule entre les appareils : le temps qui reste, car leurs horloges diffèrent. */
    fun toJson(now: Long): JSONObject? = when (this) {
        is At -> if (until > now) JSONObject().put("left", (until - now) / 1000.0) else null
        End -> JSONObject().put("end", true)
    }

    companion object {
        /** Durées proposées, en minutes. */
        val CHOICES = listOf(15, 30, 60)

        /** Le son baisse pendant les dernières secondes : avant l'heure prévue, et avant la fin du titre. */
        const val FADE = 30.0
        const val FADE_END = 10.0

        fun after(minutes: Int, now: Long): Sleep = At(now + minutes * 60_000L)

        /** Reçu il y a [ageMs] ; null s'il n'y en a pas, ou plus. */
        fun parse(o: JSONObject?, ageMs: Long, now: Long): Sleep? {
            if (o == null) return null
            if (o.optBoolean("end")) return End
            val until = now - ageMs + (o.optDouble("left", 0.0) * 1000).toLong()
            return if (until > now) At(until) else null
        }
    }
}
