package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DirectionsCar
import androidx.compose.material.icons.filled.Event
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.Flag
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.reco.trackFrom
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import com.ttroyal.mamusique.ui.theme.Manrope
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

// Dessin du bilan d'écoute. Le serveur envoie les chiffres et les phrases (server/src/bilan.rs) ;
// mesures communes avec web/public/bilan.css (téléphone).

private val Gold = Color(0xFFE9B44C)
private val GoldDark = Color(0xFFB8862E)
private val Sand = Color(0xFFF0DDB4)

/** Ce que les pages du bilan demandent. */
class BilanActions(
    val go: (period: String) -> Unit,
    val recap: () -> Unit,
    val share: () -> Unit,
    val soundtrack: () -> Unit,
    val title: (index: Int) -> Unit,
    val artist: (name: String) -> Unit,
    val mix: () -> Unit,
)

internal fun JSONObject.list(key: String): List<JSONObject> = optJSONArray(key)?.objects().orEmpty()
internal fun JSONArray.objects(): List<JSONObject> = (0 until length()).map { getJSONObject(it) }
internal fun JSONObject.textOrNull(key: String): String? = if (isNull(key)) null else optString(key).ifEmpty { null }
private fun JSONObject.part(key: String) = optDouble(key, 0.0).toFloat()
private fun JSONObject.color(key: String) = hex(optString(key))
private fun hex(s: String): Color = runCatching { Color(0xFF000000 or s.removePrefix("#").toLong(16)) }.getOrDefault(AppColors.Header)

@Composable
private fun T(
    text: String, size: TextUnit, weight: FontWeight = FontWeight.Normal, color: Color = AppColors.Text, modifier: Modifier = Modifier,
    line: Float = 1.35f, tight: Float = 0f, align: TextAlign? = null, lines: Int = Int.MAX_VALUE, balance: Boolean = false,
) = Text(
    text, modifier, color = color, fontSize = size, fontWeight = weight, lineHeight = line.em, letterSpacing = tight.em, textAlign = align,
    maxLines = lines, overflow = TextOverflow.Ellipsis,
    style = if (balance) LocalTextStyle.current.copy(lineBreak = LineBreak.Heading) else LocalTextStyle.current,
)

/* ---------- L'empreinte ---------- */

/** Contour d'une couche autour de (0, 0), à l'échelle d'un carré de 400 : même tracé que server/src/card.rs. */
private fun outline(v: JSONArray?, k: Float): Path {
    val p = List(24) { h ->
        val a = ((h + 0.5) * 15 - 90) * PI / 180
        val r = 58 + 105 * (v?.optDouble(h, 0.0) ?: 0.0)
        Offset((r * cos(a)).toFloat() * k, (r * sin(a)).toFloat() * k)
    }
    val t = 0.17f
    return Path().apply {
        moveTo(p[0].x, p[0].y)
        for (i in 0 until 24) {
            val a = p[(i + 23) % 24]; val b = p[i]; val c = p[(i + 1) % 24]; val e = p[(i + 2) % 24]
            cubicTo(b.x + (c.x - a.x) * t, b.y + (c.y - a.y) * t, c.x - (e.x - b.x) * t, c.y - (e.y - b.y) * t, c.x, c.y)
        }
        close()
    }
}

