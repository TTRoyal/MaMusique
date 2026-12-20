package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.SecondaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.Loading
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import androidx.compose.runtime.LaunchedEffect
import com.ttroyal.mamusique.ui.theme.AppColors

@Composable
fun LibraryScreen(api: SbApi, player: PlayerConnection, onPlaylist: (String) -> Unit) {
    var tab by rememberSaveable { mutableIntStateOf(0) }
    Column(Modifier.fillMaxSize()) {
        Text(
            "Bibliothèque",
            color = AppColors.Text,
            fontSize = 24.sp,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(16.dp),
        )
        SecondaryTabRow(selectedTabIndex = tab, containerColor = AppColors.Bg, contentColor = AppColors.Text) {
            Tab(selected = tab == 0, onClick = { tab = 0 }, text = { Text("Playlists") })
            Tab(selected = tab == 1, onClick = { tab = 1 }, text = { Text("Titres likés") })
        }
        if (tab == 0) PlaylistsTab(api, onPlaylist) else LikedTab(api, player)
    }
}

@Composable
private fun PlaylistsTab(api: SbApi, onPlaylist: (String) -> Unit) {
    val load = rememberLoad("myPlaylists") { api.myPlaylists() }
    val list = load.data
    LaunchedEffect(list) {
        list?.take(4)?.forEach { p -> PageCache.prefetch("playlist:${p.id}") { api.playlist(p.id) } }
    }
    when {
        list == null && load.loading -> SkeletonList()
        load.error != null -> ErrorView(load.error, load.reload)
        list != null -> PullToRefreshBox(isRefreshing = load.loading, onRefresh = load.reload) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 8.dp)) {
                if (list.isEmpty()) item { EmptyText("Aucune playlist.") }
                items(list, key = { it.id }) { p ->
                    Row(
                        Modifier.fillMaxWidth().clickable { Previews.playlists[p.id] = p; onPlaylist(p.id) }.padding(horizontal = 16.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Artwork(p.image, 56.dp)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(p.name, color = AppColors.Text, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            p.count?.let { Text("$it titres", color = AppColors.TextMuted, fontSize = 13.sp) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun LikedTab(api: SbApi, player: PlayerConnection) {
    val state by player.state.collectAsState()
    val load = rememberLoad("liked") { api.likedTracks() }
    val list = load.data
    when {
        list == null && load.loading -> SkeletonList()
        load.error != null -> ErrorView(load.error, load.reload)
        list != null -> PullToRefreshBox(isRefreshing = load.loading, onRefresh = load.reload) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 8.dp)) {
                if (list.isEmpty()) item { EmptyText("Aucun titre liké pour l'instant.") }
                itemsIndexed(list) { i, t ->
                    TrackRow(t, onClick = { player.playQueue(list, i) }, active = state.current?.id == t.id)
                }
            }
        }
    }
}

@Composable
private fun SkeletonList() {
    Column(Modifier.fillMaxSize().padding(vertical = 8.dp)) { repeat(8) { TrackRowSkeleton() } }
}
