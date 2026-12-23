package com.ttroyal.mamusique.playlists

import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.AutoAwesome
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.GridView
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material.icons.filled.Waves
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asComposePath
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.ColorUtils
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.refreshPlaylists
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import com.ttroyal.mamusique.ui.theme.Manrope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Changements en cours sur une playlist ; rien n'est gardé avant « Enregistrer ». */
class PlaylistDraft internal constructor(val id: String, val oldName: String, val image: String?, val onRenamed: (String) -> Unit) {
    val before = PlaylistStyles.get(id) ?: PlaylistStyle()
    var name by mutableStateOf(oldName)
    var style by mutableStateOf(before)
    var tab by mutableIntStateOf(0)
    var picking by mutableStateOf(false)
    var error by mutableStateOf<String?>(null)
}

/** « Personnaliser » : écran par-dessus l'app, où l'on règle une playlist. */
object PlaylistEditor {
    private val scope = MainScope()
    private val _current = MutableStateFlow<PlaylistDraft?>(null)
    val current: StateFlow<PlaylistDraft?> = _current.asStateFlow()

    fun open(id: String, name: String, image: String?, onRenamed: (String) -> Unit) {
        _current.value = PlaylistDraft(id, name, image, onRenamed)
    }

    fun cancel() {
        val d = _current.value ?: return
        _current.value = null
        if (d.style.photo != d.before.photo) PlaylistStyles.dropPhoto(d.id, d.style.photo)
    }

    fun save(api: SbApi) {
        val d = _current.value ?: return
        _current.value = null
        val style = d.style.copy(description = d.style.description.trim())
        if (style != d.before) PlaylistStyles.save(d.id, style, newPhoto = style.photo != d.before.photo)
        val name = d.name.trim()
        if (name.isEmpty() || name == d.oldName) return toast("Playlist enregistrée")
        scope.launch {
            runCatching { api.renamePlaylist(d.id, name) }
                .onSuccess { d.onRenamed(name); refreshPlaylists(d.id); toast("Playlist enregistrée") }
                .onFailure { toast(it.message ?: "Impossible de renommer") }
        }
    }

    /** Image choisie dans la galerie. */
    fun picked(d: PlaylistDraft, uri: Uri) {
        d.picking = true
        d.error = null
        scope.launch {
            val r = runCatching {
                withContext(Dispatchers.IO) { PlaylistStyles.keepPhoto(d.id, PlaylistCovers.preparePhoto(MaMusiqueApp.instance.contentResolver, uri)) }
            }
            d.picking = false
            r.onFailure { d.error = it.message ?: "Cette image ne peut pas être lue." }
            r.onSuccess { version ->
                // Écran fermé entre-temps : l'image ne servira pas.
                if (_current.value !== d) return@onSuccess PlaylistStyles.dropPhoto(d.id, version)
                if (d.style.photo != d.before.photo) PlaylistStyles.dropPhoto(d.id, d.style.photo)
                d.style = d.style.copy(kind = CoverKind.PHOTO, photo = version)
            }
        }
    }

    private fun toast(m: String) = Toast.makeText(MaMusiqueApp.instance, m, Toast.LENGTH_LONG).show()
}

