package com.ttroyal.mamusique.party

import android.content.Intent
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.ttroyal.mamusique.ui.theme.AppColors

private fun guestsText(n: Int) = when (n) {
    0 -> "Aucun invité"
    1 -> "1 invité"
    else -> "$n invités"
}

/** QR code sombre sur blanc, un pixel par module, avec la marge qu'attendent les appareils photo. */
private fun qrCode(text: String): ImageBitmap {
    val m = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.MARGIN to 4))
    val dark = AppColors.OnAccent.toArgb()
    val pixels = IntArray(m.width * m.height) { i -> if (m[i % m.width, i / m.width]) dark else android.graphics.Color.WHITE }
    return Bitmap.createBitmap(pixels, m.width, m.height, Bitmap.Config.ARGB_8888).asImageBitmap()
}

/** Bandeau « soirée en cours » au-dessus du mini-lecteur : ouvre le QR code. */
@Composable
fun PartyBanner(party: PartyHost, modifier: Modifier = Modifier) {
    val s by party.state.collectAsState()
    if (s.phase != PartyState.Phase.ON) return
    Row(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(AppColors.SurfaceAlt)
            .clickable(role = Role.Button, onClickLabel = "Afficher le QR code") { party.sheet.value = true }
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(Icons.Filled.QrCode2, null, tint = AppColors.Accent, modifier = Modifier.size(22.dp))
        Text("Soirée en cours", fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
        Text(if (s.offline) "Hors ligne" else guestsText(s.guests), fontSize = 13.sp, color = if (s.offline) AppColors.Danger else AppColors.TextMuted)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PartySheet(party: PartyHost) {
    val open by party.sheet.collectAsState()
    if (!open) return
    val s by party.state.collectAsState()
    val on = s.phase == PartyState.Phase.ON
    ModalBottomSheet(
        onDismissRequest = { party.sheet.value = false },
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = AppColors.Surface,
    ) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).navigationBarsPadding().padding(start = 22.dp, end = 22.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(if (on) "Soirée en cours" else "Mode party", fontSize = 22.sp, fontWeight = FontWeight.ExtraBold)
            if (on) RunningParty(s) else {
                Text(
                    "Partage un QR code : tes invités cherchent des titres et les ajoutent à ta file depuis leur téléphone, sans appli ni compte.",
                    fontSize = 15.sp, color = AppColors.TextMuted,
                )
                Text("Pendant la soirée, les écoutes ne comptent pas dans tes recommandations.", fontSize = 15.sp, color = AppColors.TextMuted)
            }
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(s.control, role = Role.Switch, onValueChange = party::setControl),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Les invités peuvent mettre en pause et changer de titre", fontSize = 15.sp, modifier = Modifier.weight(1f).padding(end = 12.dp))
                Switch(
                    checked = s.control, onCheckedChange = null,
                    colors = SwitchDefaults.colors(checkedTrackColor = AppColors.Accent, checkedThumbColor = AppColors.OnAccent),
                )
            }
            s.error?.let { Text(it, color = AppColors.Danger, fontSize = 14.sp) }
            Button(
                onClick = { if (on) { party.stop(); party.sheet.value = false } else party.start() },
                enabled = s.phase != PartyState.Phase.STARTING,
                modifier = Modifier.fillMaxWidth().height(52.dp),
                colors = ButtonDefaults.buttonColors(containerColor = AppColors.Accent, contentColor = AppColors.OnAccent),
            ) {
                Text(
                    when (s.phase) {
                        PartyState.Phase.OFF -> "Lancer la soirée"
                        PartyState.Phase.STARTING -> "Ouverture…"
                        PartyState.Phase.ON -> "Terminer la soirée"
                    },
                    fontSize = 15.sp, fontWeight = FontWeight.ExtraBold,
                )
            }
        }
    }
}

@Composable
private fun RunningParty(s: PartyState) {
    val context = LocalContext.current
    val qr = remember(s.url) { qrCode(s.url) }
    Text("Tes invités scannent ce code avec l'appareil photo de leur téléphone.", fontSize = 15.sp, color = AppColors.TextMuted)
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Image(qr, "QR code de la soirée", Modifier.size(280.dp).clip(RoundedCornerShape(18.dp)), filterQuality = FilterQuality.None)
        Spacer(Modifier.height(12.dp))
        Text(
            if (s.offline) "Connexion au serveur perdue, nouvel essai…" else guestsText(s.guests) + " en ligne",
            fontSize = 15.sp, fontWeight = FontWeight.Bold, color = if (s.offline) AppColors.Danger else AppColors.Text,
        )
        TextButton(onClick = {
            val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, s.url)
            context.startActivity(Intent.createChooser(send, "Partager la soirée"))
        }) { Text("Partager le lien", color = AppColors.Accent, fontWeight = FontWeight.Bold) }
    }
}
