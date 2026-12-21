package com.ttroyal.mamusique.api

data class Track(
    val id: String,
    val title: String,
    val artist: String,
    val artistId: String? = null,
    val album: String? = null,
    val albumId: String? = null,
    /** Durée en secondes. */
    val duration: Double? = null,
    val thumbnail: String? = null,
)

data class Artist(val id: String, val name: String, val image: String? = null)
data class Album(
    val id: String,
    val title: String,
    val artist: String? = null,
    val image: String? = null,
    val artistId: String? = null,
    /** Année de sortie, seulement si l'API la donne. */
    val year: String? = null,
)
data class Playlist(val id: String, val name: String, val image: String? = null, val count: Int? = null)
data class User(val id: String, val name: String, val image: String? = null)

data class SearchResults(
    val tracks: List<Track>,
    val artists: List<Artist>,
    val albums: List<Album>,
    /** Réponse brute (debug), affichée quand rien n'a pu être lu. */
    val raw: String? = null,
)
data class AlbumPage(val album: Album, val tracks: List<Track>)
data class ArtistPage(
    val artist: Artist,
    val topTracks: List<Track>,
    val albums: List<Album>,
    val related: List<Artist> = emptyList(),
)
data class PlaylistPage(val playlist: Playlist, val tracks: List<Track>)