@Composable
fun PlaylistEditorScreen(d: PlaylistDraft, api: SbApi) {
    val look = rememberPlaylistLook(d.id, d.image, d.style)
    val tone = look.tone ?: PlaylistColors.ALL[0].second
    val header by animateColorAsState(Color(PlaylistColors.header(tone)), tween(250), label = "editorHeader")
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri -> if (uri != null) PlaylistEditor.picked(d, uri) }
    val pickPhoto = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }

    Column(
        Modifier
            .fillMaxSize()
            .background(AppColors.Bg)
            // Rien ne doit traverser vers la page d'en dessous.
            .pointerInput(Unit) {},
    ) {
        Column(Modifier.fillMaxWidth().background(header).statusBarsPadding().padding(start = 8.dp, end = 16.dp, top = 6.dp, bottom = 18.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = PlaylistEditor::cancel) { Icon(Icons.Filled.Close, "Annuler", tint = AppColors.Text) }
                Text("Personnaliser", fontSize = 18.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.weight(1f).padding(start = 4.dp))
                val ready = d.name.isNotBlank() && !d.picking
                Box(
                    Modifier
                        .height(44.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .background(if (ready) AppColors.Accent else AppColors.SurfaceAlt)
                        .clickable(enabled = ready, role = Role.Button) { PlaylistEditor.save(api) }
                        .padding(horizontal = 18.dp),
                    contentAlignment = Alignment.Center,
                ) { Text("Enregistrer", fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, color = if (ready) AppColors.OnAccent else AppColors.TextMuted) }
            }
            Row(Modifier.padding(start = 8.dp, top = 12.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Artwork(look.cover, 124.dp, radius = AppShapes.Artwork, seed = d.id)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Field("Nom de la playlist", d.name, { d.name = it.take(100) }, 48.dp, 16, FontWeight.ExtraBold, single = true)
                    Field("Description", d.style.description, { d.style = d.style.copy(description = it.take(200)) }, 68.dp, 14, FontWeight.Normal, single = false)
                }
            }
        }
        Column(Modifier.weight(1f).imePadding().navigationBarsPadding().padding(start = 16.dp, end = 16.dp, top = 16.dp)) {
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(AppColors.Surface).padding(4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                listOf("Cover", "Couleur", "Lecture").forEachIndexed { i, label ->
                    val on = d.tab == i
                    Box(
                        Modifier
                            .weight(1f)
                            .height(44.dp)
                            .clip(RoundedCornerShape(13.dp))
                            .background(if (on) AppColors.Accent else Color.Transparent)
                            .selectable(on, role = Role.Tab) { d.tab = i },
                        contentAlignment = Alignment.Center,
                    ) { Text(label, fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, color = if (on) AppColors.OnAccent else AppColors.Text) }
                }
            }
            Spacer(Modifier.height(6.dp))
            androidx.compose.runtime.key(d.tab) {
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(top = 12.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    when (d.tab) {
                        0 -> CoverTab(d, tone, pickPhoto)
                        1 -> ColorTab(d, tone)
                        else -> PlayTab(d)
                    }
                }
            }
        }
    }
}

/* ---------- Onglets ---------- */

