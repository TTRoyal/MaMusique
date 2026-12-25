package com.ttroyal.mamusique.api

/**
 * Limite de SB'Music : 40 requêtes par 30 s. Les pages en laissent [KEPT] à la musique, et tout
 * attend quand le serveur demande une pause (429). Mêmes règles que quota.rs (PC) et quota.js (web).
 */
class ApiQuota(private val now: () -> Long = { System.nanoTime() / 1_000_000 }) {
    private val sent = ArrayDeque<Long>()
    private var pausedUntil = Long.MIN_VALUE

    /** Prend une place : 0 si la requête peut partir, sinon le temps à attendre (ms) avant de redemander. */
    @Synchronized
    fun take(music: Boolean): Long {
        val t = now()
        while (sent.isNotEmpty() && t - sent.first() >= WINDOW_MS) sent.removeFirst()
        if (t < pausedUntil) return pausedUntil - t
        if (!music && sent.size >= LIMIT - KEPT) return sent[sent.size - (LIMIT - KEPT)] + WINDOW_MS - t
        sent.addLast(t)
        return 0
    }

    /**
     * Places libres tout de suite pour une page : une page faite de plusieurs recherches s'y
     * adapte au lieu d'attendre.
     */
    @Synchronized
    fun free(): Int {
        val t = now()
        return if (t < pausedUntil) 0 else (LIMIT - KEPT - sent.count { t - it < WINDOW_MS }).coerceAtLeast(0)
    }

    /** Le serveur a répondu 429. */
    @Synchronized
    fun refused(retryAfter: String?) {
        val secs = (retryAfter?.trim()?.toLongOrNull() ?: 5L).coerceIn(1, 30)
        pausedUntil = maxOf(pausedUntil, now() + secs * 1000)
    }

    /** Pour le compteur affiché : requêtes des 30 dernières secondes, et pause restante (ms). */
    @Synchronized
    fun used(): Pair<Int, Long> {
        val t = now()
        return sent.count { t - it < WINDOW_MS } to (if (pausedUntil > t) pausedUntil - t else 0L)
    }

    companion object {
        const val LIMIT = 40
        const val KEPT = 8
        const val WINDOW_MS = 30_000L
        val shared = ApiQuota()
    }
}
