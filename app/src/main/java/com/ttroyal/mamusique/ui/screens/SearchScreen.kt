package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.BuildConfig
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Found
import com.ttroyal.mamusique.api.HiddenPlaylists
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.RecentSearches
import com.ttroyal.mamusique.api.SearchExtras
import com.ttroyal.mamusique.api.SearchResults
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.playlists.playlistCover
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.ChipRow
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.ScreenTitle
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import com.ttroyal.mamusique.ui.components.titles
import com.ttroyal.mamusique.ui.components.trackMenu
import com.ttroyal.mamusique.ui.components.pagePadding
import com.ttroyal.mamusique.ui.components.LocalDock
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import com.ttroyal.mamusique.ui.theme.Manrope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** Le « meilleur résultat » mis en avant en haut de la recherche. */
private sealed interface Best {
    data class OfArtist(val a: com.ttroyal.mamusique.api.Artist) : Best
    data class OfAlbum(val a: com.ttroyal.mamusique.api.Album) : Best
    data class OfTrack(val index: Int) : Best
}

private fun bestResult(q: String, r: SearchResults): Best? {
    val needle = q.trim().lowercase()
    SearchExtras.bestArtist(q, r)?.let { return Best.OfArtist(it) }
    r.albums.firstOrNull { it.title.lowercase() == needle }?.let { return Best.OfAlbum(it) }
    if (r.tracks.isNotEmpty()) return Best.OfTrack(0)
    r.albums.firstOrNull()?.let { return Best.OfAlbum(it) }
    return null
}

