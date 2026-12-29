package com.ttroyal.mamusique.ui.screens

import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.AlbumPage
import com.ttroyal.mamusique.api.ApiQuota
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.Genre
import com.ttroyal.mamusique.api.Genres
import com.ttroyal.mamusique.api.HeardStyles
import com.ttroyal.mamusique.api.HomeRows
import com.ttroyal.mamusique.api.Release
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Song
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.Directory
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.Progress
import com.ttroyal.mamusique.onair.Show
import com.ttroyal.mamusique.onair.started
import com.ttroyal.mamusique.player.PlayHistory
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.reco.Listen
import com.ttroyal.mamusique.reco.SharedSettings
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.ProgressLine
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.supervisorScope
import kotlinx.coroutines.withContext
import java.time.LocalDate

/*
 * Les rangées de l'accueil « Reprendre », « Podcasts », « Nouveautés de tes artistes », « Tes styles » et « Le top du
 * moment ». Comme pc/src/ui/home_rows.rs et web/public/js/homerows-ui.js.
 */

/** Ce qui reste d'une ouverture de l'accueil à l'autre. */
object HomeRowsData {
    /** Le jour où elles ont été lues, et les sorties. */
    internal var news by mutableStateOf<Pair<Long, List<Release>>?>(null)
    internal var top by mutableStateOf<Pair<Long, List<Song>>?>(null)
    internal var started by mutableStateOf<StartedAlbum?>(null)

    /** Playlists écoutées, la dernière d'abord. */
    internal var heard by mutableStateOf(emptyList<String>())

    /** Titres du top déjà trouvés sur SB'Music. Un titre pas trouvé sera cherché de nouveau au prochain appui. */
    internal val found = mutableStateMapOf<Song, Track>()

    /** Place du titre du top qu'on cherche. */
    internal var busy by mutableStateOf<Int?>(null)

    /** Un titre touché se cherche même si on quitte l'accueil. */
    private val scope = MainScope()

    /** À la déconnexion. */
    fun forget() { news = null; started = null; heard = emptyList() }

    /** Lit le journal, et rend les écoutes. */
    internal suspend fun readHeard(): List<Listen> =
        withContext(Dispatchers.IO) { EventLog.read().listens }.also { heard = HomeRows.heardPlaylists(it) }

    /** Le top vient de Deezer : ce titre et les suivants sont cherchés sur SB'Music au moment de les jouer. */
    internal fun playTop(songs: List<Song>, i: Int, api: SbApi, player: PlayerConnection, onError: (String) -> Unit) {
        if (busy != null) return
        busy = i
        scope.launch {
            try {
                val list = supervisorScope {
                    val jobs = songs.drop(i).take(HomeRows.topCount(ApiQuota.shared.free())).mapIndexed { k, s ->
                        async { found[s] ?: api.findSong(s, urgent = k == 0)?.also { found[s] = it } }
                    }
                    // Seule l'erreur du titre touché compte.
                    listOf(jobs[0].await()) + jobs.drop(1).map { runCatching { it.await() }.getOrNull() }
                }
                if (list[0] == null) onError("SB’Music n’a pas « ${songs[i].title} ».")
                else player.playQueue(list.filterNotNull(), 0, source = "le top du moment")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                onError(e.message ?: "Impossible de lire ce titre")
            } finally {
                busy = null
            }
        }
    }
}

/** Un album commencé et la place du titre à jouer. */
internal class StartedAlbum(val title: String, val page: AlbumPage, val at: Int, val image: String?)

internal class HomeRowsState(val api: SbApi, val today: Long, val styles: List<Genre>) {
    var topOpen by mutableStateOf(false)
}

