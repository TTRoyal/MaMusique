package com.ttroyal.mamusique.devices

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Devices
import androidx.compose.material.icons.filled.Smartphone
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.player.PlayerUiState
import com.ttroyal.mamusique.ui.theme.AppColors

/** Bleu quand le son sort d'un autre appareil. */
@Composable
fun DevicesButton(devices: Devices) {
    val away by devices.shown.collectAsState()
    IconButton(onClick = { devices.sheet.value = true }) {
        Icon(Icons.Filled.Devices, "Tes appareils", tint = if (away?.reachable == true) AppColors.Accent else AppColors.Text)
    }
}

/** Le lecteur est le même partout : ici, on choisit seulement d'où sort le son. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DevicesSheet(devices: Devices, state: PlayerUiState) {
    val open by devices.sheet.collectAsState()
    if (!open) return
    val list by devices.list.collectAsState()
    val shown by devices.shown.collectAsState()
    val error by devices.error.collectAsState()
    val from = shown?.takeIf { it.reachable }
    val any = state.current != null
    // La soirée d'un autre appareil ne se reprend que d'ici.
    val partyAway = list.any { it.party != null }
    val close = { devices.sheet.value = false }
    ModalBottomSheet(
        onDismissRequest = close,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = AppColors.Surface,
    ) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).navigationBarsPadding().padding(start = 22.dp, end = 22.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("D'où sort le son ?", fontSize = 22.sp, fontWeight = FontWeight.ExtraBold)
            Text("La musique et la file sont les mêmes partout.", fontSize = 14.sp, color = AppColors.TextMuted)
            DeviceRow(Icons.Filled.Smartphone, "Ce téléphone", if (from == null) "Le son sort d'ici" else "Mettre le son ici", active = from == null, enabled = any) {
                from?.let(devices::take)
                close()
            }
            for (d in list) {
                val active = d.id == from?.id
                val sub = if (!d.online) "Hors ligne" else if (active) "Le son sort d'ici" else "Mettre le son ici"
                DeviceRow(if (d.phone) Icons.Filled.Smartphone else Icons.Filled.Computer, d.name, sub, active, enabled = d.online && any && !partyAway) {
                    if (!active) devices.give(d)
                    close()
                }
            }
            from?.let { d ->
                // Pendant un glissement, le curseur suit le doigt ; la commande part quand on le lâche.
                var volume by remember { mutableStateOf<Float?>(null) }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Icon(Icons.AutoMirrored.Filled.VolumeUp, "Volume de ${d.name}", tint = AppColors.Text, modifier = Modifier.size(20.dp))
                    Slider(
                        value = volume ?: d.state?.volume ?: 1f, onValueChange = { volume = it }, modifier = Modifier.weight(1f),
                        onValueChangeFinished = { volume?.let { devices.setVolume(d, it) }; volume = null },
                        colors = SliderDefaults.colors(thumbColor = AppColors.Text, activeTrackColor = AppColors.Accent, inactiveTrackColor = AppColors.ProgressTrack),
                    )
                }
            }
            val e = error
            if (e != null) {
                Text(e, fontSize = 14.sp, color = AppColors.Danger)
            } else if (list.isEmpty()) {
                Text("Ouvre MaMusique sur ton PC, avec le même compte SB'Music : il apparaîtra ici.", fontSize = 15.sp, color = AppColors.TextMuted)
            }
        }
    }
}

@Composable
private fun DeviceRow(icon: ImageVector, name: String, sub: String, active: Boolean, enabled: Boolean, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(if (active) AppColors.Header else AppColors.Surface)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Icon(icon, null, tint = if (active) AppColors.Accent else AppColors.Text)
        Column(Modifier.weight(1f)) {
            Text(name, fontSize = 15.sp, fontWeight = FontWeight.Bold, color = if (active) AppColors.Accent else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(sub, fontSize = 13.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
