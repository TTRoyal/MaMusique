package com.ttroyal.mamusique.ui.components

import androidx.compose.foundation.ContextMenuArea
import androidx.compose.foundation.ContextMenuItem
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.LocalScrollbarStyle
import androidx.compose.foundation.ScrollbarStyle
import androidx.compose.foundation.VerticalScrollbar
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollbarAdapter
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.PointerIcon
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.SubcomposeAsyncImage
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.ui.AppColors
import com.ttroyal.mamusique.ui.AppShapes
import com.ttroyal.mamusique.ui.AppState
import com.ttroyal.mamusique.ui.Screen
import com.ttroyal.mamusique.ui.formatDuration

/* ---------- Chargement des pages ---------- */

class Load<T>(val data: T?, val loading: Boolean, val error: String?, val reload: () -> Unit)

private val pageCache = HashMap<String, Any?>()

/** Charge une page (avec cache mémoire : revenir en arrière est instantané). */
@Suppress("UNCHECKED_CAST")
@Composable
fun <T> rememberLoad(key: String, tick: Int = 0, block: suspend () -> T): Load<T> {
    var data by remember(key) { mutableStateOf(pageCache[key] as T?) }
    var loading by remember(key) { mutableStateOf(data == null) }
    var error by remember(key) { mutableStateOf<String?>(null) }
    var reloads by remember(key) { mutableStateOf(0) }
    LaunchedEffect(key, reloads, tick) {
        loading = true
        error = null
        runCatching { block() }
            .onSuccess { data = it; pageCache[key] = it }
            .onFailure { if (data == null) error = it.message ?: "Erreur" }
        loading = false
    }
    return Load(data, loading, error) { reloads++ }
}

fun invalidatePage(key: String) { pageCache.remove(key) }

/* ---------- Défilement ---------- */

val ThinScrollbar = ScrollbarStyle(
    minimalHeight = 48.dp,
    thickness = 8.dp,
    shape = RoundedCornerShape(4.dp),
    hoverDurationMillis = 250,
    unhoverColor = AppColors.SurfaceAlt,
    hoverColor = AppColors.ProgressTrack,
)

/** Colonne défilante avec la barre fine aux couleurs de l'app. */
@Composable
fun ScrollPage(
    modifier: Modifier = Modifier,
    state: LazyListState = rememberLazyListState(),
    contentPadding: PaddingValues = PaddingValues(bottom = 32.dp),
    content: LazyListScope.() -> Unit,
) {
    Box(modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), state = state, contentPadding = contentPadding, content = content)
        CompositionLocalProvider(LocalScrollbarStyle provides ThinScrollbar) {
            VerticalScrollbar(
                rememberScrollbarAdapter(state),
                Modifier.align(Alignment.CenterEnd).fillMaxHeight().padding(vertical = 8.dp, horizontal = 3.dp),
            )
        }
    }
}

/* ---------- Visuels ---------- */

@Composable
fun Artwork(url: String?, modifier: Modifier = Modifier, radius: Dp = AppShapes.Artwork, round: Boolean = false, placeholder: ImageVector = Icons.Filled.MusicNote) {
    val shape = if (round) CircleShape else RoundedCornerShape(radius)
    Box(modifier.clip(shape).background(AppColors.SurfaceAlt), contentAlignment = Alignment.Center) {
        if (url.isNullOrBlank()) {
            Icon(placeholder, null, tint = AppColors.TextMuted, modifier = Modifier.fillMaxSize(0.4f))
        } else {
            SubcomposeAsyncImage(
                model = url,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
                error = { Icon(placeholder, null, tint = AppColors.TextMuted, modifier = Modifier.fillMaxSize(0.4f)) },
            )
        }
    }
}

@Composable
fun InitialAvatar(name: String, size: Dp = 40.dp, onClick: (() -> Unit)? = null) {
    Box(
        Modifier.size(size).clip(CircleShape).background(AppColors.Accent)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick).hand() else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        Text(name.trim().take(1).uppercase().ifBlank { "?" }, color = AppColors.OnAccent, fontWeight = FontWeight.ExtraBold, style = MaterialTheme.typography.titleLarge)
    }
}

fun Modifier.hand() = pointerHoverIcon(PointerIcon.Hand)

