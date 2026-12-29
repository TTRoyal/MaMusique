package com.ttroyal.mamusique.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.outlined.Edit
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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import android.widget.Toast
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.TextButton
import androidx.compose.ui.platform.LocalContext
import com.ttroyal.mamusique.api.Normalize
import com.ttroyal.mamusique.ui.components.CreatePlaylistDialog
import com.ttroyal.mamusique.ui.components.refreshPlaylists
import androidx.compose.runtime.CompositionLocalProvider
import com.ttroyal.mamusique.ui.components.LocalPlaylistContext
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Dislikes
import com.ttroyal.mamusique.api.Genres
import com.ttroyal.mamusique.api.ReadyLists
import com.ttroyal.mamusique.api.ReadyOrder
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.PlayHistory
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.playlists.PlaylistColors
import com.ttroyal.mamusique.playlists.PlaylistEditor
import com.ttroyal.mamusique.playlists.PlaylistStyles
import com.ttroyal.mamusique.playlists.Transition
import com.ttroyal.mamusique.playlists.rememberPlaylistLook
import com.ttroyal.mamusique.reco.monday
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.LoadState
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.SkeletonBox
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import com.ttroyal.mamusique.ui.components.rememberArtworkColor
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.components.titles
import com.ttroyal.mamusique.ui.components.pagePadding
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.format.DateTimeFormatter

/** Ce que l'en-tête coloré affiche. */
private class HeaderInfo(
    val image: String?,
    val title: String?,
    val subtitle: String?,
    val round: Boolean = false,
    /** Toucher le sous-titre (ex. : nom de l'artiste d'un album). */
    val onSubtitle: (() -> Unit)? = null,
    val description: String? = null,
    /** Couleurs choisies pour la page ; sinon tirées de la pochette. */
    val header: Color? = null,
    val accent: Color? = null,
    /** Playlist jouée depuis cette page, et si « Lire » la mélange. */
    val playlist: String? = null,
    val shuffle: Boolean = false,
    val action: HeaderAction? = null,
    /** Lance la page autrement qu'avec ses titres ; true : dans le désordre. */
    val onPlay: ((Boolean) -> Unit)? = null,
    /** On cherche les titres à lancer. */
    val busy: Boolean = false,
)

/** Bouton avec un texte, à côté de « Aléatoire ». */
private class HeaderAction(val icon: ImageVector, val label: String, val enabled: Boolean = true, val onClick: () -> Unit)

@Composable
fun AlbumScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit, onArtist: (String) -> Unit) {
    val load = rememberLoad("album:$id") { api.album(id) }
    val preview = Previews.albums[id]
    val page = load.data
    val info = HeaderInfo(
        image = page?.album?.image ?: preview?.image,
        title = page?.let { Normalize.albumTitle(it.album.title, preview?.title, it.tracks) } ?: preview?.title,
        subtitle = listOfNotNull(page?.album?.artist ?: preview?.artist, page?.tracks?.size?.let { titles(it) }).joinToString(" · "),
        onSubtitle = run {
            val aid = page?.album?.artistId ?: preview?.artistId ?: page?.tracks?.firstNotNullOfOrNull { it.artistId }
            val aname = page?.album?.artist ?: preview?.artist
            val open = com.ttroyal.mamusique.ui.components.LocalOpenArtist.current
            when {
                aid != null -> { { onArtist(aid) } }
                !aname.isNullOrBlank() && open != null -> { { open(null, aname, page?.tracks?.firstOrNull()?.id) } }
                else -> null
            }
        },
    )

    // Aimer l'album = l'enregistrer dans la bibliothèque (/me/albums).
    val saved = rememberLoad("savedAlbums") { api.savedAlbums() }
    var liked by remember(id) { mutableStateOf<Boolean?>(null) }
    // Une sortie vue sur l'accueil n'a son vrai identifiant qu'une fois la page lue.
    val albumId = page?.album?.id
    LaunchedEffect(saved.data, albumId) { saved.data?.let { list -> if (liked == null && albumId != null) liked = list.any { it.id == albumId } } }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    CollectionPage(load, info, onBack,
        tracks = page?.tracks.orEmpty(),
        player = player,
        source = info.title?.let { "l’album $it" },
        liked = liked,
        onToggleLike = {
            val next = !(liked ?: false)
            liked = next
            scope.launch {
                runCatching { api.setAlbumSaved(albumId ?: id, next) }
                    .onSuccess { PageCache.refresh("savedAlbums", "library") }
                    .onFailure {
                        liked = !next
                        Toast.makeText(context, it.message ?: "Impossible d’enregistrer l’album", Toast.LENGTH_LONG).show()
                    }
            }
        },
    ) { p -> trackList(p.tracks, player, numbered = true, source = info.title?.let { "l’album $it" }) }
}