/** Lit ce qui manque une fois l'accueil affiché. [key] : l'accueil rechargé redemande ce qui n'a pas répondu. */
@Composable
internal fun rememberHomeRows(api: SbApi, player: PlayerConnection, favorites: List<Artist>, key: Any): HomeRowsState {
    val today = LocalDate.now().toEpochDay()
    // Rangés à l'ouverture de l'accueil, pas pendant qu'il est affiché.
    val state = remember(today) { HomeRowsState(api, today, Genres.byTaste(HeardStyles.names()).take(4)) }
    LaunchedEffect(Unit) { HeardStyles.ask(MaMusiqueApp.instance.server) }
    LaunchedEffect(today, key) {
        if (HomeRowsData.top?.first != today) launch { api.topSongs().let { if (it.isNotEmpty()) HomeRowsData.top = today to it } }
        if (HomeRowsData.news?.first != today) {
            val followed = try { api.followedArtists() } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
            val list = api.releases(HomeRows.artistsToWatch(followed.map { it.name }, favorites.map { it.name }), today)
            // Rien trouvé : Deezer n'a peut-être pas répondu, on redemandera.
            if (list.isNotEmpty()) HomeRowsData.news = today to list
        }
    }
    val version by PlayHistory.version.collectAsState()
    val player by player.state.collectAsState()
    LaunchedEffect(version, player.current?.id) {
        // Le titre d'avant est noté juste après le changement.
        delay(500)
        try { HomeRowsData.started = startedAlbum(api) } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }
    return state
}

private suspend fun startedAlbum(api: SbApi): StartedAlbum? {
    val last = HomeRows.lastOfAlbum(HomeRowsData.readHeard(), System.currentTimeMillis()) ?: return null
    val key = "album:${last.albumId}"
    val page = PageCache.get<AlbumPage>(key) ?: api.album(last.albumId!!).also { PageCache.put(key, it) }
    val at = HomeRows.nextIn(page.tracks, last.id)
    return if (at < 0) null else StartedAlbum(last.album?.takeIf { it.isNotBlank() } ?: page.album.title, page, at, page.album.image ?: last.thumbnail)
}

/* ---------- Reprendre ---------- */

private sealed interface Resume {
    class OfEpisode(val p: Progress) : Resume
    class OfAlbum(val a: StartedAlbum) : Resume
    class OfStation(val t: Track) : Resume
}

internal fun LazyListScope.resumeRow(rows: HomeRowsState, player: PlayerConnection) {
    item(key = "resume") {
        val progress by OnAir.progress.collectAsState()
        val stations by OnAir.stations.collectAsState()
        val st by player.state.collectAsState()
        val list = HomeRows.resumeOrder(
            remember(progress) { progress.started().map(Resume::OfEpisode) }, HomeRowsData.started?.let(Resume::OfAlbum), stations.map { Resume.OfStation(it.track) },
        )
        if (list.isNotEmpty()) Column {
            SectionTitle("Reprendre")
            LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(list) { x ->
                    when (x) {
                        is Resume.OfEpisode -> {
                            val t = x.p.track
                            val left = if (x.p.duration > x.p.position) "Reste ${minutes(x.p.duration - x.p.position)}" else t.artist
                            ResumeCard(t.thumbnail, t.id, t.title, left, st.isPlaying && st.current?.id == t.id, x.p.fraction) { player.playOnAir(listOf(t), 0, t.artist) }
                        }
                        is Resume.OfAlbum -> {
                            val source = "l’album ${x.a.title}"
                            val n = x.a.page.tracks.size
                            ResumeCard(x.a.image, x.a.page.album.id, x.a.title, "Titre ${x.a.at + 1} sur $n", st.isPlaying && st.source == source, x.a.at.toFloat() / n) {
                                player.playOrToggle(source) { player.playQueue(x.a.page.tracks, x.a.at, source = source) }
                            }
                        }
                        is Resume.OfStation -> ResumeCard(x.t.thumbnail, x.t.id, x.t.title, x.t.album?.ifEmpty { null } ?: "Radio", st.isPlaying && st.current?.id == x.t.id, null) {
                            player.playOnAir(listOf(x.t), 0, "tes radios")
                        }
                    }
                }
            }
        }
    }
}