/** Bouton icône carré arrondi. */
@Composable
fun IconBtn(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    size: Dp = 40.dp,
    iconSize: Dp = 20.dp,
    bg: Color = AppColors.Surface,
    tint: Color = AppColors.Text,
    radius: Dp = 14.dp,
    enabled: Boolean = true,
) {
    Box(
        Modifier.size(size).clip(RoundedCornerShape(radius)).background(bg)
            .clickable(enabled = enabled, onClick = onClick).hand(),
        contentAlignment = Alignment.Center,
    ) { Icon(icon, label, tint = if (enabled) tint else tint.copy(alpha = 0.35f), modifier = Modifier.size(iconSize)) }
}

@Composable
fun PlayButton(onClick: () -> Unit, size: Dp = 56.dp, playing: Boolean = false) {
    Box(
        Modifier.size(size).clip(RoundedCornerShape(size * 0.34f)).background(AppColors.Accent).clickable(onClick = onClick).hand(),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow,
            if (playing) "Pause" else "Lire",
            tint = AppColors.OnAccent,
            modifier = Modifier.size(size * 0.5f),
        )
    }
}

@Composable
fun Chips(labels: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier, compact: Boolean = false) {
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(if (compact) 6.dp else 8.dp)) {
        labels.forEachIndexed { i, l ->
            val on = i == selected
            Box(
                Modifier.clip(RoundedCornerShape(AppShapes.Chip)).background(if (on) AppColors.Accent else AppColors.Surface)
                    .clickable { onSelect(i) }.hand().padding(horizontal = if (compact) 12.dp else 16.dp, vertical = if (compact) 7.dp else 9.dp),
            ) {
                Text(
                    l, style = if (compact) MaterialTheme.typography.labelSmall else MaterialTheme.typography.labelMedium,
                    color = if (on) AppColors.OnAccent else AppColors.Text, maxLines = 1, softWrap = false,
                )
            }
        }
    }
}

@Composable
fun SectionTitle(title: String, action: String? = null, onAction: (() -> Unit)? = null, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().padding(top = 28.dp, bottom = 14.dp), verticalAlignment = Alignment.Bottom) {
        Text(title, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.weight(1f))
        if (action != null && onAction != null) {
            Text(action, style = MaterialTheme.typography.labelMedium, color = AppColors.TextMuted, modifier = Modifier.clickable(onClick = onAction).hand())
        }
    }
}

