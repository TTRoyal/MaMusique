package com.ttroyal.mamusique.api

import android.util.Log
import com.ttroyal.mamusique.BuildConfig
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

    /** Dernière réponse brute reçue (pour le diagnostic). */
    @Volatile private var lastRaw: String? = null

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
        Log.d(TAG, "$method $path -> $code ${text.take(2000)}")
        lastRaw = "HTTP $code\n" + text.take(3000)
        val body = if (text.isBlank()) null else runCatching { json.parseToJsonElement(text) }.getOrNull()
        if (code !in 200..299) {
            val msg = ((body as? JsonObject)?.get("error") as? JsonPrimitive)?.content ?: "Erreur $code"
            // En debug, on montre aussi la requête pour aider au diagnostic.
            throw ApiException(code, if (BuildConfig.DEBUG) "$msg\n($method $path → HTTP $code)" else msg)
        }
        return body
    }

    /* ---------- Recherche & catalogue ---------- */

    /**
     * Recherche. Requête de la doc : `type=track,artist,album`. Si l'API renvoie une réponse
     * vide (`{}` observé), on réessaie type par type, puis sans `type`.
     */
    suspend fun search(q: String, limit: Int = 20): SearchResults {
        val base = "/search?q=${enc(q)}&limit=$limit"
        val log = StringBuilder()
        suspend fun attempt(path: String): SearchResults {
            val r = N.searchResults(call(path))
            log.append("GET ").append(path).append('\n').append(lastRaw ?: "").append("\n\n")
            return r
        }
        fun SearchResults.isEmpty() = tracks.isEmpty() && artists.isEmpty() && albums.isEmpty()

        var r = attempt("$base&type=track,artist,album")
        if (r.isEmpty()) {
            val perType = listOf("track", "artist", "album").map { t ->
                runCatching { attempt("$base&type=$t") }.getOrNull()
            }
            r = SearchResults(
                tracks = perType.flatMap { it?.tracks.orEmpty() }.distinctBy { it.id },
                artists = perType.flatMap { it?.artists.orEmpty() }.distinctBy { it.id },
                albums = perType.flatMap { it?.albums.orEmpty() }.distinctBy { it.id },
            )
        }
        if (r.isEmpty()) r = runCatching { attempt(base) }.getOrDefault(r)
        Log.d(TAG, "search '$q' -> ${r.tracks.size} titres, ${r.artists.size} artistes, ${r.albums.size} albums")
        return if (r.isEmpty()) r.copy(raw = log.toString().trim()) else r
    }

    private suspend fun albumById(id: String): AlbumPage = coroutineScope {
        val a = async { call("/albums/${enc(id)}") }
        val t = async { runCatching { call("/albums/${enc(id)}/tracks") }.getOrNull() }
        val albumJson = a.await()
        val info = N.album(N.unwrap(albumJson, "album") ?: JsonObject(emptyMap())).let { if (it.id.isEmpty()) it.copy(id = id) else it }
        // Les titres peuvent venir de /albums/:id/tracks ou être inclus dans /albums/:id.
        val list = N.items(t.await(), "tracks").ifEmpty { N.items((N.unwrap(albumJson, "album") as? JsonObject)?.get("tracks"), "tracks") }
        val tracks = list.map(N::track).map {
            it.copy(album = it.album ?: info.title, albumId = it.albumId ?: info.id, thumbnail = it.thumbnail ?: info.image)
        }
        AlbumPage(info, tracks)
    }

    /**
     * Page album. Si l'id n'est pas un album (404, ex. un single des nouveautés qui est en
     * fait un titre), on regarde s'il s'agit d'un titre et on ouvre son album, ou le titre seul.
     */
    suspend fun album(id: String): AlbumPage = try {
        albumById(id)
    } catch (e: ApiException) {
        if (e.status != 404) throw e
        val trackJson = runCatching { call("/tracks/${enc(id)}") }.getOrNull() ?: throw e
        val track = N.track(N.unwrap(trackJson, "track") ?: throw e).let { if (it.id.isEmpty()) it.copy(id = id) else it }
        val albumId = track.albumId
        if (albumId != null && albumId != id) runCatching { albumById(albumId) }.getOrNull()
            ?: AlbumPage(Album(id, track.album ?: track.title, track.artist, track.thumbnail), listOf(track))
        else AlbumPage(Album(id, track.album ?: track.title, track.artist, track.thumbnail), listOf(track))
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

    /** Albums enregistrés (`/me/albums`, éléments `{ album }` ou albums directs). */
    suspend fun savedAlbums(): List<Album> =
        N.items(call("/me/albums"), "albums").map { N.album((it as? JsonObject)?.get("album") ?: it) }

    suspend fun setAlbumSaved(id: String, save: Boolean) {
        call("/me/albums?ids=${enc(id)}", if (save) "PUT" else "DELETE")
    }

    /** Artistes suivis (`/me/following`). */
    suspend fun followedArtists(): List<Artist> =
        N.items(call("/me/following?type=artist"), "artists").map { N.artist((it as? JsonObject)?.get("artist") ?: it) }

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
        const val TAG = "SbApi"

        /** URL du flux audio (Ogg/Opus, Range supporté). À appeler avec le header Authorization. */
        fun streamUrl(trackId: String) =
            "${Config.API_BASE}/streams/${URLEncoder.encode(trackId, "UTF-8").replace("+", "%20")}"
    }
}