/** [hours] : repères d'heures autour. [onAccent] : couleurs lisibles sur le bleu clair. [hole] : couleur du fond. */
@Composable
fun BilanPrint(layers: List<JSONObject>, modifier: Modifier, hours: Boolean = false, onAccent: Boolean = false, hole: Color = AppColors.Header) {
    val measurer = rememberTextMeasurer()
    Canvas(
        modifier.aspectRatio(if (hours) 1.03f else 1f)
            .clearAndSetSemantics { contentDescription = "Empreinte : temps écouté heure par heure, une couleur par artiste" },
    ) {
        val k = size.width / if (hours) 412f else 336f
        val c = center
        if (hours) for (r in listOf(110.5f, 163f)) drawCircle(
            AppColors.OnHeaderMuted.copy(alpha = .28f), r * k, c,
            style = Stroke(1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(2 * k, 6 * k))),
        )
        layers.forEachIndexed { i, l ->
            val color = when {
                onAccent && i == layers.lastIndex -> AppColors.Text
                onAccent && i == 0 -> AppColors.MiniPlayer
                else -> l.color("color")
            }
            val path = outline(l.optJSONArray("v"), k)
            path.translate(c)
            drawPath(path, color)
        }
        drawCircle(hole, 54 * k, c)
        if (hours) for ((h, x, y) in listOf(Triple(0, 0f, -181f), Triple(6, 185f, 0f), Triple(12, 0f, 185f), Triple(18, -185f, 0f))) {
            val t = measurer.measure("$h\u00a0h", TextStyle(fontFamily = Manrope, fontWeight = FontWeight.Bold, fontSize = (14 * k).toSp(), color = AppColors.OnHeaderMuted))
            drawText(t, topLeft = Offset(c.x + x * k - t.size.width / 2f, c.y + y * k - t.size.height / 2f))
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Legend(layers: List<JSONObject>) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(18.dp, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (l in layers.reversed()) Row(verticalAlignment = Alignment.CenterVertically) {
            Dot(l.color("color"))
            Spacer(Modifier.width(8.dp))
            T(l.optString("name"), 13.sp, FontWeight.SemiBold, AppColors.OnHeaderMuted, lines = 1)
        }
    }
}

@Composable
private fun Dot(color: Color) = Box(Modifier.size(10.dp).clip(CircleShape).background(color))

/* ---------- Boutons et en-tête ---------- */

@Composable
private fun Pill(icon: ImageVector, label: String?, bg: Color, fg: Color, modifier: Modifier = Modifier, name: String? = null, onClick: () -> Unit) {
    Row(
        modifier.height(48.dp).clip(RoundedCornerShape(16.dp)).background(bg).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = if (label == null) 14.dp else 20.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, name, tint = fg, modifier = Modifier.size(20.dp))
        if (label != null) T(label, 15.sp, FontWeight.ExtraBold, fg, lines = 1)
    }
}

/** Choix entre plusieurs vues : la case active est bleue. */
@Composable
fun BilanSegments(labels: List<String>, selected: Int?, modifier: Modifier = Modifier, stretch: Boolean = false, onSelect: (Int) -> Unit) {
    val side = if (LocalDensity.current.fontScale > 1.15f) 12.dp else 20.dp // écriture agrandie dans les réglages du téléphone
    Row(modifier.clip(RoundedCornerShape(16.dp)).background(AppColors.Surface).padding(3.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        labels.forEachIndexed { i, l ->
            Box(
                Modifier.then(if (stretch) Modifier.weight(1f) else Modifier).height(44.dp).clip(RoundedCornerShape(14.dp))
                    .background(if (i == selected) AppColors.Accent else Color.Transparent)
                    .clickable(role = Role.Tab) { onSelect(i) }.padding(horizontal = side),
                contentAlignment = Alignment.Center,
            ) { T(l, 14.sp, FontWeight.ExtraBold, if (i == selected) AppColors.OnAccent else AppColors.Text, lines = 1) }
        }
    }
}

@Composable
fun BilanTop(d: JSONObject?, onBack: () -> Unit, go: (String) -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = 6.dp, end = 16.dp, top = 14.dp, bottom = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text) }
        T("Bilan", 24.sp, FontWeight.ExtraBold, modifier = Modifier.weight(1f), lines = 1)
        BilanSegments(listOf("Mois", "Année"), d?.let { if (isYear(it)) 1 else 0 }) { i -> d?.textOrNull(if (i == 0) "month" else "year")?.let(go) }
    }
}

private fun isYear(d: JSONObject) = d.optString("period").length == 4

@Composable
private fun When(d: JSONObject, go: (String) -> Unit) {
    @Composable
    fun arrow(key: String, icon: ImageVector, label: String) {
        val to = d.textOrNull(key)
        IconButton(onClick = { to?.let(go) }, enabled = to != null) {
            Icon(icon, label, tint = AppColors.OnHeaderMuted.copy(alpha = if (to == null) .35f else 1f), modifier = Modifier.size(18.dp))
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        arrow("previous", Icons.AutoMirrored.Filled.ArrowBack, "Période précédente")
        T(d.optString("label"), 14.sp, FontWeight.Bold, AppColors.OnHeaderMuted)
        arrow("next", Icons.AutoMirrored.Filled.ArrowForward, "Période suivante")
    }
}

@Composable
private fun Stats(items: List<JSONArray>) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        for (s in items) Column {
            T(s.optString(0), 24.sp, FontWeight.ExtraBold, line = 1.3f, lines = 1)
            T(s.optString(1), 13.sp, color = AppColors.OnHeaderMuted, lines = 2)
        }
    }
}

