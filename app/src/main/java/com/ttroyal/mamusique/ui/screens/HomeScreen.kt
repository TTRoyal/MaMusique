package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.ChipRow
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.InitialAvatar
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.SkeletonBox
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

private class HomeData(
    val name: String?,
    val releases: List<Album>,
    val recent: List<Track>,
    val playlists: List<Playlist>,
)

@Composable
fun HomeScreen(
    api: SbApi,
    player: PlayerConnection,
    onAlbum: (String) -> Unit,
    onPlaylist: (String) -> Unit,
    onLiked: () -> Unit,
    onLogout: () -> Unit,
) {
    val state by player.state.collectAsState()
    val load = rememberLoad("home") {
        coroutineScope {
            val me = async { runCatching { api.me() }.getOrNull() }
            val releases = async { runCatching { api.newReleases() }.getOrDefault(emptyList()) }
            val recent = async { runCatching { api.recentlyPlayed() }.getOrDefault(emptyList()) }
            val playlists = async { runCatching { api.myPlaylists() }.getOrDefault(emptyList()) }
            HomeData(me.await()?.name, releases.await(), recent.await(), playlists.await())
        }
    }
    val data = load.data
    when {
        data == null && load.loading -> return HomeSkeleton()
        load.error != null -> return ErrorView(load.error, load.reload)
        data == null -> return
    }
    // Filtre : 0 = Tout, 1 = Albums, 2 = Playlists
    var filter by rememberSaveable { mutableStateOf(0) }
    var menu by remember { mutableStateOf(false) }

    // Précharge les premiers albums des nouveautés : leur page s'ouvrira sans attendre.
    LaunchedEffect(data.releases) {
        data.releases.take(4).forEach { a -> PageCache.prefetch("album:${a.id}") { api.album(a.id) } }
    }

    val recentShown = data.recent.distinctBy { it.id }.take(10)
    val showAlbums = filter != 2
    val showPlaylists = filter != 1

    PullToRefreshBox(isRefreshing = load.loading, onRefresh = load.reload, modifier = Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 20.dp, bottom = 24.dp)) {
            item {
                Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "Salut" + (data.name?.takeIf { it.isNotBlank() }?.let { " $it" } ?: ""),
                        style = MaterialTheme.typography.headlineMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Box {
                        InitialAvatar(data.name ?: "?") { menu = true }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            DropdownMenuItem(text = { Text("Se déconnecter") }, onClick = { menu = false; onLogout() })
                        }
                    }
                }
            }
            item {
                Spacer(Modifier.height(18.dp))
                ChipRow(listOf("Tout", "Albums", "Playlists"), filter, { filter = it ?: 0 }, allowNone = false)
            }
            if (showPlaylists) {
                item {
                    ShortcutGrid(data.playlists, onLiked = onLiked, onPlaylist = { p ->
                        Previews.playlists[p.id] = p
                        onPlaylist(p.id)
                    })
                }
            }
            if (showAlbums && recentShown.isNotEmpty()) {
                item { SectionTitle("Reprendre l’écoute") }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        itemsIndexed(recentShown, key = { i, t -> "${t.id}-$i" }) { i, t ->
                            CoverCard(t.thumbnail, t.title, t.artist, active = state.current?.id == t.id, size = 120) {
                                player.playQueue(recentShown, i, source = "Écouté récemment")
                            }
                        }
                    }
                }
            }
            if (showAlbums && data.releases.isNotEmpty()) {
                item { SectionTitle("Nouveautés") }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(data.releases, key = { it.id }) { AlbumCard(it) { onAlbum(it.id) } }
                    }
                }
            }
            if (data.releases.isEmpty() && recentShown.isEmpty() && data.playlists.isEmpty()) {
                item { Text("Rien à afficher pour l'instant. Va voir l'onglet Recherche !", color = AppColors.TextMuted, modifier = Modifier.padding(18.dp)) }
            }
        }
    }
}

/** Grille 2 colonnes de raccourcis : Titres likés + premières playlists. */
@Composable
private fun ShortcutGrid(playlists: List<Playlist>, onLiked: () -> Unit, onPlaylist: (Playlist) -> Unit) {
    val tiles: List<Pair<String, (() -> Unit)>> = buildList {
        add("Titres likés" to onLiked)
        playlists.take(5).forEach { p -> add(p.name to { onPlaylist(p) }) }
    }
    val images = buildList { add(null); playlists.take(5).forEach { add(it.image) } }
    Column(Modifier.padding(start = 18.dp, end = 18.dp, top = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        tiles.indices.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { i ->
                    Row(
                        Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(AppShapes.Chip))
                            .background(AppColors.Surface)
                            .clickable(onClick = tiles[i].second),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (i == 0) {
                            Box(Modifier.size(48.dp).background(AppColors.MiniPlayer), contentAlignment = Alignment.Center) {
                                Icon(Icons.Filled.Favorite, null, tint = AppColors.Accent, modifier = Modifier.size(22.dp))
                            }
                        } else {
                            Artwork(images[i], 48.dp, radius = 0.dp)
                        }
                        Spacer(Modifier.width(8.dp))
                        Text(tiles[i].first, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(end = 6.dp))
                    }
                }
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

@Composable
fun CoverCard(image: String?, title: String, subtitle: String?, active: Boolean = false, size: Int = 140, round: Boolean = false, onClick: () -> Unit) {
    Column(
        Modifier.width(size.dp).clickable(onClick = onClick),
        horizontalAlignment = if (round) Alignment.CenterHorizontally else Alignment.Start,
    ) {
        Artwork(image, size.dp, round = round)
        Spacer(Modifier.height(6.dp))
        Text(title, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = if (active) AppColors.AccentText else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        subtitle?.takeIf { it.isNotBlank() }?.let { Text(it, color = AppColors.TextMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    }
}

@Composable
fun AlbumCard(album: Album, onClick: () -> Unit) {
    CoverCard(album.image, album.title, album.artist) {
        Previews.albums[album.id] = album
        onClick()
    }
}

@Composable
private fun HomeSkeleton() {
    Column(Modifier.fillMaxSize().padding(top = 20.dp)) {
        SkeletonBox(Modifier.padding(horizontal = 18.dp).width(180.dp).height(28.dp))
        Spacer(Modifier.height(22.dp))
        Row(Modifier.padding(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            repeat(3) { SkeletonBox(Modifier.width(72.dp).height(32.dp), radius = 12.dp) }
        }
        Spacer(Modifier.height(16.dp))
        repeat(2) {
            Row(Modifier.padding(horizontal = 18.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                SkeletonBox(Modifier.weight(1f).height(48.dp), radius = 12.dp)
                SkeletonBox(Modifier.weight(1f).height(48.dp), radius = 12.dp)
            }
        }
        Spacer(Modifier.height(24.dp))
        Row(Modifier.padding(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            repeat(3) { SkeletonBox(Modifier.size(120.dp), radius = 18.dp) }
        }
        Spacer(Modifier.height(16.dp))
        repeat(3) { TrackRowSkeleton() }
    }
}
