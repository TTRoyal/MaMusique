package com.ttroyal.mamusique.ui.components

import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListItemInfo
import androidx.compose.foundation.lazy.LazyListLayoutInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DragIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.PlayerUiState
import com.ttroyal.mamusique.reco.Cuts
import com.ttroyal.mamusique.reco.SharedSettings
import com.ttroyal.mamusique.reco.StyleCuts
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Un titre à venir. [place] : dans l'ordre de lecture ; [index] : dans la file. */
private data class QueueRow(val key: String, val place: Int, val index: Int, val track: Track, val auto: Boolean, /** Style coupé qui le fera sauter. */ val cut: String?)

private fun PlayerUiState.upcoming(cuts: Cuts): List<QueueRow> {
    val seen = HashMap<String, Int>()
    val from = order.indexOf(index) + 1
    return order.drop(from).mapIndexedNotNull { i, at ->
        val t = queue.getOrNull(at) ?: return@mapIndexedNotNull null
        // Un même titre peut être deux fois dans la file.
        val n = seen.merge(t.id, 1, Int::plus)
        QueueRow("${t.id}#$n", from + i, at, t, at in auto, if (at in chosen) null else cuts.why(t.id))
    }
}

/** Le titre tenu du doigt ; [rows] : l'ordre montré tant que le lecteur n'a pas suivi. */
private class QueueDrag(val list: LazyListState) {
    var rows by mutableStateOf<List<QueueRow>?>(null)
    var key by mutableStateOf<String?>(null)
    /** Haut de la ligne tenue, dans la liste. */
    var top by mutableFloatStateOf(0f)
    private var swapped: LazyListLayoutInfo? = null

    private fun info(key: String?): LazyListItemInfo? = list.layoutInfo.visibleItemsInfo.find { it.key == key }

    fun start(row: QueueRow, shown: List<QueueRow>) {
        val i = info(row.key) ?: return
        rows = shown
        top = i.offset.toFloat()
        key = row.key
    }

    /** Écart entre le doigt et la place actuelle de la ligne. */
    fun shift(row: String) = if (row == key) info(row)?.let { top - it.offset } ?: 0f else 0f

    fun swap() {
        val rows = rows ?: return
        val layout = list.layoutInfo
        // La liste n'a pas encore été redessinée depuis le dernier échange.
        if (layout === swapped) return
        val me = info(key) ?: return
        val middle = top + me.size / 2
        val target = layout.visibleItemsInfo.find { it.key != key && middle >= it.offset && middle < it.offset + it.size } ?: return
        val from = rows.indexOfFirst { it.key == key }
        val to = rows.indexOfFirst { it.key == target.key }
        if (from < 0 || to < 0) return
        // Sans ça, la liste suivrait la première ligne visible au lieu de rester en place.
        if (me.index == list.firstVisibleItemIndex || target.index == list.firstVisibleItemIndex) {
            list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset)
        }
        this.rows = rows.toMutableList().apply { add(to, removeAt(from)) }
        swapped = layout
    }

    /** Défile quand la ligne tenue approche d'un bord. */
    suspend fun autoScroll(step: Float) {
        while (key != null) {
            withFrameNanos { }
            val size = info(key)?.size ?: continue
            val layout = list.layoutInfo
            when {
                top < layout.viewportStartOffset + size / 2 -> list.scrollBy(-step)
                top + size > layout.viewportEndOffset - size / 2 -> list.scrollBy(step)
            }
            swap()
        }
    }
}

/**
 * Les titres à venir : on les glisse par la poignée et on les retire avec la croix.
 * [onMove] et [onRemove] sont faux si le titre ne peut plus changer.
 * [addedBy] : prénom de l'invité par titre. [suggestions] : titre affiché avant les suggestions.
 */