@Composable
fun CenterMessage(text: String, action: String? = null, onAction: (() -> Unit)? = null) {
    Column(Modifier.fillMaxWidth().padding(48.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Text(text, style = MaterialTheme.typography.bodyMedium, color = AppColors.TextMuted)
        if (action != null && onAction != null) {
            Row(
                Modifier.clip(RoundedCornerShape(14.dp)).background(AppColors.Surface).clickable(onClick = onAction).hand()
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Filled.Refresh, null, tint = AppColors.Text, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text(action, style = MaterialTheme.typography.labelLarge)
            }
        }
    }
}

@Composable
fun Loading() {
    Box(Modifier.fillMaxWidth().padding(64.dp), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(color = AppColors.Accent, strokeWidth = 3.dp, modifier = Modifier.size(32.dp))
    }
}

/* ---------- Cartes ---------- */

@Composable
fun CoverCard(image: String?, title: String, subtitle: String?, width: Dp = 168.dp, round: Boolean = false, active: Boolean = false, onClick: () -> Unit) {
    val hover = remember { MutableInteractionSource() }
    val hovered by hover.collectIsHoveredAsState()
    Column(
        Modifier.width(width + 20.dp).clip(RoundedCornerShape(22.dp)).background(if (hovered) AppColors.Surface else Color.Transparent)
            .hoverable(hover).clickable(onClick = onClick).hand().padding(10.dp),
        horizontalAlignment = if (round) Alignment.CenterHorizontally else Alignment.Start,
    ) {
        Box {
            Artwork(image, Modifier.size(width), round = round)
            if (hovered && !round) {
                Box(Modifier.align(Alignment.BottomEnd).padding(10.dp)) { PlayButton(onClick, size = 44.dp) }
            }
        }
        Spacer(Modifier.height(10.dp))
        Text(title, style = MaterialTheme.typography.titleSmall, color = if (active) AppColors.AccentText else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (!subtitle.isNullOrBlank()) Text(subtitle, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
fun <T> CardRow(items: List<T>, key: (T) -> String, content: @Composable (Int, T) -> Unit) {
    val state = rememberLazyListState()
    Box {
        LazyRow(state = state, horizontalArrangement = Arrangement.spacedBy(4.dp), contentPadding = PaddingValues(horizontal = 18.dp)) {
            items(items.size, key = { "${key(items[it])}-$it" }) { content(it, items[it]) }
        }
    }
}

/* ---------- Liste de titres ---------- */

@Composable
fun TrackListHeader(showAlbum: Boolean) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 40.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("#", style = MaterialTheme.typography.labelSmall, color = AppColors.TextMuted, modifier = Modifier.width(40.dp))
        Text("Titre", style = MaterialTheme.typography.labelSmall, color = AppColors.TextMuted, modifier = Modifier.weight(1f))
        if (showAlbum) Text("Album", style = MaterialTheme.typography.labelSmall, color = AppColors.TextMuted, modifier = Modifier.weight(0.7f))
        Spacer(Modifier.width(48.dp))
        Text("Durée", style = MaterialTheme.typography.labelSmall, color = AppColors.TextMuted, modifier = Modifier.width(56.dp))
    }
    Box(Modifier.fillMaxWidth().padding(horizontal = 28.dp).height(1.dp).background(AppColors.SurfaceAlt))
    Spacer(Modifier.height(6.dp))
}

/** Ligne de titre : clic = lecture, clic droit = menu (file d'attente, playlists, album, artiste). */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TrackRow(
    app: AppState,
    t: Track,
    number: Int?,
    showArtwork: Boolean = true,
    showAlbum: Boolean = true,
    extraMenu: List<ContextMenuItem> = emptyList(),
    onPlay: () -> Unit,
) {
    val player by app.player.state.collectAsStateCompat()
    val active = player.current?.id == t.id
    val hover = remember { MutableInteractionSource() }
    val hovered by hover.collectIsHoveredAsState()
    val menu = buildList {
        add(ContextMenuItem("Lire ensuite") { app.player.enqueue(t, next = true); app.toast("Lu ensuite") })
        add(ContextMenuItem("Ajouter à la file d'attente") { app.player.enqueue(t); app.toast("Ajouté à la file d'attente") })
        add(ContextMenuItem(if (app.isLiked(t)) "Retirer des titres likés" else "Ajouter aux titres likés") { app.toggleLike(t) })
        app.playlists.take(15).forEach { p -> add(ContextMenuItem("Ajouter à « ${p.name} »") { app.addToPlaylist(p, t) }) }
        t.albumId?.let { id -> add(ContextMenuItem("Aller à l'album") { app.open(Screen.AlbumPage(id)) }) }
        t.artistId?.let { id -> add(ContextMenuItem("Aller à l'artiste") { app.open(Screen.ArtistPage(id)) }) }
        addAll(extraMenu)
    }
    ContextMenuArea(items = { menu }) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 28.dp).clip(RoundedCornerShape(14.dp))
                .background(if (active) AppColors.Surface else if (hovered) AppColors.Surface.copy(alpha = 0.6f) else Color.Transparent)
                .hoverable(hover).clickable(onClick = onPlay).hand().padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.width(40.dp)) {
                when {
                    active && player.isPlaying -> Icon(Icons.Filled.GraphicEq, "En cours", tint = AppColors.Accent, modifier = Modifier.size(18.dp))
                    hovered -> Icon(Icons.Filled.PlayArrow, "Lire", tint = AppColors.Text, modifier = Modifier.size(18.dp))
                    number != null -> Text("$number", style = MaterialTheme.typography.labelLarge, color = if (active) AppColors.Accent else AppColors.TextMuted)
                }
            }
            if (showArtwork) {
                Artwork(t.thumbnail, Modifier.size(44.dp), radius = AppShapes.ArtworkSmall)
                Spacer(Modifier.width(14.dp))
            }
            Column(Modifier.weight(1f)) {
                Text(t.title, style = MaterialTheme.typography.titleMedium, color = if (active) AppColors.AccentText else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    t.artist, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = if (t.artistId != null) Modifier.clickable { app.open(Screen.ArtistPage(t.artistId)) }.hand() else Modifier,
                )
            }
            if (showAlbum) {
                Text(
                    t.album.orEmpty(), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(0.7f).padding(end = 12.dp)
                        .then(if (t.albumId != null) Modifier.clickable { app.open(Screen.AlbumPage(t.albumId)) }.hand() else Modifier),
                )
            }
            val liked = app.isLiked(t)
            Box(Modifier.width(48.dp), contentAlignment = Alignment.Center) {
                if (liked || hovered) {
                    Icon(
                        if (liked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                        if (liked) "Retirer des titres likés" else "Ajouter aux titres likés",
                        tint = if (liked) AppColors.Accent else AppColors.TextMuted,
                        modifier = Modifier.size(20.dp).clickable { app.toggleLike(t) }.hand(),
                    )
                }
            }
            Text(formatDuration(t.duration), style = MaterialTheme.typography.bodySmall, modifier = Modifier.width(56.dp))
        }
    }
}

