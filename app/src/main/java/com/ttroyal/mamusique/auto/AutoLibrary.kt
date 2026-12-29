package com.ttroyal.mamusique.auto

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.PlayHistory
import com.ttroyal.mamusique.player.toMediaItem
import com.ttroyal.mamusique.playlists.PlaylistCovers
import com.ttroyal.mamusique.playlists.PlaylistImages
import com.ttroyal.mamusique.playlists.PlaylistStyles
import com.ttroyal.mamusique.ui.components.titles
import com.ttroyal.mamusique.api.ApiQuota
import com.ttroyal.mamusique.api.Genres
import com.ttroyal.mamusique.api.HeardStyles
import com.ttroyal.mamusique.api.HomeRows
import com.ttroyal.mamusique.api.ReadyLists
import com.ttroyal.mamusique.api.Song
import com.ttroyal.mamusique.reco.EventLog
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull
import java.time.LocalDate
import java.util.concurrent.ConcurrentHashMap

/**
 * Arborescence montrée par Android Auto (maquette « 6. Android Auto ») :
 * 4 onglets (Accueil, Titres likés, Playlists, Récents), puis albums, playlists, artistes et mix.
 *
 * Ids des éléments :
 * - dossiers : `root`, `tab/home`, `tab/liked`, `tab/playlists`, `tab/recent`, `playlist/<id>`,
 *   `album/<id>`, `artist/<id>`, `mix`, `search/<requête>`
 * - à jouer : `play|<dossier>|<id du titre>` (toute la liste du dossier part dans la file),
 *   `shuffle|<dossier>` (la liste en aléatoire).
 */
class AutoLibrary(private val context: Context) {
    private val app get() = MaMusiqueApp.instance
    private val api get() = app.api

    /** Titres de chaque dossier déjà ouvert : sert à remplir la file quand on touche un titre. */
    private val tracksOf = ConcurrentHashMap<String, List<Track>>()

    /** Paquet de l'appli qui affiche (Android Auto) : on lui donne accès aux pochettes. */
    var caller: String? = null

    val loggedIn get() = app.tokenStore.tokens.value != null

    fun root(): MediaItem = folder(ROOT, "MaMusique")

    /** Réglages de la racine : recherche possible, listes par défaut, dossiers en grille. */
    fun rootExtras() = Bundle().apply {
        putBoolean(SEARCH_SUPPORTED, true)
        putInt(STYLE_BROWSABLE, STYLE_GRID)
        putInt(STYLE_PLAYABLE, STYLE_LIST)
    }

    suspend fun children(parentId: String): List<MediaItem> = when {
        parentId == ROOT -> listOf(
            folder(TAB_HOME, "Accueil"),
            folder(TAB_LIKED, "Titres likés", style = STYLE_LIST),
            folder(TAB_PLAYLISTS, "Playlists"),
            folder(TAB_RECENT, "Récents", style = STYLE_LIST),
        )
        parentId == TAB_HOME -> home()
        parentId == TAB_PLAYLISTS -> api.myPlaylists().map { playlistItem(it, null) }
        parentId.startsWith(SEARCH) -> searchItems(parentId.removePrefix(SEARCH))
        else -> trackList(parentId, tracks(parentId))
    }

    /** Titres d'un dossier (chargés une fois puis gardés). */
    suspend fun tracks(parentId: String): List<Track> {
        tracksOf[parentId]?.let { return it }
        val list = when {
            parentId == TAB_LIKED -> api.likedTracks()
            parentId == TAB_RECENT -> api.recentlyPlayed().take(50)
            parentId == MIX -> app.reco.mix().tracks
            parentId == TOP -> found(api.topSongs())
            parentId.startsWith(READY) -> ReadyLists.find(parentId.removePrefix(READY))?.let { found(api.readySongs(it, LocalDate.now().toEpochDay())) }.orEmpty()
            parentId.startsWith(WEEK) -> app.reco.week().firstOrNull { it.id == parentId.removePrefix(WEEK) }?.tracks.orEmpty()
            parentId.startsWith(STYLE) -> Genres.ALL.firstOrNull { it.id == parentId.removePrefix(STYLE) }
                ?.let { api.genre(it, LocalDate.now().toEpochDay()).tracks }.orEmpty()
            parentId.startsWith(PLAYLIST) -> api.playlist(parentId.removePrefix(PLAYLIST)).tracks
            parentId.startsWith(ALBUM) -> api.album(parentId.removePrefix(ALBUM)).tracks
            parentId.startsWith(ARTIST) -> api.artist(parentId.removePrefix(ARTIST)).topTracks
            parentId.startsWith(SEARCH) -> api.search(parentId.removePrefix(SEARCH)).tracks
            else -> emptyList()
        }.filter { it.id.isNotEmpty() }.distinctBy { it.id }
        // Le mix est déjà gardé pour la journée, sans les « Je n'aime pas » : pas de copie ici.
        if (parentId != MIX) tracksOf[parentId] = list
        return list
    }

