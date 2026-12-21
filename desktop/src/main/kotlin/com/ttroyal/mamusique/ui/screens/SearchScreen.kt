package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.SearchResults
import com.ttroyal.mamusique.ui.AppColors
import com.ttroyal.mamusique.ui.AppShapes
import com.ttroyal.mamusique.ui.AppState
import com.ttroyal.mamusique.ui.Screen
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.CardRow
import com.ttroyal.mamusique.ui.components.CenterMessage
import com.ttroyal.mamusique.ui.components.Chips
import com.ttroyal.mamusique.ui.components.CoverCard
import com.ttroyal.mamusique.ui.components.Loading
import com.ttroyal.mamusique.ui.components.PlayButton
import com.ttroyal.mamusique.ui.components.ScrollPage
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.hand
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Champ de recherche (aussi affiché dans la barre du haut). */
@Composable
fun SearchField(app: AppState, autoFocus: Boolean, modifier: Modifier = Modifier) {
    val focus = remember { FocusRequester() }
    Row(
        modifier.widthIn(max = 520.dp).height(46.dp).clip(RoundedCornerShape(16.dp)).background(AppColors.Surface)
            .then(if (autoFocus) Modifier.border(2.dp, AppColors.Accent, RoundedCornerShape(16.dp)) else Modifier)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Search, null, tint = if (autoFocus) AppColors.Accent else AppColors.TextMuted, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(10.dp))
        Box(Modifier.weight(1f)) {
            if (app.searchQuery.isEmpty()) Text("Artistes, titres, albums…", style = MaterialTheme.typography.bodyMedium, color = AppColors.TextMuted)
            BasicTextField(
                value = app.searchQuery,
                onValueChange = { app.searchQuery = it; if (app.screen != Screen.Search) app.open(Screen.Search) },
                singleLine = true,
                textStyle = MaterialTheme.typography.titleSmall,
                cursorBrush = SolidColor(AppColors.Accent),
                modifier = Modifier.fillMaxWidth().focusRequester(focus),
            )
        }
        if (app.searchQuery.isNotEmpty()) {
            Box(Modifier.size(26.dp).clip(RoundedCornerShape(13.dp)).background(AppColors.SurfaceAlt).clickable { app.searchQuery = "" }.hand(), contentAlignment = Alignment.Center) {
                Icon(Icons.Filled.Close, "Effacer", tint = AppColors.Text, modifier = Modifier.size(14.dp))
            }
        }
    }
    if (autoFocus) LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
}

private class Results(val r: SearchResults, val playlists: List<Playlist>)

