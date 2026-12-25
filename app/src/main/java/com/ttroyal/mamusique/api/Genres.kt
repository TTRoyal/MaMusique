package com.ttroyal.mamusique.api

import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.reco.toJson
import com.ttroyal.mamusique.reco.trackFrom
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.json.JSONObject
import java.time.LocalDate
import java.util.concurrent.ConcurrentHashMap

/** Un style à parcourir. [query] : ce qu'on cherche sur Deezer ; [artists] : joués quand Deezer ne répond pas. */
class Genre(val id: String, val name: String, val color: String, val motif: String, val query: String, artists: String) {
    val cover get() = "drawn:$motif::$color"
    val usual = artists.split('|')
}

/** Page d'un style : ses artistes du jour et leurs titres. */
class GenrePage(val artists: List<Artist>, val tracks: List<Track>)

/** Playlist publique de Deezer. */
class PublicList(val id: String, val title: String, val count: Int)

/**
 * Les styles de la page Recherche et ce que leur page propose. SB'Music ne connaît pas les styles :
 * les playlists publiques de Deezer disent quels artistes en jouer. Mêmes styles et mêmes règles que
 * pc/src/genres.rs et web/public/js/genres.js : les modifier ensemble.
 */
object Genres {
    val ALL = listOf(
        Genre("hard-techno", "Hard techno", "#3D78C2", "barres", "hard techno", "Sara Landry|Nico Moreno|Klangkuenstler|Kobosil|I Hate Models|999999999|Trym|Charlie Sparks"),
        Genre("techno", "Techno", "#2E7D6B", "disque", "techno", "Charlotte de Witte|Adam Beyer|Amelie Lens|Enrico Sangiuliano|Carl Cox|Jeff Mills|Ben Klock|Nina Kraviz"),
        Genre("house", "House", "#B5562B", "vagues", "house", "Fisher|Chris Lake|MK|Purple Disco Machine|Kerri Chandler|Frankie Knuckles|Gorgon City|Dom Dolla"),
        Genre("trance", "Trance", "#3F5F9E", "bandes", "trance", "Armin van Buuren|Above & Beyond|Paul van Dyk|Ferry Corsten|ATB|Aly & Fila|Cosmic Gate|Gareth Emery"),
        Genre("rap", "Rap", "#983A3A", "damier", "rap français", "Ninho|PNL|Nekfeu|Damso|SCH|Booba|Vald|Orelsan"),
        Genre("hardstyle", "Hardstyle", "#8A6420", "sommets", "hardstyle", "Headhunterz|Brennan Heart|Wildstylez|Sub Zero Project|Coone|Da Tweekaz|Sound Rush|Noisecontrollers"),
        Genre("synth-pop", "Synth-pop", "#35708F", "disque", "synthpop", "Depeche Mode|New Order|Pet Shop Boys|CHVRCHES|M83|The Human League|Eurythmics|a-ha"),
        Genre("variete-francaise", "Variété française", "#4A628F", "vagues", "variété française", "Jean-Jacques Goldman|Francis Cabrel|Céline Dion|Michel Sardou|Zaz|Vianney|Indochine|Mylène Farmer"),
        Genre("drum-and-bass", "Drum and bass", "#7A4A2C", "bandes", "drum and bass", "Pendulum|Chase & Status|Sub Focus|Netsky|Noisia|Andy C|Wilkinson|Dimension"),
        Genre("disco", "Disco", "#2F6B4F", "damier", "disco", "Chic|Donna Summer|Boney M.|Gloria Gaynor|Sister Sledge|Village People|Cerrone|Bee Gees"),
        Genre("afro", "Afro", "#9A5B1E", "sommets", "afro", "Burna Boy|Wizkid|Davido|Rema|Tems|Asake|Black Coffee|Ayra Starr"),
        Genre("rock", "Rock", "#4B566B", "barres", "rock", "Queen|AC/DC|Foo Fighters|Arctic Monkeys|Nirvana|Red Hot Chili Peppers|The Rolling Stones|Muse"),
    )