@Composable
private fun CoverTab(d: PlaylistDraft, tone: Int, pickPhoto: () -> Unit) {
    val s = d.style
    val isFirst = s.kind == CoverKind.FIRST || (s.kind == CoverKind.DEFAULT && d.image == null)
    Choices(
        listOf(
            Choice(Icons.Filled.AutoAwesome, "Dessinée", s.kind == CoverKind.DRAWN) {
                // Une cover dessinée a sa propre couleur, au départ choisie d'après la playlist.
                d.style = s.copy(kind = CoverKind.DRAWN, color = s.color ?: PlaylistColors.hex(PlaylistColors.startFor(d.id)))
            },
            Choice(Icons.Filled.Image, "Ma photo", s.kind == CoverKind.PHOTO) {
                if (s.photo != null) d.style = s.copy(kind = CoverKind.PHOTO) else if (!d.picking) pickPhoto()
            },
            Choice(Icons.Filled.GridView, "Mosaïque", s.kind == CoverKind.MOSAIC) { d.style = s.copy(kind = CoverKind.MOSAIC) },
            Choice(Icons.Filled.Album, "1er titre", isFirst) { d.style = s.copy(kind = CoverKind.FIRST) },
        ),
    )
    when (s.kind) {
        CoverKind.DRAWN -> {
            Caption("Motif")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PlaylistCovers.MOTIFS.forEach { m ->
                    Tile(m.label, s.motif == m.key, Modifier.weight(1f).aspectRatio(1f), { d.style = s.copy(motif = m.key) }) {
                        Artwork("drawn:${m.key}::${PlaylistColors.hex(tone)}", 88.dp, radius = 12.dp)
                    }
                }
            }
            Caption("Icône")
            PlaylistCovers.ICONS.chunked(4).forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEach { icon ->
                        val on = s.icon == icon.key
                        Box(
                            Modifier
                                .weight(1f)
                                .height(48.dp)
                                .clip(RoundedCornerShape(14.dp))
                                .background(if (on) AppColors.Accent else AppColors.Surface)
                                .selectable(on, role = Role.RadioButton) { d.style = s.copy(icon = icon.key) }
                                .semantics { contentDescription = icon.label },
                            contentAlignment = Alignment.Center,
                        ) { Glyph(icon.key, if (on) AppColors.OnAccent else AppColors.Text, 22.dp) }
                    }
                }
            }
        }
        CoverKind.PHOTO -> {
            Row(
                Modifier.fillMaxWidth().height(48.dp).clip(RoundedCornerShape(16.dp)).background(AppColors.SurfaceAlt)
                    .clickable(enabled = !d.picking, role = Role.Button, onClick = pickPhoto),
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Filled.Image, null, tint = AppColors.Text, modifier = Modifier.size(18.dp))
                Text("Changer d’image", fontSize = 14.sp, fontWeight = FontWeight.ExtraBold)
            }
            Note("L’image est recadrée en carré et allégée avant d’être envoyée sur ton serveur.")
        }
        CoverKind.MOSAIC -> {
            val thumbs by PlaylistImages.thumbs.collectAsState()
            Note(
                if (thumbs[d.id].orEmpty().size < 4) "Il faut quatre pochettes différentes. En attendant, c’est celle du premier titre."
                else "Les pochettes des quatre premiers titres. Elle suit la playlist quand tu la changes.",
            )
        }
        else -> Note(if (isFirst) "La pochette du premier titre." else "La cover de SB’Music.")
    }
    if (d.picking) Note("Préparation de l’image…")
    d.error?.let { Text(it, fontSize = 13.sp, color = AppColors.Danger) }
}

@Composable
private fun ColorTab(d: PlaylistDraft, tone: Int) {
    val s = d.style
    val auto = s.kind != CoverKind.DRAWN && s.color == null
    if (s.kind != CoverKind.DRAWN) {
        ToggleRow("Couleur automatique", "Tirée de la cover choisie", auto) { on -> d.style = s.copy(color = if (on) null else PlaylistColors.hex(tone)) }
    }
    PlaylistColors.ALL.chunked(4).forEach { row ->
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            row.forEach { (label, c) ->
                val on = !auto && tone == c
                Tile(label, on, Modifier.weight(1f).height(56.dp), { d.style = s.copy(color = PlaylistColors.hex(c)) }) {
                    Box(Modifier.fillMaxSize().background(Color(c)), contentAlignment = Alignment.Center) {
                        if (on) Icon(Icons.Filled.Check, null, tint = Color.White)
                    }
                }
            }
        }
    }
    var custom by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(AppColors.Surface)) {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button) { custom = !custom }.height(52.dp).padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Autre couleur", fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            Box(Modifier.size(44.dp, 30.dp).clip(RoundedCornerShape(10.dp)).background(Color(tone)))
        }
        if (custom) ColorSliders(tone) { d.style = d.style.copy(color = PlaylistColors.hex(it)) }
    }
    ToggleRow("Teinter aussi le lecteur", "Pendant que cette playlist joue", s.tintPlayer) { d.style = s.copy(tintPlayer = it) }
}

