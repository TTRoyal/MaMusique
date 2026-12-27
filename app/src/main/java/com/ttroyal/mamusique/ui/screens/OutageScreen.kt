package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.outage.Outage
import com.ttroyal.mamusique.outage.Up
import com.ttroyal.mamusique.ui.components.LocalDock
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.delay

private val Amber = Color(0xFFE9B44C)
private val AmberLight = Color(0xFFF6D999)
private val BlueLight = Color(0xFF9BE7FF)
private val Green = Color(0xFF4FB89B)
private val Coral = Color(0xFFFF9A8A)

/** Une page faite avec SB'Music : remplacée par la page de panne tant qu'il ne répond pas. [profile] : la pastille du compte. */
@Composable
fun NeedsMusic(onRadios: () -> Unit, profile: @Composable () -> Unit, content: @Composable () -> Unit) {
    val s by Outage.state.collectAsState()
    val closed = s.up.closed
    if (s.up.sb) content() else if (closed != null) {
        val browser = LocalUriHandler.current
        // Un code d'accès ne s'entre que chez SB'Music.
        OutagePage(
            "SB'Music est fermé au public",
            "« $closed »\n\nSi un administrateur de SB'Music t'a donné un code d'accès, entre-le sur leur site. Ta musique reviendra ensuite ici toute seule.",
            "Ouvrir SB'Music", { runCatching { browser.openUri("https://sb-music.com") } }, Modifier.background(AppColors.Bg).statusBarsPadding(), profile = profile,
        )
    } else OutagePage(
        "SB'Music ne répond pas",
        "La panne vient de chez eux, pas de ta connexion. Tes titres reviendront tout seuls dès que SB'Music remarchera.",
        "Radios", onRadios, Modifier.background(AppColors.Bg).statusBarsPadding(), profile = profile,
    )
}

/** Page Soirée quand le serveur MaMusique ne répond pas. */
@Composable
fun PartyOutage(onHome: () -> Unit) = OutagePage(
    "Pas de soirée pour l'instant",
    "Le serveur MaMusique ne répond pas, et les invités passent par lui. Le reste de ta musique marche normalement.",
    "Accueil", onHome, amber = true,
)

/** La vague du lecteur s'arrête. Mêmes mesures que outage.css (site, téléphone). */
@Composable
private fun OutagePage(
    title: String, text: String, second: String, onSecond: () -> Unit, modifier: Modifier = Modifier, amber: Boolean = false, profile: (@Composable () -> Unit)? = null,
) {
    val s by Outage.state.collectAsState()
    Column(modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = LocalDock.current + 24.dp)) {
        Box {
            Box(Modifier.padding(top = 40.dp)) { if (amber) StoppedWave(Amber, AmberLight) else StoppedWave(AppColors.Accent, BlueLight) }
            // À la même place que sur l'accueil.
            if (profile != null) Box(Modifier.align(Alignment.TopEnd).padding(top = 16.dp, end = 18.dp)) { profile() }
        }
        Column(Modifier.padding(horizontal = 16.dp)) {
            Spacer(Modifier.height(30.dp))
            Text(title, fontSize = 28.sp, lineHeight = 34.sp, fontWeight = FontWeight.ExtraBold)
            Spacer(Modifier.height(12.dp))
            Text(text, fontSize = 15.sp, lineHeight = 23.sp, color = AppColors.MiniPlayerMuted)
            Spacer(Modifier.height(22.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Pill(if (s.trying) "Essai…" else "Réessayer", AppColors.Accent, AppColors.OnAccent, !s.trying, Modifier.weight(1f), Outage::retry)
                Pill(second, AppColors.SurfaceAlt, AppColors.Text, true, Modifier.weight(1f), onSecond)
            }
            Spacer(Modifier.height(12.dp))
            NextTry(s.trying, s.failed, s.up.closed != null, s.nextAt)
            Spacer(Modifier.height(22.dp))
            Rows(s.up)
        }
    }
}

@Composable
private fun NextTry(trying: Boolean, failed: Boolean, closed: Boolean, nextAt: Long) {
    fun left() = ((nextAt - System.currentTimeMillis() + 999) / 1000).toInt().coerceIn(0, 30)
    var secs by remember(nextAt) { mutableIntStateOf(left()) }
    LaunchedEffect(nextAt) {
        while (true) {
            secs = left()
            delay(250)
        }
    }
    Text(
        if (trying) "On vérifie…" else (if (!failed) "" else if (closed) "Toujours fermé. " else "Toujours rien. ") + "Nouvel essai dans $secs s",
        fontSize = 14.sp, lineHeight = 21.sp, color = AppColors.TextMuted,
    )
}