private fun stats(d: JSONObject, max: Int) = d.optJSONArray("stats")?.let { a -> (0 until min(a.length(), max)).map { a.getJSONArray(it) } }.orEmpty()

@Composable
private fun Section(title: String, content: @Composable ColumnScope.() -> Unit) {
    Column {
        T(title, 22.sp, FontWeight.ExtraBold, modifier = Modifier.padding(bottom = 14.dp))
        content()
    }
}

/* ---------- Pages ---------- */

@Composable
fun BilanBody(d: JSONObject, playing: Boolean, currentId: String?, act: BilanActions) {
    when {
        !d.optBoolean("enough") -> Early(d, act)
        isYear(d) -> Year(d, act)
        else -> Month(d, playing, currentId, act)
    }
}

@Composable
private fun Month(d: JSONObject, playing: Boolean, currentId: String?, act: BilanActions) {
    val layers = remember(d) { d.list("print") }
    Column(
        Modifier.padding(horizontal = 12.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(AppColors.Header)
            .padding(start = 18.dp, end = 18.dp, top = 8.dp, bottom = 18.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        BilanPrint(layers, Modifier.widthIn(max = 300.dp).fillMaxWidth(), hours = true)
        Legend(layers)
        When(d, act.go)
        T(d.optString("title"), 34.sp, FontWeight.ExtraBold, line = 1.1f, tight = -.02f, align = TextAlign.Center, balance = true)
        T(d.optString("text"), 15.sp, color = AppColors.OnHeaderMuted, line = 1.5f, align = TextAlign.Center)
        Stats(stats(d, 3))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Pill(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Ta bande-son", AppColors.Accent, AppColors.OnAccent, Modifier.weight(1f), onClick = act.soundtrack)
            Pill(Icons.Filled.Share, null, AppColors.ProgressTrack, AppColors.Text, name = "Partager", onClick = act.share)
        }
    }
    Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 28.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(32.dp)) {
        Section("Tes artistes") { d.list("artists").forEachIndexed { i, a -> ArtistLine(i, a) { act.artist(a.optString("name")) } } }
        Section("Tes titres") { d.list("titles").forEachIndexed { i, t -> TitleLine(i, t, currentId) { act.title(i) } } }
        d.optJSONObject("style")?.let { s -> Section("Ton style musical") { Style(s) } }
        Section("Jour par jour") { Bars(d.list("bars"), Modifier.fillMaxWidth().height(176.dp)) }
        val moments = d.list("moments")
        if (moments.isNotEmpty()) Section("Ce qui n’arrive qu’à toi") {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { moments.forEach { Moment(it) } }
        }
        T(d.optString("note"), 13.sp, color = AppColors.TextMuted, line = 1.55f)
    }
}

@Composable
private fun Line(i: Int, onClick: () -> Unit, content: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).clickable(onClick = onClick).padding(8.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        T("${i + 1}", 14.sp, FontWeight.ExtraBold, AppColors.TextMuted, Modifier.width(18.dp), align = TextAlign.Center, lines = 1)
        content()
    }
}

@Composable
private fun ArtistLine(i: Int, a: JSONObject, onClick: () -> Unit) = Line(i, onClick) {
    val name = a.optString("name")
    Artwork(a.optJSONObject("track")?.textOrNull("thumbnail"), 48.dp, round = true, seed = name)
    Column {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            T(name, 15.sp, FontWeight.Bold, modifier = Modifier.weight(1f), lines = 1)
            T(a.optString("time"), 15.sp, FontWeight.Bold, lines = 1)
        }
        Box(Modifier.padding(top = 6.dp, bottom = 4.dp).fillMaxWidth().clip(RoundedCornerShape(3.dp)).background(AppColors.SurfaceAlt)) {
            Gauge(a.part("v"), 6.dp, a.color("color"))
        }
        T(a.optString("tracks"), 12.5.sp, color = AppColors.TextMuted, lines = 1)
    }
}