@Composable
private fun ColorSliders(color: Int, onPick: (Int) -> Unit) {
    // Teinte, saturation et clarté choisies ici : relues de la couleur, elles se perdraient dans les gris.
    var hsl by remember { mutableStateOf(PlaylistColors.hsl(color)) }
    var last by remember { mutableIntStateOf(color) }
    LaunchedEffect(color) { if (color != last) { hsl = PlaylistColors.hsl(color); last = color } }
    fun at(i: Int, v: Float) = hsl.copyOf().also { it[i] = v }
    fun set(i: Int, v: Float) {
        hsl = at(i, v)
        last = ColorUtils.HSLToColor(hsl)
        onPick(last)
    }
    fun ramp(i: Int, from: Float, to: Float, n: Int) = List(n + 1) { k -> Color(ColorUtils.HSLToColor(at(i, from + (to - from) * k / n))) }
    Column(Modifier.padding(start = 14.dp, end = 14.dp, bottom = 10.dp)) {
        RampSlider("Teinte", hsl[0], 0f..359f, List(13) { Color(ColorUtils.HSLToColor(floatArrayOf(it * 30f % 360f, 0.6f, 0.5f))) }) { set(0, it) }
        RampSlider("Saturation", hsl[1], 0f..1f, ramp(1, 0f, 1f, 4)) { set(1, it) }
        // Ni trop sombre ni trop claire : le texte de la page est blanc.
        RampSlider("Clarté", hsl[2], 0.15f..0.65f, ramp(2, 0.15f, 0.65f, 4)) { set(2, it) }
    }
}

/** Curseur posé sur un dégradé qui montre ce qu'on obtient à chaque endroit. */
@Composable
private fun RampSlider(label: String, value: Float, range: ClosedFloatingPointRange<Float>, colors: List<Color>, onChange: (Float) -> Unit) {
    Box(contentAlignment = Alignment.Center) {
        Box(Modifier.fillMaxWidth().height(12.dp).clip(CircleShape).background(Brush.horizontalGradient(colors)))
        Slider(
            value = value.coerceIn(range),
            onValueChange = onChange,
            valueRange = range,
            modifier = Modifier.semantics { contentDescription = label },
            colors = SliderDefaults.colors(thumbColor = AppColors.Text, activeTrackColor = Color.Transparent, inactiveTrackColor = Color.Transparent),
        )
    }
}

@Composable
private fun PlayTab(d: PlaylistDraft) {
    val s = d.style
    fun choice(icon: ImageVector, label: String, t: Transition) = Choice(icon, label, s.transition == t) { d.style = s.copy(transition = t) }
    Caption("Transition entre les titres")
    Choices(
        listOf(
            choice(Icons.Filled.Tune, "Comme l’appli", Transition.APP),
            choice(Icons.Filled.Album, "DJ", Transition.DJ),
            choice(Icons.Filled.Waves, "Fondu", Transition.FADE),
            choice(Icons.Filled.SkipNext, "Aucune", Transition.OFF),
        ),
    )
    Note(
        when (s.transition) {
            Transition.APP -> "Suit le réglage général de MaMusique."
            Transition.DJ -> "Scratch, rembobinage, montée, écho : les titres s'enchaînent comme avec un DJ."
            Transition.FADE -> "Le titre baisse pendant que le suivant monte."
            Transition.OFF -> "Un titre finit, le suivant commence."
        },
    )
    if (s.transition == Transition.DJ || s.transition == Transition.FADE) {
        Column {
            Row {
                Text("Durée", fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                Text("${s.transitionSecs} s", fontSize = 14.sp, fontWeight = FontWeight.Bold)
            }
            Slider(
                value = s.transitionSecs.toFloat(),
                onValueChange = { d.style = d.style.copy(transitionSecs = Math.round(it)) },
                valueRange = 2f..20f,
                modifier = Modifier.semantics { contentDescription = "Durée de la transition" },
                colors = SliderDefaults.colors(thumbColor = AppColors.Text, activeTrackColor = AppColors.Accent, inactiveTrackColor = AppColors.ProgressTrack),
            )
        }
    }
    HorizontalDivider(color = AppColors.SurfaceAlt)
    ToggleRow("Toujours en aléatoire", "Le bouton Lire mélange la playlist", s.shuffle) { d.style = s.copy(shuffle = it) }
    ToggleRow("Continuer à la fin", "Avec des titres du même style", s.goOn) { d.style = s.copy(goOn = it) }
}

/* ---------- Petits composants ---------- */

@Composable
private fun Field(label: String, value: String, onChange: (String) -> Unit, height: Dp, size: Int, weight: FontWeight, single: Boolean) {
    BasicTextField(
        value = value,
        onValueChange = onChange,
        singleLine = single,
        textStyle = TextStyle(fontFamily = Manrope, fontSize = size.sp, fontWeight = weight, color = AppColors.Text, lineHeight = (size + 6).sp),
        cursorBrush = SolidColor(AppColors.Text),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
        modifier = Modifier.fillMaxWidth().semantics { contentDescription = label },
        decorationBox = { inner ->
            Box(
                Modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(14.dp)).background(Color(0x7306090F)).padding(horizontal = 14.dp, vertical = if (single) 0.dp else 11.dp),
                contentAlignment = if (single) Alignment.CenterStart else Alignment.TopStart,
            ) {
                if (value.isEmpty()) Text(label, fontSize = size.sp, color = AppColors.OnHeaderMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                inner()
            }
        },
    )
}

private class Choice(val icon: ImageVector, val label: String, val on: Boolean, val pick: () -> Unit)

/** Choix sur deux colonnes. */
@Composable
private fun Choices(list: List<Choice>) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        list.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { row.forEach { ChoiceButton(it) } }
        }
    }
}

