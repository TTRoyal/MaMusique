package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.profile.PROFILE_NAME_MAX
import com.ttroyal.mamusique.ui.theme.AppColors

// Briques du menu de l'avatar et des réglages, sans état de l'app (voir AccountMenu.kt).

internal val UpToDate = Color(0xFF4FB89B)

/** DJ, Fondu ou Aucune, puis la durée ([secs], null quand il n'y en a pas). */
@Composable
internal fun TransitionPicker(labels: List<String>, selected: Int, about: String?, secs: Int?, range: IntRange, onSelect: (Int) -> Unit, onSecs: (Int) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(AppColors.Bg).padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        labels.forEachIndexed { i, label ->
            val on = i == selected
            Box(
                Modifier.weight(1f).heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).background(if (on) AppColors.Accent else Color.Transparent)
                    .selectable(on, role = Role.RadioButton) { onSelect(i) },
                contentAlignment = Alignment.Center,
            ) { Text(label, color = if (on) AppColors.OnAccent else AppColors.Text, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1) }
        }
    }
    if (about != null) Text(about, color = AppColors.TextMuted, fontSize = 13.sp, lineHeight = 19.sp, modifier = Modifier.padding(top = 14.dp))
    if (secs == null) return
    Spacer(Modifier.height(14.dp))
    SettingSlider("Durée", "Durée des transitions en secondes", secs, range, 1, "s", onSecs)
}

