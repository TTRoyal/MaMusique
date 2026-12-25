package com.ttroyal.mamusique.api

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.doubleOrNull

/**
 * La doc SB'Music ne décrit le format de réponse que pour /search. Ces fonctions
 * acceptent plusieurs formes courantes (tableau direct, `{ items }`, `{ tracks }`,
 * champs `title`/`name`, etc.). Si un écran reste vide, c'est ici qu'il faut ajuster.
 */
internal object Normalize {

    /** Un texte vide compte comme absent : SB'Music envoie parfois `"title": ""`. */
    private operator fun JsonElement?.get(key: String): JsonElement? =
        (this as? JsonObject)?.get(key)?.takeUnless { it is JsonNull || (it is JsonPrimitive && it.content.isBlank()) }

    private fun JsonElement?.str(): String? = when (this) {
        null, is JsonNull -> null
        is JsonPrimitive -> content
        else -> null
    }

    private fun first(o: JsonElement?, vararg keys: String): JsonElement? =
        keys.firstNotNullOfOrNull { o[it] }

    /** Nom lisible d'une valeur : chaîne, objet {name|title} ou liste (jointe par virgules). */
    private fun nameOf(v: JsonElement?): String? = when (v) {
        null, is JsonNull -> null
        is JsonPrimitive -> v.content
        is JsonArray -> v.mapNotNull(::nameOf).filter { it.isNotBlank() }.joinToString(", ").ifBlank { null }
        is JsonObject -> first(v, "name", "title").str()
    }

    private fun imageOf(o: JsonElement?): String? {
        val img = first(
            o, "image_xl", "cover_xl", "image_large", "cover_large", "thumbnail_large", "cover_big",
            "artwork_large", "image_big", "thumbnail", "image", "cover", "artwork", "picture", "avatar",
        ) ?: (o["images"] as? JsonArray ?: o["thumbnails"] as? JsonArray)?.let(::largest)
        return when (img) {
            is JsonPrimitive -> img.content
            is JsonObject -> img["url"].str()
            else -> null
        }
    }

    /** Plus grande image d'une liste (width/height), sinon la dernière (souvent la plus grande). */
    private fun largest(list: JsonArray): JsonElement? {
        fun dim(e: JsonElement): Double {
            val w = (e["width"] as? JsonPrimitive)?.doubleOrNull ?: 0.0
            val h = (e["height"] as? JsonPrimitive)?.doubleOrNull ?: 0.0
            return w * h
        }
        return if (list.any { dim(it) > 0 }) list.maxByOrNull(::dim) else list.lastOrNull()
    }

    private fun idOf(o: JsonElement?): String = first(o, "id", "_id").str() ?: ""

    /** Extrait un tableau d'une réponse (tableau direct ou enveloppé). */
    fun items(res: JsonElement?, vararg keys: String): List<JsonElement> {
        if (res is JsonArray) return res
        if (res !is JsonObject) return emptyList()
        for (k in keys.toList() + kotlin.collections.listOf("items", "data", "results")) {
            when (val v = res[k]) {
                is JsonArray -> return v
                is JsonObject -> (v["items"] as? JsonArray)?.let { return it }
                else -> {}
            }
        }
        return emptyList()
    }

    /**
     * Réponse de /search. Formes acceptées :
     * - `{ tracks, artists, albums }` (chacun en tableau ou `{ items }`)
     * - la même chose enveloppée dans `data` / `results`
     * - une liste mélangée (`[...]`, `{ results: [...] }`…) où chaque élément a un champ `type`
     */
    fun searchResults(res: JsonElement?): SearchResults {
        var root: JsonElement? = res
        for (k in kotlin.collections.listOf("data", "results", "result", "search")) {
            val inner = root[k]
            if (inner is JsonObject) root = inner
        }
        fun pick(vararg keys: String) = keys.firstNotNullOfOrNull { k -> items(root[k]).takeIf { it.isNotEmpty() } }.orEmpty()

        var tracks = pick("tracks", "track", "songs").map(::track)
        var artists = pick("artists", "artist").map(::artist)
        var albums = pick("albums", "album").map(::album)

        if (tracks.isEmpty() && artists.isEmpty() && albums.isEmpty()) {
            // Liste mélangée : on trie selon le champ type / kind.
            val mixed = items(root, "hits")
            val byType = mixed.groupBy { el ->
                (first(el, "type", "kind", "object", "_type").str() ?: "track").lowercase().removeSuffix("s")
            }
            tracks = (byType["track"].orEmpty() + byType["song"].orEmpty()).map(::track)
            artists = byType["artist"].orEmpty().map(::artist)
            albums = byType["album"].orEmpty().map(::album)
        }
        return SearchResults(tracks.filter { it.id.isNotEmpty() }, artists, albums)
    }

