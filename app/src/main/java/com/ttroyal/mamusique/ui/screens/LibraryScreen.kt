package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.DonutLarge
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.History
import androidx.compose.material3.IconButton
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import android.widget.Toast
import kotlinx.coroutines.launch
import com.ttroyal.mamusique.ui.components.CreatePlaylistDialog
import com.ttroyal.mamusique.ui.components.refreshPlaylists
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.playlists.playlistCover
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.ChipRow
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.ScreenTitle
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.components.titles
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

private class LibraryData(val playlists: List<Playlist>, val albums: List<Album>, val artists: List<Artist>)

@Composable
fun LibraryScreen(
    api: SbApi,
    onPlaylist: (String) -> Unit,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
    onLiked: () -> Unit,
    onRecent: () -> Unit,
    onBilan: () -> Unit,
) {
    var creating by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    // Filtre : null = tout, 0 = Playlists, 1 = Albums, 2 = Artistes
    var filter by rememberSaveable { mutableStateOf<Int?>(null) }
    val load = rememberLoad("library") {
        coroutineScope {
            val p = async { runCatching { api.myPlaylists() }.getOrDefault(emptyList()) }
            val a = async { runCatching { api.savedAlbums() }.getOrDefault(emptyList()) }
            val r = async { runCatching { api.followedArtists() }.getOrDefault(emptyList()) }
            LibraryData(p.await(), a.await(), r.await())
        }
    }
    val data = load.data
    LaunchedEffect(data) {
        data?.playlists?.take(4)?.forEach { p -> PageCache.prefetch("playlist:${p.id}") { api.playlist(p.id) } }
    }

    Column(Modifier.fillMaxSize()) {
        Spacer(Modifier.height(20.dp))
        Row(Modifier.fillMaxWidth().padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            ScreenTitle("Bibliothèque", Modifier.weight(1f))
            IconButton(onClick = { creating = true }) {
                Icon(Icons.Filled.Add, "Nouvelle playlist", tint = AppColors.Text, modifier = Modifier.size(28.dp))
            }
        }
        Spacer(Modifier.height(16.dp))
        ChipRow(listOf("Playlists", "Albums", "Artistes"), filter, { filter = it })
        when {
            data == null && load.loading -> Column(Modifier.padding(top = 12.dp)) { repeat(8) { TrackRowSkeleton() } }
            load.error != null -> ErrorView(load.error, load.reload)
            data != null -> PullToRefreshBox(isRefreshing = load.loading, onRefresh = load.reload) {
                LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp)) {
                    item {
                        Text("Récents", fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = AppColors.TextMuted, modifier = Modifier.padding(horizontal = 18.dp, vertical = 8.dp))
                    }
                    if (filter == null || filter == 0) {
                        item { LikedRow(onLiked) }
                        item { RecentRow(onRecent) }
                        item { BilanRow(onBilan) }
                        items(data.playlists, key = { "p-" + it.id }) { p ->
                            LibraryRow(playlistCover(p), p.name, listOfNotNull("Playlist", p.count?.let { titles(it) }).joinToString(" · ")) {
                                Previews.playlists[p.id] = p; onPlaylist(p.id)
                            }
                        }
                    }
                    if (filter == null || filter == 1) {
                        items(data.albums, key = { "a-" + it.id }) { a ->
                            LibraryRow(a.image, a.title, listOfNotNull("Album", a.artist).joinToString(" · ")) {
                                Previews.albums[a.id] = a; onAlbum(a.id)
                            }
                        }
                        if (filter == 1 && data.albums.isEmpty()) item { EmptyText("Aucun album enregistré. Ouvre un album et touche le cœur.") }
                    }
                    if (filter == null || filter == 2) {
                        items(data.artists, key = { "r-" + it.id }) { a ->
                            LibraryRow(a.image, a.name, "Artiste", round = true) {
                                Previews.artists[a.id] = a; onArtist(a.id)
                            }
                        }
                        if (filter == 2 && data.artists.isEmpty()) item { EmptyText("Tu ne suis aucun artiste pour l'instant.") }
                    }
                }
            }
        }
    }

    if (creating) {
        CreatePlaylistDialog(onDismiss = { creating = false }) { name ->
            creating = false
            scope.launch {
                runCatching { api.createPlaylist(name) }
                    .onSuccess { p ->
                        refreshPlaylists()
                        if (p.id.isNotEmpty()) { Previews.playlists[p.id] = p; onPlaylist(p.id) }
                    }
                    .onFailure { Toast.makeText(context, it.message ?: "Impossible de créer la playlist", Toast.LENGTH_SHORT).show() }
            }
        }
    }
}

@Composable
private fun RecentRow(onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(56.dp).clip(RoundedCornerShape(AppShapes.ArtworkSmall)).background(AppColors.SurfaceAlt),
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.History, null, tint = AppColors.Text) }
        Spacer(Modifier.width(12.dp))
        Column {
            Text("Récemment écoutés", fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Text("Historique", fontSize = 12.sp, color = AppColors.TextMuted)
        }
    }
}

@Composable
private fun BilanRow(onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(56.dp).clip(RoundedCornerShape(AppShapes.ArtworkSmall)).background(AppColors.Tiles[3]),
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.DonutLarge, null, tint = AppColors.Text) }
        Spacer(Modifier.width(12.dp))
        Column {
            Text("Bilan", fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Text("Ton mois et ton année en musique", fontSize = 12.sp, color = AppColors.TextMuted)
        }
    }
}

@Composable
private fun LikedRow(onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(56.dp).clip(RoundedCornerShape(AppShapes.ArtworkSmall)).background(AppColors.Liked),
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.Favorite, null, tint = AppColors.Text) }
        Spacer(Modifier.width(12.dp))
        Column {
            Text("Titres likés", fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Text("Playlist", fontSize = 12.sp, color = AppColors.TextMuted)
        }
    }
}

@Composable
private fun LibraryRow(image: String?, title: String, subtitle: String, round: Boolean = false, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(image, 56.dp, round = round, seed = title)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(subtitle, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