@Composable
fun PlaylistScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit) {
    val load = rememberLoad("playlist:$id") { api.playlist(id) }
    val preview = Previews.playlists[id]
    val page = load.data
    var renamed by remember(id) { mutableStateOf<String?>(null) }
    val styles by PlaylistStyles.all.collectAsState()
    val style = styles[id]
    val look = rememberPlaylistLook(id, page?.playlist?.image ?: preview?.image)
    val mine = rememberLoad("myPlaylists") { api.myPlaylists() }.data.orEmpty().any { it.id == id }
    val title = renamed ?: page?.playlist?.name ?: preview?.name
    val count = (page?.tracks?.size ?: preview?.count)?.let { titles(it) }
    val transition = when (style?.transition) {
        null -> null
        Transition.APP -> "transition de l’appli"
        Transition.DJ -> "transition DJ ${style.transitionSecs} s"
        Transition.FADE -> "fondu ${style.transitionSecs} s"
        Transition.OFF -> "sans transition"
    }
    val info = HeaderInfo(
        image = look.cover ?: page?.tracks?.firstOrNull()?.thumbnail,
        title = title,
        subtitle = listOfNotNull("Playlist".takeIf { style == null || count == null }, count, transition).joinToString(" · "),
        description = style?.description?.trim()?.ifEmpty { null },
        header = look.header,
        accent = look.accent,
        playlist = id,
        shuffle = style?.shuffle == true,
        action = if (mine && title != null) {
            HeaderAction(Icons.Outlined.Edit, "Personnaliser") { PlaylistEditor.open(id, title, page?.playlist?.image ?: preview?.image) { renamed = it } }
        } else null,
    )
    var open by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    fun toast(m: String) = Toast.makeText(context, m, Toast.LENGTH_LONG).show()

    CompositionLocalProvider(LocalPlaylistContext provides id) {
        CollectionPage(
            load, info, onBack, tracks = page?.tracks.orEmpty(), player = player, source = info.title?.let { "la playlist $it" },
            menu = {
                IconButton(onClick = { open = true }) { Icon(Icons.Filled.MoreVert, "Options de la playlist", tint = AppColors.Text) }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                    DropdownMenuItem(text = { Text("Renommer") }, onClick = { open = false; renaming = true })
                    DropdownMenuItem(text = { Text("Supprimer la playlist", color = AppColors.Danger) }, onClick = { open = false; deleting = true })
                }
            },
        ) { p ->
            if (p.tracks.isEmpty()) item { EmptyText("Playlist vide. Ajoute des titres avec le bouton ⋮ (ou un appui long) sur n’importe quel titre.") }
            else trackList(p.tracks, player, numbered = false, source = info.title?.let { "la playlist $it" }, info)
        }
    }

    if (renaming) {
        CreatePlaylistDialog(
            onDismiss = { renaming = false },
            title = "Renommer la playlist",
            confirm = "Renommer",
            initial = info.title.orEmpty(),
        ) { name ->
            renaming = false
            scope.launch {
                runCatching { api.renamePlaylist(id, name) }
                    .onSuccess { renamed = name; refreshPlaylists(id) }
                    .onFailure { toast(it.message ?: "Impossible de renommer") }
            }
        }
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            containerColor = AppColors.Surface,
            title = { Text("Supprimer « ${info.title ?: "cette playlist"} » ?", fontWeight = FontWeight.ExtraBold) },
            text = { Text("La playlist sera supprimée de ta bibliothèque.", color = AppColors.TextMuted) },
            confirmButton = {
                TextButton(onClick = {
                    deleting = false
                    scope.launch {
                        runCatching { api.deletePlaylist(id) }
                            .onSuccess { onServer ->
                                PlaylistStyles.forget(id, com.ttroyal.mamusique.MaMusiqueApp.instance.server)
                                refreshPlaylists(id)
                                toast(if (onServer) "Playlist supprimée" else "Playlist retirée de l'app (SB'Music ne permet pas encore de la supprimer)")
                                onBack()
                            }
                            .onFailure { toast(it.message ?: "Impossible de supprimer la playlist") }
                    }
                }) { Text("Supprimer", color = AppColors.Danger, fontWeight = FontWeight.Bold) }
            },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text("Annuler", color = AppColors.TextMuted) } },
        )
    }
}

