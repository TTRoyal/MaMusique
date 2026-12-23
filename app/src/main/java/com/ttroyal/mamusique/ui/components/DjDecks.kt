package com.ttroyal.mamusique.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.DjStage
import com.ttroyal.mamusique.player.Gesture
import com.ttroyal.mamusique.player.MixView
import com.ttroyal.mamusique.player.smoothstep
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.sqrt

/*
 * L'animation du mode DJ (comme ui/decks.rs sur PC) : deux platines qui suivent exactement ce que
 * fait le son (scratch, rembobinage, boucles…), le fader qui passe de l'une à l'autre et les temps
 * de la mesure.
 */

/** 33 tours par minute. */
private const val DEGREES = 33.333 / 60.0 * 360.0

/** Apparaît et disparaît en douceur autour du mix. */
private fun presence(v: MixView, at: Double) =
    (smoothstep(0.0, 0.4, at) * (1.0 - smoothstep(v.end - 0.6, v.end, at))).toFloat()

/** Fader : 0 = titre sortant, 1 = titre suivant. */
private fun fader(v: MixView, at: Double): Float {
    val p = v.plan
    return when {
        p.gesture == Gesture.Blend || p.gesture == Gesture.Fade -> 0.5 * smoothstep(0.0, p.drop * 0.6, at) + 0.5 * smoothstep(p.drop, p.over, at)
        // Le fader claque à chaque coup de scratch.
        p.gesture == Gesture.Scratch && at < p.drop -> 0.5 * p.scratchLevel(at)
        else -> smoothstep(p.drop - 0.12, p.drop, at)
    }.toFloat()
}

/** Bat à chaque temps. */
private fun pulse(v: MixView, at: Double) = (at / v.plan.beat).let { exp(-(it - floor(it)) * 4.0) }.toFloat()

/** L'instant du mix, relu à chaque image. */
@Composable
private fun rememberMixTime(v: MixView): State<Double> {
    val at = remember(v) { mutableDoubleStateOf(v.at()) }
    LaunchedEffect(v) { while (true) withFrameNanos { at.doubleValue = v.at() } }
    return at
}

/** La grande scène, posée sur la pochette pendant un mix. */
@Composable
fun DjScene(side: Dp, accent: Color) {
    val v = DjStage.view.collectAsState().value ?: return
    val time = rememberMixTime(v)
    Box(
        Modifier
            .size(side)
            .graphicsLayer { alpha = presence(v, time.value) }
            .clip(RoundedCornerShape(AppShapes.Artwork))
            .background(AppColors.Bg),
    ) {
        Canvas(Modifier.fillMaxSize()) {
            // Un éclair quand le titre suivant tombe.
            val since = time.value - v.plan.drop
            if (since >= 0) drawRect(accent.copy(alpha = 0.35f * exp(-since * 3.0).toFloat()))
        }
        // Le geste, en haut.
        Text(
            "Mode DJ", Modifier.fillMaxWidth().offset(y = side * 0.055f), color = AppColors.OnHeaderMuted,
            fontSize = 12.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center,
        )
        Text(
            v.plan.gesture.label, Modifier.fillMaxWidth().offset(y = side * 0.105f), color = AppColors.Text,
            fontSize = 24.sp, fontWeight = FontWeight.ExtraBold, textAlign = TextAlign.Center, maxLines = 1,
        )
        val r = side * 0.205f
        Deck(v.from, side, side * 0.265f, r, accent, { 1f - fader(v, time.value) }, { v.plan.platterA(time.value) }, { pulse(v, time.value) }, right = false)
        Deck(v.to, side, side * 0.735f, r, accent, { fader(v, time.value) }, { v.plan.platterB(time.value) }, { pulse(v, time.value) }, right = true)
        Canvas(Modifier.fillMaxSize()) { mixer(v, time.value, accent) }
    }
}

/** Fader et les quatre temps de la mesure ; le titre suivant tombe toujours sur le premier. */
private fun DrawScope.mixer(v: MixView, at: Double, accent: Color) {
    val s = size.width
    val x0 = s * 0.3f
    val x1 = s * 0.7f
    val y = s * 0.855f
    drawRoundRect(AppColors.SurfaceAlt, Offset(x0, y - s * 0.006f), Size(x1 - x0, s * 0.012f), CornerRadius(s * 0.006f))
    val x = x0 + (x1 - x0) * fader(v, at)
    drawRoundRect(AppColors.Text, Offset(x - s * 0.018f, y - s * 0.0375f), Size(s * 0.036f, s * 0.075f), CornerRadius(s * 0.01f))
    drawLine(accent, Offset(x, y - s * 0.0235f), Offset(x, y + s * 0.0235f), s * 0.006f)
    val beat = floor((at - v.plan.drop) / v.plan.beat).toInt().mod(4)
    val pulse = pulse(v, at)
    for (i in 0 until 4) {
        val lit = i == beat
        drawCircle(if (lit) accent else AppColors.SurfaceAlt, s * if (lit) 0.011f + 0.004f * pulse else 0.009f, Offset(s * (0.5f + (i - 1.5f) * 0.045f), s * 0.945f))
    }
}