/** [share] : part déjà écoutée, null pour une radio en direct. */
@Composable
private fun ResumeCard(image: String?, seed: String, title: String, sub: String, playing: Boolean, share: Float?, onClick: () -> Unit) {
    Row(
        Modifier.width(290.dp).heightIn(min = 88.dp).clip(RoundedCornerShape(AppShapes.Artwork)).background(AppColors.Surface)
            .clickable(role = Role.Button, onClickLabel = if (playing) "Mettre en pause" else "Reprendre", onClick = onClick).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(image, 64.dp, radius = 14.dp, seed = seed)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(sub, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (share != null) ProgressLine(share, Modifier.padding(top = 8.dp).fillMaxWidth())
            else Row(Modifier.padding(top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(7.dp).clip(CircleShape).background(AppColors.AccentText))
                Text("En direct", fontSize = 12.sp, fontWeight = FontWeight.ExtraBold, color = AppColors.AccentText, modifier = Modifier.padding(start = 6.dp))
            }
        }
        Box(Modifier.size(44.dp).clip(RoundedCornerShape(15.dp)).background(AppColors.Accent), contentAlignment = Alignment.Center) {
            Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, null, tint = AppColors.OnAccent, modifier = Modifier.size(24.dp))
        }
    }
}

/* ---------- Podcasts ---------- */

/** Ce que montre la rangée « Podcasts » ; vide si le réglage est éteint. */
@Composable
internal fun rememberHomeShows(): List<Show> {
    if (!SharedSettings.flag(SharedSettings.HOME_PODCASTS)) return emptyList()
    val mine by OnAir.shows.collectAsState()
    // La même liste que la page Podcasts.
    val top = rememberLoad("podcasts:0") { Directory.topShows(0) }.data.orEmpty()
    return remember(mine, top) { HomeRows.homeShows(mine, top) }
}

internal fun LazyListScope.podcastsRow(shows: List<Show>, onShow: (Show) -> Unit, onAll: () -> Unit) {
    if (shows.isEmpty()) return
    item(key = "podcasts") {
        SectionTitle("Podcasts", "Tout voir", onAll)
        LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items(shows, key = { it.id }) { s -> CoverCard(s.image, s.name, s.author, size = 120) { onShow(s) } }
        }
    }
}

/* ---------- Sorties, styles et top ---------- */

private const val TOP_FEW = 5

/** Ce qui suit « Récemment écoutés ». */
internal fun LazyListScope.discoverRows(rows: HomeRowsState, player: PlayerConnection, onAlbum: (String) -> Unit, onGenre: (String) -> Unit, onSearch: () -> Unit) {
    val news = HomeRowsData.news?.second.orEmpty()
    if (news.isNotEmpty()) item(key = "news") {
        SectionTitle("Nouveautés de tes artistes")
        LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items(news) { r ->
                val id = HomeRows.releaseId(r.artist, r.title)
                CoverCard(r.image, r.title, "${r.artist} · ${HomeRows.whenOut(r.day, rows.today)}") {
                    Previews.albums[id] = Album(id, r.title, r.artist, r.image)
                    onAlbum(id)
                }
            }
        }
    }
    item(key = "styles") {
        SectionTitle("Tes styles", "Tout voir", onSearch)
        rows.styles.chunked(2).forEach { GenrePair(it, player, onGenre) }
    }
    val top = HomeRowsData.top?.second.orEmpty()
    if (top.isEmpty()) return
    item(key = "top") {
        SectionTitle("Le top du moment", (if (rows.topOpen) "Voir moins" else "Tout voir").takeIf { top.size > TOP_FEW }) { rows.topOpen = !rows.topOpen }
    }
    itemsIndexed(if (rows.topOpen) top else top.take(TOP_FEW), key = { i, _ -> "top-$i" }) { i, s ->
        val context = LocalContext.current
        val st by player.state.collectAsState()
        val here = st.current != null && st.current?.id == HomeRowsData.found[s]?.id
        TopRow(i + 1, s, here, busy = HomeRowsData.busy == i) {
            if (here) player.toggle()
            else HomeRowsData.playTop(top, i, rows.api, player) { Toast.makeText(context, it, Toast.LENGTH_LONG).show() }
        }
    }
}

@Composable
private fun TopRow(place: Int, s: Song, here: Boolean, busy: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).padding(horizontal = 18.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "$place", fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, textAlign = TextAlign.Center, maxLines = 1,
            color = if (place <= 3) AppColors.AccentText else AppColors.TextMuted, modifier = Modifier.width(28.dp),
        )
        Spacer(Modifier.width(8.dp))
        Artwork(s.image, 44.dp, radius = 10.dp, seed = s.title)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(s.title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = if (here) AppColors.AccentText else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(s.artist, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (busy) CircularProgressIndicator(Modifier.size(20.dp), color = AppColors.Accent, strokeWidth = 2.dp)
    }
}
