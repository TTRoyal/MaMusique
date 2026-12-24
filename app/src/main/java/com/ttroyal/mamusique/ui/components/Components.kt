package com.ttroyal.mamusique.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.IconButton
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Radio
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import com.ttroyal.mamusique.api.ImageUrl
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.runtime.mutableStateOf
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.devices.Devices
import com.ttroyal.mamusique.devices.DevicesButton
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.onair.isRadio
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.player.PlayerUiState
import com.ttroyal.mamusique.playlists.PlaylistCovers
import com.ttroyal.mamusique.playlists.rememberPlayerLook
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import com.ttroyal.mamusique.ui.theme.formatDuration
import kotlinx.coroutines.delay

/** Pochette : coins de 18 dp en grand, 9 dp en vignette (ou ronde pour un artiste). */
@Composable
fun Artwork(image: String?, size: Dp, modifier: Modifier = Modifier, round: Boolean = false, radius: Dp? = null, seed: String? = null) {
    val url = PlaylistCovers.shown(seed, image)
    val radio = com.ttroyal.mamusique.onair.isRadioId(seed)
    val shape = when {
        round -> CircleShape
        radius != null -> RoundedCornerShape(radius)
        size >= 100.dp -> RoundedCornerShape(AppShapes.Artwork)
        else -> RoundedCornerShape(AppShapes.ArtworkSmall)
    }
    Box(
        modifier
            .size(size)
            .clip(shape)
            .background(if (seed != null) AppColors.tile(seed) else AppColors.SurfaceAlt),
        contentAlignment = Alignment.Center,
    ) {
        Icon(if (radio) Icons.Filled.Radio else Icons.Filled.MusicNote, null, tint = if (seed != null) AppColors.Text else AppColors.TextMuted, modifier = Modifier.size(size / 3))
        if (!url.isNullOrBlank()) {
            // Grands affichages : version haute résolution si le CDN la fournit, sinon
            // l'image d'origine, agrandie avec un filtrage lissé (pas de pixels visibles).
            val big = size >= 160.dp
            val hi = remember(url, big) { if (big && !PlaylistCovers.isOwn(url)) ImageUrl.hiRes(url) ?: url else url }
            var src by remember(hi) { mutableStateOf(hi) }
            val context = androidx.compose.ui.platform.LocalContext.current
            val px = with(androidx.compose.ui.platform.LocalDensity.current) { size.roundToPx() }
            val request = remember(src, px) {
                coil3.request.ImageRequest.Builder(context)
                    .data(PlaylistCovers.data(src))
                    .memoryCacheKey(if (radio) "$src#$px" else src) // un petit logo n'est pas posé pareil en grand
                    // Pendant le chargement de la grande image, on montre tout de suite la
                    // miniature déjà en mémoire (même URL d'origine) au lieu d'un carré vide.
                    .placeholderMemoryCacheKey(url)
                    .size(px, px)
                    .build()
            }
            AsyncImage(
                model = request,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                filterQuality = if (big) FilterQuality.High else FilterQuality.Low,
                onError = { if (src != url) src = url },
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/** Ouvre la page d'un artiste depuis n'importe quel nom d'artiste (fourni par MainActivity). */
val LocalOpenArtist = androidx.compose.runtime.staticCompositionLocalOf<((id: String?, name: String, trackId: String?) -> Unit)?> { null }

/** Ouvre la page d'un podcast (fourni par MainActivity). */
val LocalOpenShow = androidx.compose.runtime.staticCompositionLocalOf<((com.ttroyal.mamusique.onair.Show) -> Unit)?> { null }

/** Rend un nom d'artiste cliquable (par son id, sinon recherché par son nom). */
@Composable
fun Modifier.openArtist(artistId: String?, name: String, trackId: String? = null): Modifier {
    val open = LocalOpenArtist.current
    return if (open != null && (artistId != null || name.isNotBlank())) this.clickable { open(artistId, name, trackId) } else this
}

/**
 * Nom(s) d'artiste où chaque artiste est touchable séparément (« Tiësto & Tate McRae » :
 * toucher Tate McRae ouvre sa page). [onOpen] remplace l'ouverture par défaut.
 */
@Composable
fun ArtistLinks(
    artist: String,
    artistId: String?,
    trackId: String?,
    color: androidx.compose.ui.graphics.Color,
    fontSize: androidx.compose.ui.unit.TextUnit,
    modifier: Modifier = Modifier,
    prefix: String? = null,
    fontWeight: FontWeight? = null,
    onOpen: ((id: String?, name: String) -> Unit)? = null,
) {
    val local = LocalOpenArtist.current
    val open: ((String?, String) -> Unit)? = onOpen ?: local?.let { o -> { id, name -> o(id, name, trackId) } }
    val names = com.ttroyal.mamusique.api.ArtistNames.split(artist)
    // Radio, podcast : ce n'est pas un artiste.
    if (open == null || isOnAirId(trackId)) {
        val plain = listOfNotNull(prefix?.takeIf { it.isNotBlank() }, artist.takeIf { it.isNotBlank() }).joinToString(" · ")
        Text(plain, color = color, fontSize = fontSize, fontWeight = fontWeight, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = modifier)
        return
    }
    // Morceaux : préfixe, puis noms (touchables) et séparateurs (texte simple).
    val parts = buildList {
        var i = 0
        for (m in com.ttroyal.mamusique.api.ArtistNames.SEPARATOR.findAll(artist)) {
            add(artist.substring(i, m.range.first) to true)
            add(m.value to false)
            i = m.range.last + 1
        }
        add(artist.substring(i) to true)
    }.filter { it.first.isNotEmpty() }
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        if (!prefix.isNullOrBlank()) {
            Text(if (artist.isNotBlank()) "$prefix · " else prefix, color = color, fontSize = fontSize, fontWeight = fontWeight, maxLines = 1, softWrap = false)
        }
        for ((piece, isName) in parts) {
            val name = com.ttroyal.mamusique.api.ArtistNames.clean(piece)
            if (!isName || name.isEmpty()) {
                Text(piece, color = color, fontSize = fontSize, fontWeight = fontWeight, maxLines = 1, softWrap = false)
                continue
            }
            // L'id fourni par l'API ne vaut que s'il n'y a qu'un artiste.
            val id = if (names.size == 1) artistId else null
            Text(
                name,
                color = color, fontSize = fontSize, fontWeight = fontWeight,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .weight(1f, fill = false)
                    .tallTouch(6.dp) { open(id, name) },
            )
        }
    }
}

/**
 * Agrandit la zone de toucher de [extra] au-dessus et au-dessous sans changer la mise en page :
 * on mesure avec la marge, puis on se déclare à la taille d'origine.
 */
private fun Modifier.tallTouch(extra: androidx.compose.ui.unit.Dp, onClick: () -> Unit): Modifier = this
    .layout { measurable, constraints ->
        val e = extra.roundToPx()
        val p = measurable.measure(constraints.copy(maxHeight = if (constraints.hasBoundedHeight) constraints.maxHeight + 2 * e else constraints.maxHeight))
        layout(p.width, (p.height - 2 * e).coerceAtLeast(0)) { p.place(0, -e) }
    }
    .clickable(role = Role.Button, onClickLabel = "Voir l'artiste", onClick = onClick)
    .padding(vertical = extra)

@Composable
fun TrackRow(
    track: Track,
    onClick: () -> Unit,
    active: Boolean = false,
    index: Int? = null,
    subtitlePrefix: String? = null,
    accent: androidx.compose.ui.graphics.Color = AppColors.AccentText,
) {
    val actions = LocalTrackActions.current
    val playlistId = LocalPlaylistContext.current
    Row(
        Modifier
            .fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = actions?.let { a -> { a.open(track, playlistId) } },
            )
            .padding(start = 18.dp, end = if (actions != null) 4.dp else 18.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (index != null) {
            Text(
                "$index",
                color = if (active) accent else AppColors.TextMuted,
                fontSize = 13.sp,
                modifier = Modifier.width(24.dp),
            )
            Spacer(Modifier.width(10.dp))
        } else {
            Artwork(track.thumbnail, 48.dp, seed = track.id)
            Spacer(Modifier.width(12.dp))
        }
        Column(Modifier.weight(1f).padding(vertical = 3.dp)) {
            Text(
                track.title,
                color = if (active) accent else AppColors.Text,
                fontWeight = FontWeight.SemiBold,
                fontSize = 14.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            ArtistLinks(track.artist, track.artistId, track.id, AppColors.TextMuted, 12.sp, prefix = subtitlePrefix)
        }
        Text(formatDuration(track.duration), color = AppColors.TextMuted, fontSize = 12.sp)
        if (actions != null) {
            IconButton(onClick = { actions.open(track, playlistId) }, modifier = Modifier.size(40.dp)) {
                Icon(Icons.Filled.MoreVert, "Plus d’options", tint = AppColors.TextMuted, modifier = Modifier.size(20.dp))
            }
        }
    }
}

@Composable
fun ScreenTitle(text: String, modifier: Modifier = Modifier) {
    Text(text, style = MaterialTheme.typography.headlineMedium, modifier = modifier.padding(horizontal = 18.dp))
}

@Composable
fun SectionTitle(text: String, action: String? = null, onAction: (() -> Unit)? = null) {
    Row(
        Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 12.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        Text(text, style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (action != null && onAction != null) {
            Text(
                action,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                color = AppColors.TextMuted,
                modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClick = onAction).padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
    }
}

/** Puce de filtre (Tout / Albums / Playlists…). */
@Composable
fun FilterChip(label: String, selected: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .clip(RoundedCornerShape(AppShapes.Chip))
            .background(if (selected) AppColors.Accent else AppColors.Surface)
            .clickable(role = Role.Tab, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 9.dp),
    ) {
        Text(label, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = if (selected) AppColors.OnAccent else AppColors.Text)
    }
}

@Composable
fun ChipRow(labels: List<String>, selected: Int?, onSelect: (Int?) -> Unit, allowNone: Boolean = true) {
    Row(Modifier.padding(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        labels.forEachIndexed { i, l ->
            FilterChip(l, selected == i) { onSelect(if (selected == i && allowNone) null else i) }
        }
    }
}

@Composable
fun Loading() {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(color = AppColors.Accent)
    }
}

@Composable
fun ErrorView(error: Throwable, onRetry: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(error.message ?: "Erreur", color = AppColors.Danger, textAlign = TextAlign.Center)
        Spacer(Modifier.height(16.dp))
        Button(onClick = onRetry, colors = ButtonDefaults.buttonColors(containerColor = AppColors.Surface)) {
            Text("Réessayer", color = AppColors.Text)
        }
    }
}

@Composable
fun EmptyText(text: String) {
    Text(text, color = AppColors.TextMuted, modifier = Modifier.padding(18.dp))
}

/** Mini-lecteur en carte arrondie bleu nuit, au-dessus de la barre d'onglets. */
@Composable
fun MiniPlayer(state: PlayerUiState, player: PlayerConnection, devices: Devices, onOpen: () -> Unit) {
    val track = state.current ?: return EmptyMiniPlayer(devices)
    var progress by remember { mutableFloatStateOf(0f) }
    val look = rememberPlayerLook(state.playlist)
    val tint by animateColorAsState(look.playerBar ?: AppColors.MiniPlayer, tween(450), label = "miniPlayer")
    LaunchedEffect(track.id, state.isPlaying) {
        while (true) {
            val d = player.durationMs()
            progress = if (track.isRadio) 1f else if (d > 0) player.positionMs().toFloat() / d else 0f
            if (!state.isPlaying) break
            delay(500)
        }
    }
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = 10.dp, end = 10.dp, bottom = 8.dp)
            .clip(RoundedCornerShape(AppShapes.Card))
            .background(tint)
            .clickable(onClick = onOpen),
    ) {
        Row(Modifier.padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Box {
                Artwork(track.thumbnail, 40.dp, radius = 14.dp, seed = track.id)
                DjMini(40.dp, 14.dp, look.accent ?: AppColors.Accent)
            }
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(track.title, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                ArtistLinks(track.artist, track.artistId, track.id, AppColors.MiniPlayerMuted, 12.sp)
            }
            DevicesButton(devices, look.accent ?: AppColors.Accent, 20.dp)
            Box(
                Modifier
                    .size(44.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(AppColors.Text)
                    .clickable(role = Role.Button, onClick = player::toggle),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    if (state.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                    contentDescription = if (state.isPlaying) "Pause" else "Lecture",
                    tint = AppColors.Bg,
                    modifier = Modifier.size(22.dp),
                )
            }
            IconButton(onClick = player::next, enabled = state.hasNext) {
                Icon(Icons.Filled.SkipNext, "Titre suivant", tint = if (state.hasNext) AppColors.Text else AppColors.MiniPlayerMuted.copy(alpha = 0.5f), modifier = Modifier.size(24.dp))
            }
        }
        // Fine barre de progression en bas de la carte.
        Box(Modifier.fillMaxWidth().padding(horizontal = 14.dp).height(2.dp).background(if (look.playerBar != null) AppColors.Text.copy(alpha = 0.2f) else AppColors.ProgressTrack)) {
            Box(Modifier.fillMaxWidth(progress.coerceIn(0f, 1f)).height(2.dp).background(AppColors.Text))
        }
        Spacer(Modifier.height(6.dp))
    }
}

/** Rien ne joue sur le lecteur montré : le bouton « Appareils » reste là tant qu'il y en a d'autres. */
@Composable
private fun EmptyMiniPlayer(devices: Devices) {
    val shown by devices.shown.collectAsState()
    val list by devices.list.collectAsState()
    if (list.none { it.online }) return
    val name = shown?.name
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 10.dp, end = 10.dp, bottom = 8.dp)
            .clip(RoundedCornerShape(AppShapes.Card))
            .background(AppColors.MiniPlayer)
            .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(40.dp).clip(RoundedCornerShape(14.dp)).background(AppColors.Header), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.MusicNote, null, tint = AppColors.TextMuted, modifier = Modifier.size(20.dp))
        }
        Column(Modifier.weight(1f).padding(horizontal = 10.dp)) {
            Text(if (name == null) "Rien en lecture ici" else "Rien sur $name", fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val hint = if (name != null) "Choisis un titre, il se lancera là-bas." else if (list.any { it.playing }) "Choisis un titre, les autres continuent." else "Choisis un titre."
            Text(hint, fontSize = 12.sp, color = AppColors.MiniPlayerMuted, maxLines = 2)
        }
        DevicesButton(devices, size = 20.dp)
    }
}

