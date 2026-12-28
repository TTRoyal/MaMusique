package com.ttroyal.mamusique.ui.screens

import android.widget.Toast
import androidx.compose.material.icons.filled.Pause
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.LocalTrackActions
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.SkeletonBox
import com.ttroyal.mamusique.ui.components.ReleaseDate
import com.ttroyal.mamusique.ui.components.StyleAndDuration
import com.ttroyal.mamusique.ui.components.TrackRowSkeleton
import com.ttroyal.mamusique.ui.components.rememberArtworkColor
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.components.pagePadding
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.launch

/** Page artiste (maquette « 5. Page artiste ») : en-tête, Suivre, titres phares, albums, similaires. */
@Composable
fun ArtistScreen(
    id: String,
    api: SbApi,
    player: PlayerConnection,
    onBack: () -> Unit,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
) {
    val load = rememberLoad("artist:$id") { api.artist(id) }
    val page = load.data
    val preview = Previews.artists[id]
    val artist = page?.artist ?: preview
    val name = artist?.name
    val image = artist?.image
    val source = name
    val tracks = page?.topTracks.orEmpty()

    // En-tête : couleur tirée de la photo, sinon couleur de l'artiste mêlée à moitié au bleu nuit.
    val noPhoto = lerp(AppColors.tileCalm(id), AppColors.Header, 0.5f)
    val headerColor by rememberArtworkColor(image, fallback = if (image.isNullOrBlank()) noPhoto else AppColors.Header)

    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var following by remember(id) { mutableStateOf<Boolean?>(null) }
    LaunchedEffect(id) { following = runCatching { api.isFollowing(id) }.getOrNull() ?: false }
    val toggleFollow: () -> Unit = {
        val next = !(following ?: false)
        following = next
        scope.launch {
            runCatching { api.setFollowing(id, next, artist) }
                .onSuccess { PageCache.refresh("library") }
                .onFailure {
                    following = !next
                    Toast.makeText(context, it.message ?: "Action impossible", Toast.LENGTH_LONG).show()
                }
        }
    }
    val play: () -> Unit = { if (tracks.isNotEmpty()) player.playOrToggle(source) { player.playQueue(tracks, 0, source = source) } }

    if (page == null && !load.loading && load.error != null) {
        Box(Modifier.fillMaxSize().statusBarsPadding()) {
            ErrorView(load.error, load.reload)
            IconButton(onClick = onBack, modifier = Modifier.padding(4.dp)) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text)
            }
        }
        return
    }

    val listState = rememberLazyListState()
    val collapsed by remember { derivedStateOf { listState.firstVisibleItemIndex > 0 } }
    var showAll by remember(id) { mutableStateOf(false) }
    // Toutes les chansons, chargées quand on déplie la liste.
    var allTracks by remember(id) { mutableStateOf<List<Track>?>(PageCache.get("artistAll:$id")) }
    LaunchedEffect(id, showAll, page != null) {
        if (!showAll || page == null || allTracks != null) return@LaunchedEffect
        allTracks = api.allArtistTracks(page).also { PageCache.put("artistAll:$id", it) }
    }
    val state by player.state.collectAsState()
    val playingHere = state.source == source && state.queue.isNotEmpty() && state.isPlaying

    Box(Modifier.fillMaxSize()) {
        LazyColumn(state = listState, modifier = Modifier.fillMaxSize(), contentPadding = pagePadding()) {
            item {
                ArtistHeader(
                    id = id, name = name, image = image, color = headerColor,
                    albumCount = page?.albums?.size,
                    following = following, onFollow = toggleFollow,
                    canPlay = tracks.isNotEmpty(), playing = playingHere, onPlay = play,
                    onShuffle = { if (tracks.isNotEmpty()) player.playQueue(tracks, 0, source = source, shuffle = true) },
                    onPlayNext = { tracks.asReversed().forEach(player::playNext) },
                    onBack = onBack,
                )
            }
            if (page == null) {
                items(6) { TrackRowSkeleton() }
            } else {
                val full = if (showAll) allTracks else null
                val shown = full ?: if (showAll) tracks else tracks.take(5)
                val queue = full ?: tracks
                item { SectionTitle(if (full != null) "Toutes les chansons (${full.size})" else "Titres phares") }
                if (tracks.isEmpty()) item { EmptyText("Aucun titre phare.") }
                itemsIndexed(shown, key = { i, t -> "t$i-${t.id}" }) { i, t ->
                    TopTrackRow(i + 1, t, active = state.current?.id == t.id) { player.playQueue(queue, i, source = source, chosen = true) }
                }
                if (showAll && full == null) {
                    items(3) { TrackRowSkeleton() }
                } else if (tracks.isNotEmpty()) {
                    item {
                        Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                            Text(
                                if (showAll) "Voir moins" else "Voir toutes les chansons",
                                fontSize = 13.sp, fontWeight = FontWeight.Bold, color = AppColors.Text,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(14.dp))
                                    .border(BorderStroke(1.5.dp, AppColors.TextMuted), RoundedCornerShape(14.dp))
                                    .clickable(role = Role.Button) { showAll = !showAll }
                                    .padding(horizontal = 18.dp, vertical = 10.dp),
                            )
                        }
                    }
                }
                if (page.albums.isNotEmpty()) {
                    item { SectionTitle("Albums") }
                    item {
                        LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            items(page.albums, key = { it.id }) { a ->
                                AlbumTile(a) { Previews.albums[a.id] = a; onAlbum(a.id) }
                            }
                        }
                    }
                }
                if (page.related.isNotEmpty()) {
                    item { SectionTitle("Artistes similaires") }
                    item {
                        LazyRow(contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            items(page.related, key = { it.id }) { a ->
                                RelatedArtist(a) { Previews.artists[a.id] = a; onArtist(a.id) }
                            }
                        }
                    }
                }
            }
        }

        // Barre collante quand l'en-tête est passé.
        AnimatedVisibility(collapsed, enter = fadeIn(), exit = fadeOut()) {
            Row(
                Modifier.fillMaxWidth().background(AppColors.Header).statusBarsPadding().padding(start = 4.dp, end = 12.dp, top = 4.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text) }
                Text(name.orEmpty(), fontSize = 17.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                PlayButton(44.dp, 16.dp, tracks.isNotEmpty(), play, playingHere)
            }
        }
    }
}

