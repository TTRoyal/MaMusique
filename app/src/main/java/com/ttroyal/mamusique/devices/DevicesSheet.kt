package com.ttroyal.mamusique.devices

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Devices
import androidx.compose.material.icons.filled.Public
import androidx.compose.material.icons.filled.Smartphone
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.party.PartyState
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.theme.AppColors

/** Bleu quand on contrôle un autre appareil. */
@Composable
fun DevicesButton(devices: Devices, accent: Color = AppColors.Accent, size: Dp = 24.dp) {
    val away by devices.shown.collectAsState()
    IconButton(onClick = { devices.sheet.value = true }) {
        Icon(Icons.Filled.Devices, away?.let { "Appareils : tu contrôles ${it.name}" } ?: "Appareils", tint = if (away != null) accent else AppColors.Text, modifier = Modifier.size(size))
    }
}

/** Écouter ici, ou contrôler un autre appareil. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DevicesSheet(devices: Devices, player: PlayerConnection) {
    val open by devices.sheet.collectAsState()
    if (!open) return
    val all by devices.list.collectAsState()
    // App fermée : l'appareil n'est pas proposé.
    val list = all.filter { it.online }
    val shown by devices.shown.collectAsState()
    val error by devices.error.collectAsState()
    val here by player.here.collectAsState()
    // Une soirée d'ici se gère d'ici.
    val party by MaMusiqueApp.instance.party.here.collectAsState()
    val locked = party.phase != PartyState.Phase.OFF
    val close = { devices.sheet.value = false }
    ModalBottomSheet(
        onDismissRequest = close,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        containerColor = AppColors.Surface,
    ) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).navigationBarsPadding().padding(start = 16.dp, end = 16.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Appareils", fontSize = 22.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.padding(horizontal = 4.dp))
            Label("Écouter ici, les autres continuent")
            DeviceRow(Icons.Filled.Smartphone, "Ce téléphone", playingText(here.current, here.isPlaying), here.isPlaying, active = shown == null, enabled = true) {
                devices.listenHere()
                close()
            }
            if (list.isNotEmpty()) Label("Contrôler un autre appareil", Modifier.padding(top = 8.dp))
            for (d in list) {
                DeviceRow(kindIcon(d.kind), d.name, playingText(d.state?.track, d.playing), d.playing, active = d.id == shown?.id, enabled = !locked) {
                    devices.control(d)
                    close()
                }
            }
            val e = error
            if (e != null) {
                Text(e, fontSize = 14.sp, color = AppColors.Danger)
            } else if (list.isEmpty()) {
                Label("Ouvre MaMusique sur ton PC, avec le même compte SB'Music : il apparaîtra ici.")
            } else if (locked) {
                Label("Termine ta soirée pour contrôler un autre appareil.")
            }
        }
    }
}

private fun kindIcon(kind: String) = when (kind) {
    "android" -> Icons.Filled.Smartphone
    "web" -> Icons.Filled.Public
    else -> Icons.Filled.Computer
}

private fun playingText(t: Track?, playing: Boolean) = when {
    t == null -> "Rien en lecture"
    playing -> "${t.title} · ${t.artist}"
    else -> "En pause · ${t.title} · ${t.artist}"
}

@Composable
private fun Label(text: String, modifier: Modifier = Modifier) =
    Text(text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = AppColors.TextMuted, modifier = modifier.padding(horizontal = 4.dp))

@Composable
private fun DeviceRow(icon: ImageVector, name: String, sub: String, playing: Boolean, active: Boolean, enabled: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 62.dp)
            .clip(shape)
            .background(if (active) AppColors.Header else if (enabled) AppColors.SurfaceAlt else AppColors.SurfaceAlt.copy(alpha = 0.45f))
            .then(if (active) Modifier.border(2.dp, AppColors.Accent, shape) else Modifier)
            .selectable(selected = active, enabled = enabled, role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(42.dp).clip(RoundedCornerShape(14.dp)).background(Color(0xFF0F2140)), contentAlignment = Alignment.Center) {
            Icon(icon, null, tint = if (active) AppColors.Accent else if (enabled) AppColors.Text else AppColors.TextMuted, modifier = Modifier.size(22.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(name, fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, color = if (enabled) AppColors.Text else AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(sub, fontSize = 13.sp, color = AppColors.MiniPlayerMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (playing) Bars(if (active) AppColors.Accent else AppColors.Text)
        if (active) Icon(Icons.Filled.Check, null, tint = AppColors.Accent, modifier = Modifier.size(20.dp))
    }
}

/** Trois petites barres animées : cet appareil joue. */
@Composable
private fun Bars(color: Color) {
    val t = rememberInfiniteTransition(label = "bars")
    Row(Modifier.height(12.dp), horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.Bottom) {
        for (ms in listOf(900, 600, 750)) {
            val h by t.animateFloat(1f, 0.35f, infiniteRepeatable(tween(ms), RepeatMode.Reverse), label = "bar")
            Box(Modifier.width(3.dp).height(12.dp).graphicsLayer { scaleY = h; transformOrigin = TransformOrigin(0.5f, 1f) }.clip(RoundedCornerShape(1.dp)).background(color))
        }
    }
}
