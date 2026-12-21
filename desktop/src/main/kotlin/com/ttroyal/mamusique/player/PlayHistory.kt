package com.ttroyal.mamusique.player

import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.system.AppDirs
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.io.File

@Serializable
data class StoredTrack(
    val id: String, val title: String, val artist: String,
    val artistId: String? = null, val album: String? = null, val albumId: String? = null,
    val duration: Double? = null, val thumbnail: String? = null, val at: Long = 0,
) {
    fun toTrack() = Track(id, title, artist, artistId, album, albumId, duration, thumbnail)
    companion object {
        fun of(t: Track, at: Long = 0) = StoredTrack(t.id, t.title, t.artist, t.artistId, t.album, t.albumId, t.duration, t.thumbnail, at)
    }
}

internal val storeJson = Json { ignoreUnknownKeys = true; encodeDefaults = false }

/**
 * Historique d'écoute gardé sur le PC : l'API ne note pas toujours les titres joués via
 * /streams dans /me/player/recently-played.
 */
object PlayHistory {
    private const val MAX = 200
    private val file get() = File(AppDirs.data, "history.json")

    @Synchronized
    fun load(): List<Pair<Track, Long>> = runCatching {
        storeJson.decodeFromString(ListSerializer(StoredTrack.serializer()), file.readText()).map { it.toTrack() to it.at }
    }.getOrDefault(emptyList())

    @Synchronized
    fun record(t: Track) {
        if (t.id.isEmpty()) return
        val list = load()
        if (list.firstOrNull()?.first?.id == t.id) return
        val next = (listOf(t to System.currentTimeMillis()) + list).take(MAX).map { (tr, at) -> StoredTrack.of(tr, at) }
        runCatching { file.writeText(storeJson.encodeToString(ListSerializer(StoredTrack.serializer()), next)) }
    }
}
