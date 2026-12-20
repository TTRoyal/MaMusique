package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.Loading
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.SkeletonBox
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import androidx.compose.foundation.layout.size
import com.ttroyal.mamusique.ui.components.Previews
import androidx.compose.runtime.LaunchedEffect
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

@Composable
fun HomeScreen(
    api: SbApi,
    player: PlayerConnection,
    onAlbum: (String) -> Unit,
    onLogout: () -> Unit,
) {
    val state by player.state.collectAsState()
    val load = rememberLoad("home") {
        coroutineScope {
            val me = async { runCatching { api.me() }.getOrNull() }
            val releases = async { runCatching { api.newReleases() }.getOrDefault(emptyList()) }
            val recent = async { runCatching { api.recentlyPlayed() }.getOrDefault(emptyList()) }
            Triple(me.await(), releases.await(), recent.await())
        }
    }
    val data = load.data
    when {
        data == null && load.loading -> return HomeSkeleton()
        load.error != null -> return ErrorView(load.error, load.reload)
        data == null -> return
    }
    val (me, releases, recent) = data
    val recentShown = recent.take(10)

    // Précharge les premiers albums des nouveautés : leur page s'ouvrira sans attendre.
    LaunchedEffect(releases) {
        releases.take(4).forEach { a -> PageCache.prefetch("album:${a.id}") { api.album(a.id) } }
    }

    PullToRefreshBox(isRefreshing = load.loading, onRefresh = load.reload, modifier = Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            item {
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, top = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "Salut" + (me?.name?.takeIf { it.isNotBlank() }?.let { " $it" } ?: ""),
                        color = AppColors.Text,
                        fontSize = 24.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(onClick = onLogout) {
                        Icon(Icons.AutoMirrored.Filled.Logout, "Se déconnecter", tint = AppColors.TextMuted)
                    }
                }
            }
            if (releases.isNotEmpty()) {
                item { SectionTitle("Nouveautés") }
                item {
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(releases, key = { it.id }) { AlbumCard(it) { onAlbum(it.id) } }
                    }
                }
            }
            if (recentShown.isNotEmpty()) {
                item { SectionTitle("Écouté récemment") }
                itemsIndexed(recentShown) { i, t ->
                    TrackRow(t, onClick = { player.playQueue(recentShown, i) }, active = state.current?.id == t.id)
                }
            }
            if (releases.isEmpty() && recentShown.isEmpty()) {
                item { Text("Rien à afficher pour l'instant. Va voir l'onglet Recherche !", color = AppColors.TextMuted, modifier = Modifier.padding(16.dp)) }
            }
        }
    }
}

@Composable
fun AlbumCard(album: Album, onClick: () -> Unit) {
    Column(Modifier.width(140.dp).clickable { Previews.albums[album.id] = album; onClick() }) {
        Artwork(album.image, 140.dp)
        Spacer(Modifier.height(6.dp))
        Text(album.title, color = AppColors.Text, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        album.artist?.let { Text(it, color = AppColors.TextMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    }
}

@Composable
private fun HomeSkeleton() {
    Column(Modifier.fillMaxSize().padding(top = 16.dp)) {
        SkeletonBox(Modifier.padding(horizontal = 16.dp).width(180.dp).height(28.dp))
        Spacer(Modifier.height(28.dp))
        SkeletonBox(Modifier.padding(horizontal = 16.dp).width(120.dp).height(20.dp))
        Spacer(Modifier.height(12.dp))
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            repeat(3) { SkeletonBox(Modifier.size(140.dp)) }
        }
        Spacer(Modifier.height(24.dp))
        repeat(5) { TrackRowSkeleton() }
    }
}
