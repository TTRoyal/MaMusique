package com.ttroyal.mamusique.ui.screens

import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.ui.components.PageCache
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import java.time.LocalDate
import kotlin.random.Random

/** Mix du jour : recommandations de l'API, ou à défaut un mélange de tes tops et écoutes récentes. */
class Mix(val tracks: List<Track>, val fromApi: Boolean, val note: String? = null)

/**
 * Construit le mix à partir de « graines » (tes titres et artistes les plus écoutés).
 * Les listes déjà chargées par l'accueil peuvent être passées pour éviter des appels en double.
 */
suspend fun loadMix(
    api: SbApi,
    topTracks: List<Track>? = null,
    topArtistIds: List<String>? = null,
    recent: List<Track>? = null,
): Mix = coroutineScope {
    val tt = async { topTracks ?: runCatching { api.topTracks() }.getOrDefault(emptyList()) }
    val ta = async { topArtistIds ?: runCatching { api.topArtists().map { it.id } }.getOrDefault(emptyList()) }
    val rc = async { recent ?: runCatching { api.recentlyPlayed() }.getOrDefault(emptyList()) }
    val seedTracks = tt.await().map { it.id }.ifEmpty { rc.await().map { it.id } }.distinct()
    // Les titres « Je n'aime pas » ne reviennent jamais dans le mix.
    val recs = com.ttroyal.mamusique.api.Dislikes.filter(runCatching { api.recommendations(seedTracks, ta.await()) }.getOrDefault(emptyList()))
    val mix = if (recs.isNotEmpty()) Mix(recs, fromApi = true) else {
        // Même mélange toute la journée, nouveau mélange le lendemain.
        var pool = (tt.await() + rc.await()).filter { it.id.isNotEmpty() }.distinctBy { it.id }
        // Rien dans tes tops ni ton historique : on part de tes titres likés.
        if (pool.size < 10) pool = (pool + runCatching { api.likedTracks() }.getOrDefault(emptyList()))
            .filter { it.id.isNotEmpty() }.distinctBy { it.id }
        Mix(com.ttroyal.mamusique.api.Dislikes.filter(pool).shuffled(Random(LocalDate.now().toEpochDay())).take(30), fromApi = false, note = api.lastRecommendationError)
    }
    PageCache.put("mix", mix)
    mix
}