/** En-tête des pages album / playlist / artiste. */
@Composable
fun PageHeader(
    image: String?,
    kind: String,
    title: String,
    subtitle: @Composable () -> Unit,
    round: Boolean = false,
    color: Color = AppColors.Header,
    content: @Composable BoxScope.() -> Unit = {},
) {
    Box(Modifier.fillMaxWidth().background(color).padding(start = 28.dp, end = 28.dp, top = 12.dp, bottom = 28.dp)) {
        Row(verticalAlignment = Alignment.Bottom) {
            Artwork(image, Modifier.size(220.dp), round = round)
            Spacer(Modifier.width(28.dp))
            Column(Modifier.weight(1f)) {
                Text(kind, style = MaterialTheme.typography.labelMedium, color = AppColors.OnHeaderMuted)
                Spacer(Modifier.height(6.dp))
                Text(
                    title,
                    style = if (title.length > 28) MaterialTheme.typography.displayMedium else MaterialTheme.typography.displayLarge,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(14.dp))
                subtitle()
            }
        }
        content()
    }
}

@Composable
fun SquareTile(modifier: Modifier = Modifier, content: @Composable BoxScope.() -> Unit) =
    Box(modifier.aspectRatio(1f), content = content)

@Composable
fun <T> kotlinx.coroutines.flow.StateFlow<T>.collectAsStateCompat() = this.collectAsState()

/** Barre fine (progression, volume) : clic ou glisser pour régler, pastille au survol. */
@Composable
fun SeekBar(
    value: Float,
    onChange: (Float) -> Unit,
    onChangeFinished: () -> Unit = {},
    modifier: Modifier = Modifier,
    active: Color = AppColors.Text,
    track: Color = AppColors.ProgressTrack,
    hoverActive: Color = AppColors.Accent,
) {
    val hover = remember { MutableInteractionSource() }
    val hovered by hover.collectIsHoveredAsState()
    var width by remember { mutableStateOf(1f) }
    var dragging by remember { mutableStateOf(false) }
    val change by rememberUpdatedState(onChange)
    val finished by rememberUpdatedState(onChangeFinished)
    val v = value.coerceIn(0f, 1f)
    Box(
        modifier.height(20.dp).hoverable(hover).hand()
            .onSizeChanged { width = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(Unit) {
                detectTapGestures { o -> change((o.x / width).coerceIn(0f, 1f)); finished() }
            }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragStart = { o -> dragging = true; change((o.x / width).coerceIn(0f, 1f)) },
                    onDragEnd = { dragging = false; finished() },
                    onDragCancel = { dragging = false; finished() },
                ) { c, _ -> change((c.position.x / width).coerceIn(0f, 1f)) }
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        val on = hovered || dragging
        Box(Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(3.dp)).background(track))
        Box(Modifier.fillMaxWidth(v).height(5.dp).clip(RoundedCornerShape(3.dp)).background(if (on) hoverActive else active))
        if (on) {
            Box(
                Modifier.offset { androidx.compose.ui.unit.IntOffset((width * v - 6.5.dp.toPx()).toInt(), 0) }
                    .size(13.dp).clip(CircleShape).background(AppColors.Text),
            )
        }
    }
}