@Composable
fun SearchScreen(
    api: SbApi,
    player: PlayerConnection,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
    onPlaylist: (String) -> Unit,
    onGenre: (String) -> Unit,
) {
    val state by player.state.collectAsState()
    var query by rememberSaveable { mutableStateOf("") }
    // Filtre : null = tout, 0 = Titres, 1 = Albums, 2 = Artistes
    var filter by rememberSaveable { mutableStateOf<Int?>(null) }
    var results by remember { mutableStateOf<SearchResults?>(PageCache.get("search:${query.trim().lowercase()}")) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var playlists by remember { mutableStateOf<List<Playlist>>(emptyList()) }
    val mine = rememberLoad("myPlaylists") { api.myPlaylists() }

    val recent by RecentSearches.list.collectAsState()
    LaunchedEffect(Unit) { withContext(Dispatchers.IO) { RecentSearches.load() } }
    // Un résultat ouvert ou lancé rejoint les recherches récentes.
    val open: (Found) -> Unit = { f ->
        RecentSearches.add(f)
        when (f) {
            is Found.OfArtist -> { Previews.artists[f.a.id] = f.a; onArtist(f.a.id) }
            is Found.OfAlbum -> { Previews.albums[f.a.id] = f.a; onAlbum(f.a.id) }
            is Found.OfPlaylist -> { Previews.playlists[f.p.id] = f.p; onPlaylist(f.p.id) }
            is Found.OfTrack -> player.playQueue(listOf(f.t), 0, source = f.t.title)
        }
    }
    val play: (List<Track>, Int) -> Unit = { tracks, i ->
        RecentSearches.add(Found.OfTrack(tracks[i]))
        player.playQueue(tracks, i, source = "Recherche « ${query.trim()} »", chosen = true)
    }

    // Playlists : les tiennes dont le nom correspond, plus celles que l'API trouve.
    LaunchedEffect(query, filter, mine.data) {
        val q = query.trim()
        if (q.length < 2) { playlists = emptyList(); return@LaunchedEffect }
        val local = mine.data.orEmpty().filter { SearchExtras.matches(it.name, q) }
        playlists = local
        if (filter != 3) return@LaunchedEffect
        val key = "searchPl:${q.lowercase()}"
        PageCache.get<List<Playlist>>(key)?.let { playlists = it; return@LaunchedEffect }
        delay(350)
        runCatching { api.searchPlaylists(q, mine.data.orEmpty()) }.onSuccess { PageCache.put(key, it); playlists = it }
    }

    // Recherche « debouncée » (limite de 40 req / 30 s) et mise en cache par texte.
    LaunchedEffect(query) {
        val q = query.trim()
        val key = "search:${q.lowercase()}"
        if (q.length < 2) {
            results = null; error = null; loading = false
            return@LaunchedEffect
        }
        PageCache.get<SearchResults>(key)?.let { results = it; error = null; return@LaunchedEffect }
        delay(350)
        loading = true
        try {
            val r = api.searchAll(q)
            PageCache.put(key, r)
            results = r
            error = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            error = e.message ?: "Erreur"
        } finally {
            loading = false
        }
    }

    Column(Modifier.fillMaxSize()) {
        Spacer(Modifier.height(20.dp))
        ScreenTitle("Recherche")
        Spacer(Modifier.height(16.dp))
        Row(
            Modifier
                .padding(horizontal = 18.dp)
                .fillMaxWidth()
                .height(48.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(AppColors.Surface)
                .padding(start = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Filled.Search, null, tint = AppColors.TextMuted, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(10.dp))
            BasicTextField(
                value = query,
                onValueChange = { query = it },
                singleLine = true,
                textStyle = TextStyle(fontFamily = Manrope, fontSize = 15.sp, color = AppColors.Text),
                cursorBrush = SolidColor(AppColors.Accent),
                modifier = Modifier.weight(1f),
                decorationBox = { inner ->
                    if (query.isEmpty()) Text("Titres, artistes, albums, playlists", color = AppColors.TextMuted, fontSize = 15.sp)
                    inner()
                },
            )
            when {
                loading -> CircularProgressIndicator(Modifier.padding(14.dp).size(18.dp), strokeWidth = 2.dp, color = AppColors.TextMuted)
                query.isNotEmpty() -> IconButton(onClick = { query = "" }) { Icon(Icons.Filled.Close, "Effacer", tint = AppColors.TextMuted) }
            }
        }
        Spacer(Modifier.height(14.dp))
        if (query.isNotEmpty()) {
            ChipRow(listOf("Titres", "Albums", "Artistes", "Playlists"), filter, { filter = it })
            Spacer(Modifier.height(6.dp))
        }

        val r = results
        when {
            query.trim().length < 2 -> SearchHome(
                player, recent.filter { it !is Found.OfPlaylist || it.p.id !in HiddenPlaylists.ids() },
                onOpen = open, onRemove = RecentSearches::remove, onClear = RecentSearches::clear, onGenre = onGenre,
            )
            error != null -> EmptyText(error!!)
            r == null && loading -> Column { repeat(6) { TrackRowSkeleton() } }
            r == null -> Unit // la recherche part dans un instant
            filter == 3 -> LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding(top = 8.dp)) {
                if (playlists.isEmpty()) item { EmptyText("Aucune de tes playlists ne porte ce nom.") }
                items(playlists, key = { "pl-" + it.id }) { p ->
                    ResultRow(playlistCover(p), p.name, listOfNotNull("Playlist", p.count?.let { titles(it) }).joinToString(" · ")) { open(Found.OfPlaylist(p)) }
                }
            }
            r.tracks.isEmpty() && r.artists.isEmpty() && r.albums.isEmpty() && playlists.isEmpty() -> Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = LocalDock.current),
            ) {
                EmptyText("Aucun résultat.")
                // Diagnostic (builds de debug) : la réponse brute de l'API.
                if (BuildConfig.DEBUG && r.raw != null) {
                    SelectionContainer {
                        Text(r.raw, color = AppColors.TextMuted, fontSize = 11.sp, fontFamily = FontFamily.Monospace, modifier = Modifier.padding(horizontal = 18.dp))
                    }
                }
            }
            else -> {
                val best = if (filter == null) bestResult(query, r) else null
                LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding(top = 8.dp)) {
                    if (best != null) item {
                        BestCard(best, r, onPlay = { i -> play(r.tracks, i) }, onOpen = open)
                    }
                    val all = filter == null
                    // « Tout » montre un aperçu de chaque type ; les filtres donnent la liste complète.
                    if ((all || filter == 2) && r.artists.isNotEmpty()) {
                        if (all) item { SectionTitle("Artistes") }
                        items(if (all) r.artists.take(3) else r.artists, key = { "ar-" + it.id }) { a ->
                            ResultRow(a.image, a.name, "Artiste", round = true) { open(Found.OfArtist(a)) }
                        }
                    }
                    if ((all || filter == 0) && r.tracks.isNotEmpty()) {
                        if (all) item { SectionTitle("Titres") }
                        itemsIndexed(if (all) r.tracks.take(6) else r.tracks) { i, t ->
                            TrackRow(t, onClick = { play(r.tracks, i) }, active = state.current?.id == t.id, subtitlePrefix = "Titre")
                        }
                    }
                    if ((all || filter == 1) && r.albums.isNotEmpty()) {
                        if (all) item { SectionTitle("Albums") }
                        items(if (all) r.albums.take(5) else r.albums, key = { "al-" + it.id }) { a ->
                            ResultRow(a.image, a.title, listOfNotNull("Album", a.artist).joinToString(" · ")) { open(Found.OfAlbum(a)) }
                        }
                    }
                    if (all && playlists.isNotEmpty()) {
                        item { SectionTitle("Tes playlists") }
                        items(playlists, key = { "pl-" + it.id }) { p ->
                            ResultRow(playlistCover(p), p.name, listOfNotNull("Playlist", p.count?.let { titles(it) }).joinToString(" · ")) { open(Found.OfPlaylist(p)) }
                        }
                    }
                    val none = when {
                        filter == 0 && r.tracks.isEmpty() -> "Aucun titre trouvé."
                        filter == 1 && r.albums.isEmpty() -> "Aucun album trouvé."
                        filter == 2 && r.artists.isEmpty() -> "Aucun artiste trouvé."
                        else -> null
                    }
                    if (none != null) item { EmptyText(none) }
                }
            }
        }
    }
}

