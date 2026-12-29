package com.ttroyal.mamusique.player

import androidx.compose.runtime.mutableStateMapOf
import com.ttroyal.mamusique.api.ApiQuota
import com.ttroyal.mamusique.api.Dislikes
import com.ttroyal.mamusique.api.HomeRows
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Song
import com.ttroyal.mamusique.api.Track
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.supervisorScope

/**
 * Joue une liste de titres Deezer (playlists toutes prêtes, top du moment) : les premiers titres sont
 * cherchés sur SB'Music, puis les suivants par petits lots quand la file se termine, pour ne pas
 * dépasser la limite de requêtes. Comme pc/src/player/feed.rs et web/public/js/ready-play.js.
 * Fil principal seulement.
 */
object SongFeed {
    /** Lots essayés d'affilée quand SB'Music n'a aucun titre d'un lot. */
    private const val DIGS = 3

    /** Ce qui reste à jouer de la dernière liste lancée. [given] : les titres déjà donnés. */
    private class Feed(val source: String, val songs: List<Song>, var at: Int, val given: HashSet<String>)
    private var feed: Feed? = null

    /** Titres déjà trouvés sur SB'Music. Un titre pas trouvé n'est pas retenu : il sera cherché de nouveau. */
    val found = mutableStateMapOf<Song, Track>()

    /** Ce titre seul sur SB'Music, cherché s'il n'est pas déjà connu. */
    suspend fun one(api: SbApi, s: Song): Track =
        found[s] ?: api.findSong(s, urgent = true)?.also { found[s] = it } ?: throw missing(s)

    private fun missing(s: Song) = IllegalStateException("SB’Music n’a pas « ${s.title} ».")

    /** Les titres à partir de [at], autant que les requêtes libres le permettent. Le premier passe devant les pages. */
    private suspend fun find(api: SbApi, songs: List<Song>, at: Int): List<Result<Track?>> = supervisorScope {
        songs.drop(at).take(HomeRows.topCount(ApiQuota.shared.free())).mapIndexed { k, s ->
            async { found[s] ?: api.findSong(s, urgent = k == 0)?.also { found[s] = it } }
        }.map { job -> runCatching { job.await() } }
    }

    /** Le premier lot où SB'Music a des titres, et où reprendre ensuite. [skip] : déjà dans la file. */
    private suspend fun dig(api: SbApi, songs: List<Song>, from: Int, skip: Set<String>): Pair<List<Track>, Int> {
        var at = from
        repeat(DIGS) {
            if (at >= songs.size) return@repeat
            val batch = find(api, songs, at)
            // L'erreur du premier (hors ligne, accès refusé…) explique mieux que « pas trouvé ».
            batch[0].getOrThrow()
            at += batch.size
            val tracks = Dislikes.filter(batch.mapNotNull { it.getOrNull() }).filter { it.id !in skip }.distinctBy { it.id }
            if (tracks.isNotEmpty()) return tracks to at
        }
        return emptyList<Track>() to at
    }

    /** Les titres à lancer à partir de [i]. [touched] : ce titre-là précisément, sinon le premier trouvé. */
    suspend fun start(api: SbApi, source: String, songs: List<Song>, i: Int = 0, touched: Boolean = false): List<Track> {
        val before = api.received.get()
        val (tracks, at) = if (touched) {
            val batch = find(api, songs, i)
            val first = batch[0].getOrThrow() ?: throw missing(songs[i])
            (listOf(first) + Dislikes.filter(batch.drop(1).mapNotNull { it.getOrNull() })).distinctBy { it.id } to i + batch.size
        } else dig(api, songs, i, emptySet())
        if (tracks.isEmpty()) throw IllegalStateException("SB’Music n’a trouvé aucun de ces titres. Réessaie plus tard. (${api.received.get() - before} résultats reçus)")
        feed = Feed(source, songs, at, tracks.mapTo(HashSet()) { it.id })
        return tracks
    }

    /** Reste-t-il des titres de cette liste ? [playing] : le titre en cours, qui doit en venir. */
    fun has(source: String?, playing: String): Boolean = feed?.let { it.source == source && playing in it.given && it.at < it.songs.size } == true

    /** Le lot suivant, vide quand la liste est finie. [skip] : identifiants déjà dans la file. */
    suspend fun more(api: SbApi, skip: Set<String>): List<Track> {
        val f = feed ?: return emptyList()
        val (tracks, at) = dig(api, f.songs, f.at, skip)
        f.at = at
        tracks.forEach { f.given += it.id }
        return tracks
    }
}
