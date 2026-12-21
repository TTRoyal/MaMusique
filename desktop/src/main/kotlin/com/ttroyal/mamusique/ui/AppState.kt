package com.ttroyal.mamusique.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.api.User
import com.ttroyal.mamusique.auth.AuthManager
import com.ttroyal.mamusique.player.Player
import com.ttroyal.mamusique.update.Updater
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

sealed interface Screen {
    data object Home : Screen
    data object Search : Screen
    data object Liked : Screen
    data object Recent : Screen
    data object Mix : Screen
    data class AlbumPage(val id: String, val preview: Album? = null) : Screen
    data class ArtistPage(val id: String, val preview: Artist? = null) : Screen
    data class PlaylistPage(val id: String, val preview: Playlist? = null) : Screen
}

/** État global de l'interface : navigation, bibliothèque, messages. */
class AppState(
    val api: SbApi,
    val player: Player,
    val auth: AuthManager,
    val updater: Updater,
) {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    /* ---------- Navigation (avec retour / avancer comme un navigateur) ---------- */
    private val back = mutableStateListOf<Screen>(Screen.Home)
    private val forward = mutableStateListOf<Screen>()
    val screen: Screen get() = back.last()
    val canGoBack get() = back.size > 1
    val canGoForward get() = forward.isNotEmpty()

    fun open(s: Screen) {
        if (s == screen) return
        back.add(s); forward.clear()
    }
    fun goBack() { if (back.size > 1) forward.add(back.removeAt(back.lastIndex)) }
    fun goForward() { if (forward.isNotEmpty()) back.add(forward.removeAt(forward.lastIndex)) }

    var showQueue by mutableStateOf(true)
    var fullPlayer by mutableStateOf(false)
    var showSettings by mutableStateOf(false)
    var searchQuery by mutableStateOf("")

    /** Petit message en bas de l'écran (« Ajouté à Sport »…). */
    var toast by mutableStateOf<String?>(null)
        private set
    private var toastId = 0
    fun toast(msg: String) {
        val id = ++toastId
        toast = msg
        scope.launch { kotlinx.coroutines.delay(2800); if (toastId == id) toast = null }
    }

    /* ---------- Bibliothèque ---------- */
    var user by mutableStateOf<User?>(null)
    var playlists by mutableStateOf<List<Playlist>>(emptyList())
    var savedAlbums by mutableStateOf<List<Album>>(emptyList())
    var followedArtists by mutableStateOf<List<Artist>>(emptyList())
    var likedIds by mutableStateOf<Set<String>>(emptySet())
    /** Incrémenté pour forcer le rechargement des pages (bouton Actualiser). */
    var refreshTick by mutableStateOf(0)

    fun loadLibrary() = scope.launch {
        coroutineScope {
            val me = async { runCatching { api.me() }.getOrNull() }
            val pl = async { runCatching { api.myPlaylists() }.getOrNull() }
            val al = async { runCatching { api.savedAlbums() }.getOrNull() }
            val ar = async { runCatching { api.followedArtists() }.getOrNull() }
            val li = async { runCatching { api.likedTracks() }.getOrNull() }
            me.await()?.let { user = it }
            pl.await()?.let { playlists = it }
            al.await()?.let { savedAlbums = it }
            ar.await()?.let { followedArtists = it }
            li.await()?.let { list -> likedIds = list.map { it.id }.toSet() }
        }
    }

    fun refreshPlaylists() = scope.launch { runCatching { api.myPlaylists() }.getOrNull()?.let { playlists = it } }

    fun isLiked(t: Track) = t.id in likedIds

    fun toggleLike(t: Track) {
        val like = !isLiked(t)
        likedIds = if (like) likedIds + t.id else likedIds - t.id
        scope.launch {
            runCatching { api.setLiked(listOf(t.id), like) }.onFailure {
                likedIds = if (like) likedIds - t.id else likedIds + t.id
                toast("Impossible de modifier les titres likés")
            }.onSuccess { toast(if (like) "Ajouté aux titres likés" else "Retiré des titres likés") }
        }
    }

    fun isSaved(a: Album) = savedAlbums.any { it.id == a.id }

    fun toggleSaved(a: Album) {
        val save = !isSaved(a)
        val before = savedAlbums
        savedAlbums = if (save) listOf(a) + savedAlbums else savedAlbums.filter { it.id != a.id }
        scope.launch {
            runCatching { api.setAlbumSaved(a.id, save) }.onFailure {
                savedAlbums = before
                toast("Impossible de modifier ta bibliothèque")
            }.onSuccess { toast(if (save) "Album ajouté à ta bibliothèque" else "Album retiré de ta bibliothèque") }
        }
    }

    fun addToPlaylist(p: Playlist, t: Track) = scope.launch {
        runCatching { api.addToPlaylist(p.id, listOf(t.id)) }
            .onSuccess { toast("Ajouté à ${p.name}"); refreshPlaylists() }
            .onFailure { toast("Ajout impossible : ${it.message?.lineSequence()?.first()}") }
    }

    fun createPlaylist(name: String, then: ((Playlist) -> Unit)? = null) = scope.launch {
        runCatching { api.createPlaylist(name) }
            .onSuccess { p -> toast("Playlist « ${p.name} » créée"); refreshPlaylists(); then?.invoke(p) }
            .onFailure { toast("Création impossible : ${it.message?.lineSequence()?.first()}") }
    }

    fun logout() {
        player.shutdown()
        auth.logout()
        user = null; playlists = emptyList(); savedAlbums = emptyList(); followedArtists = emptyList(); likedIds = emptySet()
    }
}