@Composable
private fun ResultRow(image: String?, title: String, subtitle: String, round: Boolean = false, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(image, 48.dp, round = round, seed = title)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(subtitle, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun BestCard(best: Best, r: SearchResults, onPlay: (Int) -> Unit, onOpen: (Found) -> Unit) {
    val (image, title, subtitle, round) = when (best) {
        is Best.OfArtist -> Quad(best.a.image, best.a.name, "Artiste", true)
        is Best.OfAlbum -> Quad(best.a.image, best.a.title, listOfNotNull("Album", best.a.artist).joinToString(" · "), false)
        is Best.OfTrack -> r.tracks[best.index].let { Quad(it.thumbnail, it.title, "Titre · ${it.artist}", false) }
    }
    Row(
        Modifier
            .padding(horizontal = 18.dp, vertical = 8.dp)
            .fillMaxWidth()
            .clip(RoundedCornerShape(AppShapes.Card))
            .background(AppColors.Surface)
            .combinedClickable(onLongClick = trackMenu((best as? Best.OfTrack)?.let { r.tracks[it.index] })) {
                when (best) {
                    is Best.OfArtist -> onOpen(Found.OfArtist(best.a))
                    is Best.OfAlbum -> onOpen(Found.OfAlbum(best.a))
                    is Best.OfTrack -> onPlay(best.index)
                }
            }
            .padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(image, 84.dp, round = round, radius = if (round) null else AppShapes.Artwork)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text("MEILLEUR RÉSULTAT", fontSize = 11.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.8.sp, color = AppColors.AccentText)
            Text(title, fontSize = 20.sp, fontWeight = FontWeight.ExtraBold, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
            Text(subtitle, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
        }
    }
}

private data class Quad(val image: String?, val title: String, val subtitle: String, val round: Boolean)
