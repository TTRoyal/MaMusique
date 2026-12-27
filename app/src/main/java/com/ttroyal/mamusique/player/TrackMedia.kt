package com.ttroyal.mamusique.player

import android.content.Context
import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.auto.ArtworkProvider
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.onair.isRadio
import com.ttroyal.mamusique.playlists.PlaylistCovers
import com.ttroyal.mamusique.api.Track
import org.json.JSONArray
import org.json.JSONObject

private const val EXTRA_ARTIST_ID = "artistId"
private const val EXTRA_ALBUM_ID = "albumId"
private const val EXTRA_DURATION = "duration"
private const val EXTRA_AUTO = "auto"
private const val EXTRA_CHOSEN = "chosen"
private const val EXTRA_PLACED = "placed"
private const val EXTRA_PLAYLIST = "playlist"
private const val EXTRA_THUMB = "thumb"
private const val EXTRA_URL = "url"

/** Titre ajouté par la suite automatique, pas choisi par toi. */
internal val MediaItem.isAuto get() = mediaMetadata.extras?.getBoolean(EXTRA_AUTO) == true

/** Playlist d'où vient le titre : ses réglages s'appliquent (transition, couleur, suite). */
internal val MediaItem.playlistId get() = mediaMetadata.extras?.getString(EXTRA_PLAYLIST)?.takeIf { !isAuto }

/** Titre déplacé par toi : les ajouts des invités ne passent pas devant. */
internal val MediaItem.isPlaced get() = mediaMetadata.extras?.getBoolean(EXTRA_PLACED) == true

/** Titre lancé par toi, un par un : il passe même si son style est coupé (voir StyleCuts). */
internal val MediaItem.isChosen get() = mediaMetadata.extras?.getBoolean(EXTRA_CHOSEN) == true

internal fun MediaItem.chosen(on: Boolean): MediaItem {
    val extras = Bundle(mediaMetadata.extras ?: Bundle.EMPTY).apply { if (on) putBoolean(EXTRA_CHOSEN, true) else remove(EXTRA_CHOSEN) }
    return buildUpon().setMediaMetadata(mediaMetadata.buildUpon().setExtras(extras).build()).build()
}

/** Le même titre, choisi par toi : ce n'est plus une suggestion. */
internal fun MediaItem.placed(): MediaItem {
    val extras = Bundle(mediaMetadata.extras ?: Bundle.EMPTY).apply { remove(EXTRA_AUTO); putBoolean(EXTRA_PLACED, true) }
    return buildUpon().setMediaMetadata(mediaMetadata.buildUpon().setExtras(extras).build()).build()
}

/** D'où vient le son : [url] pour une radio ou un épisode, sinon SB'Music. */
private fun MediaItem.Builder.setStream(id: String, url: String?) =
    if (isOnAirId(id)) setUri(url) else setUri(SbApi.streamUrl(id)).setMimeType("audio/ogg")

/** Le même titre, avec l'adresse de son flux : elle se perd entre l'interface et le service. */
internal fun MediaItem.withStream(): MediaItem =
    if (localConfiguration != null) this else buildUpon().setStream(mediaId, mediaMetadata.extras?.getString(EXTRA_URL)).build()

/** La même radio, avec le titre qui passe à l'antenne. */
internal fun MediaItem.withArtist(artist: String): MediaItem =
    buildUpon().setMediaMetadata(mediaMetadata.buildUpon().setArtist(artist).build()).build()