@Composable
private fun Gauge(v: Float, height: Dp, color: Color) =
    Box(Modifier.fillMaxWidth(v.coerceIn(.01f, 1f)).height(height).clip(RoundedCornerShape(height / 2)).background(color))

@Composable
private fun TitleLine(i: Int, v: JSONObject, currentId: String?, onClick: () -> Unit) = Line(i, onClick) {
    val t = remember(v) { trackFrom(v.getJSONObject("track")) }
    Artwork(t.thumbnail, 48.dp, seed = t.id)
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            T(t.title, 15.sp, FontWeight.Bold, if (t.id == currentId) AppColors.AccentText else AppColors.Text, lines = 1)
            T(t.artist, 12.5.sp, color = AppColors.TextMuted, lines = 1)
        }
        Column(horizontalAlignment = Alignment.End) {
            T(v.optString("plays"), 14.sp, FontWeight.Bold, lines = 1)
            T(v.optString("time"), 12.5.sp, color = AppColors.TextMuted, lines = 1)
        }
    }
}

@Composable
private fun Moment(m: JSONObject) {
    val kind = m.optString("kind")
    val (icon, bg) = when (kind) {
        "night" -> Icons.Filled.Bedtime to AppColors.Header
        "loop" -> Icons.Filled.Repeat to Color(0xFF3A2C10)
        "heart" -> Icons.Filled.Favorite to Color(0xFF103A33)
        "car" -> Icons.Filled.DirectionsCar to Color(0xFF143F52)
        "first" -> Icons.Filled.Flag to AppColors.SurfaceAlt
        else -> Icons.Filled.Event to AppColors.SurfaceAlt
    }
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(bg).padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Icon(icon, null, tint = AppColors.Text, modifier = Modifier.size(24.dp))
        T(m.optString("title"), 16.sp, FontWeight.ExtraBold, line = 1.25f)
        T(m.optString("text"), 13.5.sp, color = if (kind == "loop") Sand else AppColors.OnHeaderMuted, line = 1.5f)
    }
}

@Composable
private fun Bars(items: List<JSONObject>, modifier: Modifier, big: Boolean = false) {
    val many = items.size > 7
    BoxWithConstraints(modifier) {
        val room = maxHeight - 58.dp // les deux textes
        Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(if (many) 3.dp else 14.dp), verticalAlignment = Alignment.Bottom) {
            for (b in items) {
                val top = b.optBoolean("top")
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                    T(b.optString("time"), if (big) 17.sp else 14.sp, FontWeight.ExtraBold, modifier = Modifier.wide(), lines = 1)
                    Spacer(Modifier.height(8.dp))
                    Box(
                        Modifier.widthIn(max = if (big) 400.dp else 88.dp).fillMaxWidth().height((room * b.part("v")).coerceAtLeast(6.dp))
                            .clip(RoundedCornerShape(if (many) 5.dp else if (big) 18.dp else 12.dp))
                            .background(if (big) (if (top) AppColors.Text else Color(0xFF5FAE9C)) else if (top) AppColors.Accent else AppColors.ProgressTrack),
                    )
                    Spacer(Modifier.height(8.dp))
                    T(b.optString("label"), if (many) 12.sp else 13.sp, if (big) FontWeight.Bold else FontWeight.Normal, if (big) AppColors.Text else AppColors.TextMuted, Modifier.wide(), lines = 1)
                }
            }
        }
    }
}

/** Un texte peut être plus large que sa colonne, sans la pousser. */
private fun Modifier.wide() = wrapContentWidth(unbounded = true)

@Composable
private fun Style(d: JSONObject) {
    val items = remember(d) { d.list("styles") }
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(AppColors.Surface).padding(20.dp)) {
        T(d.optString("title"), 28.sp, FontWeight.ExtraBold, line = 1.15f, tight = -.02f)
        T(d.optString("text"), 14.sp, color = AppColors.TextMuted, modifier = Modifier.padding(top = 6.dp, bottom = 18.dp), line = 1.5f)
        Row(Modifier.height(16.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            for (s in items) Box(Modifier.weight(s.part("v").coerceAtLeast(.02f)).fillMaxHeight().clip(RoundedCornerShape(6.dp)).background(s.color("color")))
        }
        Column(Modifier.padding(top = 18.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            for (s in items) Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Dot(s.color("color"))
                Column(Modifier.weight(1f)) {
                    T(s.optString("name"), 14.sp, FontWeight.Bold, lines = 1)
                    s.textOrNull("text")?.let { T(it, 12.5.sp, color = AppColors.TextMuted, lines = 1) }
                }
                T(s.optString("time"), 14.sp, lines = 1)
            }
        }
    }
}

