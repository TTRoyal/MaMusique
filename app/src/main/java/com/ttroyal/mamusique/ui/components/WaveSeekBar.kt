package com.ttroyal.mamusique.ui.components

import android.provider.Settings
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import com.ttroyal.mamusique.ui.theme.AppColors

/** Une couche de vagues : bosses de largeur [l] et hauteur [a] (dp), défilant vers la gauche en [periodMs]. */
private class WaveLayer(val l: Float, val a: Float, val color: Color, val alpha: Float, val periodMs: Float)

private val layers = listOf(
    WaveLayer(64f, 7f, Color(0xFF5AB8FF), 0.75f, 2200f),
    WaveLayer(96f, 10f, Color(0xFF9BE7FF), 0.45f, 3400f),
    WaveLayer(140f, 8f, Color(0xFFF2F6FF), 0.30f, 4800f),
)

/**
 * Barre de progression « Vague douce » du lecteur plein écran (maquette choisie par Mathéo) :
 * vagues superposées au-dessus de la partie lue, qui défilent pendant la lecture et se figent
 * en pause, pouce creux. Tap = saut ; glisser = aperçu ([onPreview]) puis seek au relâchement.
 */
@Composable
fun WaveSeekBar(
    fraction: Float,
    playing: Boolean,
    background: Color,
    valueText: String,
    enabled: Boolean,
    onPreview: (Float?) -> Unit,
    onSeek: (Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val reduceMotion = remember {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
    // Temps d'animation : n'avance que pendant la lecture (les vagues se figent en pause).
    var timeMs by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(playing, reduceMotion) {
        if (!playing || reduceMotion) return@LaunchedEffect
        var last = withFrameMillis { it }
        while (true) {
            withFrameMillis { now ->
                timeMs = (timeMs + (now - last)) % 1_000_000f
                last = now
            }
        }
    }
    var dragging by remember { mutableFloatStateOf(-1f) }
    val thumb by animateDpAsState(if (dragging >= 0f) 30.dp else 26.dp, tween(120), label = "thumb")
    val shown = (if (dragging >= 0f) dragging else fraction).coerceIn(0f, 1f)

    Box(
        modifier
            .fillMaxWidth()
            .height(48.dp)
            .semantics {
                contentDescription = "Position dans le titre"
                stateDescription = valueText
                progressBarRangeInfo = ProgressBarRangeInfo(shown, 0f..1f)
                if (enabled) setProgress { v -> onSeek(v.coerceIn(0f, 1f)); true }
            }
            .then(
                if (!enabled) Modifier else Modifier.pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        fun f(x: Float) = (x / size.width).coerceIn(0f, 1f)
                        var value = f(down.position.x)
                        dragging = value
                        onPreview(value)
                        down.consume()
                        while (true) {
                            val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            if (!change.pressed) break
                            value = f(change.position.x)
                            dragging = value
                            onPreview(value)
                            change.consume()
                        }
                        dragging = -1f
                        onPreview(null)
                        onSeek(value)
                    }
                },
            ),
    ) {
        // Couches de vagues, avec un fondu vers le pouce (masque DstIn sur un calque à part).
        Canvas(Modifier.fillMaxSize().graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)) {
            val base = baseline()
            val pos = size.width * shown
            if (pos <= 0f) return@Canvas
            clipRect(right = pos) {
                for (layer in layers) drawWaves(layer, base, timeMs)
            }
            val fade = 56.dp.toPx()
            drawRect(
                Brush.horizontalGradient(
                    0f to Color.Black,
                    1f to Color.Transparent,
                    startX = pos - fade,
                    endX = pos,
                ),
                blendMode = BlendMode.DstIn,
            )
        }
        // Piste, partie lue et pouce.
        Canvas(Modifier.fillMaxSize()) {
            val base = baseline()
            val pos = size.width * shown
            val stroke = 6.dp.toPx()
            drawLine(AppColors.ProgressTrack, Offset(0f, base), Offset(size.width, base), stroke, StrokeCap.Round)
            if (pos > 0f) drawLine(AppColors.Accent, Offset(0f, base), Offset(pos, base), stroke, StrokeCap.Round)
            val r = thumb.toPx() / 2
            drawCircle(Color.Black.copy(alpha = 0.25f), r + 3.dp.toPx(), Offset(pos, base + 2.dp.toPx()))
            drawCircle(background, r, Offset(pos, base))
            drawCircle(AppColors.Text, r - 1.5.dp.toPx(), Offset(pos, base), style = Stroke(3.dp.toPx()))
        }
    }
}

/** Ligne de base : 12 dp au-dessus du bas de la zone de 36 dp, elle-même en bas de la zone tactile. */
private fun DrawScope.baseline() = size.height - 12.dp.toPx()

private fun DrawScope.drawWaves(layer: WaveLayer, base: Float, timeMs: Float) {
    val l = layer.l.dp.toPx()
    val a = layer.a.dp.toPx()
    val shift = ((timeMs % layer.periodMs) / layer.periodMs) * l
    val path = Path()
    var x = -shift
    path.moveTo(x, base)
    while (x < size.width) {
        // Demi-arche quadratique : sommet à la hauteur a (point de contrôle à 2a).
        path.quadraticTo(x + l / 2, base - 2 * a, x + l, base)
        x += l
    }
    path.lineTo(x, base)
    path.lineTo(-shift, base)
    path.close()
    drawPath(path, layer.color.copy(alpha = layer.alpha))
}