    /** Les styles du plus au moins écouté ([names], voir [HeardStyles]), puis les autres dans l'ordre habituel. */
    fun byTaste(names: List<String>): List<Genre> = ALL.sortedBy { g -> names.indexOf(g.name).let { if (it < 0) names.size else it } }

    private const val LISTS = 3
    private const val MIN_TITLES = 20
    private const val ARTISTS = 8
    private const val MIN_ARTISTS = 3

    /** Une page d'environ 32 titres : moins il y a d'artistes, plus chacun en a. */
    private const val TITLES = 32

    /** Les artistes changent d'un jour à l'autre et reviennent tous les trois jours. */
    private const val TURNS = 3

    /** Les playlists à lire : celles qui portent le nom du style, sinon les premières. */
    fun listsFor(found: List<PublicList>, query: String): List<String> {
        val all = found.filter { it.count >= MIN_TITLES }
        return all.filter { SearchExtras.matches(it.title, query) }.ifEmpty { all }.take(LISTS).map { it.id }
    }

    /**
     * Artistes du jour : d'abord ceux que plusieurs playlists partagent, puis ceux qui y ont le plus
     * de titres. [lists] : pour chaque playlist, ses titres (titre, artiste).
     */
    fun artistsOf(lists: List<List<Pair<String, String>>>, day: Long): List<String> {
        class Found(val name: String) { val lists = HashSet<Int>(); var count = 0 }
        val found = LinkedHashMap<String, Found>()
        lists.forEachIndexed { i, songs ->
            for ((_, artist) in songs) {
                val key = SearchExtras.fold(artist)
                if (key.isEmpty() || key == "various artists") continue
                found.getOrPut(key) { Found(artist) }.apply { this.lists += i; count++ }
            }
        }
        val sorted = found.values.sortedWith(compareByDescending<Found> { it.lists.size }.thenByDescending { it.count })
        val (today, later) = sorted.withIndex().partition { it.index % TURNS == Math.floorMod(day, TURNS.toLong()).toInt() }
        return (today + later).take(ARTISTS).map { it.value.name }
    }

    /** Autant d'artistes que de recherches possibles sans attendre ([free]), de 3 à 8. */
    fun artistsNow(names: List<String>, free: Int) = names.take(free.coerceIn(MIN_ARTISTS, ARTISTS))

    /** Un titre de chaque artiste, puis un deuxième… sans doublon. */
    fun mixOf(byArtist: List<List<Track>>): List<Track> {
        val ids = HashSet<String>()
        val names = HashSet<Pair<String, String>>()
        val each = byArtist.size.coerceAtLeast(1).let { (TITLES + it - 1) / it }
        val lists = byArtist.map { l ->
            l.filter { t ->
                val key = SearchExtras.fold(t.title) to SearchExtras.fold(t.artist)
                t.id !in ids && key !in names && ids.add(t.id) && names.add(key)
            }.take(each)
        }
        return (0 until each).flatMap { i -> lists.mapNotNull { it.getOrNull(i) } }
    }

    /** Titres trouvés avec le seul nom du style, rangés par artiste principal. */
    fun groupsOf(tracks: List<Track>): List<Pair<String, List<Track>>> {
        val groups = LinkedHashMap<String, Pair<String, MutableList<Track>>>()
        for (t in tracks) {
            val name = ArtistNames.split(t.artist).first()
            val key = SearchExtras.fold(name)
            if (t.id.isEmpty() || key.isEmpty()) continue
            groups.getOrPut(key) { name to mutableListOf() }.second += t
        }
        return groups.values.take(ARTISTS)
    }

    private val pages = ConcurrentHashMap<String, GenrePage>()

    /** La page du jour, calculée une fois : elle coûte une recherche par artiste. */
    suspend fun page(api: SbApi, g: Genre): GenrePage {
        val day = LocalDate.now().toEpochDay()
        val key = "${g.id}:$day"
        pages[key]?.let { return it }
        val page = api.genre(g, day)
        return page.also { pages[key] = it }
    }
}

