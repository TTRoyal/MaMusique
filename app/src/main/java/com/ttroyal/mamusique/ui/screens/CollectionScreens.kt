package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.LoadState
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.SkeletonBox
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import com.ttroyal.mamusique.ui.theme.AppColors

@Composable
fun AlbumScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit, onArtist: (String) -> Unit) {
    val load = rememberLoad("album:$id") { api.album(id) }
    val preview = Previews.albums[id]
    CollectionScaffold(load, onBack, placeholder = {
        headerPlaceholder(preview?.image, preview?.title, preview?.artist)
    }) { page ->
        collectionHeader(
            image = page.album.image,
            title = page.album.title,
            subtitle = page.album.artist,
            tracks = page.tracks,
            player = player,
        )
        trackList(page.tracks, player, numbered = true)
    }
}

@Composable
fun PlaylistScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit) {
    val load = rememberLoad("playlist:$id") { api.playlist(id) }
    val preview = Previews.playlists[id]
    CollectionScaffold(load, onBack, placeholder = {
        headerPlaceholder(preview?.image, preview?.name, preview?.count?.let { "$it titres" })
    }) { page ->
        collectionHeader(
            image = page.playlist.image ?: page.tracks.firstOrNull()?.thumbnail,
            title = page.playlist.name,
            subtitle = "${page.tracks.size} titres",
            tracks = page.tracks,
            player = player,
        )
        trackList(page.tracks, player, numbered = false)
    }
}

@Composable
fun ArtistScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val load = rememberLoad("artist:$id") { api.artist(id) }
    val preview = Previews.artists[id]
    CollectionScaffold(load, onBack, placeholder = {
        headerPlaceholder(preview?.image, preview?.name, null, round = true)
    }) { page ->
        collectionHeader(
            image = page.artist.image,
            title = page.artist.name,
            subtitle = null,
            tracks = page.topTracks,
            player = player,
            round = true,
        )
        if (page.topTracks.isNotEmpty()) {
            item { SectionTitle("Populaires") }
            trackList(page.topTracks.take(10), player, numbered = true)
        }
        if (page.albums.isNotEmpty()) {
            item { SectionTitle("Albums") }
            item {
                LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(page.albums, key = { it.id }) { AlbumCard(it) { onAlbum(it.id) } }
                }
            }
        }
    }
}

/** Gère chargement / erreur / bouton retour autour d'une page de détail. */
@Composable
private fun <T> CollectionScaffold(
    load: LoadState<T>,
    onBack: () -> Unit,
    placeholder: LazyListScope.() -> Unit,
    content: LazyListScope.(T) -> Unit,
) {
    Box(Modifier.fillMaxSize()) {
        val data = load.data
        when {
            // Pendant le chargement : l'en-tête déjà connu (titre, pochette) + des lignes fantômes.
            data == null && load.loading -> LazyColumn(Modifier.fillMaxSize(), userScrollEnabled = false) {
                placeholder()
                items(8) { TrackRowSkeleton() }
            }
            load.error != null -> ErrorView(load.error, load.reload)
            data != null -> LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                content(data)
            }
        }
        IconButton(onClick = onBack, modifier = Modifier.padding(4.dp)) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text)
        }
    }
}

private fun LazyListScope.collectionHeader(
    image: String?,
    title: String,
    subtitle: String?,
    tracks: List<Track>,
    player: PlayerConnection,
    round: Boolean = false,
) {
    item {
        Column(
            Modifier.fillMaxWidth().padding(top = 48.dp, start = 16.dp, end = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Artwork(image, 220.dp, round = round)
            Spacer(Modifier.height(16.dp))
            Text(title, color = AppColors.Text, fontSize = 24.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
            subtitle?.let { Text(it, color = AppColors.TextMuted, modifier = Modifier.padding(top = 4.dp)) }
            if (tracks.isNotEmpty()) {
                androidx.compose.foundation.layout.Row(
                    Modifier.padding(top = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Button(
                        onClick = { player.playQueue(tracks, 0) },
                        colors = ButtonDefaults.buttonColors(containerColor = AppColors.Accent),
                    ) {
                        Icon(Icons.Filled.PlayArrow, null, tint = AppColors.Text)
                        Text("Lecture", color = AppColors.Text, fontWeight = FontWeight.Bold)
                    }
                    OutlinedButton(onClick = { player.playQueue(tracks.shuffled(), 0) }) {
                        Icon(Icons.Filled.Shuffle, null, tint = AppColors.Text)
                        Text(" Aléatoire", color = AppColors.Text)
                    }
                }
            }
            Spacer(Modifier.height(8.dp))
        }
    }
}

private fun LazyListScope.headerPlaceholder(image: String?, title: String?, subtitle: String?, round: Boolean = false) {
    item {
        Column(
            Modifier.fillMaxWidth().padding(top = 48.dp, start = 16.dp, end = 16.dp, bottom = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (image != null) Artwork(image, 220.dp, round = round)
            else SkeletonBox(Modifier.size(220.dp))
            Spacer(Modifier.height(16.dp))
            if (title != null) Text(title, color = AppColors.Text, fontSize = 24.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
            else SkeletonBox(Modifier.width(200.dp).height(26.dp))
            subtitle?.let { Text(it, color = AppColors.TextMuted, modifier = Modifier.padding(top = 4.dp)) }
            Spacer(Modifier.height(64.dp)) // place des boutons Lecture / Aléatoire
        }
    }
}

private fun LazyListScope.trackList(tracks: List<Track>, player: PlayerConnection, numbered: Boolean) {
    if (tracks.isEmpty()) {
        item { EmptyText("Aucun titre.") }
        return
    }
    itemsIndexed(tracks) { i, t ->
        val state by player.state.collectAsState()
        TrackRow(
            t,
            onClick = { player.playQueue(tracks, i) },
            active = state.current?.id == t.id,
            index = if (numbered) i + 1 else null,
        )
    }
}
