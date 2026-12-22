package com.ttroyal.mamusique.player

import android.content.Context
import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import org.json.JSONArray
import org.json.JSONObject

private const val EXTRA_ARTIST_ID = "artistId"
private const val EXTRA_ALBUM_ID = "albumId"
private const val EXTRA_DURATION = "duration"
private const val EXTRA_AUTO = "auto"
private const val EXTRA_PLACED = "placed"

/** Titre ajouté par la suite automatique, pas choisi par toi. */
internal val MediaItem.isAuto get() = mediaMetadata.extras?.getBoolean(EXTRA_AUTO) == true

/** Titre déplacé par toi : les ajouts des invités ne passent pas devant. */
internal val MediaItem.isPlaced get() = mediaMetadata.extras?.getBoolean(EXTRA_PLACED) == true

/** Le même titre, choisi par toi : ce n'est plus une suggestion. */
internal fun MediaItem.placed(): MediaItem {
    val extras = Bundle(mediaMetadata.extras ?: Bundle.EMPTY).apply { remove(EXTRA_AUTO); putBoolean(EXTRA_PLACED, true) }
    return buildUpon().setMediaMetadata(mediaMetadata.buildUpon().setExtras(extras).build()).build()
}

internal fun Track.toMediaItem(auto: Boolean = false): MediaItem =
    MediaItem.Builder()
        .setMediaId(id)
        .setUri(SbApi.streamUrl(id))
        .setMimeType("audio/ogg")
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(title)
                .setArtist(artist)
                .setAlbumTitle(album)
                .setArtworkUri(thumbnail?.let(Uri::parse))
                .setExtras(Bundle().apply {
                    putString(EXTRA_ARTIST_ID, artistId)
                    putString(EXTRA_ALBUM_ID, albumId)
                    duration?.let { putDouble(EXTRA_DURATION, it) }
                    if (auto) putBoolean(EXTRA_AUTO, true)
                })
                .build(),
        )
        .build()

internal fun MediaItem.toTrack(): Track = Track(
    id = mediaId,
    title = mediaMetadata.title?.toString() ?: "",
    artist = mediaMetadata.artist?.toString() ?: "",
    artistId = mediaMetadata.extras?.getString(EXTRA_ARTIST_ID),
    album = mediaMetadata.albumTitle?.toString(),
    albumId = mediaMetadata.extras?.getString(EXTRA_ALBUM_ID),
    duration = mediaMetadata.extras?.takeIf { it.containsKey(EXTRA_DURATION) }?.getDouble(EXTRA_DURATION),
    thumbnail = mediaMetadata.artworkUri?.toString(),
)

/**
 * Mémorise la file de lecture (titres, position, provenance) pour la reprendre au
 * redémarrage de l'app, en pause, là où on s'était arrêté.
 * [name] : « playback », ou [PARTY] pour la file mise de côté pendant une soirée.
 */
internal class PlaybackMemory(context: Context, name: String = "playback") {
    companion object { const val PARTY = "partyAside" }

    private val prefs = context.getSharedPreferences(name, Context.MODE_PRIVATE)

    class Saved(val tracks: List<Track>, val index: Int, val positionMs: Long, val source: String?, val shuffle: Boolean, val repeatMode: Int)

    fun save(tracks: List<Track>, index: Int, positionMs: Long, shuffle: Boolean, repeatMode: Int) {
        if (tracks.isEmpty()) return clear()
        val arr = JSONArray()
        // On garde au plus 200 titres autour du titre en cours.
        val from = (index - 50).coerceAtLeast(0)
        val slice = tracks.subList(from, minOf(tracks.size, from + 200))
        slice.forEach { t ->
            arr.put(JSONObject().apply {
                put("id", t.id); put("title", t.title); put("artist", t.artist)
                t.artistId?.let { put("artistId", it) }
                t.album?.let { put("album", it) }
                t.albumId?.let { put("albumId", it) }
                t.duration?.let { put("duration", it) }
                t.thumbnail?.let { put("thumbnail", it) }
            })
        }
        prefs.edit()
            .putString("tracks", arr.toString())
            .putInt("index", index - from)
            .putLong("position", positionMs)
            .putBoolean("shuffle", shuffle)
            .putInt("repeat", repeatMode)
            .apply()
    }

    fun savePosition(positionMs: Long) = prefs.edit().putLong("position", positionMs).apply()

    var source: String?
        get() = prefs.getString("source", null)
        set(v) { prefs.edit().putString("source", v).apply() }

    fun load(): Saved? = runCatching {
        val arr = JSONArray(prefs.getString("tracks", null) ?: return null)
        val tracks = (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            Track(
                id = o.getString("id"),
                title = o.optString("title"),
                artist = o.optString("artist"),
                artistId = o.optString("artistId").ifEmpty { null },
                album = o.optString("album").ifEmpty { null },
                albumId = o.optString("albumId").ifEmpty { null },
                duration = if (o.has("duration")) o.getDouble("duration") else null,
                thumbnail = o.optString("thumbnail").ifEmpty { null },
            )
        }
        if (tracks.isEmpty()) null
        else Saved(
            tracks,
            prefs.getInt("index", 0).coerceIn(0, tracks.size - 1),
            prefs.getLong("position", 0L),
            source,
            prefs.getBoolean("shuffle", false),
            prefs.getInt("repeat", 0),
        )
    }.getOrNull()

    fun clear() = prefs.edit().clear().apply()
}
