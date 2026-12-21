package com.ttroyal.mamusique.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.ContextMenuArea
import androidx.compose.foundation.ContextMenuItem
import androidx.compose.foundation.LocalScrollbarStyle
import androidx.compose.foundation.VerticalScrollbar
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollbarAdapter
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.ChevronLeft
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Fullscreen
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.SystemUpdateAlt
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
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
import com.ttroyal.mamusique.BuildInfo
import com.ttroyal.mamusique.player.Repeat
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.Chips
import com.ttroyal.mamusique.ui.components.IconBtn
import com.ttroyal.mamusique.ui.components.InitialAvatar
import com.ttroyal.mamusique.ui.components.ThinScrollbar
import com.ttroyal.mamusique.ui.components.hand
import com.ttroyal.mamusique.ui.components.invalidatePage
import com.ttroyal.mamusique.ui.screens.AlbumScreen
import com.ttroyal.mamusique.ui.screens.ArtistScreen
import com.ttroyal.mamusique.ui.screens.HomeScreen
import com.ttroyal.mamusique.ui.screens.NameDialog
import com.ttroyal.mamusique.ui.screens.PlaylistScreen
import com.ttroyal.mamusique.ui.screens.SearchField
import com.ttroyal.mamusique.ui.screens.SearchScreen
import com.ttroyal.mamusique.ui.screens.TrackCollectionScreen
import com.ttroyal.mamusique.update.UpdateState
import kotlinx.coroutines.launch

/** Fenêtre principale : bibliothèque à gauche, page au centre, « En cours » à droite, lecteur en bas. */
@Composable
fun MainShell(app: AppState) {
    Box(Modifier.fillMaxSize().background(AppColors.Window)) {
        Column(Modifier.fillMaxSize().padding(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Sidebar(app, Modifier.width(280.dp).fillMaxHeight())
                Column(Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.Bg)) {
                    TopBar(app)
                    Box(Modifier.weight(1f)) {
                        when (val s = app.screen) {
                            Screen.Home -> HomeScreen(app)
                            Screen.Search -> SearchScreen(app)
                            Screen.Liked, Screen.Recent, Screen.Mix -> TrackCollectionScreen(app, s)
                            is Screen.AlbumPage -> AlbumScreen(app, s)
                            is Screen.ArtistPage -> ArtistScreen(app, s)
                            is Screen.PlaylistPage -> PlaylistScreen(app, s)
                        }
                    }
                }
                if (app.showQueue) NowPlayingPanel(app, Modifier.width(320.dp).fillMaxHeight())
            }
            PlayerBar(app)
        }
        AnimatedVisibility(app.fullPlayer, enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
            FullPlayer(app)
        }
        app.toast?.let { msg ->
            Box(Modifier.fillMaxSize().padding(bottom = 120.dp), contentAlignment = Alignment.BottomCenter) {
                Text(msg, style = MaterialTheme.typography.labelLarge, color = AppColors.OnAccent,
                    modifier = Modifier.clip(RoundedCornerShape(14.dp)).background(AppColors.Accent).padding(horizontal = 18.dp, vertical = 12.dp))
            }
        }
        if (app.showSettings) SettingsDialog(app)
    }
}

/* ---------- Barre du haut ---------- */

@Composable
private fun TopBar(app: AppState) {
    var menu by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(horizontal = 28.dp, vertical = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        IconBtn(Icons.Filled.ChevronLeft, "Retour", app::goBack, size = 36.dp, radius = 18.dp, enabled = app.canGoBack)
        Spacer(Modifier.width(8.dp))
        IconBtn(Icons.Filled.ChevronRight, "Avancer", app::goForward, size = 36.dp, radius = 18.dp, enabled = app.canGoForward)
        Spacer(Modifier.width(14.dp))
        SearchField(app, autoFocus = app.screen == Screen.Search, modifier = Modifier.weight(1f))
        Spacer(Modifier.weight(0.2f))
        Spacer(Modifier.width(12.dp))
        IconBtn(Icons.Filled.Refresh, "Actualiser", {
            invalidatePage("home"); app.refreshTick++; app.loadLibrary()
        }, size = 40.dp, radius = 20.dp)
        Spacer(Modifier.width(10.dp))
        Box {
            InitialAvatar(app.user?.name ?: "M", 40.dp) { menu = true }
            DropdownMenu(menu, { menu = false }, containerColor = AppColors.Surface) {
                app.user?.name?.let { DropdownMenuItem({ Text(it, color = AppColors.TextMuted) }, {}, enabled = false) }
                DropdownMenuItem({ Text("Réglages et mises à jour") }, { menu = false; app.showSettings = true })
                DropdownMenuItem({ Text("Se déconnecter") }, { menu = false; app.logout() })
            }
        }
    }
}

