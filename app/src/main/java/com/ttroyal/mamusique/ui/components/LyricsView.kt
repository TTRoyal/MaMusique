package com.ttroyal.mamusique.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.LyricLine
import com.ttroyal.mamusique.api.Lyrics
import com.ttroyal.mamusique.api.LyricsApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.isOnAir
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

/** Temps laissé à la lecture après un défilement à la main. */
private const val HANDS_OFF_MS = 4_000L

/** La ligne s'allume un peu avant d'être chantée. */
private const val LEAD_MS = 200L

val LYRICS_BUTTON_HEIGHT = 40.dp

/** Bouton « Paroles » du lecteur, allumé quand elles sont affichées. */
@Composable
fun LyricsButton(on: Boolean, accent: Color, onChange: (Boolean) -> Unit) {
    val fg = if (on) AppColors.OnAccent else AppColors.Text
    Row(
        Modifier
            .height(LYRICS_BUTTON_HEIGHT)
            .clip(RoundedCornerShape(14.dp))
            .background(if (on) accent else Color.White.copy(alpha = 0.10f))
            .toggleable(on, role = Role.Switch, onValueChange = onChange)
            .padding(horizontal = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Lyrics, null, tint = fg, modifier = Modifier.size(18.dp))
        Text("Paroles", color = fg, fontSize = 13.sp, fontWeight = FontWeight.Bold)
    }
}

/** Paroles d'un titre ; [result] est vide tant qu'on ne sait pas. */
class LyricsState {
    var result by mutableStateOf<Result<Lyrics>?>(null)
        internal set
    internal var attempt by mutableIntStateOf(0)

    /** Quelque chose à montrer. Vrai aussi si la recherche a échoué (réseau), pour pouvoir réessayer. */
    val available: Boolean
        get() = result?.let { it.isFailure || it.getOrNull() is Lyrics.Synced || it.getOrNull() is Lyrics.Plain } ?: false

    fun retry() { attempt++ }
}

/** Cherche les paroles dès que le titre est affiché : le bouton n'apparaît que s'il y en a. */
@Composable
fun rememberLyrics(track: Track): LyricsState {
    val state = remember(track.id) { LyricsState() }
    LaunchedEffect(state, state.attempt) {
        // Ni radios ni podcasts.
        if (track.isOnAir) return@LaunchedEffect
        state.result = null
        state.result = try {
            Result.success(LyricsApi.of(track))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    return state
}

/** Paroles du titre en cours, à la place de la pochette. */
@Composable
fun LyricsView(track: Track, lyrics: LyricsState, positionMs: () -> Long, onSeek: (Long) -> Unit, modifier: Modifier = Modifier) {
    Box(modifier, contentAlignment = Alignment.Center) {
        val r = lyrics.result ?: return@Box
        when (val l = r.getOrNull()) {
            null -> Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Message("Impossible de charger les paroles.")
                TextButton(onClick = lyrics::retry) { Text("Réessayer", color = AppColors.Text, fontWeight = FontWeight.Bold) }
            }
            is Lyrics.Synced -> SyncedLines(track.id, l.lines, positionMs, onSeek)
            is Lyrics.Plain -> LazyColumn(Modifier.fillMaxSize().fadedEdges(), contentPadding = PaddingValues(vertical = 24.dp)) {
                itemsIndexed(l.lines) { _, line ->
                    Text(line, fontSize = 19.sp, lineHeight = 27.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(vertical = 3.dp))
                }
            }
            // La pochette reste affichée (voir LyricsState.available).
            Lyrics.Instrumental, Lyrics.NotFound -> {}
        }
    }
}

@Composable
private fun Message(text: String) =
    Text(text, color = AppColors.OnHeaderMuted, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)

/** Lignes qui suivent la musique ; toucher une ligne y va. */
@Composable
private fun SyncedLines(id: String, lines: List<LyricLine>, positionMs: () -> Long, onSeek: (Long) -> Unit) {
    var current by remember(id) { mutableIntStateOf(-1) }
    LaunchedEffect(id) {
        while (true) {
            val pos = positionMs() + LEAD_MS
            current = lines.indexOfLast { it.atMs <= pos }
            delay(80)
        }
    }
    val list = remember(id) { LazyListState() }
    // Défilement à la main : on laisse lire, puis on recentre.
    val dragged by list.interactionSource.collectIsDraggedAsState()
    var free by remember(id) { mutableStateOf(false) }
    LaunchedEffect(dragged) {
        if (dragged) free = true else if (free) {
            delay(HANDS_OFF_MS)
            free = false
        }
    }
    var opened by remember(id) { mutableStateOf(false) }
    LaunchedEffect(id, current, free) {
        if (free || current < 0) return@LaunchedEffect
        // La marge du haut place la ligne au milieu de la zone.
        if (opened) list.animateScrollToItem(current) else list.scrollToItem(current)
        opened = true
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val half = maxHeight / 2
        LazyColumn(
            Modifier.fillMaxSize().fadedEdges(),
            state = list,
            contentPadding = PaddingValues(top = (half - 40.dp).coerceAtLeast(0.dp), bottom = half),
        ) {
            itemsIndexed(lines) { i, line ->
                val color by animateColorAsState(if (i == current) AppColors.Text else AppColors.Text.copy(alpha = 0.45f), tween(250), label = "line")
                Text(
                    line.text.ifEmpty { "♪" },
                    color = color,
                    fontSize = 24.sp,
                    lineHeight = 31.sp,
                    fontWeight = FontWeight.ExtraBold,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .clickable {
                            free = false
                            onSeek(line.atMs)
                        }
                        .padding(vertical = 9.dp),
                )
            }
        }
    }
}

/** Les lignes s'effacent vers le haut et le bas. */
private fun Modifier.fadedEdges() = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    drawRect(
        Brush.verticalGradient(0f to Color.Transparent, 0.12f to Color.Black, 0.88f to Color.Black, 1f to Color.Transparent),
        blendMode = BlendMode.DstIn,
    )
}
