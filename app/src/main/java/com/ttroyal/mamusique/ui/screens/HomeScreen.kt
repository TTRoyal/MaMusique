package com.ttroyal.mamusique.ui.screens

import androidx.compose.material.icons.filled.Pause
import androidx.compose.foundation.background
import android.widget.Toast
import androidx.compose.foundation.border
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
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.PlayArrow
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.launch
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.ui.components.CreatePlaylistDialog
import com.ttroyal.mamusique.ui.components.refreshPlaylists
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
import com.ttroyal.mamusique.player.PlaybackSettings
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.playlists.playlistCover
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.ChipRow
import com.ttroyal.mamusique.ui.components.EmptyText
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
import com.ttroyal.mamusique.reco.Mix
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

private class HomeData(
    val name: String?,
    val releases: List<Album>,
    val recent: List<Track>,
    val playlists: List<Playlist>,
    val topArtists: List<Artist>,
    val mix: Mix,
    val bilan: org.json.JSONObject?,
    val relatedTo: Artist?,
    val related: List<Artist>,
)

private fun greeting(): String = when (java.time.LocalTime.now().hour) {
    in 5..11 -> "Bonjour"
    in 12..17 -> "Bon après-midi"
    else -> "Bonsoir"
}

@Composable
fun HomeScreen(
    api: SbApi,
    player: PlayerConnection,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
    onPlaylist: (String) -> Unit,
    onLiked: () -> Unit,
    onRecent: () -> Unit,
    onMix: () -> Unit,
    onForYou: (String) -> Unit,
    onBilan: (String) -> Unit,
    onLogout: () -> Unit,
) {
    val state by player.state.collectAsState()
    val load = rememberLoad("home") {
        coroutineScope {
            val me = async { runCatching { api.me() }.getOrNull() }
            val releases = async { runCatching { api.newReleases() }.getOrDefault(emptyList()) }
            val recent = async { runCatching { api.recentlyPlayed() }.getOrDefault(emptyList()) }
            val playlists = async { runCatching { api.myPlaylists() }.getOrDefault(emptyList()) }
            val topArtists = async { runCatching { api.topArtists() }.getOrDefault(emptyList()) }
            val artists = topArtists.await()
            val mix = async { loadMix() }
            // L'accueil n'attend pas longtemps cette annonce.
            val bilan = async { kotlinx.coroutines.withTimeoutOrNull(4_000) { runCatching { Bilan.announced() }.getOrNull() } }
            // « Parce que tu écoutes X » : artistes proches de ton artiste n°1 (ou du dernier écouté).
            val seed = artists.firstOrNull() ?: recent.await().firstOrNull()?.let { t ->
                t.artistId?.let { Artist(it, t.artist) }
            }
            val related = async { seed?.let { s -> runCatching { api.relatedArtists(s.id) }.getOrDefault(emptyList()) }.orEmpty() }
            HomeData(me.await()?.name, releases.await(), recent.await(), playlists.await(), artists, mix.await(), bilan.await(), seed, related.await())
        }
    }
    val data = load.data
    when {
        data == null && load.loading -> return HomeSkeleton()
        load.error != null -> return ErrorView(load.error, load.reload)
        data == null -> return
    }
    val mix = data.mix.withoutDisliked()
    // Une fois l'accueil affiché : elles s'y ajoutent quand elles sont prêtes.
    val forYou = rememberLoad("week") { loadWeek() }.data.orEmpty()
    // Filtre : 0 = Tout, 1 = Musique, 2 = Playlists
    var filter by rememberSaveable { mutableStateOf(0) }
    var menu by remember { mutableStateOf(false) }
    var creating by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val received by com.ttroyal.mamusique.reco.SharedSettings.received.collectAsState()
    var transition by remember(received) { mutableStateOf(PlaybackSettings.transition(context)) }
    var transitionSec by remember(received) { mutableStateOf(PlaybackSettings.durationSec(context)) }
    var durationDialog by remember { mutableStateOf(false) }
    if (durationDialog) {
        var v by remember { mutableStateOf(transitionSec.toFloat()) }
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { durationDialog = false },
            containerColor = AppColors.Surface,
            title = { Text("Durée des transitions") },
            text = {
                androidx.compose.foundation.layout.Column {
                    Text("${v.toInt()} s", fontWeight = androidx.compose.ui.text.font.FontWeight.Bold, color = AppColors.Text)
                    androidx.compose.material3.Slider(
                        value = v,
                        onValueChange = { v = Math.round(it).toFloat() },
                        valueRange = PlaybackSettings.DURATION_RANGE.first.toFloat()..PlaybackSettings.DURATION_RANGE.last.toFloat(),
                        colors = androidx.compose.material3.SliderDefaults.colors(
                            thumbColor = AppColors.Accent,
                            activeTrackColor = AppColors.Accent,
                            inactiveTrackColor = AppColors.ProgressTrack,
                            activeTickColor = androidx.compose.ui.graphics.Color.Transparent,
                            inactiveTickColor = androidx.compose.ui.graphics.Color.Transparent,
                        ),
                    )
                    Text("En mode DJ, c'est la longueur des mix où les deux titres jouent ensemble.", color = AppColors.TextMuted, fontSize = 12.sp)
                }
            },
            confirmButton = {
                androidx.compose.material3.TextButton(onClick = {
                    PlaybackSettings.setDurationSec(v.toInt())
                    transitionSec = v.toInt()
                    durationDialog = false
                }) { Text("OK", color = AppColors.Accent) }
            },
            dismissButton = {
                androidx.compose.material3.TextButton(onClick = { durationDialog = false }) { Text("Annuler", color = AppColors.TextMuted) }
            },
        )
    }

    // Précharge les premiers albums des nouveautés : leur page s'ouvrira sans attendre.
    LaunchedEffect(data.releases) {
        data.releases.take(4).forEach { a -> PageCache.prefetch("album:${a.id}") { api.album(a.id) } }
    }

    val recentShown = withHistory(data.recent).take(12)
    val music = filter != 2
    val lists = filter != 1

    PullToRefreshBox(isRefreshing = load.loading, onRefresh = { PageCache.invalidate("mix"); load.reload() }, modifier = Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 16.dp, bottom = 24.dp)) {
            item {
                Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        greeting() + (data.name?.takeIf { it.isNotBlank() }?.let { " $it" } ?: ""),
                        style = MaterialTheme.typography.headlineMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Box(
                        Modifier.size(40.dp).clip(RoundedCornerShape(14.dp)).background(AppColors.Surface).clickable(onClick = onRecent),
                        contentAlignment = Alignment.Center,
                    ) { Icon(Icons.Filled.History, "Récemment écoutés", tint = AppColors.Text, modifier = Modifier.size(20.dp)) }
                    Spacer(Modifier.width(10.dp))
                    Box {
                        InitialAvatar(data.name ?: "?", size = 40.dp) { menu = true }
                        com.ttroyal.mamusique.ui.components.QuotaBadge(Modifier.matchParentSize())
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            DropdownMenuItem(
                                text = { Text("Soirée") },
                                onClick = { menu = false; com.ttroyal.mamusique.MaMusiqueApp.instance.party.screen.value = true },
                            )
                            DropdownMenuItem(
                                text = { Text("Transitions : " + PlaybackSettings.LABELS[transition]) },
                                onClick = { transition = PlaybackSettings.cycle(context); transitionSec = PlaybackSettings.durationSec(context) },
                            )
                            if (transition != PlaybackSettings.OFF) {
                                DropdownMenuItem(
                                    text = { Text("Durée des transitions : ${transitionSec} s") },
                                    onClick = { menu = false; durationDialog = true },
                                )
                            }
                            com.ttroyal.mamusique.ui.components.QuotaMenuItem()
                            val updater = com.ttroyal.mamusique.MaMusiqueApp.instance.updater
                            val channel by updater.channel.collectAsState()
                            DropdownMenuItem(
                                text = { Text("Mises à jour : " + channel.label) },
                                onClick = {
                                    val next = if (channel == com.ttroyal.mamusique.update.UpdateChannel.PROD) com.ttroyal.mamusique.update.UpdateChannel.DEV else com.ttroyal.mamusique.update.UpdateChannel.PROD
                                    updater.setChannel(next)
                                    android.widget.Toast.makeText(
                                        context,
                                        if (next == com.ttroyal.mamusique.update.UpdateChannel.DEV) "Canal Bêta : dernières nouveautés, parfois instables"
                                        else "Canal Prod : la prochaine version stable s'installera",
                                        android.widget.Toast.LENGTH_LONG,
                                    ).show()
                                },
                            )
                            val updateStatus by updater.status.collectAsState()
                            DropdownMenuItem(
                                text = {
                                    Column {
                                        Text("Chercher une mise à jour")
                                        Text("Build ${updater.currentBuild} · $updateStatus", color = AppColors.TextMuted, fontSize = 12.sp)
                                    }
                                },
                                onClick = { updater.checkNow() },
                            )
                            DropdownMenuItem(text = { Text("Se déconnecter") }, onClick = { menu = false; onLogout() })
                        }
                    }
                }
            }
            item {
                Spacer(Modifier.height(16.dp))
                ChipRow(listOf("Tout", "Musique", "Playlists"), filter, { filter = it ?: 0 }, allowNone = false)
            }
            item {
                ShortcutGrid(data.playlists, onLiked = onLiked, onRecent = onRecent, onPlaylist = { p ->
                    Previews.playlists[p.id] = p
                    onPlaylist(p.id)
                })
            }
            if (music || forYou.isNotEmpty()) {
                item { SectionTitle("Pour toi") }
                if (mix.tracks.isEmpty() && data.bilan == null && forYou.isEmpty()) item {
                    EmptyText("Écoute ou like quelques titres et tes recommandations apparaîtront ici." +
                        (mix.note?.let { "\n(Recommandations SB'Music indisponibles : $it)" } ?: ""))
                } else item {
                    val st by player.state.collectAsState()
                    val mixPlaying = st.source == "ton mix du jour" && st.queue.isNotEmpty() && st.isPlaying
                    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        if (music && mix.tracks.isNotEmpty()) item(key = "mix") {
                            MixCard(mix, onOpen = onMix, playing = mixPlaying) {
                                player.playOrToggle("ton mix du jour") { player.playQueue(mix.tracks, 0, source = "ton mix du jour") }
                            }
                        }
                        if (music && data.bilan != null) item(key = "bilan") {
                            val period = data.bilan.optString("period")
                            val prefs = remember { context.getSharedPreferences("home", android.content.Context.MODE_PRIVATE) }
                            BilanCard(data.bilan, isNew = prefs.getString("bilan_seen", null) != period) {
                                prefs.edit().putString("bilan_seen", period).apply()
                                onBilan(period)
                            }
                        }
                        items(forYou, key = { "w-" + it.id }) { w -> CoverCard(w.image, w.name, w.about, size = 152) { onForYou(w.id) } }
                    }
                }
            }
            if (music && recentShown.isNotEmpty()) {
                item { SectionTitle("Récemment écoutés", "Tout voir", onRecent) }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        itemsIndexed(recentShown, key = { i, t -> "${t.id}-$i" }) { i, t ->
                            CoverCard(t.thumbnail, t.title, t.artist, active = state.current?.id == t.id, size = 120) {
                                player.playQueue(recentShown, i, source = "tes écoutes récentes")
                            }
                        }
                    }
                }
            }
            if (music && data.topArtists.isNotEmpty()) {
                item { SectionTitle("Tes artistes préférés") }
                item { ArtistRow(data.topArtists, onArtist) }
            }
            if (lists) {
                item { SectionTitle("Tes playlists") }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        item { NewPlaylistCard { creating = true } }
                        items(data.playlists, key = { "p-" + it.id }) { p ->
                            CoverCard(playlistCover(p), p.name, p.count?.let { "$it titres" } ?: "Playlist", size = 120) {
                                Previews.playlists[p.id] = p
                                onPlaylist(p.id)
                            }
                        }
                    }
                }
            }
            if (music && data.related.isNotEmpty() && data.relatedTo != null) {
                item { SectionTitle("Parce que tu écoutes ${data.relatedTo.name}") }
                item { ArtistRow(data.related, onArtist) }
            }
            if (music && data.releases.isNotEmpty()) {
                item { SectionTitle("Nouveautés") }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(data.releases, key = { it.id }) { AlbumCard(it) { onAlbum(it.id) } }
                    }
                }
            }
            if (data.releases.isEmpty() && recentShown.isEmpty() && data.playlists.isEmpty() && mix.tracks.isEmpty()) {
                item { Text("Rien à afficher pour l'instant. Va voir l'onglet Recherche !", color = AppColors.TextMuted, modifier = Modifier.padding(18.dp)) }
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

/** Grille 2 colonnes de raccourcis : Titres likés, Récemment écoutés, puis tes playlists. */
@Composable
private fun ShortcutGrid(
    playlists: List<Playlist>,
    onLiked: () -> Unit,
    onRecent: () -> Unit,
    onPlaylist: (Playlist) -> Unit,
) {
    class Tile(val name: String, val image: String?, val icon: androidx.compose.ui.graphics.vector.ImageVector?, val seed: String? = null, val playlist: Playlist? = null, val onClick: () -> Unit)
    val tiles = buildList {
        add(Tile("Titres likés", null, Icons.Filled.Favorite, onClick = onLiked))
        add(Tile("Récemment écoutés", null, Icons.Filled.History, onClick = onRecent))
        playlists.take(8 - size).forEach { p -> add(Tile(p.name, p.image, null, p.id, p) { onPlaylist(p) }) }
    }
    Column(Modifier.padding(start = 18.dp, end = 18.dp, top = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        tiles.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { t ->
                    Row(
                        Modifier
                            .weight(1f)
                            .height(56.dp)
                            .clip(RoundedCornerShape(AppShapes.Chip))
                            .background(AppColors.Surface)
                            .clickable(onClick = t.onClick),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (t.icon != null) {
                            Box(Modifier.size(56.dp).background(if (t.icon == Icons.Filled.Favorite) AppColors.Liked else AppColors.SurfaceAlt), contentAlignment = Alignment.Center) {
                                Icon(t.icon, null, tint = AppColors.Text, modifier = Modifier.size(22.dp))
                            }
                        } else {
                            Artwork(t.playlist?.let { playlistCover(it) } ?: t.image, 56.dp, radius = 0.dp, seed = t.seed ?: t.name)
                        }
                        Spacer(Modifier.width(10.dp))
                        Text(t.name, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(end = 8.dp))
                    }
                }
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/** Le mix du jour dans « Pour toi », en carte large : trois pochettes en éventail, les artistes et un bouton Lire. */
@Composable
private fun MixCard(mix: Mix, onOpen: () -> Unit, playing: Boolean = false, onPlay: () -> Unit) {
    val covers = mix.tracks.mapNotNull { it.thumbnail }.distinct().take(3)
    val artists = mix.tracks.map { it.artist }.filter { it.isNotBlank() }.distinct().take(2)
    Column(Modifier.width(244.dp).clickable(onClick = onOpen)) {
        Box(Modifier.fillMaxWidth().height(152.dp).clip(RoundedCornerShape(AppShapes.Artwork)).background(AppColors.Header)) {
            Box(Modifier.align(Alignment.CenterStart).padding(start = 12.dp).size(112.dp)) {
                for (i in 2 downTo 0) {
                    val offset = (2 - i) * 12
                    Artwork(covers.getOrNull(i), 88.dp, modifier = Modifier.padding(start = (24 - offset).dp, top = offset.dp), radius = 14.dp)
                }
            }
            Column(Modifier.padding(start = 136.dp, end = 12.dp, top = 34.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                artists.forEach { Text(it, fontSize = 12.sp, color = AppColors.OnHeaderMuted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
            Box(
                Modifier.align(Alignment.BottomEnd).padding(10.dp).size(44.dp).clip(RoundedCornerShape(15.dp)).background(AppColors.Accent).clickable(onClick = onPlay),
                contentAlignment = Alignment.Center,
            ) { Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Lire le mix", tint = AppColors.OnAccent, modifier = Modifier.size(24.dp)) }
        }
        CardText("Ton mix du jour", "${mix.tracks.size} titres " + if (mix.fromApi) "recommandés pour toi" else "d’après tes écoutes")
    }
}

/** Titre et sous-titre sous l'image d'une carte de « Pour toi ». */
@Composable
internal fun CardText(title: String, subtitle: String) {
    Spacer(Modifier.height(6.dp))
    Text(title, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Text(subtitle, color = AppColors.TextMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun ArtistRow(artists: List<Artist>, onArtist: (String) -> Unit) {
    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        items(artists.filter { it.id.isNotEmpty() }, key = { "a-" + it.id }) { a ->
            CoverCard(a.image, a.name, null, size = 104, round = true) {
                Previews.artists[a.id] = a
                onArtist(a.id)
            }
        }
    }
}

@Composable
private fun NewPlaylistCard(onClick: () -> Unit) {
    Column(Modifier.width(120.dp).clickable(onClick = onClick)) {
        Box(
            Modifier.size(120.dp).clip(RoundedCornerShape(AppShapes.Artwork)).border(2.dp, AppColors.ProgressTrack, RoundedCornerShape(AppShapes.Artwork)),
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.Add, null, tint = AppColors.Accent, modifier = Modifier.size(32.dp)) }
        Spacer(Modifier.height(6.dp))
        Text("Nouvelle playlist", fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

@Composable
fun CoverCard(image: String?, title: String, subtitle: String?, active: Boolean = false, size: Int = 140, round: Boolean = false, onClick: () -> Unit) {
    Column(
        Modifier.width(size.dp).clickable(onClick = onClick),
        horizontalAlignment = if (round) Alignment.CenterHorizontally else Alignment.Start,
    ) {
        Artwork(image, size.dp, round = round, seed = title)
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