    /** Les onglets se rechargent à chaque ouverture (nouveaux likes, nouvelles écoutes). */
    fun forget(parentId: String) {
        if (parentId.startsWith("tab/")) tracksOf.remove(parentId)
    }

    /**
     * Accueil, dans l'ordre de celui du PC et du téléphone : raccourcis (Titres likés et dernières
     * playlists écoutées), Pour toi (mix du jour, playlists de la semaine), Reprendre, Récemment
     * écoutés, Nouveautés de tes artistes, Tes styles, Playlists toutes prêtes, Le top du moment, Tes artistes préférés,
     * Tes playlists, Parce que tu écoutes…, Nouveautés. Chaque source a un temps limité : une
     * rangée lente est laissée de côté plutôt que de faire attendre la voiture.
     */
    private suspend fun home(): List<MediaItem> = coroutineScope {
        suspend fun <T> soon(ms: Long = 5_000, block: suspend () -> T): T? =
            withTimeoutOrNull(ms) { runCatching { block() }.getOrNull() }
        val today = LocalDate.now().toEpochDay()
        val listens = async(Dispatchers.IO) { soon { EventLog.read().listens }.orEmpty() }
        val playlists = async { soon { api.myPlaylists() }.orEmpty() }
        val mix = async { soon(4_000) { app.reco.mix().tracks }.orEmpty() }
        val week = async { soon(4_000) { app.reco.week() }.orEmpty() }
        val recent = async { soon { tracks(TAB_RECENT) }.orEmpty() }
        val topArtists = async { soon { api.topArtists() }.orEmpty() }
        val fresh = async { soon { api.newReleases() }.orEmpty() }
        val started = async {
            soon {
                val last = HomeRows.lastOfAlbum(listens.await(), System.currentTimeMillis()) ?: return@soon null
                val page = api.album(last.albumId!!)
                if (HomeRows.nextIn(page.tracks, last.id) < 0) null
                else page.album.copy(title = last.album?.takeIf { it.isNotBlank() } ?: page.album.title, image = page.album.image ?: last.thumbnail)
            }
        }
        val news = async {
            soon(6_000) {
                val followed = runCatching { api.followedArtists() }.getOrDefault(emptyList())
                api.releases(HomeRows.artistsToWatch(followed.map { it.name }, topArtists.await().map { it.name }), today)
            }.orEmpty()
        }
        val related = async {
            val seed = topArtists.await().firstOrNull()
                ?: recent.await().firstOrNull()?.let { t -> t.artistId?.let { Artist(it, t.artist) } }
            seed?.let { s -> s to soon { api.relatedArtists(s.id) }.orEmpty() }
        }
        val top = async { soon { api.topSongs() }.orEmpty() }

        val mixTracks = mix.await()
        val mixArtists = mixTracks.map { it.artist }.filter { it.isNotBlank() }.distinct().take(2)
        val myLists = playlists.await()
        buildList {
            // Raccourcis
            add(folder(TAB_LIKED, "Titres likés", group = "Raccourcis", style = STYLE_LIST))
            HomeRows.heardFirst(myLists, HomeRows.heardPlaylists(listens.await()), null).take(7)
                .forEach { add(playlistItem(it, "Raccourcis")) }
            // Pour toi
            add(folder(
                MIX, "Ton mix du jour",
                subtitle = if (mixArtists.isEmpty()) "D'après tes écoutes" else mixArtists.joinToString(", ") + "…",
                image = mixTracks.firstNotNullOfOrNull { it.thumbnail },
                group = "Pour toi", style = STYLE_LIST,
            ))
            week.await().forEach { w ->
                tracksOf[WEEK + w.id] = w.tracks
                add(folder(WEEK + w.id, w.name, w.about, w.image ?: w.tracks.firstNotNullOfOrNull { it.thumbnail }, "Pour toi", STYLE_LIST))
            }
            // Reprendre
            started.await()?.let { add(albumItem(it, "Reprendre")) }
            // Récemment écoutés : touchés, ils jouent la liste des écoutes.
            recent.await().take(12).forEach { add(trackItem(TAB_RECENT, it, group = "Récemment écoutés")) }
            // Nouveautés de tes artistes
            news.await().forEach { r ->
                add(folder(ALBUM + HomeRows.releaseId(r.artist, r.title), r.title, "${r.artist} · ${HomeRows.whenOut(r.day, today)}", r.image, "Nouveautés de tes artistes", STYLE_LIST))
            }
            // Tes styles
            Genres.byTaste(HeardStyles.names()).take(4).forEach { g ->
                add(folder(STYLE + g.id, g.name, "Style", g.cover, "Tes styles", STYLE_LIST))
            }
            // Playlists toutes prêtes (Deezer, cherchées sur SB'Music à l'ouverture)
            ReadyLists.featured.take(10).forEach { add(folder(READY + it.id, it.name, it.about, it.cover, "Playlists toutes prêtes", STYLE_LIST)) }
            // Le top du moment (Deezer, cherché sur SB'Music à l'ouverture)
            if (top.await().isNotEmpty()) {
                add(folder(TOP, "Le top du moment", "Les titres les plus écoutés", top.await().firstNotNullOfOrNull { it.image }, "Le top du moment", STYLE_LIST))
            }
            // Tes artistes préférés
            topArtists.await().take(10).forEach { add(artistItem(it, "Tes artistes préférés")) }
            // Tes playlists
            myLists.forEach { add(playlistItem(it, "Tes playlists")) }
            // Parce que tu écoutes…
            related.await()?.let { (seed, list) ->
                list.take(10).forEach { add(artistItem(it, "Parce que tu écoutes ${seed.name}")) }
            }
            // Nouveautés
            fresh.await().take(12).forEach { add(albumItem(it, "Nouveautés")) }
        }
    }

