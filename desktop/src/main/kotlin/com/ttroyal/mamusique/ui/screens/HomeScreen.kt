package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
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
import com.ttroyal.mamusique.ui.components.hand
import com.ttroyal.mamusique.ui.components.rememberLoad
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import java.time.LocalDate
import kotlin.random.Random

data class Mix(val tracks: List<Track>, val fromApi: Boolean)

/** « Ton mix du jour » : recommandations de l'API, sinon un mélange du jour de tes tops et écoutes. */
suspend fun loadMix(api: SbApi, topTracks: List<Track>? = null, topArtistIds: List<String>? = null, recent: List<Track>? = null): Mix = coroutineScope {
    val tt = async { topTracks ?: runCatching { api.topTracks() }.getOrDefault(emptyList()) }
    val ta = async { topArtistIds ?: runCatching { api.topArtists().map { it.id } }.getOrDefault(emptyList()) }
    val rc = async { recent ?: runCatching { api.recentlyPlayed() }.getOrDefault(emptyList()) }
    val seedTracks = tt.await().map { it.id }.ifEmpty { rc.await().map { it.id } }.distinct()
    val recs = runCatching { api.recommendations(seedTracks, ta.await()) }.getOrDefault(emptyList())
    if (recs.isNotEmpty()) Mix(recs, true) else {
        var pool = (tt.await() + rc.await()).filter { it.id.isNotEmpty() }.distinctBy { it.id }
        if (pool.size < 10) pool = (pool + runCatching { api.likedTracks() }.getOrDefault(emptyList())).filter { it.id.isNotEmpty() }.distinctBy { it.id }
        Mix(pool.shuffled(Random(LocalDate.now().toEpochDay())).take(30), false)
    }
}

private class HomeData(
    val releases: List<Album>,
    val recent: List<Track>,
    val topArtists: List<Artist>,
    val mix: Mix,
    val relatedTo: Artist?,
    val related: List<Artist>,
)

fun greeting(): String = when (java.time.LocalTime.now().hour) {
    in 5..11 -> "Bonjour"
    in 12..17 -> "Bon après-midi"
    else -> "Bonsoir"
}

