package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.ContextMenuItem
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.ui.AppColors
import com.ttroyal.mamusique.ui.AppState
import com.ttroyal.mamusique.ui.Screen
import com.ttroyal.mamusique.ui.components.CardRow
import com.ttroyal.mamusique.ui.components.CenterMessage
import com.ttroyal.mamusique.ui.components.CoverCard
import com.ttroyal.mamusique.ui.components.IconBtn
import com.ttroyal.mamusique.ui.components.Loading
import com.ttroyal.mamusique.ui.components.PageHeader
import com.ttroyal.mamusique.ui.components.PlayButton
import com.ttroyal.mamusique.ui.components.ScrollPage
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.TrackListHeader
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.hand
import com.ttroyal.mamusique.ui.components.invalidatePage
import com.ttroyal.mamusique.ui.components.rememberLoad
import kotlinx.coroutines.launch

private fun totalDuration(tracks: List<Track>): String {
    val s = tracks.sumOf { it.duration ?: 0.0 }.toLong()
    if (s <= 0) return ""
    return if (s >= 3600) " · ${s / 3600} h ${(s % 3600) / 60} min" else " · ${s / 60} min"
}

/** Boutons lire / aléatoire / extras sous l'en-tête. */
@Composable
private fun Actions(app: AppState, tracks: List<Track>, source: String, extra: @Composable () -> Unit = {}) {
    val state by app.player.state.collectAsState()
    val playingThis = state.isPlaying && state.source == source && tracks.any { it.id == state.current?.id }
    Row(Modifier.padding(horizontal = 28.dp, vertical = 22.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        PlayButton({ if (playingThis) app.player.toggle() else app.player.playQueue(tracks, 0, source) }, size = 60.dp, playing = playingThis)
        IconBtn(Icons.Filled.Shuffle, "Lecture aléatoire", {
            if (!app.player.state.value.shuffle) app.player.toggleShuffle()
            app.player.playQueue(tracks, tracks.indices.random(), source)
        }, size = 48.dp, radius = 16.dp)
        extra()
    }
}

@Composable
fun AlbumScreen(app: AppState, s: Screen.AlbumPage) {
    val load = rememberLoad("album:${s.id}") { app.api.album(s.id) }
    val page = load.data
    val album = page?.album ?: s.preview
    ScrollPage {
        item {
            PageHeader(album?.image, "Album", album?.title ?: "", subtitle = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val artistId = page?.tracks?.firstOrNull()?.artistId
                    Text(
                        album?.artist.orEmpty(), style = MaterialTheme.typography.titleSmall,
                        modifier = if (artistId != null) Modifier.clickable { app.open(Screen.ArtistPage(artistId)) }.hand() else Modifier,
                    )
                    if (page != null) Text(" · ${page.tracks.size} titres" + totalDuration(page.tracks), style = MaterialTheme.typography.bodyMedium, color = AppColors.OnHeaderMuted)
                }
            })
        }
        when {
            page == null && load.loading -> { item { Loading() }; return@ScrollPage }
            page == null -> { item { CenterMessage(load.error ?: "Album introuvable", "Réessayer", load.reload) }; return@ScrollPage }
        }
        val p = page!!
        item {
            Actions(app, p.tracks, "l'album ${p.album.title}") {
                val saved = app.isSaved(p.album)
                IconBtn(
                    if (saved) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                    if (saved) "Retirer de ta bibliothèque" else "Ajouter à ta bibliothèque",
                    { app.toggleSaved(p.album) }, size = 48.dp, radius = 16.dp, tint = AppColors.Accent,
                )
            }
        }
        item { TrackListHeader(showAlbum = false) }
        items(p.tracks.size) { i ->
            TrackRow(app, p.tracks[i], i + 1, showArtwork = false, showAlbum = false) { app.player.playQueue(p.tracks, i, "l'album ${p.album.title}") }
        }
    }
}