/* ---------- Bibliothèque (gauche) ---------- */

@Composable
private fun NavItem(icon: ImageVector, label: String, selected: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(if (selected) AppColors.SurfaceAlt else Color.Transparent)
            .clickable(onClick = onClick).hand().padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = if (selected) AppColors.Text else AppColors.TextMuted, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(14.dp))
        Text(label, style = MaterialTheme.typography.titleSmall, color = if (selected) AppColors.Text else AppColors.TextMuted)
    }
}

private data class LibItem(val title: String, val subtitle: String, val image: String?, val icon: ImageVector, val iconBg: Color?, val round: Boolean, val screen: Screen)

@Composable
private fun Sidebar(app: AppState, modifier: Modifier) {
    var tab by remember { mutableStateOf(0) }
    var creating by remember { mutableStateOf(false) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.Bg).padding(16.dp)) {
            Row(Modifier.padding(start = 8.dp, bottom = 14.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(32.dp).clip(RoundedCornerShape(10.dp)).background(AppColors.Accent), contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.MusicNote, null, tint = AppColors.OnAccent, modifier = Modifier.size(20.dp))
                }
                Spacer(Modifier.width(10.dp))
                Text("MaMusique", style = MaterialTheme.typography.titleLarge)
            }
            NavItem(Icons.Filled.Home, "Accueil", app.screen == Screen.Home) { app.open(Screen.Home) }
            NavItem(Icons.Filled.Search, "Recherche", app.screen == Screen.Search) { app.open(Screen.Search) }
        }
        Column(Modifier.weight(1f).fillMaxWidth().clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.Bg).padding(vertical = 16.dp)) {
            Row(Modifier.padding(start = 24.dp, end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.LibraryMusic, null, tint = AppColors.TextMuted, modifier = Modifier.size(22.dp))
                Spacer(Modifier.width(12.dp))
                Text("Bibliothèque", style = MaterialTheme.typography.titleSmall, color = AppColors.TextMuted, modifier = Modifier.weight(1f))
                IconBtn(Icons.Filled.Add, "Nouvelle playlist", { creating = true }, size = 32.dp, iconSize = 18.dp, radius = 10.dp)
            }
            Spacer(Modifier.height(12.dp))
            Chips(listOf("Playlists", "Albums", "Artistes"), tab, { tab = it }, Modifier.padding(horizontal = 16.dp))
            Spacer(Modifier.height(10.dp))
            val items = buildList {
                if (tab == 0) {
                    add(LibItem("Titres likés", "Playlist · ${app.likedIds.size} titres", null, Icons.Filled.Favorite, Color(0xFF3D78C2), false, Screen.Liked))
                    add(LibItem("Récemment écoutés", "Historique", null, Icons.Filled.History, AppColors.SurfaceAlt, false, Screen.Recent))
                    app.playlists.forEach { p -> add(LibItem(p.name, "Playlist" + (p.count?.let { " · $it titres" } ?: ""), p.image, Icons.AutoMirrored.Filled.QueueMusic, null, false, Screen.PlaylistPage(p.id, p))) }
                }
                if (tab == 1) app.savedAlbums.forEach { a -> add(LibItem(a.title, "Album" + (a.artist?.let { " · $it" } ?: ""), a.image, Icons.Filled.Album, null, false, Screen.AlbumPage(a.id, a))) }
                if (tab == 2) app.followedArtists.forEach { a -> add(LibItem(a.name, "Artiste", a.image, Icons.Filled.Person, null, true, Screen.ArtistPage(a.id, a))) }
            }
            val listState = rememberLazyListState()
            Box(Modifier.weight(1f)) {
                LazyColumn(Modifier.fillMaxSize().padding(horizontal = 8.dp), state = listState) {
                    items(items.size) { i ->
                        val li = items[i]
                        val cur = app.screen
                        val sel = cur == li.screen || (li.screen is Screen.PlaylistPage && cur is Screen.PlaylistPage && cur.id == li.screen.id)
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(if (sel) AppColors.Surface else Color.Transparent)
                                .clickable { app.open(li.screen) }.hand().padding(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (li.iconBg != null) {
                                Box(Modifier.size(46.dp).clip(RoundedCornerShape(12.dp)).background(li.iconBg), contentAlignment = Alignment.Center) {
                                    Icon(li.icon, null, tint = AppColors.Text, modifier = Modifier.size(20.dp))
                                }
                            } else Artwork(li.image, Modifier.size(46.dp), radius = 12.dp, round = li.round, placeholder = li.icon)
                            Spacer(Modifier.width(12.dp))
                            Column(Modifier.weight(1f)) {
                                Text(li.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(li.subtitle, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                    if (items.isEmpty()) item {
                        Text(
                            if (tab == 1) "Aucun album enregistré." else "Aucun artiste suivi.",
                            style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(16.dp),
                        )
                    }
                }
                androidx.compose.runtime.CompositionLocalProvider(LocalScrollbarStyle provides ThinScrollbar) {
                    VerticalScrollbar(rememberScrollbarAdapter(listState), Modifier.align(Alignment.CenterEnd).fillMaxHeight().padding(3.dp))
                }
            }
            UpdateBanner(app)
        }
    }
    if (creating) NameDialog("Nouvelle playlist", "", onDismiss = { creating = false }) { name ->
        creating = false
        app.createPlaylist(name) { p -> app.open(Screen.PlaylistPage(p.id, p)) }
    }
}

@Composable
private fun UpdateBanner(app: AppState) {
    val st by app.updater.state.collectAsState()
    when (val s = st) {
        is UpdateState.Downloading -> Column(Modifier.padding(horizontal = 16.dp).padding(top = 8.dp)) {
            Text("Téléchargement de la mise à jour…", style = MaterialTheme.typography.bodySmall)
            Spacer(Modifier.height(6.dp))
            LinearProgressIndicator({ s.progress }, Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)), color = AppColors.Accent, trackColor = AppColors.SurfaceAlt)
        }
        is UpdateState.Ready -> Row(
            Modifier.padding(horizontal = 12.dp).padding(top = 8.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(AppColors.Header)
                .clickable { if (app.updater.installOnExit(relaunch = true)) { app.player.shutdown(); kotlin.system.exitProcess(0) } }.hand()
                .padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Filled.SystemUpdateAlt, null, tint = AppColors.Accent, modifier = Modifier.size(22.dp))
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text("Mise à jour prête", style = MaterialTheme.typography.titleSmall)
                Text("Clique pour redémarrer (sinon à la fermeture)", style = MaterialTheme.typography.bodySmall, color = AppColors.OnHeaderMuted)
            }
        }
        else -> {}
    }
}