@Composable
private fun Pill(text: String, background: Color, color: Color, enabled: Boolean, modifier: Modifier, onClick: () -> Unit) {
    Box(
        modifier.heightIn(min = 48.dp).clip(RoundedCornerShape(24.dp)).background(if (enabled) background else background.copy(alpha = 0.5f))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 12.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, color = color, fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, textAlign = TextAlign.Center, maxLines = 2) }
}

/** Ce qui répond et ce qui est en panne. */
@Composable
private fun Rows(up: Up) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(AppColors.Surface).padding(horizontal = 18.dp, vertical = 4.dp)) {
        listOf("Ta connexion" to up.net, "Serveur MaMusique" to up.ma, "SB'Music" to up.sb).forEachIndexed { i, (name, ok) ->
            if (i > 0) HorizontalDivider(color = AppColors.SurfaceAlt)
            Row(Modifier.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Icon(if (ok) Icons.Filled.Check else Icons.Filled.Close, null, tint = if (ok) Green else Coral, modifier = Modifier.size(20.dp))
                Text(name, fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                Text(if (ok) "Répond" else if (i == 2 && up.closed != null) "Fermé" else "En panne", fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = if (ok) AppColors.TextMuted else Coral)
            }
        }
    }
}

private class Layer(val length: Float, val height: Float, val alpha: Float, val shift: Float)
private val layers = listOf(Layer(64f, 7f, 0.75f, 0.2f), Layer(96f, 10f, 0.45f, 0.55f), Layer(140f, 8f, 0.3f, 0.1f))

/** La vague du lecteur, qui retombe à plat à 62 % de la largeur. */
@Composable
private fun StoppedWave(dark: Color, light: Color) = Canvas(Modifier.fillMaxWidth().height(128.dp)) {
    val base = size.height - 14.dp.toPx()
    val end = size.width * 0.62f
    val step = 1.5.dp.toPx()
    fun smooth(t: Float): Float { val c = t.coerceIn(0f, 1f); return c * c * (3f - 2f * c) }
    layers.forEachIndexed { i, layer ->
        val l = (layer.length * 2.1f).dp.toPx()
        val a = (layer.height * 2.1f).dp.toPx()
        val path = Path()
        path.moveTo(0f, base)
        var x = 0f
        while (true) {
            val px = minOf(x, end)
            val u = ((((px - end) / l + layer.shift) % 1f) + 1f) % 1f
            path.lineTo(px, base - 12f * a * u * (1f - u) * smooth((end - px) / 133.dp.toPx()))
            if (px >= end) break
            x += step
        }
        path.lineTo(end, base)
        path.close()
        drawPath(path, listOf(dark, light, AppColors.Text)[i], alpha = layer.alpha)
    }
    val stroke = 6.dp.toPx()
    drawLine(AppColors.ProgressTrack, Offset(0f, base), Offset(size.width, base), stroke)
    drawLine(dark, Offset(0f, base), Offset(end, base), stroke)
    drawCircle(AppColors.Bg, 9.5.dp.toPx(), Offset(end, base))
    drawCircle(AppColors.Text, 9.5.dp.toPx(), Offset(end, base), style = Stroke(3.dp.toPx()))
}

/** Le reste marche sans le serveur MaMusique : un simple bandeau sur l'accueil. */
@Composable
fun OutageNotice() {
    val s by Outage.state.collectAsState()
    if (s.up.ma || s.hidden) return
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 16.dp).clip(RoundedCornerShape(16.dp)).background(AppColors.Surface)
            .padding(start = 14.dp, top = 12.dp, end = 4.dp, bottom = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.padding(top = 5.dp).size(10.dp).clip(CircleShape).background(Amber))
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(AppColors.Text, fontWeight = FontWeight.Bold)) { append("Le serveur MaMusique ne répond pas. ") }
                append("Ta musique marche, mais pas les soirées ni la synchro.")
            },
            fontSize = 14.sp, lineHeight = 20.sp, color = AppColors.TextMuted, modifier = Modifier.weight(1f),
        )
        Box(Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClick = Outage::hide), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Close, "Masquer ce message", tint = AppColors.TextMuted, modifier = Modifier.size(18.dp))
        }
    }
}