data class NavTab(val route: String, val label: String, val icon: ImageVector)

/** Barre d'onglets : l'onglet actif est une pilule avec son libellé, les autres une icône. */
@Composable
fun PillNavBar(tabs: List<NavTab>, current: String?, onSelect: (NavTab) -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().background(AppColors.Bg).padding(start = 12.dp, end = 12.dp, top = 6.dp, bottom = 10.dp),
        horizontalArrangement = Arrangement.SpaceAround,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        tabs.forEach { tab ->
            val selected = tab.route == current
            Row(
                Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(if (selected) AppColors.SurfaceAlt else AppColors.Bg)
                    .clickable(role = Role.Tab) { onSelect(tab) }
                    .padding(horizontal = 13.dp, vertical = 11.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(tab.icon, contentDescription = if (selected) null else tab.label, tint = if (selected) AppColors.Text else AppColors.TextMuted, modifier = Modifier.size(22.dp))
                if (selected) Text(tab.label, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/** Bloc gris qui pulse doucement, pour les contenus en cours de chargement. */
@Composable
fun SkeletonBox(modifier: Modifier, radius: Dp = 6.dp) {
    val transition = rememberInfiniteTransition(label = "skeleton")
    val alpha by transition.animateFloat(
        initialValue = 0.35f,
        targetValue = 0.8f,
        animationSpec = infiniteRepeatable(tween(700), RepeatMode.Reverse),
        label = "alpha",
    )
    Box(modifier.clip(RoundedCornerShape(radius)).background(AppColors.SurfaceAlt.copy(alpha = alpha)))
}

/** Ligne de titre fantôme. */
@Composable
fun TrackRowSkeleton() {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SkeletonBox(Modifier.size(48.dp), radius = AppShapes.ArtworkSmall)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            SkeletonBox(Modifier.fillMaxWidth(0.6f).height(14.dp))
            Spacer(Modifier.height(6.dp))
            SkeletonBox(Modifier.fillMaxWidth(0.35f).height(12.dp))
        }
    }
}

/** Petit avatar rond avec l'initiale. */
@Composable
fun InitialAvatar(name: String, size: Dp = 36.dp, onClick: (() -> Unit)? = null) {
    Box(
        Modifier
            .size(size)
            .clip(CircleShape)
            .background(AppColors.Accent)
            .let { if (onClick != null) it.clickable(role = Role.Button, onClick = onClick) else it },
        contentAlignment = Alignment.Center,
    ) {
        Text(name.trim().take(1).uppercase().ifEmpty { "?" }, color = AppColors.OnAccent, fontWeight = FontWeight.Bold, fontSize = 14.sp)
    }
}