/** Curseur avec sa valeur en face du nom ; [onDone] quand il est lâché. */
@Composable
internal fun SettingSlider(name: String, about: String, value: Int, range: IntRange, step: Int, unit: String, onDone: (Int) -> Unit) {
    var v by remember(value) { mutableStateOf(value.toFloat()) }
    Row(Modifier.fillMaxWidth()) {
        Text(name, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
        Text("${v.toInt()} $unit", fontSize = 14.sp, fontWeight = FontWeight.ExtraBold)
    }
    Box(contentAlignment = Alignment.Center) {
        // Barre fine et bouton rond dessinés ici ; le Slider, transparent, gère le doigt et l'accessibilité.
        val part = (v - range.first) / (range.last - range.first)
        Canvas(Modifier.fillMaxWidth().height(20.dp)) {
            val thumb = size.height / 2
            val bar = 6.dp.toPx()
            val top = (size.height - bar) / 2
            val x = thumb + (size.width - 2 * thumb) * part
            drawRoundRect(AppColors.ProgressTrack, Offset(0f, top), Size(size.width, bar), CornerRadius(bar / 2))
            drawRoundRect(AppColors.Accent, Offset(0f, top), Size(x, bar), CornerRadius(bar / 2))
            drawCircle(AppColors.Text, thumb, Offset(x, size.height / 2))
        }
        val none = Color.Transparent
        Slider(
            value = v,
            onValueChange = { v = (Math.round(it / step) * step).toFloat() },
            onValueChangeFinished = { onDone(v.toInt()) },
            valueRange = range.first.toFloat()..range.last.toFloat(),
            modifier = Modifier.semantics { contentDescription = about },
            colors = SliderDefaults.colors(thumbColor = none, activeTrackColor = none, inactiveTrackColor = none, activeTickColor = none, inactiveTickColor = none),
        )
    }
}

/** La pastille et le nom ; les toucher ouvre le profil. */
@Composable
internal fun RowScope.AccountName(name: String, face: @Composable () -> Unit, onClick: () -> Unit) {
    Row(Modifier.weight(1f).clip(RoundedCornerShape(14.dp)).clickable(role = Role.Button, onClick = onClick), verticalAlignment = Alignment.CenterVertically) {
        face()
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(name, fontSize = 16.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text("Modifier mon profil", color = AppColors.TextMuted, fontSize = 13.sp)
        }
    }
}

/** Pseudo, photo et couleur de la pastille ([selected] : rang dans [colors], null étant la couleur de l'app). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ProfileForm(
    face: @Composable () -> Unit, name: String, hint: String, hasPhoto: Boolean, colors: List<Pair<String, Color?>>, selected: Int,
    onName: (String) -> Unit, onPhoto: () -> Unit, onRemove: () -> Unit, onColor: (Int) -> Unit,
) {
    var text by remember(name) { mutableStateOf(name) }
    var focused by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    // Écran fermé pendant la saisie : le pseudo est gardé aussi.
    val save by rememberUpdatedState { if (text != name) onName(text) }
    DisposableEffect(Unit) { onDispose { save() } }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        face()
        Column(Modifier.weight(1f).padding(start = 16.dp)) {
            Text("Pseudo", color = AppColors.TextMuted, fontSize = 13.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(bottom = 6.dp))
            BasicTextField(
                text, { if (it.codePointCount(0, it.length) <= PROFILE_NAME_MAX) text = it },
                Modifier.fillMaxWidth().semantics { contentDescription = "Pseudo" }.onFocusChanged { if (focused && !it.isFocused) save(); focused = it.isFocused },
                textStyle = TextStyle(color = AppColors.Text, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, fontFamily = LocalTextStyle.current.fontFamily),
                singleLine = true, cursorBrush = SolidColor(AppColors.Accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { focus.clearFocus() }),
            ) { field ->
                val shape = RoundedCornerShape(14.dp)
                Box(
                    Modifier.fillMaxWidth().heightIn(min = 46.dp).background(AppColors.Bg, shape).border(2.dp, if (focused) AppColors.Accent else Color.Transparent, shape).padding(horizontal = 14.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    if (text.isEmpty()) Text(hint, color = AppColors.TextMuted, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    field()
                }
            }
        }
    }
    FlowRow(Modifier.padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SoftButton(if (hasPhoto) "Changer la photo" else "Choisir une photo", onPhoto)
        if (hasPhoto) SoftButton("Retirer", onRemove)
    }
    if (!hasPhoto) FlowRow(Modifier.padding(top = 8.dp)) {
        colors.forEachIndexed { i, (label, c) ->
            val on = i == selected
            Box(
                Modifier.size(48.dp).clip(CircleShape).selectable(on, role = Role.RadioButton) { onColor(i) }.semantics { contentDescription = label }
                    .padding(4.dp).border(2.dp, if (on) AppColors.Text else Color.Transparent, CircleShape).padding(4.dp).background(c ?: AppColors.Accent, CircleShape),
                contentAlignment = Alignment.Center,
            ) { if (on) Icon(Icons.Filled.Check, null, tint = if (c == null) AppColors.OnAccent else AppColors.Text, modifier = Modifier.size(18.dp)) }
        }
    }
    Text(
        "Visible dans MaMusique, sur tous tes appareils. Ton compte SB'Music ne change pas.",
        color = AppColors.TextMuted, fontSize = 13.sp, lineHeight = 19.sp, modifier = Modifier.padding(top = 10.dp),
    )
}

@Composable
internal fun SoftButton(label: String, onClick: () -> Unit) {
    Box(
        Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(14.dp)).background(AppColors.SurfaceAlt).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 16.dp),
        contentAlignment = Alignment.Center,
    ) { Text(label, fontSize = 14.sp, fontWeight = FontWeight.Bold) }
}

@Composable
internal fun MenuRow(icon: ImageVector, label: String, more: Boolean = false, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(14.dp)).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = AppColors.Text, modifier = Modifier.size(20.dp))
        Text(label, fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f).padding(horizontal = 12.dp))
        if (more) Icon(Icons.Filled.ChevronRight, null, tint = AppColors.Text, modifier = Modifier.size(20.dp))
    }
}

@Composable
internal fun SettingsGroup(title: String, content: @Composable () -> Unit) {
    Text(title, color = AppColors.TextMuted, fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = 4.dp, top = 16.dp, bottom = 8.dp))
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(AppColors.Surface).padding(horizontal = 16.dp, vertical = 14.dp)) { content() }
}

@Composable
internal fun SwitchRow(name: String, note: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).toggleable(on, role = Role.Switch, onValueChange = onChange), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            Text(name, fontSize = 15.sp, fontWeight = FontWeight.Bold)
            Text(note, color = AppColors.TextMuted, fontSize = 13.sp)
        }
        Switch(
            on, null,
            colors = SwitchDefaults.colors(
                checkedTrackColor = AppColors.Accent, checkedThumbColor = AppColors.OnAccent,
                uncheckedTrackColor = AppColors.ProgressTrack, uncheckedThumbColor = AppColors.Text, uncheckedBorderColor = Color.Transparent,
            ),
        )
    }
}

/** Styles à choisir, plusieurs à la fois ; [onMore] : « Tous les styles », s'il en reste. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun StyleChips(list: List<String>, picked: List<String>, onMore: (() -> Unit)?, onToggle: (String) -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    FlowRow(Modifier.padding(top = 4.dp, bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (name in list) {
            val on = name in picked
            Box(
                Modifier.heightIn(min = 44.dp).clip(shape).background(if (on) AppColors.Accent else AppColors.SurfaceAlt)
                    .toggleable(on, role = Role.Checkbox) { onToggle(name) }.padding(horizontal = 14.dp),
                contentAlignment = Alignment.Center,
            ) { Text(name, color = if (on) AppColors.OnAccent else AppColors.Text, fontSize = 14.sp, fontWeight = FontWeight.Bold) }
        }
        if (onMore != null) Box(
            Modifier.heightIn(min = 44.dp).clip(shape).clickable(role = Role.Button, onClick = onMore).padding(horizontal = 14.dp),
            contentAlignment = Alignment.Center,
        ) { Text("Tous les styles", color = AppColors.TextMuted, fontSize = 14.sp, fontWeight = FontWeight.Bold) }
    }
}

/** État des mises à jour, avec le bouton « Vérifier » quand [onCheck] est donné. */
@Composable
internal fun UpdateRow(title: String, note: String, ok: Boolean, icon: ImageVector, onCheck: (() -> Unit)?) {
    Row(Modifier.fillMaxWidth().heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(40.dp).background(AppColors.Bg, CircleShape), contentAlignment = Alignment.Center) {
            Icon(if (ok) Icons.Filled.Check else icon, null, tint = if (ok) UpToDate else AppColors.Accent, modifier = Modifier.size(20.dp))
        }
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Text(title, fontSize = 15.sp, fontWeight = FontWeight.Bold)
            Text(note, color = AppColors.TextMuted, fontSize = 13.sp)
        }
        if (onCheck != null) SoftButton("Vérifier", onCheck)
    }
}