internal fun Track.toMediaItem(auto: Boolean = false, playlist: String? = null, chosen: Boolean = false): MediaItem =
    MediaItem.Builder()
        .setMediaId(id)
        .setStream(id, url)
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(title)
                .setArtist(artist)
                .setAlbumTitle(album)
                // Notification, écran verrouillé et Android Auto : la pochette en haute résolution
                // (via ArtworkProvider, qui retombe sur la miniature si besoin). L'URL d'origine
                // reste dans les extras pour l'appli.
                .setArtworkUri(thumbnail?.takeIf { it.startsWith("http") || PlaylistCovers.isOwn(it) }
                    ?.let { ArtworkProvider.uriFor(MaMusiqueApp.instance, PlaylistCovers.shown(id, it) ?: it) }
                    ?: thumbnail?.let(Uri::parse))
                .setExtras(Bundle().apply {
                    thumbnail?.let { putString(EXTRA_THUMB, it) }
                    putString(EXTRA_ARTIST_ID, artistId)
                    putString(EXTRA_ALBUM_ID, albumId)
                    duration?.let { putDouble(EXTRA_DURATION, it) }
                    if (auto) putBoolean(EXTRA_AUTO, true)
                    if (chosen) putBoolean(EXTRA_CHOSEN, true)
                    playlist?.let { putString(EXTRA_PLAYLIST, it) }
                    url?.let { putString(EXTRA_URL, it) }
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
    thumbnail = mediaMetadata.extras?.getString(EXTRA_THUMB)
        ?: mediaMetadata.artworkUri?.toString()?.let(ArtworkProvider::originalOf)?.removePrefix("logo:"),
    url = mediaMetadata.extras?.getString(EXTRA_URL),
)

/**
 * Mémorise la file de lecture (titres, position, provenance) pour la reprendre au
 * redémarrage de l'app, en pause, là où on s'était arrêté.
 * [name] : « playback », ou [PARTY] pour la file mise de côté pendant une soirée.
 */
internal class PlaybackMemory(context: Context, name: String = "playback") {
    companion object { const val PARTY = "partyAside" }

    private val prefs = context.getSharedPreferences(name, Context.MODE_PRIVATE)

    class Saved(val tracks: List<Track>, private val playlists: List<String?>, private val chosen: List<Boolean>, val index: Int, val positionMs: Long, val source: String?, val shuffle: Boolean, val repeatMode: Int) {
        fun items() = tracks.mapIndexed { i, t -> t.toMediaItem(playlist = playlists[i], chosen = chosen[i]) }
    }

    /** Mémorise la file de [player]. */
    fun save(player: Player) = save(
        (0 until player.mediaItemCount).map(player::getMediaItemAt),
        player.currentMediaItemIndex, player.currentPosition, player.shuffleModeEnabled, player.repeatMode,
    )

    private fun save(items: List<MediaItem>, index: Int, positionMs: Long, shuffle: Boolean, repeatMode: Int) {
        if (items.isEmpty()) return clear()
        val arr = JSONArray()
        // On garde au plus 200 titres autour du titre en cours.
        val from = (index - 50).coerceAtLeast(0)
        items.subList(from, minOf(items.size, from + 200)).forEach { item ->
            val t = item.toTrack()
            arr.put(JSONObject().apply {
                put("id", t.id); put("title", t.title); put("artist", t.artist)
                t.artistId?.let { put("artistId", it) }
                t.album?.let { put("album", it) }
                t.albumId?.let { put("albumId", it) }
                t.duration?.let { put("duration", it) }
                t.thumbnail?.let { put("thumbnail", it) }
                t.url?.let { put("url", it) }
                item.playlistId?.let { put("playlist", it) }
                if (item.isChosen) put("chosen", true)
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
                url = o.optString("url").ifEmpty { null },
            ).let { if (it.isRadio) it.copy(artist = it.album.orEmpty()) else it } // le titre à l'antenne a changé depuis
        }
        if (tracks.isEmpty()) null
        else Saved(
            tracks,
            tracks.indices.map { arr.getJSONObject(it).optString("playlist").ifEmpty { null } },
            tracks.indices.map { arr.getJSONObject(it).optBoolean("chosen") },
            prefs.getInt("index", 0).coerceIn(0, tracks.size - 1),
            prefs.getLong("position", 0L),
            source,
            prefs.getBoolean("shuffle", false),
            prefs.getInt("repeat", 0),
        )
    }.getOrNull()

    fun clear() = prefs.edit().clear().apply()
}