@Composable
private fun RowScope.ChoiceButton(c: Choice) {
    val fg = if (c.on) AppColors.OnAccent else AppColors.Text
    Row(
        Modifier
            .weight(1f)
            .height(48.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(if (c.on) AppColors.Accent else AppColors.Surface)
            .selectable(c.on, role = Role.RadioButton, onClick = c.pick)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        Icon(c.icon, null, tint = fg, modifier = Modifier.size(18.dp))
        Text(c.label, fontSize = 13.sp, fontWeight = FontWeight.Bold, color = fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Vignette (motif, couleur) entourée quand elle est choisie. */
@Composable
private fun Tile(label: String, on: Boolean, modifier: Modifier, pick: () -> Unit, content: @Composable () -> Unit) {
    Box(
        modifier
            .clip(RoundedCornerShape(15.dp))
            .then(if (on) Modifier.border(2.dp, AppColors.Text, RoundedCornerShape(15.dp)) else Modifier)
            .selectable(on, role = Role.RadioButton, onClick = pick)
            .semantics { contentDescription = label }
            .padding(4.dp)
            .clip(RoundedCornerShape(12.dp)),
        contentAlignment = Alignment.Center,
    ) { content() }
}

@Composable
private fun Glyph(icon: String, color: Color, size: Dp) {
    val path = remember(icon) { PlaylistCovers.iconPath(icon).asComposePath() }
    Canvas(Modifier.size(size)) {
        scale(this.size.width / 24f, pivot = androidx.compose.ui.geometry.Offset.Zero) {
            drawPath(path, color, style = Stroke(1.9f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

@Composable
private fun Caption(text: String) = Text(text, fontSize = 13.sp, fontWeight = FontWeight.Bold, color = AppColors.TextMuted)

@Composable
private fun Note(text: String) = Text(text, fontSize = 13.sp, lineHeight = 19.sp, color = AppColors.TextMuted)

@Composable
private fun ToggleRow(title: String, subtitle: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(on, role = Role.Switch, onValueChange = onChange).padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 14.sp, fontWeight = FontWeight.Bold)
            Text(subtitle, fontSize = 12.sp, color = AppColors.TextMuted)
        }
        Spacer(Modifier.width(14.dp))
        Switch(
            checked = on,
            onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedTrackColor = AppColors.Accent, checkedThumbColor = AppColors.OnAccent,
                uncheckedTrackColor = AppColors.ProgressTrack, uncheckedThumbColor = AppColors.Text, uncheckedBorderColor = AppColors.ProgressTrack,
            ),
        )
    }
}