@Composable
fun ArtistScreen(app: AppState, s: Screen.ArtistPage) {
    val load = rememberLoad("artist:${s.id}") { app.api.artist(s.id) }
    val page = load.data
    val artist = page?.artist ?: s.preview
    ScrollPage {
        item {
            PageHeader(artist?.image, "Artiste", artist?.name ?: "", round = true, subtitle = {
                if (page != null) Text("${page.topTracks.size} titres populaires · ${page.albums.size} albums", style = MaterialTheme.typography.bodyMedium, color = AppColors.OnHeaderMuted)
            })
        }
        when {
            page == null && load.loading -> { item { Loading() }; return@ScrollPage }
            page == null -> { item { CenterMessage(load.error ?: "Artiste introuvable", "Réessayer", load.reload) }; return@ScrollPage }
        }
        val p = page!!
        if (p.topTracks.isNotEmpty()) {
            item { Actions(app, p.topTracks, p.artist.name) }
            item { SectionTitle("Populaires", modifier = Modifier.padding(horizontal = 28.dp)) }
            items(minOf(10, p.topTracks.size)) { i -> TrackRow(app, p.topTracks[i], i + 1) { app.player.playQueue(p.topTracks, i, p.artist.name) } }
        }
        if (p.albums.isNotEmpty()) {
            item { SectionTitle("Albums", modifier = Modifier.padding(horizontal = 28.dp)) }
            item { CardRow(p.albums, { it.id }) { _, a -> CoverCard(a.image, a.title, a.artist ?: p.artist.name) { app.open(Screen.AlbumPage(a.id, a)) } } }
        }
    }
}

@Composable
fun PlaylistScreen(app: AppState, s: Screen.PlaylistPage) {
    val key = "playlist:${s.id}"
    val load = rememberLoad(key) { app.api.playlist(s.id) }
    val page = load.data
    val pl = page?.playlist ?: s.preview
    var renaming by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    ScrollPage {
        item {
            PageHeader(pl?.image ?: page?.tracks?.firstOrNull()?.thumbnail, "Playlist", pl?.name ?: "", subtitle = {
                if (page != null) Text("${page.tracks.size} titres" + totalDuration(page.tracks), style = MaterialTheme.typography.bodyMedium, color = AppColors.OnHeaderMuted)
            })
        }
        when {
            page == null && load.loading -> { item { Loading() }; return@ScrollPage }
            page == null -> { item { CenterMessage(load.error ?: "Playlist introuvable", "Réessayer", load.reload) }; return@ScrollPage }
        }
        val p = page!!
        val mine = app.playlists.any { it.id == p.playlist.id }
        item {
            Actions(app, p.tracks, "la playlist ${p.playlist.name}") {
                if (mine) {
                    IconBtn(Icons.Filled.Edit, "Renommer", { renaming = true }, size = 48.dp, radius = 16.dp)
                    IconBtn(Icons.Filled.Delete, "Supprimer la playlist", { deleting = true }, size = 48.dp, radius = 16.dp)
                }
            }
        }
        if (p.tracks.isEmpty()) item { CenterMessage("Cette playlist est vide. Clic droit sur un titre pour l'y ajouter.") }
        else item { TrackListHeader(showAlbum = true) }
        items(p.tracks.size) { i ->
            val t = p.tracks[i]
            TrackRow(
                app, t, i + 1,
                onPlay = { app.player.playQueue(p.tracks, i, "la playlist ${p.playlist.name}") },
                extraMenu = if (!mine) emptyList() else listOf(ContextMenuItem("Retirer de cette playlist") {
                    app.scope.launch {
                        runCatching { app.api.removeFromPlaylist(p.playlist.id, t.id) }
                            .onSuccess { invalidatePage(key); load.reload(); app.toast("Retiré de ${p.playlist.name}") }
                            .onFailure { app.toast("Impossible de retirer ce titre") }
                    }
                }),
            )
        }
    }
    if (renaming && page != null) {
        NameDialog("Renommer la playlist", page.playlist.name, onDismiss = { renaming = false }) { name ->
            renaming = false
            app.scope.launch {
                runCatching { app.api.renamePlaylist(page.playlist.id, name) }
                    .onSuccess { invalidatePage(key); load.reload(); app.refreshPlaylists() }
                    .onFailure { app.toast("Impossible de renommer") }
            }
        }
    }
    if (deleting && page != null) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text("Supprimer « ${page.playlist.name} » ?") },
            text = { Text("La playlist sera supprimée de ton compte SB'Music.") },
            confirmButton = {
                TextButton({
                    deleting = false
                    app.scope.launch {
                        runCatching { app.api.deletePlaylist(page.playlist.id) }
                            .onSuccess { app.refreshPlaylists(); app.goBack(); app.toast("Playlist supprimée") }
                            .onFailure { app.toast("Suppression impossible") }
                    }
                }) { Text("Supprimer", color = AppColors.Danger) }
            },
            dismissButton = { TextButton({ deleting = false }) { Text("Annuler") } },
            containerColor = AppColors.Surface,
        )
    }
}