/* ---------- En cours + file d'attente (droite) ---------- */

@Composable
private fun NowPlayingPanel(app: AppState, modifier: Modifier) {
    val st by app.player.state.collectAsState()
    val cur = st.current
    val listState = rememberLazyListState()
    Box(modifier.clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.Bg)) {
        LazyColumn(Modifier.fillMaxSize().padding(20.dp), state = listState, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("En cours", style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                    IconBtn(Icons.Filled.Close, "Fermer le panneau", { app.showQueue = false }, size = 32.dp, iconSize = 16.dp, radius = 10.dp, tint = AppColors.TextMuted)
                }
                Spacer(Modifier.height(14.dp))
            }
            if (cur == null) {
                item { Text("Lance un titre pour le voir ici.", style = MaterialTheme.typography.bodySmall) }
                return@LazyColumn
            }
            item {
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.Header).padding(16.dp)) {
                    Artwork(cur.thumbnail?.let { com.ttroyal.mamusique.api.ImageUrl.hiRes(it) } ?: cur.thumbnail, Modifier.fillMaxWidth().aspectRatio(1f))
                    Spacer(Modifier.height(14.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(cur.title, style = MaterialTheme.typography.titleLarge, maxLines = 2, overflow = TextOverflow.Ellipsis,
                                modifier = if (cur.albumId != null) Modifier.clickable { app.open(Screen.AlbumPage(cur.albumId)) }.hand() else Modifier)
                            Text(cur.artist, style = MaterialTheme.typography.bodyMedium, color = AppColors.OnHeaderMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                                modifier = if (cur.artistId != null) Modifier.clickable { app.open(Screen.ArtistPage(cur.artistId)) }.hand() else Modifier)
                        }
                        val liked = app.isLiked(cur)
                        IconBtn(if (liked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder, if (liked) "Retirer des titres likés" else "Ajouter aux titres likés",
                            { app.toggleLike(cur) }, bg = AppColors.PlayerBar, tint = AppColors.Accent)
                    }
                }
                Spacer(Modifier.height(18.dp))
                Row(verticalAlignment = Alignment.Bottom) {
                    Text("File d'attente", style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
                    Text("${st.upNext.size} titres", style = MaterialTheme.typography.bodySmall)
                }
                Spacer(Modifier.height(8.dp))
            }
            val up = st.upNext
            if (up.isEmpty()) item { Text("Rien à suivre.", style = MaterialTheme.typography.bodySmall) }
            items(minOf(up.size, 100)) { i ->
                val t = up[i]
                val hover = remember { MutableInteractionSource() }
                val hovered by hover.collectIsHoveredAsState()
                ContextMenuArea(items = { listOf(ContextMenuItem("Retirer de la file") { app.player.removeUpNext(i) }) }) {
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(if (hovered) AppColors.Surface else Color.Transparent)
                            .hoverable(hover).clickable { app.player.jumpToUpNext(i) }.hand().padding(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Artwork(t.thumbnail, Modifier.size(42.dp), radius = 10.dp)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(t.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(t.artist, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        if (hovered) Icon(Icons.Filled.Close, "Retirer", tint = AppColors.TextMuted, modifier = Modifier.size(18.dp).clickable { app.player.removeUpNext(i) }.hand())
                        else Text(formatDuration(t.duration), style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        }
        androidx.compose.runtime.CompositionLocalProvider(LocalScrollbarStyle provides ThinScrollbar) {
            VerticalScrollbar(rememberScrollbarAdapter(listState), Modifier.align(Alignment.CenterEnd).fillMaxHeight().padding(3.dp))
        }
    }
}

/* ---------- Lecteur (bas) ---------- */

@Composable
private fun ProgressSlider(app: AppState, modifier: Modifier, light: Boolean = false) {
    val st by app.player.state.collectAsState()
    var dragging by remember { mutableStateOf<Float?>(null) }
    val dur = st.durationMs.coerceAtLeast(1)
    val frac = dragging ?: (st.positionMs.toFloat() / dur).coerceIn(0f, 1f)
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Text(formatMs(if (dragging != null) (frac * dur).toLong() else st.positionMs), style = MaterialTheme.typography.labelSmall, color = AppColors.PlayerBarMuted, modifier = Modifier.width(44.dp))
        Slider(
            value = frac,
            onValueChange = { dragging = it },
            onValueChangeFinished = { dragging?.let { app.player.seek((it * dur).toLong()) }; dragging = null },
            modifier = Modifier.weight(1f).height(24.dp),
            colors = SliderDefaults.colors(
                thumbColor = AppColors.Text,
                activeTrackColor = if (light) AppColors.Accent else AppColors.Text,
                inactiveTrackColor = AppColors.ProgressTrack,
            ),
        )
        Text(formatMs(st.durationMs), style = MaterialTheme.typography.labelSmall, color = AppColors.PlayerBarMuted, modifier = Modifier.width(44.dp).padding(start = 8.dp))
    }
}

@Composable
private fun Controls(app: AppState, big: Boolean) {
    val st by app.player.state.collectAsState()
    val small = if (big) 52.dp else 36.dp
    val main = if (big) 84.dp else 48.dp
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(if (big) 22.dp else 12.dp)) {
        IconBtn(Icons.Filled.Shuffle, "Aléatoire", app.player::toggleShuffle, size = small, iconSize = if (big) 24.dp else 18.dp,
            bg = if (big && st.shuffle) AppColors.Accent else if (big) AppColors.PlayerBar else Color.Transparent,
            tint = if (st.shuffle) (if (big) AppColors.OnAccent else AppColors.Accent) else AppColors.PlayerBarMuted)
        IconBtn(Icons.Filled.SkipPrevious, "Titre précédent", app.player::previous, size = small, iconSize = if (big) 32.dp else 22.dp, bg = Color.Transparent)
        Box(Modifier.size(main).clip(RoundedCornerShape(main * 0.33f)).background(AppColors.Accent).clickable(onClick = app.player::toggle).hand(), contentAlignment = Alignment.Center) {
            if (st.isBuffering) CircularProgressIndicator(color = AppColors.OnAccent, strokeWidth = 2.5.dp, modifier = Modifier.size(main * 0.4f))
            else Icon(if (st.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (st.isPlaying) "Pause" else "Lecture", tint = AppColors.OnAccent, modifier = Modifier.size(main * 0.48f))
        }
        IconBtn(Icons.Filled.SkipNext, "Titre suivant", app.player::next, size = small, iconSize = if (big) 32.dp else 22.dp, bg = Color.Transparent)
        IconBtn(if (st.repeat == Repeat.ONE) Icons.Filled.RepeatOne else Icons.Filled.Repeat,
            when (st.repeat) { Repeat.OFF -> "Répéter"; Repeat.ALL -> "Répéter : tout"; Repeat.ONE -> "Répéter : ce titre" },
            app.player::cycleRepeat, size = small, iconSize = if (big) 24.dp else 18.dp,
            bg = if (big && st.repeat != Repeat.OFF) AppColors.Accent else if (big) AppColors.PlayerBar else Color.Transparent,
            tint = if (st.repeat != Repeat.OFF) (if (big) AppColors.OnAccent else AppColors.Accent) else AppColors.PlayerBarMuted)
    }
}

@Composable
private fun PlayerBar(app: AppState) {
    val st by app.player.state.collectAsState()
    val cur = st.current
    Row(
        Modifier.fillMaxWidth().height(88.dp).clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.PlayerBar).padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
            if (cur != null) {
                Artwork(cur.thumbnail, Modifier.size(56.dp).clickable { app.fullPlayer = true }.hand(), radius = 14.dp)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f, fill = false)) {
                    Text(cur.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(cur.artist, style = MaterialTheme.typography.bodySmall, color = AppColors.PlayerBarMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Spacer(Modifier.width(10.dp))
                val liked = app.isLiked(cur)
                Icon(if (liked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder, if (liked) "Retirer des titres likés" else "Ajouter aux titres likés",
                    tint = if (liked) AppColors.Accent else AppColors.PlayerBarMuted, modifier = Modifier.size(20.dp).clickable { app.toggleLike(cur) }.hand())
            }
        }
        Column(Modifier.weight(1.4f), horizontalAlignment = Alignment.CenterHorizontally) {
            Controls(app, big = false)
            ProgressSlider(app, Modifier.widthIn(max = 600.dp).fillMaxWidth())
            st.error?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = AppColors.Danger, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        Row(Modifier.weight(1f), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
            IconBtn(Icons.AutoMirrored.Filled.QueueMusic, "File d'attente", { app.showQueue = !app.showQueue }, size = 36.dp, iconSize = 20.dp,
                bg = Color.Transparent, tint = if (app.showQueue) AppColors.Accent else AppColors.Text)
            IconBtn(Icons.Filled.Fullscreen, "Lecteur plein écran", { app.fullPlayer = true }, size = 36.dp, iconSize = 22.dp, bg = Color.Transparent)
            Volume(app)
        }
    }
}

@Composable
private fun Volume(app: AppState) {
    val st by app.player.state.collectAsState()
    var before by remember { mutableStateOf(0.8f) }
    IconBtn(if (st.volume == 0f) Icons.AutoMirrored.Filled.VolumeOff else Icons.AutoMirrored.Filled.VolumeUp, "Couper le son", {
        if (st.volume > 0f) { before = st.volume; app.player.setVolume(0f) } else app.player.setVolume(before.coerceAtLeast(0.1f))
    }, size = 36.dp, iconSize = 20.dp, bg = Color.Transparent)
    Slider(
        st.volume, app.player::setVolume, Modifier.width(120.dp).height(24.dp),
        colors = SliderDefaults.colors(thumbColor = AppColors.Text, activeTrackColor = AppColors.Text, inactiveTrackColor = AppColors.ProgressTrack),
    )
}

/* ---------- Lecteur plein écran ---------- */

@Composable
private fun FullPlayer(app: AppState) {
    val st by app.player.state.collectAsState()
    val cur = st.current
    Box(Modifier.fillMaxSize().background(AppColors.Header).clickable(enabled = false) {}.padding(horizontal = 40.dp, vertical = 24.dp)) {
        Column(Modifier.fillMaxSize()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconBtn(Icons.Filled.KeyboardArrowDown, "Réduire le lecteur", { app.fullPlayer = false }, size = 44.dp, radius = 16.dp, bg = AppColors.PlayerBar)
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                    if (st.source != null) {
                        Text("Lecture depuis", style = MaterialTheme.typography.labelSmall, color = AppColors.OnHeaderMuted)
                        Text(st.source!!.replaceFirstChar { it.uppercase() }, style = MaterialTheme.typography.titleSmall)
                    }
                }
                Spacer(Modifier.width(44.dp))
            }
            if (cur == null) return@Column
            Row(Modifier.weight(1f).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(48.dp)) {
                Artwork(com.ttroyal.mamusique.api.ImageUrl.hiRes(cur.thumbnail) ?: cur.thumbnail, Modifier.weight(1f).widthIn(max = 520.dp).aspectRatio(1f), radius = 24.dp)
                Column(Modifier.weight(1.1f), verticalArrangement = Arrangement.spacedBy(28.dp)) {
                    Row(verticalAlignment = Alignment.Bottom) {
                        Column(Modifier.weight(1f)) {
                            Text(cur.title, style = MaterialTheme.typography.displayLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Spacer(Modifier.height(8.dp))
                            Text(cur.artist, style = MaterialTheme.typography.titleLarge, color = AppColors.OnHeaderMuted)
                        }
                        val liked = app.isLiked(cur)
                        IconBtn(if (liked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder, if (liked) "Retirer des titres likés" else "Ajouter aux titres likés",
                            { app.toggleLike(cur) }, size = 52.dp, iconSize = 24.dp, radius = 18.dp, bg = AppColors.PlayerBar, tint = AppColors.Accent)
                    }
                    ProgressSlider(app, Modifier.fillMaxWidth(), light = true)
                    Controls(app, big = true)
                    val up = st.upNext.take(4)
                    if (up.isNotEmpty()) Column(Modifier.widthIn(max = 560.dp).clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.Bg).padding(18.dp)) {
                        Row { Text("À suivre", style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f)); Text("${st.upNext.size} titres", style = MaterialTheme.typography.bodySmall) }
                        Spacer(Modifier.height(8.dp))
                        up.forEachIndexed { i, t ->
                            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).clickable { app.player.jumpToUpNext(i) }.hand().padding(6.dp), verticalAlignment = Alignment.CenterVertically) {
                                Artwork(t.thumbnail, Modifier.size(40.dp), radius = 10.dp)
                                Spacer(Modifier.width(12.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(t.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text(t.artist, style = MaterialTheme.typography.bodySmall, maxLines = 1)
                                }
                                Text(formatDuration(t.duration), style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
            }
        }
    }
}

/* ---------- Réglages ---------- */

@Composable
private fun SettingsDialog(app: AppState) {
    val upd by app.updater.state.collectAsState()
    var token by remember { mutableStateOf("") }
    androidx.compose.material3.AlertDialog(
        onDismissRequest = { app.showSettings = false },
        containerColor = AppColors.Surface,
        title = { Text("Réglages") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.width(460.dp)) {
                Text("Version 1.0.${BuildInfo.BUILD}", style = MaterialTheme.typography.titleSmall)
                Text(
                    when (val s = upd) {
                        UpdateState.Idle -> "MaMusique est à jour (vérifié toutes les 2 h)."
                        UpdateState.NoToken -> "Mises à jour automatiques désactivées : il manque le token GitHub."
                        is UpdateState.Downloading -> "Téléchargement de la version ${s.info.build}… ${(s.progress * 100).toInt()} %"
                        is UpdateState.Ready -> "Version ${s.info.build} prête : installée à la fermeture."
                        is UpdateState.Failed -> "Vérification impossible : ${s.message}"
                    },
                    style = MaterialTheme.typography.bodyMedium, color = AppColors.TextMuted,
                )
                Text("Token GitHub (lecture seule, pour les mises à jour)", style = MaterialTheme.typography.labelMedium)
                androidx.compose.material3.OutlinedTextField(
                    token, { token = it }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                    placeholder = { Text(if (app.updater.token() != null) "Déjà enregistré (laisser vide pour garder)" else "github_pat_…") },
                    visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(),
                )
            }
        },
        confirmButton = {
            androidx.compose.material3.TextButton({
                if (token.isNotBlank()) app.updater.setToken(token) else app.scope.launchCheck(app)
                app.showSettings = false
            }) { Text(if (token.isNotBlank()) "Enregistrer" else "Vérifier maintenant") }
        },
        dismissButton = { androidx.compose.material3.TextButton({ app.showSettings = false }) { Text("Fermer") } },
    )
}

private fun kotlinx.coroutines.CoroutineScope.launchCheck(app: AppState) = launch(kotlinx.coroutines.Dispatchers.IO) {
    app.updater.checkAndDownload()
}
