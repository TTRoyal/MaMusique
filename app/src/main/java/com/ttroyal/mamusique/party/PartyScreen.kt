package com.ttroyal.mamusique.party

import android.content.Intent
import android.graphics.Bitmap
import android.os.SystemClock
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AutoAwesome
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.ttroyal.mamusique.outage.Outage
import com.ttroyal.mamusique.ui.screens.PartyOutage
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.player.PlayerUiState
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.QueueList
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.delay

private fun guestsText(n: Int) = when (n) {
    0 -> "Aucun invité"
    1 -> "1 invité"
    else -> "$n invités"
}

private fun sinceText(ms: Long): String {
    val minutes = ms / 60_000
    return when {
        minutes < 1 -> "Elle vient de commencer"
        minutes < 60 -> "En cours depuis $minutes min"
        else -> "En cours depuis ${minutes / 60} h ${(minutes % 60).toString().padStart(2, '0')}"
    }
}

/** QR code sombre sur blanc, un pixel par module, avec la marge qu'attendent les appareils photo. */
private fun qrCode(text: String): ImageBitmap {
    val m = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.MARGIN to 4))
    val dark = AppColors.OnAccent.toArgb()
    val pixels = IntArray(m.width * m.height) { i -> if (m[i % m.width, i / m.width]) dark else android.graphics.Color.WHITE }
    return Bitmap.createBitmap(pixels, m.width, m.height, Bitmap.Config.ARGB_8888).asImageBitmap()
}

/** Bandeau « soirée en cours » au-dessus du mini-lecteur : ouvre l'écran Soirée. */
@Composable
fun PartyBanner(party: PartyHost, modifier: Modifier = Modifier) {
    val s by party.state.collectAsState()
    if (s.phase != PartyState.Phase.ON) return
    Row(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(AppColors.SurfaceAlt)
            .clickable(role = Role.Button, onClickLabel = "Ouvrir la soirée") { party.screen.value = true }
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(Icons.Filled.QrCode2, null, tint = AppColors.Accent, modifier = Modifier.size(22.dp))
        Text(s.place?.let { "Soirée sur $it" } ?: "Soirée en cours", maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
        Text(if (s.offline) "Hors ligne" else guestsText(s.guests), fontSize = 13.sp, color = if (s.offline) AppColors.Danger else AppColors.TextMuted)
    }
}

/** Écran Soirée : la lancer, puis gérer la file et les invités. */
@Composable
fun PartyScreen(party: PartyHost, player: PlayerConnection, state: PlayerUiState) {
    val s by party.state.collectAsState()
    Column(
        Modifier
            .fillMaxSize()
            .background(AppColors.Bg)
            // Les touches ne doivent pas atteindre la page d'en dessous.
            .clickable(remember { MutableInteractionSource() }, indication = null) {}
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        // On vient de la lancer : le QR code d'abord. Rouverte plus tard : la file.
        var tab by remember { mutableIntStateOf(if (s.phase == PartyState.Phase.ON) 0 else 2) }
        // La soirée peut jouer sur un autre de tes appareils : on montre alors sa file.
        val remote by party.remote.collectAsState()
        val shown = remote?.takeIf { s.place != null }?.state?.let { r ->
            PlayerUiState(
                queue = r.queue, index = if (r.track == null) -1 else r.index, isPlaying = r.playing, hasNext = r.index + 1 < r.queue.size,
                order = r.queue.indices.toList(), auto = r.queue.indices.filterTo(HashSet()) { r.queue[it].id in r.auto },
            )
        }
        val outage by Outage.state.collectAsState()
        when {
            s.phase == PartyState.Phase.ON -> LiveParty(party, s, player, shown ?: state, tab) { tab = it }
            // Une soirée en cours garde son écran : elle reprend toute seule.
            s.phase == PartyState.Phase.OFF && !outage.up.ma -> {
                Row(Modifier.padding(start = 20.dp, top = 8.dp)) { CloseButton(party) }
                PartyOutage { party.screen.value = false }
            }
            else -> LaunchParty(party, s)
        }
    }
}

@Composable
private fun BigButton(
    text: String, modifier: Modifier = Modifier, icon: ImageVector? = null, height: Int = 48,
    background: Color = AppColors.SurfaceAlt, color: Color = AppColors.Text, enabled: Boolean = true, onClick: () -> Unit,
) {
    Row(
        modifier
            .height(height.dp)
            .clip(RoundedCornerShape((height * 0.36f).dp))
            .background(if (enabled) background else background.copy(alpha = 0.5f))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon?.let { Icon(it, null, tint = color, modifier = Modifier.size(18.dp)) }
        Text(text, color = color, fontSize = if (height > 50) 16.sp else 14.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1)
    }
}

@Composable
private fun CloseButton(party: PartyHost) {
    Box(
        Modifier.size(44.dp).clip(RoundedCornerShape(14.dp)).background(AppColors.Surface).clickable(role = Role.Button) { party.screen.value = false },
        contentAlignment = Alignment.Center,
    ) { Icon(Icons.Filled.KeyboardArrowDown, "Fermer", tint = AppColors.Text) }
}

/* ---------- Lancer ---------- */

@Composable
private fun LaunchParty(party: PartyHost, s: PartyState) {
    Column(Modifier.fillMaxSize().padding(horizontal = 20.dp)) {
        Spacer(Modifier.height(8.dp))
        CloseButton(party)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(top = 28.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(24.dp)) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Lancer une soirée", fontSize = 34.sp, lineHeight = 38.sp, fontWeight = FontWeight.ExtraBold)
                Text("Tes invités choisissent la musique depuis leur téléphone, sans appli ni compte.", fontSize = 16.sp, lineHeight = 24.sp, color = AppColors.TextMuted)
            }
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Ce qu'ils peuvent faire", fontSize = 15.sp, fontWeight = FontWeight.ExtraBold)
                Choice("Ajouter des titres", "Tu gardes la pause et le titre suivant.", !s.control) { party.setControl(false) }
                Choice("Ajouter et piloter", "Ils peuvent aussi mettre en pause et changer de titre.", s.control) { party.setControl(true) }
            }
            Text(
                "La file démarre vide. La tienne est mise de côté et revient à la fin. Tes recommandations ne changent pas.",
                fontSize = 14.sp, lineHeight = 21.sp, color = AppColors.OnHeaderMuted,
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(AppColors.Header).padding(horizontal = 18.dp, vertical = 16.dp),
            )
            s.error?.let { Text(it, color = AppColors.Danger, fontSize = 14.sp) }
        }
        val starting = s.phase == PartyState.Phase.STARTING
        BigButton(
            if (starting) "Ouverture…" else "Lancer la soirée", Modifier.fillMaxWidth(), height = 56,
            background = AppColors.Accent, color = AppColors.OnAccent, enabled = !starting, onClick = party::start,
        )
        Spacer(Modifier.height(20.dp))
    }
}