@Composable
private fun Year(d: JSONObject, act: BilanActions) {
    val recap = d.optJSONObject("recap") ?: JSONObject()
    Column(
        Modifier.padding(horizontal = 12.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(AppColors.Accent).padding(20.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        BilanPrint(remember(d) { d.list("print") }, Modifier.width(200.dp), onAccent = true, hole = AppColors.Accent)
        Spacer(Modifier.height(12.dp))
        T(recap.optString("title"), 28.sp, FontWeight.ExtraBold, AppColors.OnAccent, line = 1.12f, tight = -.02f, align = TextAlign.Center, balance = true)
        T(recap.optString("text"), 14.sp, FontWeight.SemiBold, AppColors.OnAccent, Modifier.padding(top = 8.dp, bottom = 14.dp), line = 1.5f, align = TextAlign.Center)
        Pill(Icons.Filled.PlayArrow, "Lancer le récap", AppColors.OnAccent, AppColors.Text, Modifier.fillMaxWidth(), onClick = act.recap)
    }
    Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 28.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(32.dp)) {
        if (d.textOrNull("previous") != null || d.textOrNull("next") != null) Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { When(d, act.go) }
        Stats(stats(d, 4))
        Section("Ta collection d’empreintes") {
            T(
                "Une par mois. Chacune prend la forme de tes heures et la couleur de tes artistes.", 14.sp, color = AppColors.TextMuted,
                modifier = Modifier.offset(y = (-10).dp).padding(bottom = 4.dp), line = 1.45f,
            )
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                for (pair in d.list("prints").chunked(2)) Row(Modifier.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    for (m in pair) MonthTile(m, Modifier.weight(1f).fillMaxHeight(), act.go)
                }
            }
        }
        T(d.optString("note"), 13.sp, color = AppColors.TextMuted, line = 1.55f)
    }
}

@Composable
private fun MonthTile(m: JSONObject, modifier: Modifier, go: (String) -> Unit) {
    val drawn = m.optJSONArray("print") != null
    Column(
        modifier.heightIn(min = 212.dp).clip(RoundedCornerShape(20.dp))
            .then(if (drawn) Modifier.background(AppColors.Header).clickable { go(m.optString("period")) } else Modifier.dashed(AppColors.SurfaceAlt, 20.dp))
            .padding(14.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(if (drawn) 6.dp else 12.dp, Alignment.CenterVertically),
    ) {
        if (drawn) {
            BilanPrint(remember(m) { m.list("print") }, Modifier.size(130.dp))
            T(m.optString("label"), 14.sp, FontWeight.ExtraBold, align = TextAlign.Center)
            T(m.optString("title"), 12.5.sp, color = AppColors.OnHeaderMuted, align = TextAlign.Center)
        } else {
            Box(Modifier.size(48.dp).dashed(AppColors.ProgressTrack, 24.dp))
            T(m.optString("label"), 13.sp, FontWeight.Bold, AppColors.TextMuted, align = TextAlign.Center)
        }
    }
}

private fun Modifier.dashed(color: Color, radius: Dp) = drawBehind {
    val w = 1.5.dp.toPx()
    drawRoundRect(
        color, Offset(w / 2, w / 2), androidx.compose.ui.geometry.Size(size.width - w, size.height - w), CornerRadius(radius.toPx()),
        style = Stroke(w, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 4.dp.toPx()))),
    )
}