/** L'historique à jour (ici et sur les autres appareils), puis ce que [loaded] a en plus. */
@Composable
internal fun withHistory(loaded: List<Track>): List<Track> {
    val version by PlayHistory.version.collectAsState()
    var history by remember { mutableStateOf(emptyList<Track>()) }
    LaunchedEffect(version) { history = PlayHistory.recent() }
    return remember(history, loaded) { (history + loaded).distinctBy { it.id } }
}

@Composable
fun RecentScreen(api: SbApi, player: PlayerConnection, onBack: () -> Unit) {
    val load = rememberLoad("recent") { api.recentlyPlayed() }
    val tracks = withHistory(load.data.orEmpty())
    val info = HeaderInfo(image = tracks.firstOrNull()?.thumbnail, title = "Récemment écoutés", subtitle = load.data?.let { titles(tracks.size) } ?: "Historique")
    CollectionPage(load, info, onBack, tracks = tracks, player = player, source = "tes écoutes récentes") {
        trackList(tracks, player, numbered = false, source = "tes écoutes récentes")
    }
}

@Composable
fun MixScreen(api: SbApi, player: PlayerConnection, onBack: () -> Unit) {
    val load = rememberLoad("mix") { loadMix() }
    val mix = load.data?.withoutDisliked()
    val tracks = mix?.tracks.orEmpty()
    val info = HeaderInfo(
        image = tracks.firstOrNull()?.thumbnail,
        title = "Ton mix du jour",
        subtitle = mix?.let { m -> "${titles(m.tracks.size)} · " + if (m.fromApi) "recommandés pour toi" else "tirés de tes écoutes" } ?: "Pour toi",
    )
    CollectionPage(load, info, onBack, tracks = tracks, player = player, source = "ton mix du jour") {
        trackList(tracks, player, numbered = false, source = "ton mix du jour")
    }
}

