package com.ttroyal.mamusique.api

import com.ttroyal.mamusique.onair.Show
import com.ttroyal.mamusique.reco.Listen
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import java.time.LocalDate

/** Sortie récente d'un artiste, d'après Deezer. [day] : jour depuis 1970. */
data class Release(val title: String, val artist: String, val image: String?, val day: Long)

/** Titre du top. [short] : son nom sans les mentions entre parenthèses. */
data class Song(val title: String, val short: String, val artist: String, val image: String?)

/**
 * Rangées de l'accueil : ce qu'on peut reprendre, les sorties de tes artistes et le top du moment.
 * Mêmes règles que pc/src/home_rows.rs et web/public/js/homerows.js : les modifier ensemble.
 */
object HomeRows {
    private const val DAY_MS = 86_400_000L

    private fun JsonObject.text(k: String) = (this[k] as? JsonPrimitive)?.content?.ifEmpty { null }
    private fun JsonObject.cover() = text("cover_xl") ?: text("cover_big")

    /* ---------- Raccourcis ---------- */

    /** Identifiants des playlists écoutées, la dernière d'abord. */
    fun heardPlaylists(listens: List<Listen>): List<String> =
        listens.filter { it.playlist != null && it.played >= HEARD }.sortedByDescending { it.at }.mapNotNull { it.playlist }.distinct()

    /** Les playlists écoutées passent devant ([playing], qui joue, la première), les autres gardent leur ordre. */
    fun heardFirst(playlists: List<Playlist>, heard: List<String>, playing: String?): List<Playlist> {
        val order = (listOfNotNull(playing) + heard).distinct()
        return playlists.sortedBy { p -> order.indexOf(p.id).let { if (it < 0) order.size else it } }
    }

    /* ---------- Podcasts ---------- */

    private const val SHOWS = 12

    /** Tes podcasts d'abord, puis les plus écoutés que tu ne suis pas. */
    fun homeShows(mine: List<Show>, top: List<Show>): List<Show> = (mine + top).distinctBy { it.id }.take(SHOWS)

    /* ---------- Reprendre ---------- */

    const val RESUME = 3
    private const val ALBUM_DAYS = 7

    /** En dessous, un titre passé trop vite ne compte pas (secondes). */
    private const val HEARD = 30
    private const val MIN_ALBUM = 3

    /** Le dernier titre écouté d'un album suivi : deux titres différents du même album, l'un après l'autre. */
    fun lastOfAlbum(listens: List<Listen>, now: Long): Track? =
        listens.filter { it.played >= HEARD && now - it.at < ALBUM_DAYS * DAY_MS }.sortedBy { it.at }.map { it.track }
            .zipWithNext().lastOrNull { (a, b) -> !b.albumId.isNullOrEmpty() && a.albumId == b.albumId && a.id != b.id }?.second

    /** Place du titre à jouer après [lastId], ou -1 si l'album est fini, trop court ou n'a pas ce titre. */
    fun nextIn(tracks: List<Track>, lastId: String): Int {
        val i = tracks.indexOfFirst { it.id == lastId }
        return if (i < 0 || i + 1 >= tracks.size || tracks.size < MIN_ALBUM) -1 else i + 1
    }

    /** Un de chaque d'abord (épisode, album, radio), puis d'autres épisodes, puis d'autres radios. */
    fun <T> resumeOrder(episodes: List<T>, album: T?, stations: List<T>): List<T> =
        (episodes.take(1) + listOfNotNull(album) + stations.take(1) + episodes.drop(1) + stations.drop(1)).take(RESUME)

    /* ---------- Nouveautés de tes artistes ---------- */

    private const val ARTISTS = 10
    private const val RELEASES = 12
    private const val RELEASE_DAYS = 60

    /** Un artiste qui sort un album par semaine ne remplit pas la rangée. */
    private const val PER_ARTIST = 2

    /** Les noms à suivre : un artiste suivi, un artiste préféré, et ainsi de suite. */
    fun artistsToWatch(followed: List<String>, top: List<String>): List<String> =
        (0 until maxOf(followed.size, top.size)).flatMap { listOfNotNull(followed.getOrNull(it), top.getOrNull(it)) }
            .filter { SearchExtras.fold(it).isNotEmpty() }.distinctBy { SearchExtras.fold(it) }.take(ARTISTS)

