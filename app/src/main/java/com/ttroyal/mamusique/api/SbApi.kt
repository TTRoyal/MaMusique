package com.ttroyal.mamusique.api

import android.util.Log
import com.ttroyal.mamusique.BuildConfig
import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.auth.TokenStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.net.URLEncoder
import java.util.concurrent.atomic.AtomicInteger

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
     * - 429 : attend `Retry-After` (max 30 s) puis réessaie une fois. [ApiQuota] évite d'en arriver là.
     *
     * [urgent] : un appui (aimer, ajouter…) n'attend pas derrière les pages.
     */
    private suspend fun call(path: String, method: String = "GET", body: JsonElement? = null, retry: Boolean = true, urgent: Boolean = method != "GET"): JsonElement? {
        val token = tokens.validAccessToken() ?: throw ApiException(401, "Non connecté")
        val req = Request.Builder()
            .url(Config.API_BASE + path)
            .header("Accept", "application/json")
            .header("Authorization", "Bearer $token")
            .method(
                method,
                when {
                    method == "GET" -> null
                    body != null -> body.toString().toRequestBody("application/json; charset=utf-8".toMediaType())
                    else -> ByteArray(0).toRequestBody()
                },
            )
            .build()

        while (true) {
            val wait = ApiQuota.shared.take(music = urgent)
            if (wait == 0L) break
            delay(wait)
        }
        val (code, retryAfter, text) = withContext(Dispatchers.IO) {
            http.newCall(req).execute().use { Triple(it.code, it.header("Retry-After"), it.body.string()) }
        }
        if (code == 401 && retry) {
            if (tokens.refresh(token) != null) return call(path, method, body, retry = false, urgent = urgent)
        }
        if (code == 429 && retry) {
            ApiQuota.shared.refused(retryAfter)
            return call(path, method, body, retry = false, urgent = urgent)
        }
        Log.d(TAG, "$method $path -> $code ${text.take(2000)}")
        lastRaw = "HTTP $code\n" + text.take(3000)
        val parsed = if (text.isBlank()) null else runCatching { json.parseToJsonElement(text) }.getOrNull()
        if (code !in 200..299) {
            val o = parsed as? JsonObject
            fun field(k: String) = (o?.get(k) as? JsonPrimitive)?.content
            val msg = listOfNotNull(field("error"), field("error_description") ?: field("message") ?: field("detail"))
                .distinct().joinToString(" : ").ifBlank { text.take(200).ifBlank { "Erreur $code" } }
            // App perso : on montre toujours la requête, utile pour deviner les formats non documentés.
            throw ApiException(code, "$msg\n($method ${path.substringBefore('?')} → HTTP $code)")
        }
        return parsed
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

    /**
     * Recherche de l'écran Recherche : titres, artistes et albums. [search] reste la réponse
     * brute de SB'Music (les pages artistes construites par leur nom s'en servent).
     */
    suspend fun searchAll(q: String): SearchResults = coroutineScope {
        val known = async { publicArtists(q) }
        val r = search(q, limit = 50)
        val artists = SearchExtras.artists(q, r.artists, r.tracks, known.await())
            // Photos manquantes : une recherche publique par nom, en parallèle.
            .map { a -> async { if (a.image.isNullOrBlank()) a.copy(image = deezerPhoto(a.name)) else a } }
            .awaitAll()
        r.copy(tracks = r.tracks.distinctBy { it.id }, artists = artists, albums = SearchExtras.albums(q, r.albums, r.tracks))
    }

    /** Artistes du catalogue public Deezer (tolère les fautes de frappe). Vide en cas d'échec. */
    private suspend fun publicArtists(q: String): List<PublicArtist> = withContext(Dispatchers.IO) {
        runCatching {
            val req = Request.Builder().url("https://api.deezer.com/search/artist?q=${enc(q)}&limit=10").build()
            val call = http.newCall(req).apply { timeout().timeout(4, java.util.concurrent.TimeUnit.SECONDS) }
            call.execute().use { res ->
                val data = (Json.parseToJsonElement(res.body.string()) as? JsonObject)?.get("data") as? JsonArray
                data.orEmpty().mapNotNull { el ->
                    val o = el as? JsonObject ?: return@mapNotNull null
                    fun field(k: String) = (o[k] as? JsonPrimitive)?.content
                    PublicArtist(
                        name = field("name") ?: return@mapNotNull null,
                        // « /artist// » : image vide de Deezer.
                        image = field("picture_xl")?.takeIf { it.isNotBlank() && "/artist//" !in it },
                        fans = field("nb_fan")?.toLongOrNull() ?: 0,
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    /**
     * Toutes les chansons d'un artiste : celles de sa page d'abord (même ordre), puis la suite
     * de la recherche sur son nom, puis les titres de ses albums. Appelé seulement quand on
     * déplie la liste : jusqu'à une vingtaine de requêtes (l'API en accepte 40 par 30 s).
     */
    suspend fun allArtistTracks(page: ArtistPage): List<Track> = coroutineScope {
        val name = page.artist.name
        val found = page.topTracks.toMutableList()
        val seen = HashSet<String>()
        for (i in 0 until 4) {
            val res = attempt { call("/search?q=${enc(name)}&type=track&limit=50&offset=${i * 50}") } ?: break
            val tracks = N.searchResults(res).tracks
            found += tracks
            // `offset` n'est pas documenté : s'il est ignoré, la même page revient et on s'arrête.
            if (tracks.count { seen.add(it.id) } == 0) break
        }
        val more = if (ArtistNames.isByName(page.artist.id)) emptyList()
        else attempt { allPages("/artists/${enc(page.artist.id)}/albums", "albums") }.orEmpty().map(N::album)
        val albums = (page.albums + more + SearchExtras.albums("", emptyList(), SearchExtras.songsOf(name, found)))
            .filter { it.id.isNotBlank() }
            .distinctBy { it.id }
            .distinctBy { SearchExtras.fold(it.title) }
            .take(15)
        for (group in albums.chunked(4)) {
            group.map { a ->
                // Album connu par un de ses titres : une seule recherche, au lieu des quatre
                // requêtes de la page album.
                val song = found.firstOrNull { it.id == a.id }
                async { (if (song != null) attempt { albumTracksByName(song) } else attempt { album(a.id).tracks }).orEmpty() }
            }.awaitAll().flatten()
                // Titres d'album livrés sans artiste : ce sont ceux de l'artiste de la page.
                .mapTo(found) { if (it.artist.isBlank()) it.copy(artist = name) else it }
        }
        val songs = (page.topTracks + SearchExtras.songsOf(name, hydrate(found)))
            .distinctBy { it.id }
            .distinctBy { SearchExtras.fold(it.title) }
        SearchExtras.byPopularity(songs, popularTitles(name))
    }

    /** null en cas d'erreur, sans avaler l'annulation (page quittée). */
    private suspend fun <T> attempt(block: suspend () -> T): T? = try {
        block()
    } catch (e: kotlinx.coroutines.CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }

    /** Titres du même album que [t], trouvés par la recherche (au moins [t]). */
    private suspend fun albumTracksByName(t: Track): List<Track> {
        val album = t.album?.takeIf { it.isNotBlank() } ?: return listOf(t)
        val artist = ArtistNames.split(t.artist).first()
        val found = runCatching { search("$album $artist", limit = 50).tracks }.getOrDefault(emptyList()).filter { x ->
            x.album != null && SearchExtras.fold(x.album) == SearchExtras.fold(album) &&
                ArtistNames.split(x.artist).any { SearchExtras.fold(it) == SearchExtras.fold(artist) }
        }
        return (if (found.any { it.id == t.id }) found else listOf(t) + found).distinctBy { it.id }
    }

    private suspend fun albumById(id: String): AlbumPage = coroutineScope {
        val a = async { call("/albums/${enc(id)}") }
        val t = async { runCatching { JsonArray(allPages("/albums/${enc(id)}/tracks", "tracks")) }.getOrNull() }
        val albumJson = a.await()
        val raw = N.album(N.unwrap(albumJson, "album") ?: JsonObject(emptyMap())).let { if (it.id.isEmpty()) it.copy(id = id) else it }
        // Les titres peuvent venir de /albums/:id/tracks ou être inclus dans /albums/:id.
        val list = N.items(t.await(), "tracks").ifEmpty { N.items((N.unwrap(albumJson, "album") as? JsonObject)?.get("tracks"), "tracks") }
        val read = list.map(N::track)
        val info = if (raw.title != N.UNNAMED_ALBUM) raw else raw.copy(title = read.firstNotNullOfOrNull { it.album } ?: raw.title)
        val tracks = read.map {
            it.copy(album = it.album ?: info.title, albumId = it.albumId ?: info.id, thumbnail = it.thumbnail ?: info.image)
        }
        AlbumPage(info, tracks)
    }

    /**
     * Page album. Si l'id n'est pas un album (404, ex. un single des nouveautés qui est en
     * fait un titre), on regarde s'il s'agit d'un titre et on ouvre son album, ou le titre seul.
     * Une sortie vue sur l'accueil est connue par son artiste et son titre ([HomeRows.releaseId]).
     */
    suspend fun album(id: String): AlbumPage = try {
        HomeRows.releaseOf(id)?.let { (artist, title) -> releaseAlbum(artist, title) } ?: albumById(id)
    } catch (e: ApiException) {
        if (e.status != 404) throw e
        val trackJson = runCatching { call("/tracks/${enc(id)}") }.getOrNull() ?: throw e
        val track = N.track(N.unwrap(trackJson, "track") ?: throw e).let { if (it.id.isEmpty()) it.copy(id = id) else it }
        val albumId = track.albumId
        if (albumId != null && albumId != id) runCatching { albumById(albumId) }.getOrNull()
            ?: AlbumPage(Album(id, track.album ?: track.title, track.artist, track.thumbnail), albumTracksByName(track))
        // Titre sans id d'album : on rassemble les titres du même album par la recherche.
        else AlbumPage(Album(id, track.album ?: track.title, track.artist, track.thumbnail), albumTracksByName(track))
    }

    private suspend fun releaseAlbum(artist: String, title: String): AlbumPage {
        // Le titre seul peut sortir quand le titre et l'artiste ensemble ne donnent rien.
        val id = HomeRows.findRelease(artist, title, search("$title $artist", limit = 50))
            ?: HomeRows.findRelease(artist, title, search(title, limit = 50)) ?: throw IOException("SB’Music n’a pas encore « $title » de $artist.")
        return album(id)
    }

    /** Page d'un artiste, titres du plus au moins populaire. */
    suspend fun artist(id: String): ArtistPage {
        val page = artistUnsorted(id)
        return page.copy(topTracks = SearchExtras.byPopularity(page.topTracks, popularTitles(page.artist.name)))
    }

    /** Liste « data » d'une réponse du catalogue public Deezer (hors du thread principal). */
    private fun publicData(url: String, seconds: Long = 3): List<JsonObject> {
        val call = http.newCall(Request.Builder().url(url).build())
        call.timeout().timeout(seconds, java.util.concurrent.TimeUnit.SECONDS)
        return call.execute().use { res ->
            ((Json.parseToJsonElement(res.body.string()) as? JsonObject)?.get("data") as? JsonArray).orEmpty().filterIsInstance<JsonObject>()
        }
    }

    private fun JsonObject.field(k: String) = (this[k] as? JsonPrimitive)?.content

    /** La forme de [FORMS] qui a donné des titres, null tant qu'on ne sait pas. */
    @Volatile private var form: Int? = null
    private val learning = Mutex()

    /** Titres reçus de SB'Music depuis le lancement : dit si un échec vient d'une réponse vide. */
    val received = AtomicInteger()

    /**
     * Titres trouvés pour ces mots, avec la forme qui marche. Tant qu'elle n'est pas connue, une seule
     * recherche à la fois essaie toutes les formes et les autres l'attendent, pour ménager le quota.
     * [every] : essayer toutes les formes même si elle est connue.
     */
    private suspend fun tracksNamed(name: String, every: Boolean, urgent: Boolean = false): List<Track> =
        if (form != null) ask(name, every, urgent) else learning.withLock { ask(name, every || form == null, urgent) }

    private suspend fun ask(name: String, every: Boolean, urgent: Boolean): List<Track> {
        val first = form ?: 0
        for (i in if (every) (listOf(first) + FORMS.indices).distinct() else listOf(first)) {
            val answer = try {
                call("/search?q=${enc(name)}&limit=50${FORMS[i]}", urgent = urgent)
            } catch (e: IOException) {
                // Seule l'erreur de la première forme compte : les autres peuvent être refusées.
                if (i == first) throw e else null
            }
            val tracks = N.searchResults(answer).tracks
            if (tracks.isNotEmpty()) {
                form = i
                received.addAndGet(tracks.size)
                return tracks
            }
        }
        return emptyList()
    }

    /** Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data » : on redemande une fois. */
    private suspend fun deezer(url: String): List<JsonObject> {
        suspend fun ask() = withContext(Dispatchers.IO) { runCatching { publicData(url, 6) }.getOrDefault(emptyList()) }
        return ask().ifEmpty { delay(1500); ask() }
    }

    /** Playlists publiques de Deezer trouvées avec ces mots. */
    private suspend fun publicLists(query: String) = deezer("https://api.deezer.com/search/playlist?q=${enc(query)}&limit=25").mapNotNull { p ->
        PublicList(p.field("id") ?: return@mapNotNull null, p.field("title").orEmpty(), p.field("nb_tracks")?.toIntOrNull() ?: 0)
    }

    private suspend fun listSongs(id: String) = deezer("https://api.deezer.com/playlist/$id/tracks?limit=100")

    /** Page d'un style : ses artistes du jour et leurs titres (une recherche SB'Music par artiste). */
    suspend fun genre(g: Genre, day: Long): GenrePage = coroutineScope {
        val lists = Genres.listsFor(publicLists(g.query), g.query).map { id -> async { listSongs(id) } }.awaitAll().map { songs ->
            songs.mapNotNull { t ->
                val title = t.field("title").orEmpty()
                val artist = (t["artist"] as? JsonObject)?.field("name").orEmpty()
                if (title.isEmpty() || artist.isEmpty()) null else title to artist
            }
        }
        val known = lists.flatten().map { it.first }
        val received = AtomicInteger()
        val read = Genres.artistsNow(Genres.artistsOf(lists, day).ifEmpty { g.usual }, ApiQuota.shared.free()).map { raw ->
            async {
                val name = ArtistNames.clean(raw)
                val photo = async { deezerPhoto(name) }
                try {
                    val songs = tracksNamed(name, every = false).let { received.addAndGet(it.size); SearchExtras.byPopularity(SearchExtras.songsOf(name, it), known) }
                    Result.success(Artist(ArtistNames.id(name), name, photo.await()) to songs)
                } catch (e: IOException) {
                    Result.failure(e)
                }
            }
        }.awaitAll()
        var ok = read.mapNotNull { it.getOrNull() }.filter { it.second.isNotEmpty() }
        if (ok.isEmpty()) {
            // Aucun titre par artiste : on se contente de ce que SB'Music trouve avec le nom du style.
            var error = read.firstNotNullOfOrNull { it.exceptionOrNull() }
            val tracks = try { tracksNamed(g.query, every = true) } catch (e: IOException) { error = e; emptyList() }
            received.addAndGet(tracks.size)
            ok = Genres.groupsOf(tracks).map { (name, songs) -> async { Artist(ArtistNames.id(name), name, deezerPhoto(name)) to songs } }.awaitAll()
            if (ok.isEmpty()) throw error ?: IOException(
                "SB’Music n’a trouvé aucun titre pour ce style. Réessaie plus tard. (${lists.size} playlists, ${read.size} artistes, ${received.get()} titres reçus, version ${BuildConfig.VERSION_CODE})",
            )
        }
        GenrePage(ok.map { it.first }, Genres.mixOf(ok.map { it.second }))
    }

    /**
     * Titres d'un artiste du plus au moins écouté, d'après le classement public Deezer
     * (SB'Music ne donne pas de popularité). Vide si l'artiste n'y est pas.
     */
    private suspend fun popularTitles(name: String): List<String> = withContext(Dispatchers.IO) {
        runCatching {
            val id = deezerId(name) ?: return@runCatching emptyList()
            publicData("https://api.deezer.com/artist/$id/top?limit=100")
                .sortedByDescending { it.field("rank")?.toLongOrNull() ?: 0 }
                .mapNotNull { it.field("title") }
        }.getOrDefault(emptyList())
    }

    /** Numéro Deezer de cet artiste, le plus suivi s'il y a des homonymes (hors du thread principal). */
    private fun deezerId(name: String): String? = publicData("https://api.deezer.com/search/artist?q=${enc(name)}&limit=10")
        .filter { SearchExtras.fold(it.field("name").orEmpty()) == SearchExtras.fold(name) }
        .maxByOrNull { it.field("nb_fan")?.toLongOrNull() ?: 0 }?.field("id")

    /** Dernières sorties de ces artistes, d'après Deezer. Vide s'il ne répond pas. */
    suspend fun releases(names: List<String>, day: Long): List<Release> = coroutineScope {
        val lists = names.map { raw ->
            async(Dispatchers.IO) {
                val name = ArtistNames.clean(raw)
                name to runCatching { deezerId(name)?.let { publicData("https://api.deezer.com/artist/$it/albums?limit=100", 6) } }.getOrNull().orEmpty()
            }
        }.awaitAll()
        HomeRows.releasesOf(lists, day)
    }

    /** Titres les plus écoutés en France, d'après Deezer. Vide s'il ne répond pas. */
    suspend fun topSongs(): List<Song> = HomeRows.topSongs(listSongs("${HomeRows.TOP_LIST}"))

    /** Les titres du jour d'une playlist toute prête. */
    suspend fun readySongs(r: Ready, day: Long): List<Song> {
        var songs = HomeRows.topSongs(listSongs("${r.deezer}"), 100)
        if (songs.isEmpty()) {
            // Playlist supprimée par Deezer : une autre du même nom.
            Genres.listsFor(publicLists(r.name), r.name).firstOrNull()?.let { songs = HomeRows.topSongs(listSongs(it), 100) }
        }
        if (songs.isEmpty()) throw IOException("Cette playlist ne répond pas. Réessaie plus tard.")
        return ReadyLists.ordered(r, songs, day)
    }

    /** Ce titre du top sur SB'Music, ou null s'il n'y est pas. [urgent] : celui qu'on vient de toucher. */
    suspend fun findSong(song: Song, urgent: Boolean): Track? {
        for (q in HomeRows.songQueries(song)) {
            HomeRows.findSong(song, tracksNamed(q, every = urgent, urgent = urgent))?.let { return it }
        }
        return null
    }

    private suspend fun artistUnsorted(id: String): ArtistPage = if (ArtistNames.isByName(id)) artistByName(ArtistNames.nameOf(id)) else coroutineScope {
        val e = enc(id)
        val a = async { call("/artists/$e") }
        val top = async { runCatching { call("/artists/$e/top-tracks") }.getOrNull() }
        val albums = async { runCatching { call("/artists/$e/albums") }.getOrNull() }
        val related = async { runCatching { call("/artists/$e/related-artists") }.getOrNull() }
        val artist = N.artist(N.unwrap(a.await(), "artist") ?: JsonObject(emptyMap()))
        ArtistPage(
            artist = artist.copy(id = artist.id.ifBlank { id }),
            topTracks = hydrate(N.items(top.await(), "tracks").map(N::track)),
            albums = N.items(albums.await(), "albums").map(N::album).distinctBy { it.id },
            related = N.items(related.await(), "artists").map(N::artist).filter { it.id.isNotBlank() && it.id != id },
        )
    }

    /**
     * Trouve l'artiste d'un titre quand l'API ne donne pas son id :
     * 1) la fiche du titre (`/tracks/:id`) puis de son album ; 2) la recherche normale
     * (la même que l'écran Recherche : artistes et titres de la réponse) ; 3) le nom comme id.
     * Échec : ApiException avec les réponses brutes, pour diagnostiquer.
     */
    suspend fun findArtist(name: String, trackId: String? = null): Artist {
        val raw = StringBuilder()
        fun log(path: String) { raw.append("GET ").append(path).append('\n').append(lastRaw?.take(1500) ?: "").append("\n\n") }
        fun sameName(a: String, b: String) = a.trim().equals(b.trim(), ignoreCase = true)

        if (trackId != null) {
            val tj = runCatching { call("/tracks/${enc(trackId)}") }.getOrNull()
            log("/tracks/$trackId")
            val t = tj?.let { N.track(N.unwrap(it, "track") ?: it) }
            t?.artistId?.let { return Artist(it, t.artist.ifBlank { name }) }
            t?.albumId?.let { albumId ->
                val aj = runCatching { call("/albums/${enc(albumId)}") }.getOrNull()
                log("/albums/$albumId")
                aj?.let { N.album(N.unwrap(it, "album") ?: it) }?.artistId?.let { return Artist(it, name) }
            }
        }

        val primary = name.split(Regex(",| & | feat\\.? | ft\\.? | x ", RegexOption.IGNORE_CASE)).first().trim()
        val queries = listOf(name.trim(), primary).filter { it.isNotBlank() }.distinct()
        for (q in queries) {
            val r = runCatching { search(q, limit = 20) }.getOrNull()
            raw.append("Recherche « $q » : ${r?.artists?.size ?: 0} artistes, ${r?.tracks?.size ?: 0} titres\n")
            r?.raw?.let { raw.append(it.take(1500)).append("\n\n") }
            val artists = r?.artists.orEmpty().filter { it.id.isNotBlank() }
            artists.firstOrNull { sameName(it.name, q) }?.let { return it }
            r?.tracks.orEmpty().firstOrNull { it.artistId != null && it.artist.split(",").any { a -> sameName(a, q) } }
                ?.let { return Artist(it.artistId!!, q) }
            // Titre trouvé sans id d'artiste : sa fiche complète le donne peut-être.
            r?.tracks.orEmpty().firstOrNull { it.artist.split(",").any { a -> sameName(a, q) } }?.let { t ->
                runCatching { call("/tracks/${enc(t.id)}") }.getOrNull()
                    ?.let { N.track(N.unwrap(it, "track") ?: it) }?.artistId?.let { return Artist(it, q) }
            }
            if (q == queries.last()) artists.firstOrNull()?.let { return it }
            // Dernier essai : l'API accepte peut-être le nom comme identifiant.
            val byName = runCatching { call("/artists/${enc(q)}") }.getOrNull()
            log("/artists/$q")
            byName?.let { res ->
                val a = N.artist(N.unwrap(res, "artist") ?: res)
                if (a.name.isNotBlank() && a.name != "Artiste") return a.copy(id = a.id.ifBlank { q })
            }
        }
        throw ApiException(404, "Artiste introuvable : $name\n\n" + raw.toString().trim().take(6000))
    }

    /**
     * Page d'un artiste connu seulement par son nom : ses titres d'après la recherche (champ
     * artist qui le contient), ses albums déduits, et les artistes avec qui il collabore.
     */
    suspend fun artistByName(name: String): ArtistPage {
        val r = search(name, limit = 50)
        val mine = r.tracks.filter { t -> ArtistNames.split(t.artist).any { ArtistNames.same(it, name) } }
            .ifEmpty { r.tracks.filter { it.artist.contains(name, ignoreCase = true) } }
            .distinctBy { it.title.lowercase() }
        val albums = (r.albums.filter { a -> a.artist?.let { ArtistNames.split(it).any { n -> ArtistNames.same(n, name) } } == true } +
            // Sans id d'album, l'id du titre suffit : [album] retrouve l'album à partir de lui.
            mine.filter { !it.album.isNullOrBlank() }
                .map { Album(it.albumId?.takeIf { id -> id.isNotBlank() } ?: it.id, it.album!!, name, it.thumbnail) })
            .distinctBy { it.id }
            .distinctBy { SearchExtras.fold(it.title) }
        val related = mine.flatMap { ArtistNames.split(it.artist) }
            .filter { !ArtistNames.same(it, name) }
            .distinctBy { it.lowercase() }
            .take(12)
            .map { Artist(ArtistNames.id(it), it) }
        // Photo : un artiste SB'Music du même nom, sinon Deezer (API publique), sinon la
        // pochette d'un titre de l'artiste seul (ou du premier titre). Même ordre que sur PC.
        val photo = r.artists.firstOrNull { ArtistNames.same(it.name, name) && !it.image.isNullOrBlank() }?.image
            ?: deezerPhoto(name)
            ?: mine.firstOrNull { ArtistNames.same(it.artist, name) && !it.thumbnail.isNullOrBlank() }?.thumbnail
            ?: mine.firstNotNullOfOrNull { it.thumbnail }
        return ArtistPage(Artist(ArtistNames.id(name), name, photo), mine, albums, related)
    }

    /** Photo d'artiste via l'API publique Deezer (sans clé), si le nom correspond exactement. */
    private suspend fun deezerPhoto(name: String): String? = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
        runCatching {
            val req = okhttp3.Request.Builder().url("https://api.deezer.com/search/artist?q=${enc(name)}&limit=5").build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return@use null
                val data = (Json.parseToJsonElement(res.body.string()) as? JsonObject)?.get("data") as? JsonArray
                data?.firstNotNullOfOrNull { el ->
                    val o = el as? JsonObject ?: return@firstNotNullOfOrNull null
                    val n = (o["name"] as? JsonPrimitive)?.content ?: return@firstNotNullOfOrNull null
                    if (ArtistNames.same(n, name)) (o["picture_xl"] as? JsonPrimitive)?.content?.takeIf { it.isNotBlank() && "/artist//" !in it } else null
                }
            }
        }.getOrNull()
    }

    /** L'artiste est-il suivi ? (`GET /me/following/contains`, sinon la liste des suivis). */
    suspend fun isFollowing(id: String): Boolean = if (ArtistNames.isByName(id)) LocalFollows.contains(id) else
        runCatching { N.booleans(call("/me/following/contains?type=artist&ids=${enc(id)}"), listOf(id)).firstOrNull() }
            .getOrNull() ?: followedArtists().any { it.id == id }

    /** Suivre / ne plus suivre un artiste (`PUT|DELETE /me/following`). */
    suspend fun setFollowing(id: String, follow: Boolean, artist: Artist? = null) {
        if (ArtistNames.isByName(id)) {
            LocalFollows.set(artist ?: Artist(id, ArtistNames.nameOf(id)), follow)
            return
        }
        val m = if (follow) "PUT" else "DELETE"
        val e = enc(id)
        firstWorking(listOf(
            { call("/me/following?type=artist&ids=$e", m, idsBody(listOf(id))) },
            { call("/me/following?type=artist&ids=$e", m) },
            { call("/me/following", m, buildJsonObject { put("type", "artist"); put("ids", JsonArray(listOf(JsonPrimitive(id)))) }) },
            { call("/me/following/$e", m) },
        ))
    }

    suspend fun newReleases(): List<Album> = N.items(call("/browse/new-releases"), "albums").map(N::album)

    /* ---------- Bibliothèque ---------- */

    suspend fun me(): User = N.user(call("/me"))

    /**
     * Lit toutes les pages d'une liste (limit/offset). SB'Music renvoie 20 éléments par défaut :
     * sans ça on ne voyait que les 20 premiers likés. On avance de la taille réellement reçue
     * (l'API peut plafonner sous `limit`) et on s'arrête sur une page vide, une page sans
     * nouveaux éléments, `next` vide ou le `total` atteint. Pages lues l'une après l'autre
     * (limite de 40 requêtes / 30 s, les 429 sont gérés par `call`).
     */
    private suspend fun allPages(path: String, vararg keys: String, max: Int = 5_000): List<JsonElement> {
        val sep = if ('?' in path) '&' else '?'
        val out = mutableListOf<JsonElement>()
        val seen = HashSet<String>()
        var offset = 0
        var nextPath: String? = null
        while (out.size < max) {
            val res = try {
                call(nextPath ?: "$path${sep}limit=50&offset=$offset")
            } catch (e: ApiException) {
                // Paramètres refusés : une seule page, comme avant.
                if (offset == 0 && (e.status == 400 || e.status == 422)) return N.items(call(path), *keys)
                throw e
            }
            val page = N.items(res, *keys)
            if (page.isEmpty()) break
            // Dédoublonnage par id (aussi pour les éléments { track: … }), comme sur PC.
            val fresh = page.filter { el ->
                val o = el as? JsonObject
                // Un titre peut contenir son album : c'est alors son propre id qui compte.
                val one = o?.get("track") as? JsonObject ?: o?.takeIf { it["id"] is JsonPrimitive } ?: (o?.get("album") ?: o?.get("artist")) as? JsonObject
                val key = (one?.get("id") as? JsonPrimitive)?.content ?: el.toString()
                seen.add(key)
            }
            out += fresh
            if (fresh.isEmpty()) break
            val meta = (res as? JsonObject)?.let { o -> keys.firstNotNullOfOrNull { o[it] as? JsonObject } ?: o }
            val total = (meta?.get("total") as? JsonPrimitive)?.content?.toIntOrNull()
            val next = meta?.get("next")
            if (total != null && out.size >= total) break
            if (next is JsonNull) break
            // Lien « next » fourni : on le suit tel quel.
            val nextUrl = (next as? JsonPrimitive)?.content?.takeIf { it.isNotBlank() && it != "null" }
            if (nextUrl != null) {
                nextPath = when {
                    nextUrl.startsWith(Config.API_BASE) -> nextUrl.removePrefix(Config.API_BASE)
                    nextUrl.startsWith("/") -> nextUrl
                    else -> null
                }
                if (nextPath != null) continue
            }
            if (total == null && next == null && page.size < 20) break
            offset += page.size
        }
        return out
    }

    suspend fun likedTracks(): List<Track> = hydrate(allPages("/me/tracks", "tracks").map(N::track))

    /**
     * Certaines listes (titres likés…) ne renvoient que des ids : on complète titre, artiste
     * et pochette via `GET /tracks?ids=` (par paquets de 50), puis `/tracks/:id` en secours.
     */
    suspend fun hydrate(list: List<Track>): List<Track> {
        val missing = list.filter { it.id.isNotEmpty() && it.title == Normalize.UNTITLED && it.artist.isBlank() }.map { it.id }.distinct()
        if (missing.isEmpty()) return list
        val found = HashMap<String, Track>()
        for (chunk in missing.chunked(50)) {
            runCatching {
                N.items(call("/tracks?ids=${chunk.joinToString(",") { enc(it) }}"), "tracks").map(N::track)
            }.getOrDefault(emptyList()).filter { it.title != Normalize.UNTITLED }.forEach { found[it.id] = it }
        }
        val rest = missing.filter { it !in found }
        if (rest.isNotEmpty()) coroutineScope {
            rest.take(30).map { id ->
                id to async { runCatching { N.track(N.unwrap(call("/tracks/${enc(id)}"), "track") ?: JsonObject(emptyMap())) }.getOrNull() }
            }.forEach { (id, d) -> d.await()?.takeIf { it.title != Normalize.UNTITLED }?.let { found[id] = it } }
        }
        return list.map { t -> found[t.id]?.let { f -> f.copy(id = t.id) } ?: t }
    }

    /** Écoutes récentes : celles de tous tes appareils, complétées par l'API. */
    suspend fun recentlyPlayed(): List<Track> {
        val local = com.ttroyal.mamusique.player.PlayHistory.recent()
        val remote = runCatching {
            hydrate(N.items(call("/me/player/recently-played?limit=50"), "tracks").map(N::track).filter { it.id.isNotEmpty() })
        }.getOrDefault(emptyList())
        return hydrate((local + remote).distinctBy { it.id })
    }

    /** Essaie plusieurs formes de requête tant que l'API répond « mauvais format / mauvaise route ». */
    private suspend fun firstWorking(variants: List<suspend () -> Unit>) {
        var first: ApiException? = null
        for (v in variants) {
            try { v(); return } catch (e: ApiException) {
                if (e.status !in setOf(400, 404, 405, 415, 422)) throw e
                if (first == null) first = e
            }
        }
        throw first ?: ApiException(400, "invalid_request")
    }

    private fun idsBody(ids: List<String>) = JsonObject(mapOf("ids" to JsonArray(ids.map { JsonPrimitive(it) })))

    /** Aimer / ne plus aimer des titres (`PUT|DELETE /me/tracks`). */
    suspend fun setLiked(ids: List<String>, like: Boolean) {
        val m = if (like) "PUT" else "DELETE"
        val q = ids.joinToString(",") { enc(it) }
        firstWorking(listOf(
            { call("/me/tracks?ids=$q", m, idsBody(ids)) },
            { call("/me/tracks?ids=$q", m) },
            { call("/me/tracks", m, idsBody(ids)) },
            { ids.forEach { call("/me/tracks/${enc(it)}", m) } },
        ))
    }

    suspend fun areLiked(ids: List<String>): List<Boolean> =
        N.booleans(call("/me/tracks/contains?ids=${ids.joinToString(",") { enc(it) }}"), ids)

    /** Albums enregistrés (`/me/albums`, éléments `{ album }` ou albums directs). */
    suspend fun savedAlbums(): List<Album> =
        allPages("/me/albums", "albums").map { N.album((it as? JsonObject)?.get("album") ?: it) }

    suspend fun setAlbumSaved(id: String, save: Boolean) {
        val m = if (save) "PUT" else "DELETE"
        firstWorking(listOf(
            { call("/me/albums?ids=${enc(id)}", m, idsBody(listOf(id))) },
            { call("/me/albums?ids=${enc(id)}", m) },
            { call("/me/albums", m, idsBody(listOf(id))) },
            { call("/me/albums/${enc(id)}", m) },
        ))
    }

    /** Artistes suivis (`/me/following`). */
    suspend fun followedArtists(): List<Artist> {
        val remote = runCatching {
            allPages("/me/following?type=artist", "artists").map { N.artist((it as? JsonObject)?.get("artist") ?: it) }
        }
        val local = LocalFollows.all()
        if (remote.isFailure && local.isEmpty()) throw remote.exceptionOrNull()!!
        return (remote.getOrDefault(emptyList()) + local).distinctBy { it.id }
    }

    /* ---------- Playlists ---------- */

    suspend fun myPlaylists(): List<Playlist> {
        val hidden = HiddenPlaylists.ids()
        // Toutes les pages (limit/offset), sinon l'API peut n'en renvoyer qu'une partie.
        val all = mutableListOf<Playlist>()
        try {
            var offset = 0
            while (offset < 500) {
                val page = N.items(call("/me/playlists?limit=50&offset=$offset"), "playlists").map(N::playlist)
                val fresh = page.filter { p -> all.none { it.id == p.id } }
                all += fresh
                if (page.size < 50 || fresh.isEmpty()) break
                offset += 50
            }
        } catch (e: ApiException) {
            if (e.status != 400 && e.status != 422) throw e
            all += N.items(call("/me/playlists"), "playlists").map(N::playlist)
        }
        com.ttroyal.mamusique.playlists.PlaylistImages.learn(all)
        return all.filter { it.id !in hidden }
    }

    suspend fun playlist(id: String): PlaylistPage {
        val res = call("/playlists/${enc(id)}")
        val p = N.unwrap(res, "playlist") ?: JsonObject(emptyMap())
        val tracksEl = (p as? JsonObject)?.get("tracks")
        var list = N.items(tracksEl, "tracks").ifEmpty { N.items(res, "tracks") }
        // La playlist n'en contient qu'une partie (20 par défaut) : on lit toutes les pages de ses titres.
        val info = N.playlist(p)
        val total = info.count
        if ((total != null && total > list.size) || (total == null && list.size >= 20)) {
            runCatching { allPages("/playlists/${enc(id)}/tracks", "tracks", "items") }.getOrNull()
                ?.takeIf { it.size > list.size }?.let { list = it }
        }
        // Éléments `{ track: … }` (format façon Spotify) ou titres directs.
        val tracks = list.map { el -> N.track((el as? JsonObject)?.get("track")?.takeIf { it is JsonObject } ?: el) }
        return PlaylistPage(info, hydrate(tracks)).also { com.ttroyal.mamusique.playlists.PlaylistImages.learn(id, it) }
    }

    /** Crée une playlist (`POST /me/playlists`) et la renvoie. */
    suspend fun createPlaylist(name: String): Playlist {
        val res = call("/me/playlists", "POST", buildJsonObject { put("name", name); put("public", false) })
        val p = N.playlist(N.unwrap(res, "playlist") ?: JsonObject(emptyMap()))
        return if (p.name == "Playlist") p.copy(name = name) else p
    }

    suspend fun renamePlaylist(id: String, name: String) {
        call("/playlists/${enc(id)}", "PUT", buildJsonObject { put("name", name) })
    }

    /** Format du corps qui a marché pour l'ajout de titres (le premier essai réussi est retenu). */
    @Volatile private var addVariant: Int = -1

    /**
     * Ajoute des titres (`POST /playlists/:id/tracks`). Le corps n'est pas documenté : on essaie
     * plusieurs formats courants tant que l'API répond 400/422, et on retient celui qui marche.
     */
    suspend fun addToPlaylist(id: String, trackIds: List<String>) {
        val path = "/playlists/${enc(id)}/tracks"
        fun arr(f: (String) -> JsonElement) = JsonArray(trackIds.map(f))
        val variants: List<suspend () -> Unit> = listOf(
            { call(path, "POST", JsonObject(mapOf("ids" to arr { JsonPrimitive(it) }))) },
            { trackIds.forEach { t -> call(path, "POST", buildJsonObject { put("trackId", t) }) } },
            { trackIds.forEach { t -> call(path, "POST", buildJsonObject { put("track_id", t) }) } },
            { call(path, "POST", JsonObject(mapOf("trackIds" to arr { JsonPrimitive(it) }))) },
            { call(path, "POST", JsonObject(mapOf("track_ids" to arr { JsonPrimitive(it) }))) },
            { call(path, "POST", JsonObject(mapOf("tracks" to arr { JsonPrimitive(it) }))) },
            { call(path, "POST", JsonObject(mapOf("tracks" to arr { t -> buildJsonObject { put("id", t) } }))) },
            { trackIds.forEach { t -> call(path, "POST", buildJsonObject { put("id", t) }) } },
            { call(path, "POST", JsonObject(mapOf("uris" to arr { JsonPrimitive("sbmusic:track:$it") }))) },
            { call("$path?ids=${trackIds.joinToString(",") { enc(it) }}", "POST") },
            { trackIds.forEach { t -> call("$path/${enc(t)}", "POST") } },
            { trackIds.forEach { t -> call("$path/${enc(t)}", "PUT") } },
        )
        val order = if (addVariant >= 0) listOf(addVariant) + variants.indices.filter { it != addVariant } else variants.indices.toList()
        var last: ApiException? = null
        for (i in order) {
            try {
                variants[i]()
                addVariant = i
                return
            } catch (e: ApiException) {
                // 400/404/405/415/422 : mauvais format ou mauvaise route, on essaie le suivant.
                if (e.status !in setOf(400, 404, 405, 415, 422)) throw e
                if (last == null) last = e
            }
        }
        throw last ?: ApiException(400, "invalid_request")
    }

    /** Supprime une playlist (route non documentée : on essaie les plus probables). */
    /**
     * Supprime une playlist. Renvoie true si SB'Music l'a supprimée, false si l'API ne le
     * permet pas : elle est alors vidée (si possible) et masquée dans l'app.
     */
    suspend fun deletePlaylist(id: String): Boolean {
        val e = enc(id)
        val routes = listOf(
            "/playlists/$e" to null,
            "/me/playlists/$e" to null,
            "/me/playlists?ids=$e" to null,
            "/me/playlists" to buildJsonObject { put("ids", JsonArray(listOf(JsonPrimitive(id)))) },
            "/playlists/$e/followers" to null,
        )
        for ((r, body) in routes) {
            try {
                call(r, "DELETE", body); return true
            } catch (ex: ApiException) {
                if (ex.status == 401 || ex.status == 429 || ex.status >= 500 && ex.status != 501) throw ex
            }
        }
        // Aucune route : on vide la playlist puis on la masque.
        runCatching { call("/playlists/$e/tracks", "PUT", buildJsonObject { put("ids", JsonArray(emptyList())) }) }
        HiddenPlaylists.hide(id)
        return false
    }

    suspend fun removeFromPlaylist(id: String, trackId: String) {
        call("/playlists/${enc(id)}/tracks/${enc(trackId)}", "DELETE")
    }

    /**
     * Recherche de playlists. La doc ne prévoit pas `type=playlist` : on essaie quand même,
     * et on complète avec tes playlists dont le nom correspond.
     */
    suspend fun searchPlaylists(q: String, mine: List<Playlist>): List<Playlist> {
        val local = mine.filter { SearchExtras.matches(it.name, q) }
        val remote = runCatching {
            N.items(N.unwrap(call("/search?q=${enc(q)}&type=playlist&limit=20"), "playlists"), "playlists").map(N::playlist)
        }.getOrDefault(emptyList()).filter { it.id.isNotEmpty() }
        return (local + remote).distinctBy { it.id }
    }

    /* ---------- Découverte ---------- */

    /** Pourquoi /recommendations n'a rien donné (affiché sous « Pour toi »). */
    @Volatile var lastRecommendationError: String? = null
        private set

    suspend fun topTracks(): List<Track> = hydrate(N.items(call("/me/top/tracks"), "tracks").map(N::track))
    suspend fun topArtists(): List<Artist> = N.items(call("/me/top/artists"), "artists").map(N::artist)

    suspend fun relatedArtists(id: String): List<Artist> =
        N.items(call("/artists/${enc(id)}/related-artists"), "artists").map(N::artist)

    suspend fun artistTopTracks(id: String): List<Track> =
        hydrate(N.items(call("/artists/${enc(id)}/top-tracks"), "tracks").map(N::track)).filter { it.id.isNotEmpty() }

    /**
     * Recommandations (`GET /recommendations`, paramètres non documentés). On passe des
     * « graines » façon Spotify ; si l'API refuse, on réessaie sans paramètre.
     */
    suspend fun recommendations(seedTracks: List<String>, seedArtists: List<String>, limit: Int = 30): List<Track> {
        val params = buildList {
            if (seedTracks.isNotEmpty()) add("seed_tracks=" + seedTracks.take(3).joinToString(",") { enc(it) })
            if (seedArtists.isNotEmpty()) add("seed_artists=" + seedArtists.take(2).joinToString(",") { enc(it) })
            add("limit=$limit")
        }.joinToString("&")
        fun parse(res: JsonElement?) =
            N.items(res, "tracks", "recommendations").map(N::track).filter { it.id.isNotEmpty() }.distinctBy { it.id }
        val withSeeds = runCatching { parse(call("/recommendations?$params")) }
        withSeeds.getOrNull()?.takeIf { it.isNotEmpty() }?.let { return hydrate(it) }
        val plain = runCatching { parse(call("/recommendations?limit=$limit")) }
        plain.getOrNull()?.takeIf { it.isNotEmpty() }?.let { return hydrate(it) }
        lastRecommendationError = (withSeeds.exceptionOrNull() ?: plain.exceptionOrNull())?.message
            ?: "réponse vide : ${lastRaw?.take(300)}"
        return emptyList()
    }

    companion object {
        const val TAG = "SbApi"

        /** Façons de demander des titres, la forme documentée d'abord. SB'Music répond `{}` à certaines. */
        private val FORMS = listOf("&type=track,artist,album", "&type=track", "")

        /** URL du flux audio (Ogg/Opus, Range supporté). À appeler avec le header Authorization. */
        fun streamUrl(trackId: String) =
            "${Config.API_BASE}/streams/${URLEncoder.encode(trackId, "UTF-8").replace("+", "%20")}"
    }
}