/** Une des playlists de la semaine. */
@Composable
fun ForYouScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit) {
    val load = rememberLoad("week") { loadWeek() }
    val w = load.data?.firstOrNull { it.id == id }
    val no by Dislikes.ids.collectAsState()
    val tracks = remember(w, no) { w?.tracks.orEmpty().filter { it.id !in no } }
    val color = w?.image?.takeIf { it.startsWith("drawn:") }?.let { PlaylistColors.parse(it.substringAfterLast(':')) }
    // « Mix Ninho (21/12) » : deux semaines enregistrées ne se confondent pas.
    val name = w?.let { "${it.name} (${LocalDate.ofEpochDay(monday()).format(DateTimeFormatter.ofPattern("dd/MM"))})" }
    val kept = rememberLoad("myPlaylists") { api.myPlaylists() }.data.orEmpty().any { it.name == name }
    var saving by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val info = HeaderInfo(
        image = w?.image,
        title = w?.name,
        subtitle = w?.let { "${titles(tracks.size)} · nouvelle sélection lundi" } ?: "Playlist pour toi",
        description = w?.about,
        header = color?.let { Color(PlaylistColors.header(it)) },
        action = if (name == null) null else HeaderAction(if (kept) Icons.Filled.Check else Icons.Filled.Add, if (kept) "Enregistrée" else "Enregistrer", enabled = !kept && !saving) {
            saving = true
            // Une copie dans tes playlists : elle reste quand la sélection change.
            scope.launch {
                runCatching {
                    val p = api.createPlaylist(name)
                    check(p.id.isNotEmpty()) { "SB’Music n’a pas créé la playlist" }
                    api.addToPlaylist(p.id, tracks.map { it.id })
                }.onSuccess { Toast.makeText(context, "Playlist « $name » créée", Toast.LENGTH_SHORT).show() }
                    .onFailure {
                        saving = false
                        Toast.makeText(context, it.message ?: "Impossible d’enregistrer la playlist", Toast.LENGTH_LONG).show()
                    }
                refreshPlaylists()
            }
        },
    )
    CollectionPage(load, info, onBack, tracks = tracks, player = player, source = w?.name) {
        if (w == null) item { EmptyText("Cette playlist n’est plus proposée.") }
        else trackList(tracks, player, numbered = false, source = w.name)
    }
}

/** Page d'un style : ses artistes du jour et leurs titres. */
@Composable
fun GenreScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit, onArtist: (String) -> Unit) {
    val g = Genres.ALL.firstOrNull { it.id == id } ?: return
    val load = rememberLoad("style:$id") { Genres.page(api, g) }
    val no by Dislikes.ids.collectAsState()
    val tracks = remember(load.data, no) { load.data?.tracks.orEmpty().filter { it.id !in no } }
    val info = HeaderInfo(
        image = g.cover,
        title = g.name,
        subtitle = listOfNotNull("Style", load.data?.let { "${titles(tracks.size)} · nouveau choix chaque jour" }).joinToString(" · "),
        header = PlaylistColors.parse(g.color)?.let { Color(PlaylistColors.header(it)) },
    )
    CollectionPage(load, info, onBack, tracks = tracks, player = player, source = g.name) { page ->
        item { SectionTitle("Artistes") }
        item {
            LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(page.artists, key = { it.id }) { a ->
                    CoverCard(a.image, a.name, null, size = 132, round = true) { Previews.artists[a.id] = a; onArtist(a.id) }
                }
            }
        }
        item { SectionTitle("Titres") }
        trackList(tracks, player, numbered = false, source = g.name)
    }
}

/** Une playlist toute prête : ses titres viennent de Deezer et sont cherchés sur SB'Music quand on les lance. */
@Composable
fun ReadyScreen(id: String, api: SbApi, player: PlayerConnection, onBack: () -> Unit) {
    val r = ReadyLists.find(id) ?: return
    val order = ReadyLists.orderOf(r)
    val day = remember { LocalDate.now().toEpochDay() }
    val load = rememberLoad("prete:$id:$day") { api.readySongs(r, day) }
    val context = LocalContext.current
    val songs = load.data
    val info = HeaderInfo(
        image = r.cover,
        title = r.name,
        subtitle = songs?.let {
            val sub = when (order) { ReadyOrder.TOP -> "mis à jour chaque jour"; ReadyOrder.KEEP -> "mis à jour par Deezer"; ReadyOrder.MIX -> "nouvel ordre chaque jour" }
            "${titles(it.size)} · $sub"
        } ?: "Playlist toute prête",
        description = r.about,
        header = PlaylistColors.parse(r.color)?.let { Color(PlaylistColors.header(it)) },
        onPlay = songs?.let { list ->
            { mixed ->
                HomeRowsData.play(r.name, if (mixed) list.shuffled() else list, null, api, player) { Toast.makeText(context, it, Toast.LENGTH_LONG).show() }
            }
        },
        busy = HomeRowsData.busy == r.name,
    )
    CollectionPage(load, info, onBack, tracks = emptyList(), player = player, source = r.name) { list ->
        item { Spacer(Modifier.height(6.dp)) }
        songRows(r.name, list, list.size, numbered = order == ReadyOrder.TOP, api, player)
    }
}