    /** Les premiers titres d'une liste Deezer, retrouvés sur SB'Music sans dépasser la limite de requêtes. */
    private suspend fun found(songs: List<Song>): List<Track> = coroutineScope {
        val count = (ApiQuota.shared.free() / HomeRows.TRIES).coerceIn(1, 20)
        songs.take(count).map { s -> async { runCatching { api.findSong(s, urgent = false) }.getOrNull() } }
            .awaitAll().filterNotNull()
    }

    private suspend fun searchItems(query: String): List<MediaItem> {
        val res = api.searchAll(query)
        val tracks = res.tracks.filter { it.id.isNotEmpty() }.distinctBy { it.id }
        tracksOf[SEARCH + query] = tracks
        return buildList {
            tracks.take(20).forEach { add(trackItem(SEARCH + query, it, group = "Titres")) }
            res.artists.take(5).forEach { add(artistItem(it, "Artistes")) }
            res.albums.take(8).forEach { add(albumItem(it, "Albums", style = STYLE_LIST)) }
        }
    }

    /** Une liste de titres : « Lecture aléatoire » en premier, puis les titres. */
    private fun trackList(parentId: String, tracks: List<Track>): List<MediaItem> =
        if (tracks.isEmpty()) emptyList()
        else listOf(shuffleItem(parentId)) + tracks.map { trackItem(parentId, it) }

    /* ---------- Lecture ---------- */

    private fun playlistOf(parentId: String) = parentId.removePrefix(PLAYLIST).takeIf { it != parentId }

    /** Ce que la file doit contenir quand Android Auto demande de jouer [mediaId]. */
    suspend fun resolve(mediaId: String): Pair<List<MediaItem>, Int>? {
        val parts = mediaId.split('|')
        return when (parts[0]) {
            PLAY -> {
                if (parts.size < 3) return null
                val parent = parts[1]
                val id = parts.drop(2).joinToString("|")
                val list = tracks(parent)
                val index = list.indexOfFirst { it.id == id }
                if (index < 0) null else list.mapIndexed { i, t -> t.toMediaItem(playlist = playlistOf(parent), chosen = i == index) } to index
            }
            SHUFFLE -> {
                val parent = parts.drop(1).joinToString("|")
                val list = tracks(parent)
                if (list.isEmpty()) null else list.shuffled().map { it.toMediaItem(playlist = playlistOf(parent)) } to 0
            }
            else -> null
        }
    }

    /** « Ok Google, mets … sur MaMusique » : les titres trouvés, le premier en tête. Vide : les titres likés. */
    suspend fun playFromSearch(query: String): List<MediaItem> {
        val q = query.trim()
        val tracks = if (q.isEmpty()) tracks(TAB_LIKED).shuffled() else {
            val res = api.search(q)
            res.tracks.ifEmpty {
                // Recherche d'un artiste ou d'un album : on joue ses titres.
                res.artists.firstOrNull()?.let { api.artist(it.id).topTracks }
                    ?: res.albums.firstOrNull()?.let { api.album(it.id).tracks }
                    ?: emptyList()
            }
        }
        return tracks.filter { it.id.isNotEmpty() }.distinctBy { it.id }.map { it.toMediaItem() }
    }