/** Un résultat de recherche ouvert ou lancé. */
sealed interface Found {
    data class OfArtist(val a: Artist) : Found
    data class OfAlbum(val a: Album) : Found
    data class OfPlaylist(val p: Playlist) : Found
    data class OfTrack(val t: Track) : Found

    /** Son identifiant dans le journal, tous types confondus. */
    val key get() = when (this) {
        is OfArtist -> "artist:${a.id}"
        is OfAlbum -> "album:${a.id}"
        is OfPlaylist -> "playlist:${p.id}"
        is OfTrack -> "track:${t.id}"
    }
    val title get() = when (this) {
        is OfArtist -> a.name
        is OfAlbum -> a.title
        is OfPlaylist -> p.name
        is OfTrack -> t.title
    }
    val by get() = when (this) {
        is OfAlbum -> a.artist
        is OfTrack -> t.artist
        else -> null
    }
    val image get() = when (this) {
        is OfArtist -> a.image
        is OfAlbum -> a.image
        is OfPlaylist -> p.image
        is OfTrack -> t.thumbnail
    }

    fun toJson(): JSONObject = JSONObject().put("id", key).put("kind", key.substringBefore(':')).put("title", title).also { o ->
        by?.let { o.put("by", it) }
        image?.let { o.put("image", it) }
        if (this is OfTrack) o.put("track", t.toJson())
    }

    companion object {
        fun from(o: JSONObject): Found? {
            fun some(k: String) = if (o.isNull(k)) null else o.optString(k).ifEmpty { null }
            val id = o.optString("id").substringAfter(':', "")
            val title = some("title").orEmpty()
            return when (o.optString("kind")) {
                "artist" -> OfArtist(Artist(id, title, some("image")))
                "album" -> OfAlbum(Album(id = id, title = title, artist = some("by"), image = some("image")))
                "playlist" -> OfPlaylist(Playlist(id = id, name = title, image = some("image")))
                "track" -> o.optJSONObject("track")?.takeIf { it.optString("id").isNotEmpty() }?.let { OfTrack(trackFrom(it)) }
                else -> null
            }
        }
    }
}

/** Recherches récentes, gardées dans le journal et donc communes à tous les appareils. */
object RecentSearches {
    private const val MAX = 10

    /** Événement qui efface toutes les recherches d'avant lui. */
    private const val WIPE = "all"

    /** Le dernier événement de chaque résultat. */
    private val events = HashMap<String, JSONObject>()
    private var loaded = false
    private val _list = MutableStateFlow<List<Found>>(emptyList())

    /** La dernière d'abord. */
    val list: StateFlow<List<Found>> = _list

    /** Lit le journal, une fois (hors du thread principal). */
    fun load() {
        if (synchronized(this) { loaded }) return
        receive(EventLog.searches())
        synchronized(this) { loaded = true }
    }

    /** Événements du journal, notés ici ou sur un autre appareil. */
    @Synchronized
    fun receive(new: List<JSONObject>) {
        for (o in new) {
            val id = o.optJSONObject("search")?.optString("id")?.ifEmpty { null } ?: continue
            if ((events[id]?.optLong("at") ?: 0) <= o.optLong("at")) events[id] = o
        }
        _list.value = latest(events.values)
    }

    internal fun latest(events: Collection<JSONObject>): List<Found> {
        fun id(o: JSONObject) = o.getJSONObject("search").getString("id")
        val wiped = events.firstOrNull { id(it) == WIPE }?.optLong("at") ?: 0
        return events.filter { it.optBoolean("on") && id(it) != WIPE && it.optLong("at") > wiped }
            .sortedByDescending { it.optLong("at") }
            .mapNotNull { Found.from(it.getJSONObject("search")) }.take(MAX)
    }

    fun add(f: Found) = receive(listOf(EventLog.search(f.toJson(), true)))
    fun remove(f: Found) = receive(listOf(EventLog.search(JSONObject().put("id", f.key), false)))
    fun clear() = receive(listOf(EventLog.search(JSONObject().put("id", WIPE), false)))
}