    /** [lists] : pour chaque artiste, ses albums tels que Deezer les donne. Les plus récents d'abord. */
    fun releasesOf(lists: List<Pair<String, List<JsonObject>>>, day: Long): List<Release> = lists.flatMap { (artist, albums) ->
        albums.mapNotNull { a ->
            // « 0000-00-00 » : date inconnue.
            val date = runCatching { LocalDate.parse(a.text("release_date").orEmpty()) }.getOrNull() ?: return@mapNotNull null
            Release(a.text("title") ?: return@mapNotNull null, artist, a.cover(), date.toEpochDay())
        }.filter { it.day <= day && it.day > day - RELEASE_DAYS }
            .sortedByDescending { it.day }.distinctBy { SearchExtras.fold(it.title) }.take(PER_ARTIST)
    }.sortedByDescending { it.day }.distinctBy { SearchExtras.fold(it.title) }.take(RELEASES)

    private val WEEKDAYS = listOf("dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi")
    private val MONTHS = listOf("janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.")

    /** « aujourd’hui », « hier », « mardi », « 18 déc. » */
    fun whenOut(day: Long, today: Long): String {
        val d = LocalDate.ofEpochDay(day)
        return when {
            day == today -> "aujourd’hui"
            today - day < 2 -> "hier"
            today - day < 7 -> WEEKDAYS[d.dayOfWeek.value % 7]
            else -> "${d.dayOfMonth} ${MONTHS[d.monthValue - 1]}"
        }
    }

    // SB'Music ne connaît pas les albums de Deezer : la page d'une sortie s'ouvre par son artiste et son titre.
    private const val FIND = "find:"
    fun releaseId(artist: String, title: String) = "$FIND$artist\t$title"

    /** Artiste et titre d'un identifiant fait par [releaseId], sinon null. */
    fun releaseOf(id: String): Pair<String, String>? =
        if (!id.startsWith(FIND)) null else id.removePrefix(FIND).let { it.substringBefore('\t') to it.substringAfter('\t', "") }

    /** L'identifiant de cette sortie dans une recherche SB'Music (son album, ou un de ses titres), ou null. */
    fun findRelease(artist: String, title: String, found: SearchResults): String? {
        val key = SearchExtras.songKey(title)
        found.albums.firstOrNull { it.id.isNotEmpty() && SearchExtras.songKey(it.title) == key && SearchExtras.plays(it.artist.orEmpty(), artist) }?.let { return it.id }
        val mine = SearchExtras.songsOf(artist, found.tracks)
        // Un single peut être rangé dans un album d'un autre nom.
        val track = mine.firstOrNull { !it.album.isNullOrEmpty() && SearchExtras.songKey(it.album) == key } ?: mine.firstOrNull { SearchExtras.songKey(it.title) == key }
        return track?.let { t -> t.albumId?.ifEmpty { null } ?: t.id }
    }

    /* ---------- Le top du moment ---------- */

    /** Playlist « Top France » de Deezer. */
    const val TOP_LIST = 1109890291L
    const val TOP_ALL = 30

    /** Titres cherchés d'un coup sur SB'Music : celui qu'on touche et les suivants. */
    private const val TOP_QUEUE = 8

    fun topSongs(data: List<JsonObject>, max: Int = TOP_ALL): List<Song> = data.mapNotNull { t ->
        val title = t.text("title") ?: return@mapNotNull null
        val artist = (t["artist"] as? JsonObject)?.text("name") ?: return@mapNotNull null
        Song(title, t.text("title_short") ?: title, artist, (t["album"] as? JsonObject)?.cover())
    }.take(max)

    /** Combien en chercher, selon les requêtes libres : au moins le titre touché. */
    fun topCount(free: Int) = (free / TRIES).coerceIn(1, TOP_QUEUE)

    /**
     * Recherches à essayer l'une après l'autre jusqu'à trouver le titre : SB'Music peut ne pas le rendre
     * quand on tape le titre et l'artiste ensemble, alors qu'il le rend pour le titre seul.
     */
    const val TRIES = 3
    fun songQueries(song: Song) = listOf("${song.short} ${song.artist}", song.short, song.artist)

    /** Ce titre parmi ceux trouvés sur SB'Music, ou null : jamais un autre titre du même artiste. */
    fun findSong(song: Song, tracks: List<Track>): Track? {
        val mine = SearchExtras.songsOf(song.artist, tracks)
        val long = SearchExtras.songKey(song.title)
        val short = SearchExtras.songKey(song.short)
        return mine.firstOrNull { SearchExtras.songKey(it.title) == long } ?: mine.firstOrNull { SearchExtras.songKey(it.title) == short }
            ?: mine.firstOrNull { short.isNotEmpty() && SearchExtras.songKey(it.title).startsWith("$short ") }
    }
}
