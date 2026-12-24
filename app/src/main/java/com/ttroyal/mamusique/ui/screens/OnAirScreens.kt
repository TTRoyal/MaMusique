package com.ttroyal.mamusique.ui.screens

import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.Directory
import com.ttroyal.mamusique.onair.Episode
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.PODCAST_GENRES
import com.ttroyal.mamusique.onair.Progress
import com.ttroyal.mamusique.onair.RADIO_GENRES
import com.ttroyal.mamusique.onair.Show
import com.ttroyal.mamusique.onair.Station
import com.ttroyal.mamusique.onair.niceDate
import com.ttroyal.mamusique.onair.started
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.player.PlayerUiState
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.FilterChip
import com.ttroyal.mamusique.ui.components.LoadState
import com.ttroyal.mamusique.ui.components.LocalTrackActions
import com.ttroyal.mamusique.ui.components.ScreenTitle
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import com.ttroyal.mamusique.ui.components.rememberArtworkColor
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import com.ttroyal.mamusique.ui.theme.Manrope
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

/* Pages Radios, Podcasts et page d'un podcast. Comme pc/src/ui/onair.rs. */

private fun minutes(secs: Double): String {
    val m = (secs / 60).roundToInt().coerceAtLeast(1)
    return if (m < 60) "$m min" else "%d h %02d".format(m / 60, m % 60)
}

/** Joue [tracks] dans l'ordre affiché, ou met en pause celui qui joue déjà. */
private fun PlayerConnection.playOnAir(tracks: List<Track>, index: Int, source: String) {
    if (state.value.current?.id == tracks[index].id) toggle() else playQueue(tracks, index, source = source)
}

@Composable
fun RadiosScreen(player: PlayerConnection) {
    var text by rememberSaveable { mutableStateOf("") }
    var genre by rememberSaveable { mutableIntStateOf(0) }
    val q = settled(text)
    val state by player.state.collectAsState()
    val mine by OnAir.stations.collectAsState()
    val kept = remember(mine) { mine.mapTo(HashSet()) { it.id } }
    val load = rememberLoad(if (q.isEmpty()) "radios:$genre" else "radios?${q.lowercase()}") {
        if (q.isEmpty()) Directory.stations(RADIO_GENRES[genre].second) else Directory.searchStations(q)
    }
    Column(Modifier.fillMaxSize()) {
        FinderHeader("Radios", "Chercher une radio…", text, { text = it }, RADIO_GENRES.map { it.first }, genre) { genre = it }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            if (q.isEmpty() && genre == 0 && mine.isNotEmpty()) {
                item(key = "mine") {
                    SectionTitle("Tes radios")
                    Shelf(mine, { it.id }) { i, s ->
                        ShelfCard(s.image, s.id, s.name, s.about, active = state.current?.id == s.track.id) {
                            player.playOnAir(mine.map { it.track }, i, "tes radios")
                        }
                    }
                }
            }
            item(key = "title") {
                SectionTitle(if (q.isNotEmpty()) "Résultats" else if (genre == 0) "Les plus écoutées en France" else "Radios ${RADIO_GENRES[genre].first.lowercase()}")
            }
            results(load) { list ->
                itemsIndexed(list, key = { _, s -> s.id }) { i, s ->
                    StationRow(s, state, s.id in kept) { player.playOnAir(list.map { it.track }, i, "les radios") }
                }
            }
        }
    }
}