@Composable
fun HomeScreen(app: AppState) {
    val api = app.api
    val load = rememberLoad("home", app.refreshTick) {
        coroutineScope {
            val releases = async { runCatching { api.newReleases() }.getOrDefault(emptyList()) }
            val recent = async { runCatching { api.recentlyPlayed() }.getOrDefault(emptyList()) }
            val topArtists = async { runCatching { api.topArtists() }.getOrDefault(emptyList()) }
            val topTracks = async { runCatching { api.topTracks() }.getOrDefault(emptyList()) }
            val artists = topArtists.await()
            val mix = async { loadMix(api, topTracks.await(), artists.map { it.id }, recent.await()) }
            val seed = artists.firstOrNull() ?: recent.await().firstOrNull()?.let { t -> t.artistId?.let { Artist(it, t.artist) } }
            val related = async { seed?.let { s -> runCatching { api.relatedArtists(s.id) }.getOrDefault(emptyList()) }.orEmpty() }
            HomeData(releases.await(), recent.await(), artists, mix.await(), seed, related.await())
        }
    }
    var filter by remember { mutableStateOf(0) }
    val data = load.data
    val player = app.player

    ScrollPage {
        item {
            Row(Modifier.fillMaxWidth().padding(start = 28.dp, end = 28.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    greeting() + (app.user?.name?.takeIf { it.isNotBlank() }?.let { " $it" } ?: ""),
                    style = MaterialTheme.typography.headlineLarge, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                Chips(listOf("Tout", "Musique", "Playlists"), filter, { filter = it })
            }
        }
        item { ShortcutGrid(app, data?.mix) }
        when {
            data == null && load.loading -> item { Loading() }
            data == null -> item { CenterMessage(load.error ?: "Rien à afficher", "Réessayer", load.reload) }
        }
        if (data == null) return@ScrollPage
        if (data.recent.isEmpty() && data.releases.isEmpty() && data.topArtists.isEmpty() && data.mix.tracks.isEmpty() && app.playlists.isEmpty()) {
            item { CenterMessage("Impossible de charger l'accueil. Vérifie ta connexion.", "Réessayer", load.reload) }
            return@ScrollPage
        }
        val music = filter != 2
        val lists = filter != 1
        if (music && data.mix.tracks.isNotEmpty()) item { MixCard(data.mix, onOpen = { app.open(Screen.Mix) }) { player.playQueue(data.mix.tracks, 0, "ton mix du jour") } }
        val recent = data.recent.distinctBy { it.id }.take(20)
        if (music && recent.isNotEmpty()) {
            item { SectionTitle("Récemment écoutés", "Tout voir", { app.open(Screen.Recent) }, Modifier.padding(horizontal = 28.dp)) }
            item {
                CardRow(recent, { it.id }) { i, t ->
                    CoverCard(t.thumbnail, t.title, t.artist, active = player.state.value.current?.id == t.id) { player.playQueue(recent, i, "tes écoutes récentes") }
                }
            }
        }
        if (lists && app.playlists.isNotEmpty()) {
            item { SectionTitle("Tes playlists", modifier = Modifier.padding(horizontal = 28.dp)) }
            item {
                CardRow(app.playlists, { it.id }) { _, p ->
                    CoverCard(p.image, p.name, p.count?.let { "$it titres" } ?: "Playlist") { app.open(Screen.PlaylistPage(p.id, p)) }
                }
            }
        }
        if (music && data.topArtists.isNotEmpty()) {
            item { SectionTitle("Tes artistes préférés", modifier = Modifier.padding(horizontal = 28.dp)) }
            item { CardRow(data.topArtists, { it.id }) { _, a -> CoverCard(a.image, a.name, "Artiste", round = true, width = 150.dp) { app.open(Screen.ArtistPage(a.id, a)) } } }
        }
        if (music && data.related.isNotEmpty() && data.relatedTo != null) {
            item { SectionTitle("Parce que tu écoutes ${data.relatedTo.name}", modifier = Modifier.padding(horizontal = 28.dp)) }
            item { CardRow(data.related, { it.id }) { _, a -> CoverCard(a.image, a.name, "Artiste", round = true, width = 150.dp) { app.open(Screen.ArtistPage(a.id, a)) } } }
        }
        if (music && data.releases.isNotEmpty()) {
            item { SectionTitle("Nouveautés", modifier = Modifier.padding(horizontal = 28.dp)) }
            item { CardRow(data.releases, { it.id }) { _, a -> CoverCard(a.image, a.title, a.artist) { app.open(Screen.AlbumPage(a.id, a)) } } }
        }
    }
}

@Composable
private fun ShortcutGrid(app: AppState, mix: Mix?) {
    data class S(val name: String, val image: String?, val icon: ImageVector?, val bg: Color, val onClick: () -> Unit)
    val items = buildList {
        add(S("Titres likés", null, Icons.Filled.Favorite, Color(0xFF3D78C2)) { app.open(Screen.Liked) })
        add(S("Récemment écoutés", null, Icons.Filled.History, AppColors.SurfaceAlt) { app.open(Screen.Recent) })
        if (mix != null && mix.tracks.isNotEmpty()) add(S("Ton mix du jour", null, Icons.Filled.MusicNote, AppColors.Accent.copy(alpha = 0.85f)) { app.open(Screen.Mix) })
        app.playlists.take(8 - size).forEach { p -> add(S(p.name, p.image, Icons.Filled.QueueMusic, AppColors.SurfaceAlt) { app.open(Screen.PlaylistPage(p.id, p)) }) }
    }
    Column(Modifier.padding(horizontal = 28.dp).padding(top = 22.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        items.chunked(4).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                row.forEach { s ->
                    Row(
                        Modifier.weight(1f).height(60.dp).clip(RoundedCornerShape(14.dp)).background(AppColors.Surface)
                            .clickable(onClick = s.onClick).hand(),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (s.image != null) Artwork(s.image, Modifier.size(60.dp), radius = 0.dp)
                        else Box(Modifier.size(60.dp).background(s.bg), contentAlignment = Alignment.Center) {
                            Icon(s.icon!!, null, tint = AppColors.Text, modifier = Modifier.size(22.dp))
                        }
                        Spacer(Modifier.width(12.dp))
                        Text(s.name, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(end = 10.dp))
                    }
                }
                repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
private fun MixCard(mix: Mix, onOpen: () -> Unit, onPlay: () -> Unit) {
    val covers = mix.tracks.mapNotNull { it.thumbnail }.distinct().take(3)
    Row(
        Modifier.padding(horizontal = 28.dp).padding(top = 22.dp).fillMaxWidth().clip(RoundedCornerShape(AppShapes.Card))
            .background(AppColors.Header).clickable(onClick = onOpen).hand().padding(horizontal = 28.dp, vertical = 22.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(width = 168.dp, height = 150.dp)) {
            listOf(Triple(36, 0, 2), Triple(18, 14, 1), Triple(0, 28, 0)).forEach { (x, y, i) ->
                Artwork(covers.getOrNull(i), Modifier.offset(x.dp, y.dp).size(120.dp))
            }
        }
        Spacer(Modifier.width(28.dp))
        Column(Modifier.weight(1f)) {
            Text("Pour toi", style = MaterialTheme.typography.labelMedium, color = AppColors.OnHeaderMuted)
            Text("Ton mix du jour", style = MaterialTheme.typography.headlineLarge)
            val artists = mix.tracks.map { it.artist }.filter { it.isNotBlank() }.distinct().take(3)
            Text(
                "${mix.tracks.size} titres d'après tes écoutes" + if (artists.isNotEmpty()) " · ${artists.joinToString(", ")} et plus" else "",
                style = MaterialTheme.typography.bodyMedium, color = AppColors.OnHeaderMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(16.dp))
        PlayButton(onPlay, size = 60.dp)
    }
}