@Composable
private fun Early(d: JSONObject, act: BilanActions) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 28.dp, vertical = 40.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Canvas(Modifier.size(250.dp)) {
            val k = size.width / 400
            val dash = Stroke(2 * k, pathEffect = PathEffect.dashPathEffect(floatArrayOf(3 * k, 9 * k)))
            drawCircle(AppColors.SurfaceAlt, 170 * k, style = dash)
            drawCircle(AppColors.SurfaceAlt, 110 * k, style = dash)
            // Un premier pic, vers une heure du matin.
            drawPath(Path().apply { moveTo(200 * k, 142 * k); quadraticTo(230 * k, 96 * k, 246 * k, 154 * k); lineTo(200 * k, 200 * k); close() }, AppColors.Accent)
            drawCircle(AppColors.Surface, 58 * k)
        }
        T(d.optString("title"), 26.sp, FontWeight.ExtraBold, line = 1.2f, align = TextAlign.Center, balance = true)
        T(d.optString("text"), 15.sp, color = AppColors.TextMuted, modifier = Modifier.widthIn(max = 380.dp), line = 1.5f, align = TextAlign.Center)
        Pill(Icons.Filled.PlayArrow, "Ouvrir ton mix du jour", AppColors.Accent, AppColors.OnAccent, onClick = act.mix)
        d.textOrNull("previous")?.let { p ->
            Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).clickable { act.go(p) }.padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                T(if (isYear(d)) "Revoir l’année précédente" else "Revoir le mois précédent", 15.sp, FontWeight.Bold)
            }
        }
    }
}

/** Récap de l'année ou bilan du mois passé, dans « Pour toi ». [isNew] : pas encore ouvert. */
@Composable
fun BilanCard(b: JSONObject, isNew: Boolean, onOpen: () -> Unit) {
    Column(Modifier.width(152.dp).clickable(onClick = onOpen)) {
        Box(Modifier.size(152.dp).clip(RoundedCornerShape(AppShapes.Artwork)).background(AppColors.MiniPlayer)) {
            BilanPrint(remember(b) { b.list("print") }, Modifier.align(Alignment.Center).padding(top = 15.dp).width(118.dp), hole = AppColors.MiniPlayer)
            if (isNew) Box(Modifier.padding(10.dp).clip(RoundedCornerShape(9.dp)).background(AppColors.Text).padding(horizontal = 9.dp, vertical = 5.dp)) {
                T("Nouveau", 12.sp, FontWeight.ExtraBold, AppColors.OnAccent, line = 1.2f)
            }
        }
        // Le serveur envoie une phrase entière ; la carte n'en garde que le début.
        CardText(b.optString("title").removeSuffix(" est prêt"), b.optString("text").substringBefore(','))
    }
}

/* ---------- Récap ---------- */

/** Le récap plein écran : toucher à droite avance, à gauche recule. [card] : la carte à partager, quand elle est prête. */
@Composable
fun RecapView(d: JSONObject, card: ImageBitmap?, first: Int = 0, onClose: () -> Unit, onShare: () -> Unit, onSoundtrack: () -> Unit) {
    val slides = remember(d) { d.list("slides") }
    var at by remember(d) { mutableIntStateOf(first) }
    val s = slides.getOrNull(at) ?: return
    val kind = s.optString("kind")
    val bg = s.color("bg")
    BoxWithConstraints(Modifier.fillMaxSize().background(bg)) {
        val small = maxHeight < 740.dp
        val titleSize = if (kind == "card" || small) 34.sp else (maxWidth.value * .115f).coerceIn(30f, 46f).sp
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.weight(.35f).fillMaxHeight().tap("Écran précédent") { if (at > 0) at-- })
            Box(Modifier.weight(.65f).fillMaxHeight().tap("Écran suivant") { if (at < slides.lastIndex) at++ })
        }
        Column(
            Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().padding(start = 24.dp, end = 24.dp, top = 76.dp, bottom = 36.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) { Visual(kind, s, bg, card, small) }
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                val glyph = when {
                    kind == "night" -> Icons.Filled.Bedtime
                    s.optString("icon") == "car" -> Icons.Filled.DirectionsCar
                    else -> null
                }
                if (glyph != null) Icon(glyph, null, tint = Gold, modifier = Modifier.size(36.dp))
                T(s.optString("title"), titleSize, FontWeight.ExtraBold, line = 1.04f, tight = -.03f, balance = true)
                val soft = when (kind) { "time" -> Color(0xFFCFE9E2); "loop" -> Sand; else -> AppColors.OnHeaderMuted }
                T(s.optString("text"), if (small) 15.sp else 17.sp, FontWeight.SemiBold, soft, line = 1.45f)
                if (kind == "card") Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Pill(Icons.Filled.Share, "Partager", AppColors.Accent, AppColors.OnAccent, onClick = onShare)
                    Pill(Icons.Filled.PlayArrow, "Ta bande-son", AppColors.ProgressTrack, AppColors.Text, onClick = onSoundtrack)
                }
            }
        }
        Row(Modifier.statusBarsPadding().fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            for (i in slides.indices) Box(Modifier.weight(1f).height(28.dp).tap("Écran ${i + 1}") { at = i }.padding(end = 6.dp), contentAlignment = Alignment.Center) {
                Box(Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)).background(AppColors.Text.copy(alpha = if (i <= at) 1f else .35f)))
            }
            Spacer(Modifier.width(6.dp))
            IconButton(onClick = onClose) { Icon(Icons.Filled.Close, "Fermer", tint = AppColors.Text) }
        }
    }
}

