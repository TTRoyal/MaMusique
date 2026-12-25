package com.ttroyal.mamusique.api

import java.text.Normalizer

/** Artiste du catalogue public Deezer (sans compte). */
data class PublicArtist(val name: String, val image: String?, val fans: Long)

/**
 * Artistes et albums de la page Recherche.
 *
 * SB'Music ne renvoie en pratique que des titres : on en déduit les albums et les artistes, et
 * le catalogue public Deezer complète les artistes et leurs photos.
 * Mêmes règles que `pc/src/api/search.rs` sur PC.
 */
object SearchExtras {
    private const val MAX_ARTISTS = 10
    private const val MAX_ALBUMS = 20

    /** En dessous, un artiste Deezer absent des titres trouvés est ignoré (homonymes, reprises). */
    private const val MIN_FANS = 1000L

    private val MARKS = Regex("\\p{Mn}+")
    private val DROPPED = Regex("['’.]")
    private val OTHER = Regex("[^\\p{L}\\p{N}]+")

    /** Texte comparable : minuscules, sans accents, ponctuation remplacée par une espace. */
    fun fold(s: String): String = Normalizer.normalize(s.lowercase(), Normalizer.Form.NFD)
        .replace(MARKS, "")
        .replace("ø", "o").replace("œ", "oe").replace("æ", "ae")
        .replace(DROPPED, "")
        .replace(OTHER, " ")
        .trim()

    /** Le nom contient-il tous les mots cherchés (début de mot, ou texte tel quel) ? */
    fun matches(name: String, q: String): Boolean {
        val n = fold(name)
        val f = fold(q)
        if (f.isEmpty()) return false
        return f in n || f.split(' ').all { w -> n.split(' ').any { it.startsWith(w) } }
    }

    /** 0 = nom exact, 1 = commence par la recherche, 2 = la contient, 3 = sans rapport direct. */
    private fun rank(name: String, q: String): Int {
        val n = fold(name)
        val f = fold(q)
        return when {
            n == f -> 0
            n.startsWith(f) -> 1
            matches(name, q) -> 2
            else -> 3
        }
    }

    /** Un nom connu qui contient un séparateur reste entier (« Tyler, The Creator »). */
    private fun namesIn(artist: String, known: List<PublicArtist>): List<String> {
        val whole = ArtistNames.clean(artist)
        return if (known.any { fold(it.name) == fold(whole) }) listOf(whole) else ArtistNames.split(artist)
    }

    /** Artistes : ceux de l'API, puis ceux des titres trouvés, puis le catalogue public. */
    fun artists(q: String, api: List<Artist>, tracks: List<Track>, known: List<PublicArtist>): List<Artist> {
        val out = api.map { if (it.id.isBlank()) it.copy(id = ArtistNames.id(it.name)) else it }.toMutableList()
        fun add(raw: String) {
            val name = ArtistNames.clean(raw)
            val key = fold(name)
            if (key.isNotEmpty() && key != "various artists" && out.none { fold(it.name) == key }) {
                out += Artist(ArtistNames.id(name), name)
            }
        }
        val inTracks = tracks.flatMap { namesIn(it.artist, known) }
        // Les artistes dont le nom correspond passent avant ceux qui ont seulement un titre trouvé.
        inTracks.filter { rank(it, q) < 3 }.forEach(::add)
        known.filter { it.fans >= MIN_FANS && rank(it.name, q) < 3 }.forEach { add(it.name) }
        inTracks.forEach(::add)
        return out
            .map { a -> if (a.image.isNullOrBlank()) a.copy(image = known.firstOrNull { fold(it.name) == fold(a.name) }?.image) else a }
            .distinctBy { it.id }
            .sortedBy { rank(it.name, q) } // tri stable
            .take(MAX_ARTISTS)
    }

    /**
     * Albums : ceux de l'API, sinon ceux des titres trouvés. Sans id d'album, l'id du titre
     * suffit : `SbApi.album` retrouve l'album à partir du titre.
     */
    fun albums(q: String, api: List<Album>, tracks: List<Track>): List<Album> {
        val known = api.filter { it.id.isNotBlank() }
        val list = known.ifEmpty {
            tracks.filter { !it.album.isNullOrBlank() }.map { t ->
                Album(
                    id = t.albumId?.takeIf { it.isNotBlank() } ?: t.id,
                    title = t.album!!,
                    artist = ArtistNames.split(t.artist).first(),
                    image = t.thumbnail,
                )
            }.distinctBy { fold(it.title) to fold(it.artist.orEmpty()) }.sortedBy { rank(it.title, q) }
        }
        return list.distinctBy { it.id }.take(MAX_ALBUMS)
    }

    private val GUESTS = Regex("\\((feat|ft|avec |with )[^)]*\\)?|\\[(feat|ft)[^\\]]*\\]?|\\s(feat|ft)\\.?\\s.*")

    /** Titre sans la mention des invités, écrite différemment selon les catalogues. */
    fun songKey(title: String) = fold(title.lowercase().replace(GUESTS, " "))

    /** Les titres classés d'abord, du plus au moins populaire ; les autres gardent leur ordre à la suite. */
    fun byPopularity(tracks: List<Track>, popular: List<String>): List<Track> {
        val place = HashMap<String, Int>()
        popular.forEachIndexed { i, t -> place.putIfAbsent(songKey(t), i) }
        return tracks.sortedBy { place[songKey(it.title)] ?: Int.MAX_VALUE }
    }

    /** L'artiste [name] est-il parmi ceux de [artists] (« A, B feat. C ») ? */
    fun plays(artists: String, name: String): Boolean {
        val me = fold(name)
        return fold(artists) == me || ArtistNames.split(artists).any { fold(it) == me }
    }

    /** Les titres où joue l'artiste [name] (seul ou avec d'autres). */
    fun songsOf(name: String, tracks: List<Track>): List<Track> = tracks.filter { it.id.isNotBlank() && plays(it.artist, name) }

    /**
     * Artiste à mettre en « Meilleur résultat » : nom exact, ou début du nom de l'artiste du
     * premier titre. Il doit avoir un titre dans les résultats, sinon un homonyme obscur
     * passerait devant le morceau cherché.
     */
    fun bestArtist(q: String, r: SearchResults): Artist? {
        if (r.tracks.isEmpty()) return r.artists.firstOrNull()
        fun sings(t: Track, a: Artist) =
            fold(t.artist) == fold(a.name) || ArtistNames.split(t.artist).any { fold(it) == fold(a.name) }
        return r.artists.firstOrNull { a -> rank(a.name, q) == 0 && r.tracks.any { sings(it, a) } }
            ?: r.artists.firstOrNull { a -> fold(q).length >= 3 && rank(a.name, q) == 1 && sings(r.tracks[0], a) }
    }
}