@Composable
private fun ArtistHeader(
    id: String,
    name: String?,
    image: String?,
    color: Color,
    albumCount: Int?,
    following: Boolean?,
    onFollow: () -> Unit,
    canPlay: Boolean,
    playing: Boolean,
    onPlay: () -> Unit,
    onShuffle: () -> Unit,
    onPlayNext: () -> Unit,
    onBack: () -> Unit,
) {
    Column(
        Modifier.fillMaxWidth().background(color).statusBarsPadding().padding(bottom = 18.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.fillMaxWidth()) {
            IconButton(onClick = onBack, modifier = Modifier.padding(start = 4.dp, top = 4.dp)) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text)
            }
        }
        ArtistAvatar(id, name, image, 136.dp)
        Spacer(Modifier.height(14.dp))
        Text("Artiste", fontSize = 12.sp, fontWeight = FontWeight.Bold, color = AppColors.OnHeaderMuted)
        if (name != null) {
            Text(
                name, fontSize = 30.sp, fontWeight = FontWeight.ExtraBold, lineHeight = 34.sp, textAlign = TextAlign.Center,
                modifier = Modifier.padding(horizontal = 18.dp, vertical = 2.dp),
            )
        } else {
            SkeletonBox(Modifier.padding(vertical = 4.dp).width(180.dp).height(30.dp))
        }
        if (albumCount != null && albumCount > 0) {
            Text(if (albumCount == 1) "1 album" else "$albumCount albums", fontSize = 13.sp, color = AppColors.OnHeaderMuted)
        }
        Spacer(Modifier.height(16.dp))
        Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            val canFollow = true
            if (canFollow) {
                FollowButton(following, onFollow)
                Spacer(Modifier.width(6.dp))
            }
            var menu by remember { mutableStateOf(false) }
            Box {
                IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, "Options", tint = AppColors.OnHeaderMuted) }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = AppColors.Surface) {
                    if (canFollow) DropdownMenuItem(
                        text = { Text(if (following == true) "Ne plus suivre" else "Suivre") },
                        onClick = { menu = false; onFollow() },
                    )
                    DropdownMenuItem(
                        text = { Text("Lire les titres phares ensuite") },
                        enabled = canPlay,
                        onClick = { menu = false; onPlayNext() },
                    )
                }
            }
            Spacer(Modifier.weight(1f))
            Box(
                Modifier.size(48.dp).clip(CircleShape).background(AppColors.Surface).clickable(enabled = canPlay, role = Role.Button, onClick = onShuffle),
                contentAlignment = Alignment.Center,
            ) { Icon(Icons.Filled.Shuffle, "Aléatoire", tint = AppColors.Text, modifier = Modifier.size(22.dp)) }
            Spacer(Modifier.width(12.dp))
            PlayButton(56.dp, 20.dp, canPlay, onPlay, playing)
        }
    }
}