@Composable
fun NameDialog(title: String, initial: String, onDismiss: () -> Unit, onConfirm: (String) -> Unit) {
    var name by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { OutlinedTextField(name, { name = it }, singleLine = true, label = { Text("Nom") }) },
        confirmButton = { TextButton({ if (name.isNotBlank()) onConfirm(name.trim()) }, enabled = name.isNotBlank()) { Text("OK") } },
        dismissButton = { TextButton(onDismiss) { Text("Annuler") } },
        containerColor = AppColors.Surface,
    )
}

/** Titres likés, récemment écoutés, mix du jour : même mise en page. */
@Composable
fun TrackCollectionScreen(app: AppState, kind: Screen) {
    val (title, label, color) = when (kind) {
        Screen.Liked -> Triple("Titres likés", "tes titres likés", Color(0xFF3D78C2))
        Screen.Recent -> Triple("Récemment écoutés", "tes écoutes récentes", AppColors.SurfaceAlt)
        else -> Triple("Ton mix du jour", "ton mix du jour", AppColors.Header)
    }
    val load = rememberLoad("collection:$kind", app.refreshTick) {
        when (kind) {
            Screen.Liked -> app.api.likedTracks().also { list -> app.likedIds = list.map { it.id }.toSet() }
            Screen.Recent -> app.api.recentlyPlayed()
            else -> loadMix(app.api).tracks
        }
    }
    val tracks = load.data
    ScrollPage {
        item {
            Box(Modifier.fillMaxWidth().background(AppColors.Header).padding(start = 28.dp, end = 28.dp, top = 12.dp, bottom = 28.dp)) {
                Row(verticalAlignment = Alignment.Bottom) {
                    Box(Modifier.size(220.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(18.dp)).background(color), contentAlignment = Alignment.Center) {
                        androidx.compose.material3.Icon(
                            when (kind) { Screen.Liked -> Icons.Filled.Favorite; Screen.Recent -> Icons.Filled.History; else -> Icons.Filled.MusicNote },
                            null, tint = AppColors.Text, modifier = Modifier.size(72.dp),
                        )
                    }
                    Spacer(Modifier.width(28.dp))
                    androidx.compose.foundation.layout.Column {
                        Text("Playlist", style = MaterialTheme.typography.labelMedium, color = AppColors.OnHeaderMuted)
                        Spacer(Modifier.height(6.dp))
                        Text(title, style = MaterialTheme.typography.displayLarge)
                        Spacer(Modifier.height(14.dp))
                        if (tracks != null) Text("${tracks.size} titres" + totalDuration(tracks), style = MaterialTheme.typography.bodyMedium, color = AppColors.OnHeaderMuted)
                    }
                }
            }
        }
        when {
            tracks == null && load.loading -> { item { Loading() }; return@ScrollPage }
            tracks == null -> { item { CenterMessage(load.error ?: "Rien à afficher", "Réessayer", load.reload) }; return@ScrollPage }
        }
        val list = tracks!!
        if (list.isEmpty()) { item { CenterMessage("Rien pour l'instant.") }; return@ScrollPage }
        item { Actions(app, list, label) }
        item { TrackListHeader(showAlbum = true) }
        items(list.size) { i -> TrackRow(app, list[i], i + 1) { app.player.playQueue(list, i, label) } }
    }
}