@Composable
fun SearchScreen(app: AppState) {
    val q = app.searchQuery.trim()
    var results by remember { mutableStateOf<Results?>(null) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var filter by remember { mutableStateOf(0) }

    LaunchedEffect(q) {
        if (q.length < 2) { results = null; error = null; return@LaunchedEffect }
        delay(350) // attend la fin de la frappe
        loading = true
        error = null
        runCatching { Results(app.api.search(q), app.api.searchPlaylists(q, app.playlists)) }
            .onSuccess { results = it }
            .onFailure { error = it.message }
        loading = false
    }

    ScrollPage {
        item {
            Chips(listOf("Tout", "Titres", "Albums", "Artistes", "Playlists"), filter, { filter = it }, Modifier.padding(horizontal = 28.dp, vertical = 4.dp))
        }
        val res = results
        when {
            q.length < 2 -> { item { CenterMessage("Cherche un titre, un artiste ou un album.") }; return@ScrollPage }
            res == null && loading -> { item { Loading() }; return@ScrollPage }
            error != null && res == null -> { item { CenterMessage(error ?: "Erreur") }; return@ScrollPage }
            res == null -> return@ScrollPage
        }
        val r = res!!.r
        val empty = r.tracks.isEmpty() && r.artists.isEmpty() && r.albums.isEmpty() && res.playlists.isEmpty()
        if (empty) { item { CenterMessage("Aucun résultat pour « $q ».") }; return@ScrollPage }

        if (filter == 0) {
            item {
                Row(Modifier.padding(horizontal = 28.dp).padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                    val best = r.artists.firstOrNull()
                    val bestTrack = r.tracks.firstOrNull()
                    if (best != null || bestTrack != null) {
                        Column(Modifier.width(380.dp)) {
                            Text("Meilleur résultat", style = MaterialTheme.typography.headlineSmall)
                            Spacer(Modifier.height(14.dp))
                            Column(
                                Modifier.fillMaxWidth().clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.Header)
                                    .clickable {
                                        if (best != null) app.open(Screen.ArtistPage(best.id, best)) else app.player.playQueue(r.tracks, 0, "ta recherche")
                                    }.hand().padding(22.dp),
                            ) {
                                Artwork(best?.image ?: bestTrack?.thumbnail, Modifier.size(110.dp), round = best != null)
                                Spacer(Modifier.height(16.dp))
                                Text(best?.name ?: bestTrack!!.title, style = MaterialTheme.typography.headlineLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(
                                        if (best != null) "Artiste" else "Titre · ${bestTrack!!.artist}",
                                        style = MaterialTheme.typography.labelSmall,
                                        modifier = Modifier.clip(RoundedCornerShape(8.dp)).background(AppColors.Bg).padding(horizontal = 10.dp, vertical = 5.dp),
                                    )
                                    Spacer(Modifier.weight(1f))
                                    PlayButton({
                                        if (best != null) app.scope.launchPlayArtist(app, best.id) else app.player.playQueue(r.tracks, 0, "ta recherche")
                                    }, size = 52.dp)
                                }
                            }
                        }
                    }
                    if (r.tracks.isNotEmpty()) {
                        Column(Modifier.weight(1f)) {
                            Text("Titres", style = MaterialTheme.typography.headlineSmall)
                            Spacer(Modifier.height(8.dp))
                            r.tracks.take(4).forEachIndexed { i, t ->
                                Box(Modifier.padding(start = 0.dp)) {
                                    TrackRowCompact(app, t) { app.player.playQueue(r.tracks, i, "ta recherche") }
                                }
                            }
                        }
                    }
                }
            }
        }
        if (filter == 1) {
            item { Spacer(Modifier.height(12.dp)) }
            items(r.tracks.size) { i -> TrackRow(app, r.tracks[i], i + 1) { app.player.playQueue(r.tracks, i, "ta recherche") } }
        }
        if ((filter == 0 || filter == 2) && r.albums.isNotEmpty()) {
            item { SectionTitle("Albums", modifier = Modifier.padding(horizontal = 28.dp)) }
            item { CardRow(r.albums, { it.id }) { _, a -> CoverCard(a.image, a.title, a.artist) { app.open(Screen.AlbumPage(a.id, a)) } } }
        }
        if ((filter == 0 || filter == 3) && r.artists.isNotEmpty()) {
            item { SectionTitle("Artistes", modifier = Modifier.padding(horizontal = 28.dp)) }
            item { CardRow(r.artists, { it.id }) { _, a -> CoverCard(a.image, a.name, "Artiste", round = true, width = 150.dp) { app.open(Screen.ArtistPage(a.id, a)) } } }
        }
        if ((filter == 0 || filter == 4) && res.playlists.isNotEmpty()) {
            item { SectionTitle("Playlists", modifier = Modifier.padding(horizontal = 28.dp)) }
            item { CardRow(res.playlists, { it.id }) { _, p -> CoverCard(p.image, p.name, "Playlist") { app.open(Screen.PlaylistPage(p.id, p)) } } }
        }
        if (filter == 4 && res.playlists.isEmpty()) item { CenterMessage("Aucune playlist ne correspond.") }
    }
}

/** Ligne compacte (bloc « Titres » de la recherche). */
@Composable
private fun TrackRowCompact(app: AppState, t: com.ttroyal.mamusique.api.Track, onPlay: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).clickable(onClick = onPlay).hand().padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(t.thumbnail, Modifier.size(48.dp), radius = AppShapes.ArtworkSmall)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(t.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(t.artist, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(com.ttroyal.mamusique.ui.formatDuration(t.duration), style = MaterialTheme.typography.bodySmall)
    }
}

/** Lance les titres phares d'un artiste. */
fun kotlinx.coroutines.CoroutineScope.launchPlayArtist(app: AppState, id: String) = launch {
    runCatching { app.api.artist(id) }.onSuccess { p ->
        if (p.topTracks.isNotEmpty()) app.player.playQueue(p.topTracks, 0, p.artist.name) else app.toast("Aucun titre pour cet artiste")
    }.onFailure { app.toast("Impossible de charger l'artiste") }
}