/** Une platine : le disque, son bras et le titre. `on` : à quel point on l'entend. */
@Composable
private fun Deck(track: Track, side: Dp, x: Dp, r: Dp, accent: Color, on: () -> Float, turn: () -> Double, pulse: () -> Float, right: Boolean) {
    val y = side * 0.46f
    Canvas(Modifier.fillMaxSize()) {
        // Halo au rythme de la musique, sur la platine qu'on entend.
        val k = on().coerceIn(0f, 1f)
        drawCircle(accent.copy(alpha = 0.15f + 0.85f * k), r.toPx() * (1.05f + 0.05f * pulse() * k), Offset(x.toPx(), y.toPx()), style = Stroke(size.width * 0.012f * (0.35f + k)))
    }
    Disc(track, r, turn, { 0.45f + 0.55f * on().coerceIn(0f, 1f) }, Modifier.offset(x - r, y - r))
    Canvas(Modifier.fillMaxSize()) { arm(Offset(x.toPx(), y.toPx()), r.toPx(), right, on().coerceIn(0f, 1f)) }
    Text(
        track.title, Modifier.width(side * 0.42f).offset(x - side * 0.21f, y + r + side * 0.05f), color = AppColors.Text,
        fontSize = 13.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

/** Un vinyle, avec la pochette comme étiquette. `turn` : position du disque (s). */
@Composable
private fun Disc(track: Track, r: Dp, turn: () -> Double, light: () -> Float, modifier: Modifier = Modifier) {
    Box(modifier.size(r * 2), contentAlignment = Alignment.Center) {
        Canvas(Modifier.fillMaxSize()) {
            val radius = size.width / 2
            drawCircle(Color(0xFF05070B), radius)
            for (k in listOf(0.94f, 0.86f, 0.78f, 0.70f, 0.62f)) drawCircle(Color.White.copy(alpha = 0.055f), radius * k, style = Stroke(1.dp.toPx()))
            // Deux reflets fixes à la lumière, un repère qui tourne : on voit bien le disque bouger.
            wedge(0.76f, 0.42f, 34f, 32f, Color.White.copy(alpha = 0.06f))
            wedge(0.76f, 0.42f, 214f, 32f, Color.White.copy(alpha = 0.06f))
            rotate((turn() * DEGREES).mod(360.0).toFloat()) { wedge(0.775f, 0.35f, 0f, 4f, Color.White.copy(alpha = 0.47f)) }
        }
        Box(Modifier.graphicsLayer { rotationZ = (turn() * DEGREES).mod(360.0).toFloat(); alpha = light() }) {
            Artwork(track.thumbnail, r * 1.06f, round = true, seed = track.id)
        }
        Canvas(Modifier.size(r * 0.08f)) { drawCircle(AppColors.Bg) }
    }
}

/** Secteur de couronne, centré sur `angle` (degrés). */
private fun DrawScope.wedge(middle: Float, thickness: Float, angle: Float, width: Float, color: Color) {
    val r = size.width / 2 * middle
    drawArc(
        color, angle - width / 2, width, useCenter = false, topLeft = Offset(size.width / 2 - r, size.height / 2 - r),
        size = Size(r * 2, r * 2), style = Stroke(size.width / 2 * thickness),
    )
}

/** Bras de lecture : posé sur la platine qu'on entend, relevé sur l'autre. */
private fun DrawScope.arm(c: Offset, r: Float, right: Boolean, on: Float) {
    val s = size.width
    val side = if (right) 1f else -1f
    val pivot = c + Offset(side * r * 0.98f, -r * 0.98f)
    val rest = Offset(side * 0.12f, 1f)
    val down = Offset(-side * 0.42f, 0.9f)
    val way = rest + (down - rest) * sqrt(on)
    val d = way / way.getDistance()
    val tip = pivot + d * (r * 1.05f)
    val color = AppColors.MiniPlayerMuted
    drawLine(color, pivot, tip, s * 0.009f, StrokeCap.Round)
    drawLine(color, tip - d * (r * 0.16f), tip, s * 0.02f)
    drawCircle(AppColors.SurfaceAlt, s * 0.022f, pivot)
    drawCircle(color, s * 0.010f, pivot)
}

/** Petite platine du mini-lecteur, posée sur la pochette pendant un mix. */
@Composable
fun DjMini(size: Dp, radius: Dp, accent: Color) {
    val v = DjStage.view.collectAsState().value ?: return
    val time = rememberMixTime(v)
    // Change au moment où le titre suivant tombe, pas à chaque image.
    val dropped by remember(v) { androidx.compose.runtime.derivedStateOf { time.value >= v.plan.drop } }
    Box(
        Modifier
            .size(size)
            .graphicsLayer { alpha = presence(v, time.value) }
            .clip(RoundedCornerShape(radius))
            .background(AppColors.Bg),
        contentAlignment = Alignment.Center,
    ) {
        val r = size / 2 - 3.dp
        if (dropped) Disc(v.to, r, { v.plan.platterB(time.value) }, { 1f })
        else Disc(v.from, r, { v.plan.platterA(time.value) }, { 1f })
        Canvas(Modifier.size(size - 3.dp)) {
            drawCircle(accent.copy(alpha = 0.35f + 0.65f * pulse(v, time.value)), style = Stroke(1.5.dp.toPx()))
        }
    }
}
