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
    val thumb by animateDpAsState(if (dragging >= 0f) 22.dp else 18.dp, tween(120), label = "thumb")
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
            // Les vagues s'aplatissent aux deux bouts (début de barre et pouce) au lieu d'être coupées net.
            // Début de barre : zone d'aplatissement et fondu FIXES, ancrés au bord gauche (ils ne
            // dépendent pas de la position du pouce). Côté pouce : aplatissement court qui le suit.
            // En tout début de titre, les deux enveloppes se multiplient : la vague reste basse.
            val startRamp = 140.dp.toPx()
            val endRamp = 56.dp.toPx()
            for (layer in layers) drawWaves(layer, base, timeMs, pos, startRamp, endRamp)
            val fadeIn = 28.dp.toPx()
            val fadeOut = 40.dp.toPx()
            drawRect(
                Brush.horizontalGradient(0f to Color.Transparent, 1f to Color.Black, startX = 0f, endX = fadeIn),
                topLeft = Offset(0f, 0f),
                size = androidx.compose.ui.geometry.Size(minOf(fadeIn, pos), size.height),
                blendMode = BlendMode.DstIn,
            )
            val from = (pos - fadeOut).coerceAtLeast(0f)
            drawRect(
                Brush.horizontalGradient(0f to Color.Black, 1f to Color.Transparent, startX = pos - fadeOut, endX = pos),
                topLeft = Offset(from, 0f),
                size = androidx.compose.ui.geometry.Size(pos - from, size.height),
                blendMode = BlendMode.DstIn,
            )
            // Rien au-delà du pouce.
            drawRect(Color.Transparent, topLeft = Offset(pos, 0f), size = androidx.compose.ui.geometry.Size(size.width - pos, size.height), blendMode = BlendMode.Clear)
        }
        // Piste, partie lue et pouce.
        Canvas(Modifier.fillMaxSize()) {
            val base = baseline()
            val pos = size.width * shown
            val stroke = 6.dp.toPx()
            drawLine(AppColors.ProgressTrack, Offset(0f, base), Offset(size.width, base), stroke, StrokeCap.Round)
            if (pos > 0f) drawLine(AppColors.Accent, Offset(0f, base), Offset(pos, base), stroke, StrokeCap.Round)
            val r = thumb.toPx() / 2
            // Ombre douce et centrée : un léger halo qui s'estompe, au lieu d'un disque sombre décalé.
            val halo = r + 4.dp.toPx()
            drawCircle(
                Brush.radialGradient(
                    (r / halo) to Color.Black.copy(alpha = 0.18f),
                    1f to Color.Transparent,
                    center = Offset(pos, base + 0.5.dp.toPx()),
                    radius = halo,
                ),
                halo,
                Offset(pos, base + 0.5.dp.toPx()),
            )
            drawCircle(background, r, Offset(pos, base))
            drawCircle(AppColors.Text, r - 1.25.dp.toPx(), Offset(pos, base), style = Stroke(2.5.dp.toPx()))
        }
    }
}

/** Ligne de base : 12 dp au-dessus du bas de la zone de 36 dp, elle-même en bas de la zone tactile. */
private fun DrawScope.baseline() = size.height - 12.dp.toPx()

private fun DrawScope.drawWaves(layer: WaveLayer, base: Float, timeMs: Float, end: Float, startRamp: Float, endRamp: Float) {
    val l = layer.l.dp.toPx()
    val a = layer.a.dp.toPx()
    val shift = ((timeMs % layer.periodMs) / layer.periodMs) * l
    val step = 1.5.dp.toPx()
    fun smooth(t: Float): Float { val c = t.coerceIn(0f, 1f); return c * c * (3f - 2f * c) }
    val path = Path()
    path.moveTo(0f, base)
    var x = 0f
    while (true) {
        val px = minOf(x, end)
        // Arche parabolique de hauteur a (même forme que la demi-arche quadratique d'origine).
        val t = (((px + shift) % l) + l) % l / l
        val arch = 4f * a * t * (1f - t)
        // Enveloppe : 0 au début de la barre et au pouce, 1 au milieu.
        // Au début, la courbe monte lentement (puissance 2) : la vague finit presque plate.
        val inEnv = if (startRamp <= 0f) 0f else smooth(px / startRamp).let { it * it }
        val outEnv = if (endRamp <= 0f) 0f else smooth((end - px) / endRamp)
        val env = inEnv * outEnv
        path.lineTo(px, base - arch * env)
        if (px >= end) break
        x += step
    }
    path.lineTo(end, base)
    path.close()
    drawPath(path, layer.color.copy(alpha = layer.alpha))
}