    fun unwrap(res: JsonElement?, key: String): JsonElement? = res[key] ?: res

    const val UNTITLED = "Sans titre"

    fun track(raw: JsonElement): Track {
        // ex. { added_at, track } ou { song } / { item }
        val o = first(raw, "track", "song", "item", "media") as? JsonObject ?: raw
        // Un élément de bibliothèque peut n'avoir que l'id du titre (track_id) et son propre id.
        val trackId = first(raw, "track_id", "trackId", "song_id", "songId").str()
            ?: (raw["track"] as? JsonPrimitive)?.content
            ?: first(o, "track_id", "trackId").str()
        var duration = (first(o, "duration", "duration_s") as? JsonPrimitive)?.doubleOrNull
        if (duration == null) duration = (o["duration_ms"] as? JsonPrimitive)?.doubleOrNull?.div(1000)
        if (duration != null && duration > 10_000) duration /= 1000 // probablement en ms
        val album = o["album"]
        val artists = o["artists"]
        return Track(
            id = trackId ?: idOf(o),
            title = nameOf(first(o, "title", "name", "track_name", "trackName")) ?: UNTITLED,
            artist = nameOf(first(o, "artist", "artists", "artist_name", "artistName")) ?: "",
            artistId = first(o, "artistId", "artist_id").str() ?: o["artist"]["id"].str() ?: (artists as? JsonArray)?.firstOrNull()["id"].str(),
            album = nameOf(album),
            albumId = o["albumId"].str() ?: album["id"].str(),
            duration = duration,
            thumbnail = imageOf(o) ?: (album as? JsonObject)?.let(::imageOf),
        )
    }

    fun artist(o: JsonElement) = Artist(
        id = idOf(o).ifBlank { first(o, "artist_id", "artistId", "uuid", "slug").str() ?: "" },
        name = nameOf(first(o, "name", "title")) ?: "Artiste",
        image = imageOf(o),
    )

    fun album(o: JsonElement) = Album(
        id = idOf(o),
        title = nameOf(first(o, "title", "name")) ?: UNNAMED_ALBUM,
        artist = nameOf(first(o, "artist", "artists")),
        image = imageOf(o),
        artistId = first(o, "artist_id", "artistId").str() ?: o["artist"]["id"].str()
            ?: (o["artists"] as? JsonArray)?.firstOrNull()["id"].str(),
        year = first(o, "year", "release_year", "releaseYear", "release_date", "releaseDate").str()
            ?.let { Regex("\\d{4}").find(it)?.value },
    )

    /** Titre d'un album dont SB'Music ne donne pas le nom. */
    const val UNNAMED_ALBUM = "Album"

    /** Titre affiché d'un album : s'il n'a pas de nom, celui déjà connu à l'ouverture, sinon celui de son seul titre. */
    fun albumTitle(title: String, known: String?, tracks: List<Track>): String =
        if (title != UNNAMED_ALBUM) title
        else known?.takeIf { it.isNotBlank() && it != UNNAMED_ALBUM } ?: tracks.singleOrNull()?.title ?: title

    fun playlist(o: JsonElement): Playlist {
        val tracks = o["tracks"]
        val count = (first(o, "tracks_count", "trackCount") as? JsonPrimitive)?.doubleOrNull?.toInt()
            ?: (tracks["total"] as? JsonPrimitive)?.doubleOrNull?.toInt()
            ?: (tracks as? JsonArray)?.size
        return Playlist(
            id = idOf(o),
            name = nameOf(first(o, "name", "title")) ?: "Playlist",
            image = imageOf(o),
            count = count?.takeIf { it > 0 },
        )
    }

    fun user(raw: JsonElement?): User {
        val u = unwrap(raw, "user")
        return User(
            id = idOf(u),
            name = nameOf(first(u, "name", "username", "display_name")) ?: "",
            image = imageOf(u),
        )
    }

    /** Réponse de /me/tracks/contains : `[true,false]` ou `{ "id": true }`. */
    fun booleans(res: JsonElement?, ids: List<String>): List<Boolean> = when (res) {
        is JsonArray -> res.map { (it as? JsonPrimitive)?.booleanOrNull ?: false }
        is JsonObject -> ids.map { (res[it] as? JsonPrimitive)?.booleanOrNull ?: false }
        else -> ids.map { false }
    }
}
