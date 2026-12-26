package com.ttroyal.mamusique.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.player.PlayerUiState
import com.ttroyal.mamusique.playlists.rememberPlayerLook
import com.ttroyal.mamusique.ui.theme.AppColors

/** Hauteur de la carte du bas. Les pages passent derrière : elles laissent cette place à la fin de leur contenu. */
val LocalDock = compositionLocalOf { 0.dp }

/** Marges d'une page qui défile derrière la carte du bas. */
@Composable
fun pagePadding(top: Dp = 0.dp) = PaddingValues(top = top, bottom = LocalDock.current + 24.dp)

/** Icône d'onglet : un contour, et une partie qui se teinte quand l'onglet est ouvert. */
class TabIcon(fill: String, more: String = "") {
    val fill = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .addPath(addPathNodes(fill), fill = SolidColor(Color.White)).build()
    val line = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .addPath(addPathNodes(fill + more), stroke = SolidColor(Color.White), strokeLineWidth = 1.9f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round).build()
}

/** Mêmes tracés que web/public/js/tab-icons.js. */
object TabIcons {
    val Home = TabIcon("M4 11l8-7 8 7v8a1.5 1.5 0 0 1-1.5 1.5H15V15H9v5.5H5.5A1.5 1.5 0 0 1 4 19z")
    val Search = TabIcon("M10.5 4a6.5 6.5 0 1 0 0 13a6.5 6.5 0 0 0 0-13z", "M20 20l-4.8-4.8")
    val Radio = TabIcon(
        "M5.5 9h13A1.5 1.5 0 0 1 20 10.5v8a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5v-8A1.5 1.5 0 0 1 5.5 9z",
        "M7 9l9.5-5M10.5 14.5a1.75 1.75 0 1 1-3.5 0a1.75 1.75 0 0 1 3.5 0zM14 13h3M14 16h3",
    )
    val Podcasts = TabIcon("M12 3.5a3.5 3.5 0 0 0-3.5 3.5v4a3.5 3.5 0 0 0 7 0V7A3.5 3.5 0 0 0 12 3.5z", "M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5v3")
    val Library = TabIcon("M4 4.5h4v15H4zM8 4.5h4v15H8zM14.2 6l3.7-1l3.3 14l-3.7 1z")
}

/**
 * Bas de l'écran : bandeaux, mini-lecteur et onglets, par-dessus la page. Un fondu adoucit le haut, et
 * [onHeight] donne la place prise, sans ce fondu.
 */
@Composable
fun BottomDock(modifier: Modifier = Modifier, onHeight: (Dp) -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val density = LocalDensity.current
    val below = maxOf(14.dp, WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding())
    Column(
        modifier
            .fillMaxWidth()
            .onSizeChanged { onHeight(with(density) { it.height.toDp() } - FADE) }
            .drawBehind {
                val solid = (below + 56.dp).toPx()
                drawRect(Brush.verticalGradient(listOf(Color.Transparent, AppColors.Bg), startY = 0f, endY = (size.height - solid).coerceAtLeast(1f)))
            }
            .padding(start = 10.dp, end = 10.dp, top = FADE, bottom = below),
        content = content,
    )
}
private val FADE = 20.dp

data class NavTab(val route: String, val label: String, val icon: TabIcon)

/** Le mini-lecteur et les onglets, en une seule carte qui flotte au-dessus de la page. Sans musique, il ne reste que les onglets. */
@Composable
fun Dock(tabs: List<NavTab>, current: String?, state: PlayerUiState, player: PlayerConnection, onOpenPlayer: () -> Unit, onSelect: (NavTab) -> Unit, modifier: Modifier = Modifier) {
    val look = rememberPlayerLook(state.playlist)
    val own = look.playerBar.takeIf { state.current != null }
    val tint by animateColorAsState(own ?: AppColors.MiniPlayer, tween(450), label = "dock")
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(26.dp)).background(tint).pointerInput(Unit) {}) { // un appui entre deux onglets ne traverse pas
        MiniPlayer(state, player, look, onOpenPlayer)
        TabBar(tabs, current, tint, onSelect)
    }
}

@Composable
private fun TabBar(tabs: List<NavTab>, current: String?, tint: Color, onSelect: (NavTab) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxWidth().background(lerp(AppColors.Bg, tint, 0.62f)).padding(6.dp)) {
        val cell = maxWidth / tabs.size
        val at = tabs.indexOfFirst { it.route == current }
        val x by animateDpAsState(cell * at.coerceAtLeast(0), tween(280), label = "onglet")
        if (at >= 0) Box(Modifier.offset(x = x).width(cell).height(54.dp).clip(RoundedCornerShape(18.dp)).background(lerp(tint, Color.White, 0.07f)))
        // Le nom le plus long tient dans sa case, quels que soient l'écran et la taille de texte choisie.
        val size = with(LocalDensity.current) { minOf(11.dp, cell * 0.153f).toSp() }
        Row {
            tabs.forEachIndexed { i, tab ->
                val on = i == at
                val ink = if (on) AppColors.Text else AppColors.MiniPlayerMuted
                val filled by animateFloatAsState(if (on) 0.35f else 0f, tween(200), label = "teinte")
                Column(
                    Modifier.weight(1f).height(54.dp).clip(RoundedCornerShape(18.dp)).selectable(on, role = Role.Tab) { onSelect(tab) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
                ) {
                    Box {
                        Icon(tab.icon.fill, null, tint = ink.copy(alpha = filled), modifier = Modifier.size(24.dp))
                        Icon(tab.icon.line, null, tint = ink, modifier = Modifier.size(24.dp))
                    }
                    Text(tab.label, color = ink, fontSize = size, lineHeight = 1.3.em, letterSpacing = (-0.018).em, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                }
            }
        }
    }
}
