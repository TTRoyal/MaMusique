package com.ttroyal.mamusique.player

import com.ttroyal.mamusique.api.ApiQuota
import com.ttroyal.mamusique.auth.TokenStore
import kotlinx.coroutines.runBlocking
import okhttp3.Interceptor
import okhttp3.Response
import java.io.IOException

/**
 * Requêtes de musique (/streams/:id) : ajoute le jeton, toujours frais, et réessaie ce qui passe avec
 * un peu de patience. Le lecteur seul abandonne au bout de 3 s, avant la fin de la pause demandée.
 */
internal class MusicRequests(private val tokens: TokenStore, private val quota: ApiQuota = ApiQuota.shared) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        var renewed = false
        var tries = 0
        while (true) {
            while (true) {
                val wait = quota.take(music = true)
                if (wait == 0L) break
                pause(chain, wait)
            }
            val token = tokens.validAccessTokenBlocking()
            val req = chain.request().newBuilder().apply {
                if (token != null) header("Authorization", "Bearer $token")
            }.build()
            val res = chain.proceed(req)
            val again = when (res.code) {
                401 -> !renewed && token != null && runBlocking { tokens.refresh(token) } != null
                429, 500, 502, 503, 504 -> tries < 3
                else -> false
            }
            if (!again) return res
            res.close()
            when (res.code) {
                401 -> renewed = true
                429 -> { tries++; quota.refused(res.header("Retry-After")) }
                else -> pause(chain, 1000L shl tries++)
            }
        }
    }

    /** Attend, sauf si le titre n'est plus demandé. */
    private fun pause(chain: Interceptor.Chain, ms: Long) {
        val end = System.nanoTime() + ms * 1_000_000
        while (true) {
            if (chain.call().isCanceled()) throw IOException("Canceled")
            val left = (end - System.nanoTime()) / 1_000_000
            if (left <= 0) return
            Thread.sleep(left.coerceIn(1, 100))
        }
    }
}
