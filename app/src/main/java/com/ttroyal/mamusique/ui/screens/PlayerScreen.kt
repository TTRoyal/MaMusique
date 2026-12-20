package com.ttroyal.mamusique.ui.screens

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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.formatDuration
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun PlayerScreen(api: SbApi, player: PlayerConnection, onClose: () -> Unit, onArtist: (String) -> Unit) {
    val state by player.state.collectAsState()
    val track = state.current
    val scope = rememberCoroutineScope()

    if (track == null) {
        Box(Modifier.fillMaxSize().systemBarsPadding(), contentAlignment = Alignment.Center) {
            Text("Rien en lecture.", color = AppColors.TextMuted)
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
    LaunchedEffect(track.id) {
        liked = runCatching { api.areLiked(listOf(track.id)).firstOrNull() }.getOrNull()
    }

    Column(
        Modifier.fillMaxSize().systemBarsPadding().padding(horizontal = 24.dp),
    ) {
        IconButton(onClick = onClose, modifier = Modifier.padding(top = 4.dp)) {
            Icon(Icons.Filled.KeyboardArrowDown, "Fermer", tint = AppColors.Text, modifier = Modifier.size(32.dp))
        }

        BoxWithConstraints(Modifier.fillMaxWidth().padding(top = 16.dp), contentAlignment = Alignment.Center) {
            Artwork(track.thumbnail, minOf(maxWidth, 360.dp))
        }

        Row(Modifier.fillMaxWidth().padding(top = 32.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(track.title, color = AppColors.Text, fontSize = 22.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    track.artist,
                    color = AppColors.TextMuted,
                    fontSize = 16.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .padding(top = 4.dp)
                        .clickable(enabled = track.artistId != null) { track.artistId?.let(onArtist) },
                )
            }
            liked?.let { isLiked ->
                IconButton(onClick = {
                    val next = !isLiked
                    liked = next
                    scope.launch {
                        runCatching { api.setLiked(listOf(track.id), next) }.onFailure { liked = isLiked }
                    }
                }) {
                    Icon(
                        if (isLiked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                        if (isLiked) "Retirer des likes" else "Liker",
                        tint = if (isLiked) AppColors.Accent else AppColors.Text,
                        modifier = Modifier.size(28.dp),
                    )
                }
            }
        }

        val fraction = if (durationMs > 0) (positionMs.toFloat() / durationMs).coerceIn(0f, 1f) else 0f
        Slider(
            value = dragging ?: fraction,
            onValueChange = { dragging = it },
            onValueChangeFinished = {
                dragging?.let { player.seekTo((it * durationMs).toLong()); positionMs = (it * durationMs).toLong() }
                dragging = null
            },
            enabled = durationMs > 0,
            colors = SliderDefaults.colors(
                thumbColor = AppColors.Text,
                activeTrackColor = AppColors.Text,
                inactiveTrackColor = AppColors.SurfaceAlt,
            ),
            modifier = Modifier.padding(top = 20.dp),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            val shownMs = dragging?.let { (it * durationMs).toLong() } ?: positionMs
            Text(formatDuration(shownMs / 1000.0), color = AppColors.TextMuted, fontSize = 12.sp)
            Text(formatDuration(durationMs / 1000.0), color = AppColors.TextMuted, fontSize = 12.sp)
        }

        Row(
            Modifier.fillMaxWidth().padding(top = 24.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = player::previous, modifier = Modifier.size(56.dp)) {
                Icon(Icons.Filled.SkipPrevious, "Précédent", tint = AppColors.Text, modifier = Modifier.size(40.dp))
            }
            Box(
                Modifier.size(72.dp).clip(CircleShape).background(AppColors.Text).clickable(onClick = player::toggle),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    if (state.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                    if (state.isPlaying) "Pause" else "Lecture",
                    tint = AppColors.Bg,
                    modifier = Modifier.size(40.dp),
                )
            }
            IconButton(onClick = player::next, enabled = state.hasNext, modifier = Modifier.size(56.dp)) {
                Icon(
                    Icons.Filled.SkipNext, "Suivant",
                    tint = if (state.hasNext) AppColors.Text else AppColors.TextMuted,
                    modifier = Modifier.size(40.dp),
                )
            }
        }

        Spacer(Modifier.height(16.dp))
        if (state.isBuffering) Text("Chargement…", color = AppColors.TextMuted, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth())
        state.error?.let { Text(it, color = AppColors.Danger, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth()) }
    }
}
