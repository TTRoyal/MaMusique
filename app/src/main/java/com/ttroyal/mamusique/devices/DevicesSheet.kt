package com.ttroyal.mamusique.devices

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Devices
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Smartphone
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.player.PlayerUiState
import com.ttroyal.mamusique.playlists.rememberPlayerLook
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.AppShapes
import com.ttroyal.mamusique.ui.theme.formatDuration
import kotlinx.coroutines.delay

private val Device.icon: ImageVector get() = if (phone) Icons.Filled.Smartphone else Icons.Filled.Computer

private fun what(t: Track?) = if (t == null) "Rien en lecture" else "${t.title} · ${t.artist}"

/** Position de l'autre appareil, qui avance toute seule. */
@Composable
private fun positionOf(s: Playback): Double {
    var position by remember(s) { mutableDoubleStateOf(s.position()) }
    LaunchedEffect(s) {
        while (s.playing) {
            position = s.position()
            delay(500)
        }
    }
    return position
}

@Composable
fun DevicesButton(devices: Devices, tint: Color = AppColors.Text) {
    IconButton(onClick = { devices.sheet.value = true }) { Icon(Icons.Filled.Devices, "Tes appareils", tint = tint) }
}

@Composable
private fun PlayPause(d: Device, playing: Boolean, devices: Devices, size: Int) {
    Box(
        Modifier.size(size.dp).clip(RoundedCornerShape((size * 0.32f).dp)).background(AppColors.Text)
            .clickable(role = Role.Button) { devices.play(d, !playing) },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Lecture",
            tint = AppColors.Bg, modifier = Modifier.size((size / 2).dp),
        )
    }
}

/** Mini-lecteur quand c'est l'autre appareil qui joue : ses boutons le pilotent. */
@Composable
fun RemoteMiniPlayer(d: Device, devices: Devices) {
    val s = d.state ?: return
    val track = s.track ?: return
    val position = positionOf(s)
    val look = rememberPlayerLook(s.playingPlaylist)
    val accent = look.accent ?: AppColors.Accent
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = 10.dp, end = 10.dp, bottom = 8.dp)
            .clip(RoundedCornerShape(AppShapes.Card))
            .background(look.playerBar ?: AppColors.MiniPlayer)
            .clickable(onClickLabel = "Piloter ${d.name}") { devices.sheet.value = true },
    ) {
        Row(Modifier.padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Artwork(track.thumbnail, 40.dp, radius = 14.dp, seed = track.id)
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(track.title, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    Icon(d.icon, null, tint = accent, modifier = Modifier.size(13.dp))
                    Text("En écoute sur ${d.name}", fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = accent, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            DevicesButton(devices, accent)
            PlayPause(d, s.playing, devices, 44)
        }
        val fraction = if (s.duration > 0) (position / s.duration).toFloat().coerceIn(0f, 1f) else 0f
        Box(Modifier.fillMaxWidth().padding(horizontal = 14.dp).height(2.dp).background(if (look.playerBar != null) AppColors.Text.copy(alpha = 0.2f) else AppColors.ProgressTrack)) {
            Box(Modifier.fillMaxWidth(fraction).height(2.dp).background(AppColors.Text))
        }
        Spacer(Modifier.height(6.dp))
    }
}

/** « Tes appareils » : piloter celui qui joue, reprendre sa lecture ici ou lui envoyer la sienne. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DevicesSheet(devices: Devices, here: PlayerUiState) {
    val open by devices.sheet.collectAsState()
    if (!open) return
    val list by devices.list.collectAsState()
    val followed by devices.followed.collectAsState()
    val error by devices.error.collectAsState()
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
            Text("Tes appareils", fontSize = 22.sp, fontWeight = FontWeight.ExtraBold)
            followed?.let { Remote(it, devices) }
            DeviceRow(
                Icons.Filled.Smartphone, "Ici", if (here.isPlaying) what(here.current) else "Cet appareil",
                active = followed == null, enabled = true, onClick = { devices.follow(null) },
            )
            for (d in list) {
                val track = d.state?.track
                val sub = when {
                    !d.online -> "Hors ligne · ${what(track)}"
                    d.playing || track == null -> what(track)
                    else -> "En pause · ${what(track)}"
                }
                DeviceRow(d.icon, d.name, sub, active = followed?.id == d.id, enabled = d.online && track != null && !here.isPlaying, onClick = { devices.follow(d.id) })
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (track != null) SheetButton("Écouter ici", primary = true, Modifier.weight(1f)) { devices.take(d); close() }
                    if (d.online && !d.playing && here.current != null) SheetButton("Envoyer", primary = false, Modifier.weight(1f)) { devices.give(d); close() }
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
private fun SheetButton(text: String, primary: Boolean, modifier: Modifier, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        modifier = modifier.height(48.dp),
        colors = if (primary) ButtonDefaults.buttonColors(containerColor = AppColors.Accent, contentColor = AppColors.OnAccent)
        else ButtonDefaults.buttonColors(containerColor = AppColors.SurfaceAlt, contentColor = AppColors.Text),
    ) { Text(text, fontSize = 14.sp, fontWeight = FontWeight.Bold) }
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

/** Commandes de l'appareil qui joue. */
@Composable
private fun Remote(d: Device, devices: Devices) {
    val s = d.state ?: return
    val track = s.track ?: return
    val position = positionOf(s)
    // Pendant un glissement, le curseur suit le doigt ; la commande part quand on le lâche.
    var seek by remember(track.id) { mutableStateOf<Float?>(null) }
    var volume by remember { mutableStateOf<Float?>(null) }
    val colors = SliderDefaults.colors(thumbColor = AppColors.Text, activeTrackColor = AppColors.Accent, inactiveTrackColor = AppColors.ProgressTrack)
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(AppShapes.Card)).background(AppColors.MiniPlayer).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Artwork(track.thumbnail, 72.dp, radius = 16.dp, seed = track.id)
            Column(Modifier.weight(1f)) {
                Text(track.title, fontSize = 18.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(track.artist, fontSize = 14.sp, color = AppColors.MiniPlayerMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("En écoute sur ${d.name}", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = AppColors.Accent, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        val fraction = if (s.duration > 0) (position / s.duration).toFloat().coerceIn(0f, 1f) else 0f
        Slider(
            value = seek ?: fraction, onValueChange = { seek = it }, enabled = s.duration > 0, colors = colors,
            onValueChangeFinished = { seek?.let { devices.seek(d, it * s.duration) }; seek = null },
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(formatDuration(seek?.let { it * s.duration } ?: position), fontSize = 12.sp, color = AppColors.MiniPlayerMuted)
            Text(formatDuration(s.duration), fontSize = 12.sp, color = AppColors.MiniPlayerMuted)
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(22.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { devices.previous(d) }) { Icon(Icons.Filled.SkipPrevious, "Précédent", tint = AppColors.Text, modifier = Modifier.size(32.dp)) }
            PlayPause(d, s.playing, devices, 60)
            IconButton(onClick = { devices.next(d) }) { Icon(Icons.Filled.SkipNext, "Suivant", tint = AppColors.Text, modifier = Modifier.size(32.dp)) }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Icon(Icons.AutoMirrored.Filled.VolumeUp, "Volume de ${d.name}", tint = AppColors.Text, modifier = Modifier.size(20.dp))
            Slider(
                value = volume ?: s.volume, onValueChange = { volume = it }, colors = colors, modifier = Modifier.weight(1f),
                onValueChangeFinished = { volume?.let { devices.volume(d, it) }; volume = null },
            )
        }
    }
}