/** Deux cartes au choix : un nom et une précision. */
@Composable
internal fun ChoiceCards(choices: List<Pair<String, String>>, selected: Int, onSelect: (Int) -> Unit) {
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        choices.forEachIndexed { i, (name, note) ->
            val on = i == selected
            val shape = RoundedCornerShape(16.dp)
            Column(
                Modifier.weight(1f).fillMaxHeight().clip(shape).background(AppColors.Bg).border(2.dp, if (on) AppColors.Accent else AppColors.ProgressTrack, shape)
                    .selectable(on, role = Role.RadioButton) { onSelect(i) }.padding(14.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(name, fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.weight(1f))
                    if (on) Icon(Icons.Filled.Check, null, tint = AppColors.Accent, modifier = Modifier.size(18.dp))
                }
                Text(note, color = AppColors.TextMuted, fontSize = 13.sp, lineHeight = 18.sp, modifier = Modifier.padding(top = 3.dp))
            }
        }
    }
}

/** Nouveautés dépliables, une phrase par ligne. */
@Composable
internal fun NewsFold(title: String, notes: List<String>, open: Boolean, onToggle: () -> Unit) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(AppColors.Bg)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button, onClickLabel = if (open) "Replier" else "Déplier", onClick = onToggle).padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(title, fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            Icon(Icons.Filled.KeyboardArrowDown, null, tint = AppColors.Text, modifier = Modifier.size(22.dp).rotate(if (open) 180f else 0f))
        }
        if (open) {
            for (note in notes) Row(Modifier.padding(start = 14.dp, end = 14.dp, bottom = 6.dp)) {
                Text("•", fontSize = 13.sp, color = AppColors.Accent, modifier = Modifier.padding(end = 8.dp))
                Text(note, fontSize = 13.sp, lineHeight = 19.sp)
            }
            Spacer(Modifier.height(8.dp))
        }
    }
}