@Composable
private fun StationRow(s: Station, state: PlayerUiState, kept: Boolean, onClick: () -> Unit) {
    val context = LocalContext.current
    val active = state.current?.id == s.track.id
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(start = 18.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PlayingArtwork(s.logo, s.track.id, 56.dp, active, state.isPlaying)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(s.name, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = if (active) AppColors.AccentText else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(s.about, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = {
            OnAir.keep(s, !kept)
            Toast.makeText(context, if (kept) "Retirée de tes radios" else "Ajoutée à tes radios", Toast.LENGTH_SHORT).show()
        }) {
            Icon(
                if (kept) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                if (kept) "Retirer de tes radios" else "Ajouter à tes radios",
                tint = if (kept) AppColors.Accent else AppColors.TextMuted,
                modifier = Modifier.size(22.dp),
            )
        }
    }
}

@Composable
fun PodcastsScreen(player: PlayerConnection, onShow: (Show) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    var genre by rememberSaveable { mutableIntStateOf(0) }
    val q = settled(text)
    val mine by OnAir.shows.collectAsState()
    val progress by OnAir.progress.collectAsState()
    val started = remember(progress) { progress.started() }
    // « Reprendre » doit connaître ce qui vient d'être écouté ailleurs.
    LaunchedEffect(Unit) { MaMusiqueApp.instance.sync.wake() }
    val load = rememberLoad(if (q.isEmpty()) "podcasts:$genre" else "podcasts?${q.lowercase()}") {
        if (q.isEmpty()) Directory.topShows(PODCAST_GENRES[genre].second) else Directory.searchShows(q)
    }
    Column(Modifier.fillMaxSize()) {
        FinderHeader("Podcasts", "Chercher un podcast…", text, { text = it }, PODCAST_GENRES.map { it.first }, genre) { genre = it }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            if (q.isEmpty() && genre == 0) {
                if (started.isNotEmpty()) item(key = "resume") {
                    SectionTitle("Reprendre")
                    Shelf(started, { it.track.id }) { _, p -> ResumeCard(p) { player.playOnAir(listOf(p.track), 0, p.track.artist) } }
                }
                if (mine.isNotEmpty()) item(key = "mine") {
                    SectionTitle("Tes podcasts")
                    Shelf(mine, { it.id }) { _, s -> ShelfCard(s.image, s.id, s.name, s.author) { onShow(s) } }
                }
            }
            item(key = "title") {
                SectionTitle(if (q.isNotEmpty()) "Résultats" else if (genre == 0) "Les plus écoutés en France" else "Les plus écoutés : ${PODCAST_GENRES[genre].first}")
            }
            results(load) { list ->
                items(list, key = { it.id }) { s ->
                    Row(
                        Modifier.fillMaxWidth().clickable { onShow(s) }.padding(horizontal = 18.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Artwork(s.image, 64.dp, radius = 12.dp, seed = s.id)
                        Column(Modifier.weight(1f).padding(start = 12.dp)) {
                            Text(s.name, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Text(s.author, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
    }
}

/** [preview] : ce qu'on sait déjà du podcast, montré pendant le chargement. */
@Composable
fun ShowScreen(id: String, preview: Show?, player: PlayerConnection, onBack: () -> Unit) {
    val load = rememberLoad("show:$id") { Directory.show(id) }
    val context = LocalContext.current
    val state by player.state.collectAsState()
    val shows by OnAir.shows.collectAsState()
    val progress by OnAir.progress.collectAsState()
    val page = load.data
    val show = page?.show ?: preview ?: Show(id, "Podcast")
    val followed = shows.any { it.id == id }
    val header by rememberArtworkColor(show.image)
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
        item(key = "header") {
            Column(
                Modifier.fillMaxWidth().background(header).statusBarsPadding().padding(bottom = 18.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                IconButton(onClick = onBack, modifier = Modifier.align(Alignment.Start).padding(start = 4.dp, top = 4.dp)) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text)
                }
                Artwork(show.image, 168.dp, seed = show.id)
                Text(show.name, fontSize = 22.sp, fontWeight = FontWeight.ExtraBold, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 14.dp))
                val count = page?.episodes?.size?.let { if (it > 1) "$it épisodes" else "$it épisode" }
                Text(
                    listOfNotNull(show.author.ifEmpty { null }, count).joinToString(" · "),
                    fontSize = 13.sp, color = AppColors.OnHeaderMuted, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 4.dp, bottom = 14.dp),
                )
                Box(
                    Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(if (followed) AppColors.SurfaceAlt else AppColors.Accent)
                        .clickable(role = Role.Button) {
                            OnAir.follow(show, !followed)
                            Toast.makeText(context, if (followed) "Podcast retiré" else "Podcast suivi", Toast.LENGTH_SHORT).show()
                        }
                        .padding(horizontal = 26.dp, vertical = 11.dp),
                ) { Text(if (followed) "Abonné" else "Suivre", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = if (followed) AppColors.Text else AppColors.OnAccent) }
            }
            Spacer(Modifier.height(10.dp))
        }
        when {
            page != null && page.episodes.isEmpty() -> item { EmptyText("Aucun épisode à écouter.") }
            page != null -> itemsIndexed(page.episodes, key = { _, e -> e.track.id }) { i, e ->
                EpisodeRow(e, state, progress[e.track.id]) { player.playOnAir(page.episodes.map { it.track }, i, show.name) }
            }
            load.error != null && !load.loading -> item { Failed(load.error, load.reload) }
            else -> items(6) { TrackRowSkeleton() }
        }
    }
}

@Composable
private fun EpisodeRow(e: Episode, state: PlayerUiState, at: Progress?, onClick: () -> Unit) {
    val t = e.track
    val active = state.current?.id == t.id
    val actions = LocalTrackActions.current
    Row(
        Modifier
            .fillMaxWidth()
            .combinedClickable(onClick = onClick, onLongClick = actions?.let { a -> { a.open(t, null) } })
            .padding(horizontal = 18.dp, vertical = 9.dp),
    ) {
        PlayingArtwork(t.thumbnail, t.id, 60.dp, active, state.isPlaying)
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Text(t.title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = if (active) AppColors.AccentText else AppColors.Text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (e.about.isNotEmpty()) Text(e.about, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
            val left = at?.let { if (it.done) "Écouté" else if (it.duration > it.position) "reste ${minutes(it.duration - it.position)}" else null }
            Text(
                listOfNotNull(niceDate(e.date).ifEmpty { null }, t.duration?.let(::minutes), left).joinToString(" · "),
                fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = AppColors.OnHeaderMuted, modifier = Modifier.padding(top = 4.dp),
            )
            if (at != null && !at.done) ProgressLine(at.fraction, Modifier.padding(top = 6.dp).fillMaxWidth())
        }
    }
}

/* ---------- Morceaux communs ---------- */

/** Le texte tapé, 400 ms après la dernière frappe ; vidé tout de suite. */
@Composable
private fun settled(text: String): String {
    val now = text.trim()
    var q by remember { mutableStateOf(now) }
    LaunchedEffect(now) {
        if (now.isNotEmpty()) delay(400)
        q = now
    }
    return if (now.isEmpty()) "" else q
}

@Composable
private fun FinderHeader(title: String, hint: String, text: String, onText: (String) -> Unit, genres: List<String>, genre: Int, onGenre: (Int) -> Unit) {
    Spacer(Modifier.height(20.dp))
    ScreenTitle(title)
    Spacer(Modifier.height(16.dp))
    Row(
        Modifier.padding(horizontal = 18.dp).fillMaxWidth().height(48.dp).clip(RoundedCornerShape(16.dp)).background(AppColors.Surface).padding(start = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Search, null, tint = AppColors.TextMuted, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(10.dp))
        BasicTextField(
            value = text,
            onValueChange = onText,
            singleLine = true,
            textStyle = TextStyle(fontFamily = Manrope, fontSize = 15.sp, color = AppColors.Text),
            cursorBrush = SolidColor(AppColors.Accent),
            modifier = Modifier.weight(1f),
            decorationBox = { inner ->
                if (text.isEmpty()) Text(hint, color = AppColors.TextMuted, fontSize = 15.sp)
                inner()
            },
        )
        if (text.isNotEmpty()) IconButton(onClick = { onText("") }) { Icon(Icons.Filled.Close, "Effacer", tint = AppColors.TextMuted) }
    }
    if (text.isBlank()) {
        Spacer(Modifier.height(14.dp))
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            genres.forEachIndexed { i, g -> FilterChip(g, i == genre) { onGenre(i) } }
        }
    }
    Spacer(Modifier.height(6.dp))
}

/** La liste chargée, ou l'attente, l'erreur, l'absence de résultat. */
private fun <T> LazyListScope.results(load: LoadState<List<T>>, content: LazyListScope.(List<T>) -> Unit) {
    val list = load.data
    when {
        !list.isNullOrEmpty() -> content(list)
        list != null -> item { EmptyText("Aucun résultat.") }
        load.error != null && !load.loading -> item { Failed(load.error, load.reload) }
        else -> items(8) { TrackRowSkeleton() }
    }
}

@Composable
private fun Failed(error: Throwable, onRetry: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(error.message ?: "Erreur", color = AppColors.TextMuted, textAlign = TextAlign.Center)
        Spacer(Modifier.height(14.dp))
        FilterChip("Réessayer", false, onRetry)
    }
}

@Composable
private fun <T> Shelf(list: List<T>, key: (T) -> String, card: @Composable (Int, T) -> Unit) {
    LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        itemsIndexed(list, key = { _, t -> key(t) }) { i, t -> card(i, t) }
    }
}

@Composable
private fun ShelfCard(image: String?, seed: String, title: String, sub: String, active: Boolean = false, onClick: () -> Unit) {
    Column(Modifier.width(124.dp).clip(RoundedCornerShape(AppShapes.Artwork)).clickable(onClick = onClick)) {
        Artwork(image, 124.dp, seed = seed)
        Text(title, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = if (active) AppColors.AccentText else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 8.dp))
        Text(sub, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(bottom = 4.dp))
    }
}

/** Épisode commencé : on reprend là où tu en étais. */
@Composable
private fun ResumeCard(p: Progress, onClick: () -> Unit) {
    Row(
        Modifier.width(280.dp).clip(RoundedCornerShape(AppShapes.Artwork)).background(AppColors.Surface).clickable(onClick = onClick).padding(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(p.track.thumbnail, 60.dp, radius = 12.dp, seed = p.track.id)
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Text(p.track.title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                if (p.duration > p.position) "Reste ${minutes(p.duration - p.position)}" else p.track.artist,
                fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            ProgressLine(p.fraction, Modifier.padding(top = 8.dp).fillMaxWidth())
        }
    }
}

@Composable
private fun ProgressLine(fraction: Float, modifier: Modifier) {
    Box(modifier.height(4.dp).clip(RoundedCornerShape(2.dp)).background(AppColors.ProgressTrack)) {
        Box(Modifier.fillMaxWidth(fraction).height(4.dp).background(AppColors.Accent))
    }
}

/** Image d'une ligne ; celle qui joue montre pause ou lecture. */
@Composable
private fun PlayingArtwork(image: String?, seed: String, size: Dp, active: Boolean, playing: Boolean) {
    Box(contentAlignment = Alignment.Center) {
        Artwork(image, size, radius = 12.dp, seed = seed)
        if (active) Box(Modifier.size(size).clip(RoundedCornerShape(12.dp)).background(Color.Black.copy(alpha = 0.5f)), contentAlignment = Alignment.Center) {
            Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Lecture", tint = AppColors.Text, modifier = Modifier.size(24.dp))
        }
    }
}