@Composable
fun QueueList(
    state: PlayerUiState,
    onMove: (from: Int, to: Int, id: String) -> Boolean,
    onRemove: (at: Int, id: String) -> Boolean,
    addedBy: Map<String, String>,
    modifier: Modifier = Modifier,
    padding: PaddingValues = PaddingValues(start = 18.dp, end = 10.dp, bottom = 24.dp),
    onPlay: ((Int) -> Unit)? = null,
    header: (@Composable (chosen: Int) -> Unit)? = null,
    suggestions: (@Composable () -> Unit)? = null,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val list = rememberLazyListState()
    val drag = remember { QueueDrag(list) }
    val received by SharedSettings.received.collectAsState()
    val learned by StyleCuts.learned.collectAsState()
    // Une soirée joue tout.
    val party = MaMusiqueApp.instance.party
    val cuts = remember(received, state.index) { if (party.active || party.shown()) Cuts() else StyleCuts.now() }
    val upcoming = remember(state.order, state.index, state.queue, state.auto, state.chosen, cuts, learned) { state.upcoming(cuts) }
    LaunchedEffect(cuts, upcoming) { if (!cuts.isEmpty) StyleCuts.learn(MaMusiqueApp.instance.server, upcoming.take(StyleCuts.AHEAD).map { it.track }) }
    val latest by rememberUpdatedState(upcoming)
    LaunchedEffect(upcoming) { if (drag.key == null) drag.rows = null }
    LaunchedEffect(drag.key) { if (drag.key != null) drag.autoScroll(step = 14f) }
    val rows = drag.rows ?: upcoming
    val tooLate = { Toast.makeText(context, "Trop tard : ce titre est déjà en train d'arriver", Toast.LENGTH_SHORT).show() }

    fun drop() {
        val shown = drag.rows
        val key = drag.key
        drag.key = null
        if (shown == null || key == null) return
        // La file a pu changer pendant le geste : on repère la place par le titre d'avant.
        val row = latest.find { it.key == key }
        val at = shown.indexOfFirst { it.key == key }
        val others = latest.filter { it.key != key }
        val before = shown.take(at).lastOrNull { r -> others.any { it.key == r.key } }
        val to = (latest.firstOrNull()?.place ?: 0) + if (before == null) 0 else others.indexOfFirst { it.key == before.key } + 1
        if (row == null || row.place == to) {
            drag.rows = null
            return
        }
        if (!onMove(row.place, to, row.track.id)) {
            drag.rows = null
            tooLate()
            return
        }
        // Le nouvel ordre revient du lecteur ; au cas où il ne changerait rien, on n'attend pas plus.
        scope.launch {
            delay(1_000)
            if (drag.key == null) drag.rows = null
        }
    }

    // Les suggestions commencent à la première qui n'est pas la ligne tenue.
    val split = rows.indexOfFirst { it.auto && it.key != drag.key }.let { if (it < 0) rows.size else it }
    LazyColumn(modifier.fillMaxWidth(), state = list, contentPadding = padding) {
        header?.let { h -> item(key = "header") { h(split) } }
        items(rows.take(split), key = { it.key }) { row -> QueueLine(row, drag, rows, addedBy[row.track.id], onPlay, ::drop) { if (!onRemove(row.place, row.track.id)) tooLate() } }
        suggestions?.let { s -> item(key = "suggestions") { s() } }
        items(rows.drop(split), key = { it.key }) { row -> QueueLine(row, drag, rows, addedBy[row.track.id], onPlay, ::drop) { if (!onRemove(row.place, row.track.id)) tooLate() } }
    }
}

@Composable
private fun QueueLine(row: QueueRow, drag: QueueDrag, shown: List<QueueRow>, by: String?, onPlay: ((Int) -> Unit)?, onDrop: () -> Unit, onRemove: () -> Unit) {
    val t = row.track
    val held = drag.key == row.key
    val rows by rememberUpdatedState(shown)
    val current by rememberUpdatedState(row)
    val drop by rememberUpdatedState(onDrop)
    Row(
        Modifier
            .zIndex(if (held) 1f else 0f)
            .graphicsLayer { translationY = drag.shift(row.key) }
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(if (held) AppColors.SurfaceAlt else Color.Transparent)
            .then(if (onPlay != null) Modifier.clickable(onClickLabel = "Lire maintenant") { onPlay(row.index) } else Modifier)
            .height(58.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(t.thumbnail, 46.dp, radius = 12.dp, seed = t.id)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(t.title, fontSize = 15.sp, fontWeight = FontWeight.Bold, color = if (row.cut != null) AppColors.TextMuted else Color.Unspecified, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                buildAnnotatedString {
                    if (by != null) {
                        withStyle(SpanStyle(color = AppColors.Accent, fontWeight = FontWeight.Bold)) { append(by) }
                        append(" · ")
                    }
                    append(if (row.cut != null) "Sauté · ${row.cut}" else t.artist)
                },
                fontSize = 13.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(onClick = onRemove, modifier = Modifier.size(44.dp)) {
            Icon(Icons.Filled.Close, "Retirer ${t.title} de la file", tint = AppColors.TextMuted, modifier = Modifier.size(18.dp))
        }
        Box(
            Modifier.size(width = 36.dp, height = 58.dp).pointerInput(row.key) {
                detectVerticalDragGestures(
                    onDragStart = { drag.start(current, rows) },
                    onDragEnd = { drop() },
                    onDragCancel = { drop() },
                ) { change, dy ->
                    if (drag.key == row.key) {
                        change.consume()
                        drag.top += dy
                        drag.swap()
                    }
                }
            },
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.DragIndicator, "Glisser pour déplacer", tint = AppColors.TextMuted, modifier = Modifier.size(22.dp)) }
    }
}