/** Toutes les playlists toutes prêtes, par famille. */
@Composable
fun ReadyListsScreen(onBack: () -> Unit, onReady: (String) -> Unit) {
    LazyColumn(Modifier.fillMaxSize().statusBarsPadding(), contentPadding = pagePadding()) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                BackButton(onBack)
                Text("Playlists toutes prêtes", fontSize = 22.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.padding(start = 4.dp, end = 18.dp))
            }
        }
        items(ReadyLists.GROUPS, key = { it.name }) { g ->
            SectionTitle(g.name)
            ReadyRow(g.lists, onReady)
        }
    }
}

@Composable
fun LikedScreen(api: SbApi, player: PlayerConnection, onBack: () -> Unit) {
    val load = rememberLoad("liked") { api.likedTracks() }
    val tracks = load.data.orEmpty()
    val info = HeaderInfo(image = tracks.firstOrNull()?.thumbnail, title = "Titres likés", subtitle = load.data?.let { "Playlist · ${titles(it.size)}" } ?: "Playlist")
    CollectionPage(load, info, onBack, tracks = tracks, player = player, source = "tes titres likés") { list ->
        trackList(list, player, numbered = false, source = "tes titres likés")
    }
}

/**
 * Page de détail : en-tête teinté par la pochette (titre, boutons Aimer / Aléatoire / Lire),
 * puis le contenu. Pendant le chargement, l'en-tête déjà connu + des lignes fantômes.
 */
@Composable
private fun <T> CollectionPage(
    load: LoadState<T>,
    info: HeaderInfo,
    onBack: () -> Unit,
    tracks: List<Track>,
    player: PlayerConnection,
    source: String?,
    liked: Boolean? = null,
    onToggleLike: (() -> Unit)? = null,
    menu: (@Composable () -> Unit)? = null,
    content: LazyListScope.(T) -> Unit,
) {
    val artworkColor by rememberArtworkColor(info.image?.takeIf { info.header == null })
    val chosen by animateColorAsState(info.header ?: artworkColor, tween(300), label = "header")
    val headerColor = if (info.header != null) chosen else artworkColor
    val data = load.data
    if (data == null && !load.loading && load.error != null) {
        Box(Modifier.fillMaxSize().statusBarsPadding()) {
            ErrorView(load.error, load.reload)
            BackButton(onBack)
        }
        return
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding(), userScrollEnabled = data != null) {
        item {
            Header(info, headerColor, onBack, tracks, player, source, liked, onToggleLike, menu)
        }
        if (data == null) {
            items(8) { TrackRowSkeleton() }
        } else {
            content(data)
        }
    }
}

@Composable
private fun BackButton(onBack: () -> Unit) {
    IconButton(onClick = onBack, modifier = Modifier.padding(start = 4.dp, top = 4.dp)) {
        Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text)
    }
}