    /* ---------- Éléments ---------- */

    private fun folder(
        id: String, title: String, subtitle: String? = null, image: String? = null,
        group: String? = null, style: Int? = null, round: Boolean = false,
    ) = MediaItem.Builder()
        .setMediaId(id)
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(title)
                .setSubtitle(subtitle)
                .setArtist(subtitle)
                .setArtworkUri(art(image))
                .setIsBrowsable(true)
                .setIsPlayable(false)
                .setMediaType(if (round) MediaMetadata.MEDIA_TYPE_ARTIST else MediaMetadata.MEDIA_TYPE_FOLDER_MIXED)
                .setExtras(Bundle().apply {
                    group?.let { putString(GROUP_TITLE, it) }
                    style?.let { putInt(STYLE_BROWSABLE, it); putInt(STYLE_PLAYABLE, it) }
                })
                .build(),
        )
        .build()

    private fun albumItem(a: Album, group: String?, style: Int? = null) =
        folder(ALBUM + a.id, a.title, a.artist, a.image, group, style)

    private fun playlistItem(p: Playlist, group: String?) =
        folder(PLAYLIST + p.id, p.name, p.count?.let { titles(it) } ?: "Playlist", coverOf(p), group)

    private fun coverOf(p: Playlist) =
        PlaylistStyles.get(p.id)?.coverUrl(p.id, p.image, PlaylistImages.thumbs.value[p.id].orEmpty()) ?: p.image

    private fun artistItem(a: Artist, group: String?) =
        folder(ARTIST + a.id, a.name, "Artiste", a.image, group, STYLE_LIST, round = true)

    private fun trackItem(parentId: String, t: Track, group: String? = null) = MediaItem.Builder()
        .setMediaId("$PLAY|$parentId|${t.id}")
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(t.title)
                .setSubtitle(t.artist)
                .setArtist(t.artist)
                .setAlbumTitle(t.album)
                .setArtworkUri(art(t.thumbnail))
                .setIsBrowsable(false)
                .setIsPlayable(true)
                .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
                .setExtras(Bundle().apply { group?.let { putString(GROUP_TITLE, it) } })
                .build(),
        )
        .build()

    private fun shuffleItem(parentId: String) = MediaItem.Builder()
        .setMediaId("$SHUFFLE|$parentId")
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle("Lecture aléatoire")
                .setArtworkUri(Uri.parse("android.resource://${context.packageName}/${com.ttroyal.mamusique.R.drawable.ic_auto_shuffle}"))
                .setIsBrowsable(false)
                .setIsPlayable(true)
                .setMediaType(MediaMetadata.MEDIA_TYPE_PLAYLIST)
                .build(),
        )
        .build()

    /** Android Auto ne lit que des pochettes locales : on passe par [ArtworkProvider]. */
    private fun art(url: String?): Uri? {
        if (url.isNullOrBlank() || !(url.startsWith("http") || PlaylistCovers.isOwn(url))) return null
        val uri = ArtworkProvider.uriFor(context, url)
        caller?.let { pkg ->
            runCatching { context.grantUriPermission(pkg, uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
        return uri
    }

    companion object {
        const val ROOT = "root"
        const val TAB_HOME = "tab/home"
        const val TAB_LIKED = "tab/liked"
        const val TAB_PLAYLISTS = "tab/playlists"
        const val TAB_RECENT = "tab/recent"
        const val MIX = "mix"
        const val TOP = "top"
        const val WEEK = "week/"
        const val STYLE = "style/"
        const val READY = "prete/"
        const val PLAYLIST = "playlist/"
        const val ALBUM = "album/"
        const val ARTIST = "artist/"
        const val SEARCH = "search/"
        const val PLAY = "play"
        const val SHUFFLE = "shuffle"

        /** Clés lues par Android Auto (voir la doc « Build media apps for cars »). */
        const val SEARCH_SUPPORTED = "android.media.browse.SEARCH_SUPPORTED"
        const val STYLE_BROWSABLE = "android.media.browse.CONTENT_STYLE_BROWSABLE_HINT"
        const val STYLE_PLAYABLE = "android.media.browse.CONTENT_STYLE_PLAYABLE_HINT"
        const val GROUP_TITLE = "android.media.browse.CONTENT_STYLE_GROUP_TITLE_HINT"
        const val STYLE_LIST = 1
        const val STYLE_GRID = 2

        fun isAutoId(id: String) = id.startsWith("$PLAY|") || id.startsWith("$SHUFFLE|")
    }
}