@Composable
private fun FollowButton(following: Boolean?, onClick: () -> Unit) {
    val on = following == true
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier
            .clip(shape)
            .then(if (on) Modifier.background(AppColors.SurfaceAlt) else Modifier.border(BorderStroke(1.5.dp, AppColors.TextMuted), shape))
            .clickable(enabled = following != null, role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(if (on) Icons.Filled.Check else Icons.Filled.Add, null, tint = if (on) AppColors.Accent else AppColors.Text, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(6.dp))
        Text(if (on) "Abonné" else "Suivre", fontSize = 13.sp, fontWeight = FontWeight.Bold)
    }
}

@Composable
private fun PlayButton(size: Dp, radius: Dp, enabled: Boolean, onClick: () -> Unit, playing: Boolean = false) {
    Box(
        Modifier
            .size(size)
            .clip(RoundedCornerShape(radius))
            .background(if (enabled) AppColors.Accent else AppColors.SurfaceAlt)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Lire", tint = AppColors.OnAccent, modifier = Modifier.size(size / 2)) }
}

/** Photo ronde, ou rond de couleur avec les initiales. */
@Composable
fun ArtistAvatar(id: String, name: String?, image: String?, size: Dp) {
    if (!image.isNullOrBlank()) {
        Artwork(image, size, round = true, seed = id)
        return
    }
    val initials = name.orEmpty().split(Regex("\\s+")).filter { it.isNotBlank() }.take(2)
        .joinToString("") { it.first().uppercase() }
    Box(Modifier.size(size).clip(CircleShape).background(AppColors.tileCalm(id)), contentAlignment = Alignment.Center) {
        Text(initials, fontSize = (size.value * 0.32f).sp, fontWeight = FontWeight.ExtraBold, color = AppColors.Text)
    }
}

@Composable
private fun TopTrackRow(n: Int, track: Track, active: Boolean, onClick: () -> Unit) {
    val actions = LocalTrackActions.current
    Row(
        Modifier
            .fillMaxWidth()
            .combinedClickable(onClick = onClick, onLongClick = actions?.let { a -> { a.open(track, null) } })
            .padding(start = 18.dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("$n", fontSize = 13.sp, color = if (active) AppColors.Accent else AppColors.TextMuted, modifier = Modifier.width(22.dp))
        Artwork(track.thumbnail, 44.dp, seed = track.id, radius = 12.dp)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(track.title, fontSize = 14.sp, fontWeight = FontWeight.Bold, color = if (active) AppColors.Accent else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row {
                track.album?.takeIf { it.isNotBlank() }?.let {
                    Text(it, fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                }
                ReleaseDate(track, after = track.album)
            }
        }
        StyleAndDuration(track)
        if (actions != null) {
            IconButton(onClick = { actions.open(track, null) }, modifier = Modifier.size(40.dp)) {
                Icon(Icons.Filled.MoreVert, "Plus d’options", tint = AppColors.TextMuted, modifier = Modifier.size(20.dp))
            }
        }
    }
}

@Composable
private fun AlbumTile(album: Album, onClick: () -> Unit) {
    Column(Modifier.width(132.dp).clickable(onClick = onClick)) {
        Artwork(album.image, 132.dp, radius = 18.dp, seed = album.id)
        Spacer(Modifier.height(8.dp))
        Text(album.title, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(listOfNotNull("Album", album.year).joinToString(" · "), fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1)
    }
}

@Composable
private fun RelatedArtist(artist: Artist, onClick: () -> Unit) {
    Column(Modifier.width(92.dp).clickable(onClick = onClick), horizontalAlignment = Alignment.CenterHorizontally) {
        ArtistAvatar(artist.id, artist.name, artist.image, 92.dp)
        Spacer(Modifier.height(8.dp))
        Text(artist.name, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
    }
}
