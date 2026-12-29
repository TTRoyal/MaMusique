package com.ttroyal.mamusique.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ThumbDown
import androidx.compose.material.icons.outlined.ThumbDown
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import com.ttroyal.mamusique.ui.components.PlayPauseIcon
import com.ttroyal.mamusique.ui.components.LocalTrackActions
import android.widget.Toast
import androidx.compose.ui.platform.LocalContext
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import com.ttroyal.mamusique.ui.components.WaveSeekBar
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import com.ttroyal.mamusique.api.Released
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.Show
import com.ttroyal.mamusique.onair.isOnAir
import com.ttroyal.mamusique.onair.isRadio
import com.ttroyal.mamusique.player.AudioQuality
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.playlists.rememberPlayerLook
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.LocalOpenShow
import com.ttroyal.mamusique.ui.components.PageCache
import com.ttroyal.mamusique.ui.components.QueueList
import com.ttroyal.mamusique.ui.components.StyleTag
import com.ttroyal.mamusique.ui.components.rememberStyle
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.components.rememberArtworkColor
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.formatDuration
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlayerScreen(api: SbApi, player: PlayerConnection, onClose: () -> Unit, onArtist: (id: String?, name: String, trackId: String?) -> Unit) {
    val state by player.state.collectAsState()
    val track = state.current
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val artworkBg by rememberArtworkColor(track?.thumbnail)
    // Playlist réglée sur « Teinter aussi le lecteur » : sa couleur passe devant celle de la pochette.
    val look = rememberPlayerLook(state.playlist)
    val lookBg by animateColorAsState(look.header ?: artworkBg, tween(450), label = "playerLook")
    val bg = if (look.header != null) lookBg else artworkBg
    val accent = look.accent ?: AppColors.Accent

    val devices = com.ttroyal.mamusique.MaMusiqueApp.instance.devices
    val away by devices.shown.collectAsState()

    if (track == null) {
        // Appareil où rien ne joue : retour à la page, où l'on choisit un titre. Le délai laisse le lecteur se charger.
        LaunchedEffect(Unit) {
            delay(800)
            onClose()
        }
        Box(Modifier.fillMaxSize().background(AppColors.Header), contentAlignment = Alignment.Center) {
            Text("Rien en lecture.", color = AppColors.OnHeaderMuted)
        }
        return
    }

    // Position lue toutes les 500 ms pendant la lecture.
    var positionMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var dragging by remember { mutableStateOf<Float?>(null) }
    LaunchedEffect(track.id, state.isPlaying) {
        while (true) {
            positionMs = player.positionMs()
            durationMs = player.durationMs().takeIf { it > 0 } ?: ((track.duration ?: 0.0) * 1000).toLong()
            if (!state.isPlaying) break
            delay(500)
        }
    }

    // Like : on demande l'état à l'API pour chaque titre.
    var liked by remember(track.id) { mutableStateOf<Boolean?>(null) }
    // Radio ou podcast : le cœur le garde dans « Tes radios » ou « Tes podcasts ».
    val stations by OnAir.stations.collectAsState()
    val shows by OnAir.shows.collectAsState()
    LaunchedEffect(track.id, stations, shows) {
        if (track.isOnAir) {
            liked = OnAir.isLiked(track, stations, shows)
            return@LaunchedEffect
        }
        if (liked != null) return@LaunchedEffect
        // Si l'état ne peut pas être lu, on affiche quand même le cœur (vide).
        liked = runCatching { api.areLiked(listOf(track.id)).firstOrNull() }.getOrNull() ?: false
    }
    var showQueue by remember { mutableStateOf(false) }
    // Paroles à la place de la pochette : le choix est gardé d'un titre et d'un lancement à l'autre.
    val playerPrefs = remember { context.getSharedPreferences("player_ui", android.content.Context.MODE_PRIVATE) }
    var showLyrics by remember { mutableStateOf(playerPrefs.getBoolean("lyrics", false)) }
    val lyrics = com.ttroyal.mamusique.ui.components.rememberLyrics(track)
    val coverAlpha by androidx.compose.animation.core.animateFloatAsState(if (showLyrics && lyrics.available) 0f else 1f, tween(250), label = "coverAlpha")

    // Précharge la pochette du titre suivant pour que le fondu se fasse sans attente.
    LaunchedEffect(state.next?.thumbnail) {
        val next = state.next?.thumbnail?.takeIf { it.isNotBlank() } ?: return@LaunchedEffect
        val loader = coil3.SingletonImageLoader.get(context)
        for (u in listOfNotNull(com.ttroyal.mamusique.api.ImageUrl.hiRes(next), next).distinct()) {
            loader.enqueue(coil3.request.ImageRequest.Builder(context).data(u).memoryCacheKey(u).build())
        }
    }

    // Glisser vers le bas ferme le lecteur : il suit le doigt, puis se ferme (assez loin ou
    // assez vite) ou revient en place. La barre de progression garde ses propres gestes.
    // Valeur suivie directement (pas de coroutine par mouvement : sinon saccades).
    var dragY by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    var closing by remember { mutableStateOf(false) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    val closeDistance = with(density) { 90.dp.toPx() }
    val dragState = androidx.compose.foundation.gestures.rememberDraggableState { d ->
        if (!closing) dragY = (dragY + d).coerceAtLeast(0f)
    }
    val dragSource = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val dragged by dragSource.collectIsDraggedAsState()
    // Filet de sécurité : si le geste s'arrête sans décision (annulé, capté ailleurs), le lecteur
    // remonte toujours en place au lieu de rester bloqué à mi-chemin.
    LaunchedEffect(dragged) {
        if (dragged) return@LaunchedEffect
        delay(120)
        if (!closing && dragY > 0f) {
            androidx.compose.animation.core.animate(dragY, 0f, animationSpec = androidx.compose.animation.core.spring(stiffness = androidx.compose.animation.core.Spring.StiffnessMediumLow)) { v, _ -> if (!closing) dragY = v }
        }
    }
    Column(
        Modifier
            .fillMaxSize()
            .graphicsLayer {
                translationY = dragY
                // Léger fondu pendant le glissement, pour sentir qu'on va fermer.
                alpha = 1f - (dragY / (size.height.coerceAtLeast(1f) * 1.5f)).coerceIn(0f, 0.4f)
            }
            .draggable(
                dragState,
                androidx.compose.foundation.gestures.Orientation.Vertical,
                enabled = !closing,
                interactionSource = dragSource,
                onDragStopped = { velocity ->
                    if (dragY > closeDistance || (velocity > 700f && dragY > 8f)) {
                        // On ferme tout de suite : l'animation de sortie de la navigation part
                        // de la position actuelle (pas de double animation).
                        closing = true
                        onClose()
                    }
                    // Sinon : le filet de sécurité ci-dessus le fait remonter en place.
                },
            )
            .background(bg)
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(start = 22.dp, end = 22.dp, top = 8.dp, bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // Barre du haut : réduire, provenance, file d'attente.
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onClose) {
                Icon(Icons.Filled.KeyboardArrowDown, "Réduire", tint = AppColors.Text, modifier = Modifier.size(30.dp))
            }
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                val place = away?.takeIf { it.sounding }?.name
                if (place != null) {
                    Text("Sur $place", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = AppColors.OnHeaderMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                } else Text(
                    if (state.source != null) "LECTURE DEPUIS" else "EN LECTURE",
                    fontSize = 11.sp, letterSpacing = 0.8.sp, color = AppColors.OnHeaderMuted,
                )
                state.source?.takeIf { place == null }?.let {
                    Text(it.replaceFirstChar { c -> c.uppercase() }, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                }
            }
            com.ttroyal.mamusique.ui.components.SleepButton(state.sleep, track, accent, player::setSleep)
            IconButton(onClick = { showQueue = true }) {
                Icon(Icons.AutoMirrored.Filled.QueueMusic, "File d’attente", tint = AppColors.Text)
            }
        }

        com.ttroyal.mamusique.update.UpdateBanner(Modifier)
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            // Pochette sur toute la largeur : alignée avec le titre, la barre et les boutons.
            // Changement de titre : l'ancienne pochette s'efface en fondu pendant que la nouvelle apparaît.
            val side = minOf(maxWidth, maxHeight)
            // On attend (1,5 s max) que la nouvelle pochette soit chargée avant de lancer le fondu :
            // sinon on fondrait vers un carré vide et l'image apparaîtrait d'un coup ensuite.
            var shown by remember { mutableStateOf(track.id to track.thumbnail) }
            LaunchedEffect(track.id) {
                val target = track.id to track.thumbnail
                if (shown.first == target.first) { shown = target; return@LaunchedEffect }
                val url = track.thumbnail
                if (!url.isNullOrBlank()) {
                    val hi = com.ttroyal.mamusique.api.ImageUrl.hiRes(url) ?: url
                    kotlinx.coroutines.withTimeoutOrNull(1_500) {
                        coil3.SingletonImageLoader.get(context).execute(
                            coil3.request.ImageRequest.Builder(context).data(hi).memoryCacheKey(hi).build(),
                        )
                    }
                }
                shown = target
            }
            androidx.compose.animation.Crossfade(
                targetState = shown,
                animationSpec = androidx.compose.animation.core.tween(450, easing = { t -> t * t * (3f - 2f * t) }),
                label = "cover",
                modifier = Modifier.graphicsLayer { alpha = coverAlpha },
            ) { (id, thumb) -> Artwork(thumb, side, seed = id) }
            val style = rememberStyle(track)
            Box(Modifier.graphicsLayer { alpha = coverAlpha }) { StyleTag(style, side) }
            // Pendant un mix DJ, les platines prennent la place de la pochette.
            Box(Modifier.graphicsLayer { alpha = coverAlpha }) { com.ttroyal.mamusique.ui.components.DjScene(side, accent) }
            androidx.compose.animation.AnimatedVisibility(
                showLyrics && lyrics.available,
                enter = androidx.compose.animation.fadeIn(tween(250)),
                exit = androidx.compose.animation.fadeOut(tween(250)),
            ) {
                com.ttroyal.mamusique.ui.components.LyricsView(
                    track,
                    lyrics,
                    positionMs = player::positionMs,
                    onSeek = { player.seekTo(it); positionMs = it },
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }

        Column {
            Row(verticalAlignment = Alignment.Bottom) {
                Text(track.title, fontSize = 26.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(bottom = 4.dp))
                val actions = LocalTrackActions.current
                if (actions != null && !track.isOnAir) {
                    IconButton(onClick = { actions.open(track, null) }) {
                        Icon(Icons.AutoMirrored.Filled.PlaylistAdd, "Ajouter à une playlist", tint = AppColors.Text)
                    }
                }
                // « Je n'aime pas » : pouce vers le bas, à gauche du cœur (même règle que sur PC).
                val disliked by com.ttroyal.mamusique.api.Dislikes.ids.collectAsState()
                val isDisliked = track.id in disliked
                if (!track.isOnAir) IconButton(onClick = {
                    val next = !isDisliked
                    com.ttroyal.mamusique.api.Dislikes.set(track, next)
                    if (next) {
                        if (liked == true) {
                            liked = false
                            scope.launch { runCatching { api.setLiked(listOf(track.id), false) }.onSuccess { EventLog.like(track, false); PageCache.refresh("liked") } }
                        }
                        PageCache.refresh("mix", "home")
                        Toast.makeText(context, "Tu ne verras plus ce titre dans ton mix", Toast.LENGTH_SHORT).show()
                        if (state.hasNext) player.next()
                    }
                }) {
                    Icon(
                        if (isDisliked) Icons.Filled.ThumbDown else Icons.Outlined.ThumbDown,
                        if (isDisliked) "Annuler « Je n'aime pas »" else "Je n'aime pas",
                        tint = if (isDisliked) accent else AppColors.Text,
                    )
                }
                liked?.let { isLiked ->
                    IconButton(onClick = {
                        val next = !isLiked
                        liked = next
                        if (track.isOnAir) {
                            OnAir.like(track, next)
                            val what = if (track.isRadio) (if (next) "Ajoutée à tes radios" else "Retirée de tes radios") else if (next) "Podcast suivi" else "Podcast retiré"
                            Toast.makeText(context, what, Toast.LENGTH_SHORT).show()
                            return@IconButton
                        }
                        scope.launch {
                            runCatching { api.setLiked(listOf(track.id), next) }
                                .onSuccess { EventLog.like(track, next); PageCache.refresh("liked") }
                                .onFailure {
                                    liked = isLiked
                                    Toast.makeText(context, it.message ?: "Impossible d’aimer ce titre", Toast.LENGTH_LONG).show()
                                }
                        }
                    }) {
                        Icon(
                            if (isLiked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                            if (isLiked) "Retirer des likes" else "Aimer",
                            tint = if (isLiked) accent else AppColors.Text,
                        )
                    }
                }
            }
            // Sous les boutons, sur toute la largeur : les noms restent lisibles à côté de la date.
            val show = Show.of(track)
            val openShow = LocalOpenShow.current
            var released by remember(track.id) { mutableStateOf(Released.known(track)) }
            LaunchedEffect(track.id) {
                if (track.isOnAir || released != null) return@LaunchedEffect
                delay(600) // rien à demander pour les titres passés vite
                released = runCatching { Released.on(track) }.getOrNull()
            }
            // Un nom trop long est coupé, jamais la date de sortie.
            Row {
                // Chaque artiste est touchable séparément.
                com.ttroyal.mamusique.ui.components.ArtistLinks(
                    track.artist, track.artistId, track.id, AppColors.OnHeaderMuted, 15.sp,
                    modifier = Modifier.weight(1f, fill = false).then(show?.let { s -> Modifier.clickable(role = Role.Button, onClickLabel = "Voir le podcast") { openShow?.invoke(s) } } ?: Modifier),
                    onOpen = { id, name -> onArtist(id, name, track.id) },
                )
                released?.let { Released.text(it) }?.let { Text(" · $it", color = AppColors.OnHeaderMuted, fontSize = 15.sp, maxLines = 1, softWrap = false) }
            }
            if (AudioQuality.shown && !track.isOnAir && away?.sounding != true) {
                var quality by remember(track.id) { mutableStateOf(AudioQuality.known(track)) }
                LaunchedEffect(track.id) {
                    delay(1_500) // les titres passés vite ne coûtent pas de requête
                    if (quality == null) quality = runCatching { AudioQuality.of(track) }.getOrNull()
                }
                quality?.let { Text(it, color = AppColors.OnHeaderMuted, fontSize = 12.sp, maxLines = 1, modifier = Modifier.padding(top = 3.dp)) }
            }
        }

        Column {
            val fraction = if (track.isRadio) 1f else if (durationMs > 0) (positionMs.toFloat() / durationMs).coerceIn(0f, 1f) else 0f
            val shownMs = dragging?.let { (it * durationMs).toLong() } ?: positionMs
            // Barre « Vague douce » (maquette choisie) : vagues sur la partie lue, pouce creux.
            WaveSeekBar(
                fraction = fraction,
                playing = state.isPlaying,
                background = bg,
                valueText = if (track.isRadio) "En direct" else "${formatDuration(shownMs / 1000.0)} sur ${formatDuration(durationMs / 1000.0)}",
                enabled = durationMs > 0 && !track.isRadio,
                onPreview = { dragging = it },
                onSeek = { f ->
                    val ms = (f * durationMs).toLong()
                    player.seekTo(ms)
                    positionMs = ms
                },
            )
            Spacer(Modifier.height(8.dp))
            if (track.isRadio) Text("En direct", color = accent, fontSize = 12.sp, fontWeight = FontWeight.Bold)
            else Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(formatDuration(shownMs / 1000.0), color = AppColors.OnHeaderMuted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, style = androidx.compose.ui.text.TextStyle(fontFeatureSettings = "tnum"))
                Text(formatDuration(durationMs / 1000.0), color = AppColors.OnHeaderMuted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, style = androidx.compose.ui.text.TextStyle(fontFeatureSettings = "tnum"))
            }
        }

        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = player::toggleShuffle) {
                Icon(Icons.Filled.Shuffle, if (state.shuffle) "Désactiver l’aléatoire" else "Aléatoire", tint = if (state.shuffle) accent else AppColors.Text)
            }
            IconButton(onClick = player::previous, modifier = Modifier.size(52.dp)) {
                Icon(Icons.Filled.SkipPrevious, "Précédent", tint = AppColors.Text, modifier = Modifier.size(34.dp))
            }
            Box(
                Modifier
                    .size(72.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .background(AppColors.Text)
                    .clickable(role = Role.Button, onClick = player::toggle),
                contentAlignment = Alignment.Center,
            ) {
                PlayPauseIcon(state.isPlaying, state.isBuffering, AppColors.Header, icon = 36.dp, loader = 34.dp, stroke = 3.5.dp)
            }
            IconButton(onClick = player::next, enabled = state.hasNext, modifier = Modifier.size(52.dp)) {
                Icon(Icons.Filled.SkipNext, "Suivant", tint = if (state.hasNext) AppColors.Text else AppColors.OnHeaderMuted, modifier = Modifier.size(34.dp))
            }
            IconButton(onClick = player::cycleRepeat) {
                val (icon, label) = when (state.repeatMode) {
                    Player.REPEAT_MODE_ONE -> Icons.Filled.RepeatOne to "Répéter le titre"
                    Player.REPEAT_MODE_ALL -> Icons.Filled.Repeat to "Répéter la file"
                    else -> Icons.Filled.Repeat to "Répéter"
                }
                Icon(icon, label, tint = if (state.repeatMode == Player.REPEAT_MODE_OFF) AppColors.Text else accent)
            }
        }

        // Hauteur gardée sans le bouton : la pochette ne bouge pas d'un titre à l'autre.
        Row(
            Modifier.fillMaxWidth().heightIn(min = com.ttroyal.mamusique.ui.components.LYRICS_BUTTON_HEIGHT).clickable { showQueue = true },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                state.next?.let { "À suivre : ${it.title}" } ?: "Fin de la file",
                fontSize = 12.sp,
                color = AppColors.OnHeaderMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(end = 12.dp),
            )
            if (lyrics.available) com.ttroyal.mamusique.ui.components.LyricsButton(showLyrics, accent) {
                showLyrics = it
                playerPrefs.edit().putBoolean("lyrics", it).apply()
            }
        }
        state.error?.let { Text(it, color = AppColors.Danger, fontSize = 13.sp) }
    }

    if (showQueue) {
        ModalBottomSheet(
            onDismissRequest = { showQueue = false },
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false),
            containerColor = AppColors.Surface,
        ) {
            Text("File d’attente", fontSize = 18.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.padding(horizontal = 18.dp, vertical = 8.dp))
            state.current?.let { TrackRow(it, onClick = {}, active = true) }
            val party = com.ttroyal.mamusique.MaMusiqueApp.instance.party
            val soiree by party.state.collectAsState()
            QueueList(state, player::moveInQueue, player::removeFromQueue, soiree.addedBy, Modifier.heightIn(max = 480.dp), onPlay = player::playIndex)
        }
    }
}