@Composable
private fun Choice(title: String, text: String, chosen: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Column(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(AppColors.Surface)
            .border(2.dp, if (chosen) AppColors.Accent else AppColors.SurfaceAlt, shape)
            .selectable(chosen, role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(title, fontSize = 15.sp, fontWeight = FontWeight.ExtraBold)
        Text(text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = AppColors.TextMuted)
    }
}

/* ---------- Soirée en cours ---------- */

@Composable
private fun LiveParty(party: PartyHost, s: PartyState, player: PlayerConnection, state: PlayerUiState, tab: Int, onTab: (Int) -> Unit) {
    var ending by remember { mutableStateOf(false) }
    val elapsed by produceState(SystemClock.elapsedRealtime() - s.since, s.since) {
        while (true) {
            value = SystemClock.elapsedRealtime() - s.since
            delay(15_000)
        }
    }
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.padding(start = 20.dp, end = 20.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            CloseButton(party)
            Column(Modifier.weight(1f)) {
                Text(if (s.host.isEmpty()) "Ta soirée" else "Soirée chez ${s.host}", fontSize = 20.sp, lineHeight = 24.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    if (s.offline) "Connexion perdue, nouvel essai…" else sinceText(elapsed),
                    fontSize = 13.sp, color = if (s.offline) AppColors.Danger else AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            BigButton("Terminer", height = 44, background = AppColors.Surface) { ending = true }
        }
        s.place?.let { place ->
            Row(
                Modifier.padding(start = 20.dp, end = 20.dp, top = 14.dp).fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(AppColors.Header).padding(start = 16.dp, top = 8.dp, end = 8.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    if (s.placeOnline) "La musique joue sur $place" else "$place ne répond plus",
                    fontSize = 14.sp, fontWeight = FontWeight.Bold, color = if (s.placeOnline) AppColors.Text else AppColors.Danger,
                    maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                )
                BigButton("Écouter ici", height = 44, background = AppColors.Accent, color = AppColors.OnAccent, onClick = { party.takeHere(); com.ttroyal.mamusique.MaMusiqueApp.instance.devices.soundHere() })
            }
        }
        Row(
            Modifier.padding(horizontal = 20.dp, vertical = 16.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(AppColors.Surface).padding(4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Tab("File", tab == 0) { onTab(0) }
            Tab(if (s.guests > 0) "Invités · ${s.guests}" else "Invités", tab == 1) { onTab(1) }
            Tab("Inviter", tab == 2) { onTab(2) }
        }
        s.error?.let { Text(it, color = AppColors.Danger, fontSize = 14.sp, modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp)) }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when (tab) {
                0 -> QueueList(
                    state, party::moveShown, party::removeShown, s.addedBy, Modifier.fillMaxSize(),
                    header = { chosen -> QueueHeader(chosen) },
                    suggestions = { SuggestionsHeader(party, s) },
                )
                1 -> Guests(party, s)
                else -> Invite(s)
            }
        }
        NowPlaying(state, player, party, s)
    }
    if (ending) AlertDialog(
        onDismissRequest = { ending = false },
        containerColor = AppColors.Surface,
        title = { Text("Terminer la soirée ?", fontWeight = FontWeight.ExtraBold) },
        text = { Text("Le lien de tes invités ne marchera plus. Ta file d'avant revient.", color = AppColors.TextMuted) },
        confirmButton = {
            TextButton(onClick = { ending = false; party.stop(); party.screen.value = false }) { Text("Terminer", color = AppColors.Accent, fontWeight = FontWeight.ExtraBold) }
        },
        dismissButton = { TextButton(onClick = { ending = false }) { Text("Annuler", color = AppColors.Text) } },
    )
}

@Composable
private fun RowScope.Tab(text: String, selected: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .weight(1f)
            .height(44.dp)
            .clip(RoundedCornerShape(13.dp))
            .background(if (selected) AppColors.Accent else Color.Transparent)
            .selectable(selected, role = Role.Tab, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Text(text, fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, color = if (selected) AppColors.OnAccent else AppColors.Text, maxLines = 1) }
}

@Composable
private fun QueueHeader(chosen: Int) {
    Column(Modifier.padding(bottom = 4.dp)) {
        Text("À suivre", fontSize = 17.sp, fontWeight = FontWeight.ExtraBold)
        if (chosen == 0) Text(
            "Personne n'a encore choisi de titre. Tu peux aussi en ajouter avec la recherche de l'app.",
            fontSize = 14.sp, color = AppColors.TextMuted, modifier = Modifier.padding(top = 6.dp),
        )
    }
}

@Composable
private fun SuggestionsHeader(party: PartyHost, s: PartyState) {
    Row(Modifier.padding(top = 12.dp, bottom = 6.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(Modifier.weight(1f)) {
            Text("Ensuite, tes suggestions", fontSize = 17.sp, fontWeight = FontWeight.ExtraBold)
            Text("Après les titres de tout le monde.", fontSize = 13.sp, color = AppColors.TextMuted)
        }
        if (s.filling) BigButton("Recherche…", height = 44, enabled = false) {}
        else BigButton("Remplir", icon = Icons.Filled.AutoAwesome, height = 44, background = AppColors.Accent, color = AppColors.OnAccent, onClick = party::fill)
    }
}

/* ---------- Invités ---------- */

@Composable
private fun Guests(party: PartyHost, s: PartyState) {
    var open by remember { mutableStateOf<String?>(null) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (s.people.isEmpty()) Text(
            "Tes invités apparaîtront ici. Touche l'un d'eux pour le limiter ou le retirer.",
            fontSize = 15.sp, color = AppColors.TextMuted, modifier = Modifier.padding(horizontal = 8.dp, vertical = 12.dp),
        )
        s.people.forEach { p -> GuestCard(p, open == p.id, onToggle = { open = if (open == p.id) null else p.id }, party) }
        HorizontalDivider(Modifier.padding(horizontal = 8.dp, vertical = 8.dp), color = AppColors.SurfaceAlt)
        SwitchRow("Les nouveaux invités peuvent piloter la lecture", s.control, Modifier.padding(horizontal = 8.dp), party::setControl)
        Spacer(Modifier.height(12.dp))
    }
}

@Composable
private fun GuestCard(p: Person, open: Boolean, onToggle: () -> Unit, party: PartyHost) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(if (open) AppColors.Surface else Color.Transparent)) {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button, onClickLabel = if (open) "Replier" else "Gérer", onClick = onToggle).padding(horizontal = 14.dp).heightIn(min = 60.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(Modifier.size(44.dp).clip(CircleShape).background(AppColors.tileCalm(p.id)), contentAlignment = Alignment.Center) {
                Text(p.name.take(1).uppercase(), fontSize = 17.sp, fontWeight = FontWeight.ExtraBold)
            }
            Column(Modifier.weight(1f)) {
                Text(p.name, fontSize = 16.sp, fontWeight = FontWeight.ExtraBold, color = if (p.blocked) AppColors.TextMuted else AppColors.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(guestLine(p), fontSize = 13.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Icon(if (open) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore, null, tint = AppColors.TextMuted)
        }
        if (open) Column(Modifier.padding(start = 14.dp, end = 14.dp, bottom = 14.dp)) {
            if (p.blocked) BigButton("Reprendre dans la soirée", Modifier.fillMaxWidth()) { party.setGuest(p.id, blocked = false) }
            else {
                SwitchRow("Peut piloter la lecture", p.control) { party.setGuest(p.id, control = it) }
                BigButton("Retirer de la soirée", Modifier.fillMaxWidth(), background = Color(0xFF3A2230), color = Color(0xFFFFB3B3)) { party.setGuest(p.id, blocked = true) }
                Text("Ses titres en attente partent avec lui. Tu pourras le reprendre.", fontSize = 13.sp, color = AppColors.TextMuted, modifier = Modifier.padding(top = 10.dp))
            }
        }
    }
}

private fun guestLine(p: Person): String {
    if (p.blocked) return "Retiré de la soirée"
    val waiting = when (p.waiting) {
        0 -> "Rien en attente"
        1 -> "1 titre en attente"
        else -> "${p.waiting} titres en attente"
    }
    return if (p.control) waiting else "$waiting · ajouts seulement"
}

@Composable
private fun SwitchRow(text: String, on: Boolean, modifier: Modifier = Modifier, onChange: (Boolean) -> Unit) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 52.dp).toggleable(on, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
        Switch(
            checked = on, onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedTrackColor = AppColors.Accent, checkedThumbColor = AppColors.OnAccent,
                uncheckedTrackColor = AppColors.ProgressTrack, uncheckedThumbColor = AppColors.TextMuted, uncheckedBorderColor = AppColors.ProgressTrack,
            ),
        )
    }
}