@Composable
private fun Header(
    info: HeaderInfo,
    color: Color,
    onBack: () -> Unit,
    tracks: List<Track>,
    player: PlayerConnection,
    source: String?,
    liked: Boolean?,
    onToggleLike: (() -> Unit)?,
    menu: (@Composable () -> Unit)?,
) {
    Column(
        Modifier
            .fillMaxWidth()
            .background(color)
            .statusBarsPadding()
            .padding(bottom = 18.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.fillMaxWidth()) {
            BackButton(onBack)
            if (menu != null) Box(Modifier.align(Alignment.TopEnd).padding(end = 4.dp, top = 4.dp)) { menu() }
        }
        if (info.image != null || info.title != null) Artwork(info.image, 200.dp, round = info.round, seed = info.title)
        else SkeletonBox(Modifier.size(200.dp), radius = AppShapes.Artwork)
        Spacer(Modifier.height(14.dp))
        if (info.title != null) {
            Text(
                info.title,
                fontSize = 28.sp,
                fontWeight = FontWeight.ExtraBold,
                textAlign = TextAlign.Center,
                lineHeight = 32.sp,
                modifier = Modifier.padding(horizontal = 18.dp),
            )
        } else {
            SkeletonBox(Modifier.width(200.dp).height(30.dp))
        }
        info.subtitle?.takeIf { it.isNotBlank() }?.let {
            Text(
                it, fontSize = 13.sp, color = AppColors.OnHeaderMuted, textAlign = TextAlign.Center,
                fontWeight = if (info.onSubtitle != null) FontWeight.Bold else null,
                modifier = Modifier
                    .padding(top = 4.dp, start = 18.dp, end = 18.dp)
                    .then(if (info.onSubtitle != null) Modifier.clickable(onClick = info.onSubtitle) else Modifier),
            )
        }
        info.description?.let {
            Text(it, fontSize = 14.sp, lineHeight = 20.sp, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 6.dp, start = 24.dp, end = 24.dp))
        }
        Spacer(Modifier.height(14.dp))
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (liked != null && onToggleLike != null) {
                IconButton(onClick = onToggleLike) {
                    Icon(
                        if (liked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                        if (liked) "Retirer de la bibliothèque" else "Aimer",
                        tint = if (liked) AppColors.Accent else AppColors.OnHeaderMuted,
                    )
                }
            }
            val ready = tracks.isNotEmpty() || info.onPlay != null
            val start = info.onPlay ?: { mixed: Boolean -> if (tracks.isNotEmpty()) player.playQueue(tracks, 0, source = source, shuffle = mixed, playlist = info.playlist) }
            IconButton(onClick = { start(true) }, enabled = ready) {
                Icon(Icons.Filled.Shuffle, "Aléatoire", tint = AppColors.OnHeaderMuted)
            }
            info.action?.let { a ->
                Row(
                    Modifier
                        .padding(start = 4.dp)
                        .height(44.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(Color(0x5906090F))
                        .clickable(enabled = a.enabled, role = Role.Button, onClick = a.onClick)
                        .padding(horizontal = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(a.icon, null, tint = AppColors.Text, modifier = Modifier.size(18.dp))
                    Text(a.label, fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1)
                }
            }
            Spacer(Modifier.weight(1f))
            Box(
                Modifier
                    .padding(end = 10.dp)
                    .size(56.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .background(if (ready) info.accent ?: AppColors.Accent else AppColors.SurfaceAlt)
                    .clickable(enabled = ready, role = Role.Button) {
                        player.playOrToggle(source) { start(info.shuffle) }
                    },
                contentAlignment = Alignment.Center,
            ) {
                // Cette page est en cours de lecture : le bouton devient pause.
                val st by player.state.collectAsState()
                val playingHere = source != null && st.source == source && st.queue.isNotEmpty() && st.isPlaying
                if (info.busy) CircularProgressIndicator(Modifier.size(24.dp), color = AppColors.OnAccent, strokeWidth = 3.dp)
                else Icon(if (playingHere) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playingHere) "Pause" else "Lire", tint = AppColors.OnAccent, modifier = Modifier.size(28.dp))
            }
        }
    }
}

private fun LazyListScope.trackList(tracks: List<Track>, player: PlayerConnection, numbered: Boolean, source: String?, info: HeaderInfo? = null) {
    if (tracks.isEmpty()) {
        item { EmptyText("Aucun titre.") }
        return
    }
    item { Spacer(Modifier.height(6.dp)) }
    itemsIndexed(tracks) { i, t ->
        val state by player.state.collectAsState()
        TrackRow(
            t,
            onClick = { player.playQueue(tracks, i, source = source, playlist = info?.playlist, chosen = true) },
            active = state.current?.id == t.id,
            index = if (numbered) i + 1 else null,
            accent = info?.accent ?: AppColors.AccentText,
        )
    }
}