/** Zone à toucher sans effet visible. */
@Composable
private fun Modifier.tap(label: String, onClick: () -> Unit) =
    clickable(remember { MutableInteractionSource() }, indication = null, onClickLabel = label, role = Role.Button, onClick = onClick)

@Composable
private fun Visual(kind: String, s: JSONObject, bg: Color, card: ImageBitmap?, small: Boolean) {
    when (kind) {
        "time" -> BoxWithConstraints { Bars(s.list("bars"), Modifier.fillMaxWidth().height(min(maxHeight, 300.dp)), big = true) }
        "styles" -> Column(Modifier.widthIn(max = 460.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            for (v in s.list("styles")) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    T(v.optString("name"), 16.sp, FontWeight.ExtraBold, modifier = Modifier.weight(1f), lines = 1)
                    T(v.optString("time"), 16.sp, FontWeight.ExtraBold, lines = 1)
                }
                Gauge(v.part("v"), 10.dp, v.color("color"))
            }
        }
        "titles" -> Column(Modifier.widthIn(max = 460.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            s.list("titles").forEachIndexed { i, v ->
                val t = remember(v) { trackFrom(v.getJSONObject("track")) }
                Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Artwork(t.thumbnail, 48.dp, seed = t.id)
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            T(t.title, 16.sp, FontWeight.ExtraBold, modifier = Modifier.weight(1f), lines = 1)
                            T(v.optString("time"), 16.sp, FontWeight.ExtraBold, lines = 1)
                        }
                        Gauge(v.part("v"), 10.dp, if (i == 0) Gold else Color(0xFF7FA6DE))
                    }
                }
            }
        }
        "night" -> Column(Modifier.widthIn(max = 460.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            for (v in s.list("tracks")) {
                val t = remember(v) { trackFrom(v.getJSONObject("track")) }
                Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    T(v.optString("at"), 15.sp, FontWeight.ExtraBold, Gold, Modifier.width(52.dp), lines = 1)
                    Artwork(t.thumbnail, 48.dp, seed = t.id)
                    Column {
                        T(t.title, 16.sp, FontWeight.ExtraBold, lines = 1)
                        T(t.artist, 13.5.sp, color = AppColors.OnHeaderMuted, lines = 1)
                    }
                }
            }
        }
        "loop" -> {
            val count = s.optInt("count")
            val n = min(count, 6)
            val side = if (small) 120.dp else 158.dp
            val step = if (small) 24.dp else 32.dp
            Box(Modifier.size(side + step * 5)) {
                for (i in 0 until n) Box(
                    Modifier.offset(step * i, step * i).size(side).clip(RoundedCornerShape(24.dp)).background(if (i % 2 == 0) GoldDark else Gold)
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                ) { T("${if (i == n - 1) count else i + 1}", 20.sp, FontWeight.ExtraBold, AppColors.OnAccent) }
            }
        }
        "card" -> if (card == null) CircularProgressIndicator(color = AppColors.Accent)
        else Image(card, "Ta carte à partager", Modifier.fillMaxHeight(.95f).aspectRatio(card.width.toFloat() / card.height, matchHeightConstraintsFirst = true).clip(RoundedCornerShape(24.dp)), contentScale = ContentScale.Fit)
        else -> BilanPrint(remember(s) { s.list("print") }, Modifier.widthIn(max = if (small) 280.dp else 340.dp).fillMaxWidth(), hours = true, hole = bg)
    }
}