/* ---------- Inviter ---------- */

@Composable
private fun Invite(s: PartyState) {
    val context = LocalContext.current
    val qr = remember(s.url) { qrCode(s.url) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(22.dp, Alignment.CenterVertically),
    ) {
        Image(qr, "QR code de la soirée", Modifier.widthIn(max = 296.dp).fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(28.dp)), filterQuality = FilterQuality.None)
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Fais scanner ce code", fontSize = 22.sp, fontWeight = FontWeight.ExtraBold)
            Text("L'appareil photo suffit. La page s'ouvre toute seule.", fontSize = 15.sp, color = AppColors.TextMuted, textAlign = TextAlign.Center)
        }
        BigButton("Envoyer le lien", Modifier.fillMaxWidth(), icon = Icons.Filled.Share) {
            val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, s.url)
            context.startActivity(Intent.createChooser(send, "Partager la soirée"))
        }
    }
}

/** Le titre en cours, sous les trois onglets. */
@Composable
private fun NowPlaying(state: PlayerUiState, player: PlayerConnection, party: PartyHost, s: PartyState) {
    val t = state.current ?: return
    Row(
        Modifier.padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 12.dp).fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(AppColors.MiniPlayer).padding(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(t.thumbnail, 48.dp, radius = 12.dp, seed = t.id)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(t.title, fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val by = s.addedBy[t.id]?.let { " · choisi par $it" }.orEmpty()
            Text(t.artist + by, fontSize = 13.sp, color = AppColors.MiniPlayerMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = { if (s.place == null) player.toggle() else party.toggle(state.isPlaying) }) {
            Icon(if (state.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (state.isPlaying) "Pause" else "Lecture", tint = AppColors.Text)
        }
        IconButton(onClick = { if (s.place == null) player.next() else party.next() }, enabled = state.hasNext) {
            Icon(Icons.Filled.SkipNext, "Titre suivant", tint = if (state.hasNext) AppColors.Text else AppColors.MiniPlayerMuted)
        }
    }
}
