package com.ttroyal.mamusique.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.launch

/** Une page ouverte par-dessus les onglets (album, artiste, playlist…). */
class PageEntry(val route: String, val key: Long = System.nanoTime()) {
    /** Passe à true pour la fermer : elle glisse vers le bas puis est retirée de la pile. */
    var closing by mutableStateOf(false)
}

/**
 * Page qu'on ferme en la faisant glisser vers le bas, comme le lecteur : le geste ne part que
 * quand la liste est tout en haut (défilement imbriqué), la page suit le doigt et laisse voir
 * celle d'en dessous ; un coup rapide ou assez long la ferme, sinon elle remonte en place.
 * [closing] lance la fermeture animée, [onClosed] est appelé une fois la page sortie.
 */
@Composable
fun SwipeDownPage(
    closing: Boolean,
    onRequestClose: () -> Unit,
    onClosed: () -> Unit,
    modifier: Modifier = Modifier,
    animateIn: Boolean = true,
    content: @Composable () -> Unit,
) {
    val density = LocalDensity.current
    val threshold = with(density) { 90.dp.toPx() }
    var height by remember { mutableFloatStateOf(0f) }
    var dragY by remember { mutableFloatStateOf(0f) }
    val enter = remember { Animatable(if (animateIn) 0f else 1f) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) { enter.animateTo(1f, tween(220)) }
    LaunchedEffect(closing) {
        if (!closing) return@LaunchedEffect
        val target = if (height > 0f) height else 2000f
        animate(dragY, target, animationSpec = tween(200)) { v, _ -> dragY = v }
        onClosed()
    }
    fun settle() {
        scope.launch {
            animate(dragY, 0f, animationSpec = spring(stiffness = Spring.StiffnessMediumLow)) { v, _ -> if (!closing) dragY = v }
        }
    }
    val connection = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                // Page déjà descendue et le doigt remonte : on remonte la page avant de défiler.
                if (dragY > 0f && available.y < 0f && source == NestedScrollSource.UserInput) {
                    val used = maxOf(available.y, -dragY)
                    dragY += used
                    return Offset(0f, used)
                }
                return Offset.Zero
            }

            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                // La liste est en haut et le doigt descend encore : la page suit le doigt.
                if (available.y > 0f && source == NestedScrollSource.UserInput && !closing) {
                    dragY += available.y
                    return Offset(0f, available.y)
                }
                return Offset.Zero
            }

            override suspend fun onPreFling(available: Velocity): Velocity {
                if (dragY <= 0f) return Velocity.Zero
                if (dragY > threshold || (available.y > 700f && dragY > 8f)) onRequestClose() else settle()
                return available
            }
        }
    }
    Box(
        modifier
            .fillMaxSize()
            .onSizeChanged { height = it.height.toFloat() }
            .graphicsLayer {
                translationY = dragY
                translationX = (1f - enter.value) * size.width / 12f
                alpha = enter.value * (1f - (dragY / (size.height.coerceAtLeast(1f) * 1.5f)).coerceIn(0f, 0.4f))
            }
            .nestedScroll(connection)
            .background(AppColors.Bg),
    ) { content() }
}
