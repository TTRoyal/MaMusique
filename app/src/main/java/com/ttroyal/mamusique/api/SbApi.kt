package com.ttroyal.mamusique.api

import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.auth.TokenStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.net.URLEncoder

class ApiException(val status: Int, message: String) : IOException(message)

/** Accès à l'API SB'Music v1. */
class SbApi(private val http: OkHttpClient, private val tokens: TokenStore) {

    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private val N = Normalize

    private fun enc(s: String) = URLEncoder.encode(s, "UTF-8").replace("+", "%20")

    /**
     * Appel authentifié.
     * - 401 : rafraîchit le token puis réessaie une fois.
     * - 429 : attend `Retry-After` (max 30 s) puis réessaie une fois.
     */
    private suspend fun call(path: String, method: String = "GET", retry: Boolean = true): JsonElement? {
        val token = tokens.validAccessToken() ?: throw ApiException(401, "Non connecté")
        val req = Request.Builder()
            .url(Config.API_BASE + path)
            .header("Accept", "application/json")
            .header("Authorization", "Bearer $token")
            .method(method, if (method == "GET") null else ByteArray(0).toRequestBody())
            .build()

        val (code, retryAfter, text) = withContext(Dispatchers.IO) {
            http.newCall(req).execute().use { Triple(it.code, it.header("Retry-After"), it.body.string()) }
        }
        if (code == 401 && retry) {
            if (tokens.refresh(token) != null) return call(path, method, retry = false)
        }
        if (code == 429 && retry) {
            delay((retryAfter?.toLongOrNull() ?: 5L).coerceIn(1, 30) * 1000)
            return call(path, method, retry = false)
        }
        val body = if (text.isBlank()) null else runCatching { json.parseToJsonElement(text) }.getOrNull()
        if (code !in 200..299) {
            val msg = ((body as? JsonObject)?.get("error") as? JsonPrimitive)?.content ?: "Erreur $code"
            throw ApiException(code, msg)
        }
        return body
    }

    /* ---------- Recherche & catalogue ---------- */

    suspend fun search(q: String, limit: Int = 20): SearchResults {
        val res = call("/search?q=${enc(q)}&type=track,artist,album&limit=$limit") as? JsonObject
        return SearchResults(
            tracks = N.items(res?.get("tracks")).map(N::track),
            artists = N.items(res?.get("artists")).map(N::artist),
            albums = N.items(res?.get("albums")).map(N::album),
        )
    }

    suspend fun album(id: String): AlbumPage = coroutineScope {
        val a = async { call("/albums/${enc(id)}") }
        val t = async { call("/albums/${enc(id)}/tracks") }
        val info = N.album(N.unwrap(a.await(), "album") ?: JsonObject(emptyMap()))
        val tracks = N.items(t.await(), "tracks").map(N::track).map {
            it.copy(album = it.album ?: info.title, thumbnail = it.thumbnail ?: info.image)
        }
        AlbumPage(info, tracks)
    }

    suspend fun artist(id: String): ArtistPage = coroutineScope {
        val e = enc(id)
        val a = async { call("/artists/$e") }
        val top = async { runCatching { call("/artists/$e/top-tracks") }.getOrNull() }
        val albums = async { runCatching { call("/artists/$e/albums") }.getOrNull() }
        ArtistPage(
            artist = N.artist(N.unwrap(a.await(), "artist") ?: JsonObject(emptyMap())),
            topTracks = N.items(top.await(), "tracks").map(N::track),
            albums = N.items(albums.await(), "albums").map(N::album),
        )
    }

    suspend fun newReleases(): List<Album> = N.items(call("/browse/new-releases"), "albums").map(N::album)

    /* ---------- Bibliothèque ---------- */

    suspend fun me(): User = N.user(call("/me"))

    suspend fun likedTracks(): List<Track> = N.items(call("/me/tracks"), "tracks").map(N::track)

    suspend fun recentlyPlayed(): List<Track> =
        N.items(call("/me/player/recently-played"), "tracks").map(N::track)

    suspend fun setLiked(ids: List<String>, like: Boolean) {
        call("/me/tracks?ids=${ids.joinToString(",") { enc(it) }}", if (like) "PUT" else "DELETE")
    }

    suspend fun areLiked(ids: List<String>): List<Boolean> =
        N.booleans(call("/me/tracks/contains?ids=${ids.joinToString(",") { enc(it) }}"), ids)

    /* ---------- Playlists ---------- */

    suspend fun myPlaylists(): List<Playlist> = N.items(call("/me/playlists"), "playlists").map(N::playlist)

    suspend fun playlist(id: String): PlaylistPage {
        val res = call("/playlists/${enc(id)}")
        val p = N.unwrap(res, "playlist") ?: JsonObject(emptyMap())
        val tracksEl = (p as? JsonObject)?.get("tracks")
        val list = N.items(tracksEl, "tracks").ifEmpty { N.items(res, "tracks") }
        return PlaylistPage(N.playlist(p), list.map(N::track))
    }

    companion object {
        /** URL du flux audio (Ogg/Opus, Range supporté). À appeler avec le header Authorization. */
        fun streamUrl(trackId: String) =
            "${Config.API_BASE}/streams/${URLEncoder.encode(trackId, "UTF-8").replace("+", "%20")}"
    }
}
