package com.ttroyal.mamusique.ui.screens

import android.content.ClipData
import android.content.ClipboardManager
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.server.MaServer
import com.ttroyal.mamusique.server.ServerException
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

// Rubrique « Claude » des réglages. Mêmes textes que claude.js (web) et claude.rs (PC).

private const val ADDRESS = MaServer.SITE + "/mcp"

internal class ClaudeAction(val kind: String, val text: String, val at: Long)

private sealed interface ClaudeLink {
    data object Checking : ClaudeLink
    data object Failed : ClaudeLink
    data object Off : ClaudeLink
    class On(val actions: List<ClaudeAction>) : ClaudeLink
}

private fun read(json: JSONObject): ClaudeLink {
    if (!json.optBoolean("connected")) return ClaudeLink.Off
    val list = json.optJSONArray("actions") ?: return ClaudeLink.On(emptyList())
    return ClaudeLink.On((0 until list.length()).mapNotNull { list.optJSONObject(it) }.map { ClaudeAction(it.optString("kind"), it.optString("text"), it.optLong("at")) })
}

@Composable
internal fun ClaudeSettings() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var link by remember { mutableStateOf<ClaudeLink>(ClaudeLink.Checking) }
    var busy by remember { mutableStateOf(false) }
    fun ask() {
        scope.launch {
            link = try {
                read(MaMusiqueApp.instance.server.claude("GET"))
            } catch (e: ServerException) {
                ClaudeLink.Failed
            }
        }
    }
    // Relu à chaque retour dans l'app : la connexion se fait dans Claude.
    LifecycleResumeEffect(Unit) { ask(); onPauseOrDispose { } }
    when (val now = link) {
        ClaudeLink.Checking -> Muted("Vérification…")
        ClaudeLink.Failed -> Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Muted("L'état de la connexion n'a pas pu être lu.")
            SoftButton("Réessayer") { link = ClaudeLink.Checking; ask() }
        }
        ClaudeLink.Off -> ClaudeSteps(ADDRESS.removePrefix("https://")) {
            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("MaMusique", ADDRESS))
            Toast.makeText(context, "Adresse copiée", Toast.LENGTH_SHORT).show()
        }
        is ClaudeLink.On -> ClaudeLinked(now.actions) {
            if (busy) return@ClaudeLinked
            busy = true
            scope.launch {
                try {
                    link = read(MaMusiqueApp.instance.server.claude("DELETE"))
                } catch (e: ServerException) {
                    Toast.makeText(context, "Claude n'a pas pu être déconnecté.", Toast.LENGTH_LONG).show()
                } finally {
                    busy = false
                }
            }
        }
    }
}

@Composable
private fun Muted(text: String) = Text(text, color = AppColors.TextMuted, fontSize = 13.sp, lineHeight = 19.sp)

/** L'adresse à donner à Claude, et où. */
@Composable
internal fun ClaudeSteps(address: String, onCopy: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Muted("Demande à Claude de chercher, de lancer un titre ou de créer une playlist.")
        Step(1, "Copie l'adresse de MaMusique.") {
            Row(
                Modifier.padding(top = 8.dp).fillMaxWidth().background(AppColors.Bg, RoundedCornerShape(16.dp)).padding(start = 14.dp, top = 4.dp, end = 4.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(address, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(end = 8.dp))
                SoftButton("Copier", onCopy)
            }
        }
        Step(2, "Dans Claude, sur ordinateur, ouvre Connecteurs, puis ajoute un connecteur personnalisé avec cette adresse.")
        Step(3, "Appuie sur Autoriser. Claude pourra ensuite servir aussi sur ce téléphone.")
    }
}

@Composable
private fun Step(n: Int, text: String, more: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth()) {
        Box(Modifier.size(28.dp).background(AppColors.SurfaceAlt, CircleShape), contentAlignment = Alignment.Center) {
            Text("$n", fontSize = 13.sp, fontWeight = FontWeight.ExtraBold)
        }
        Column(Modifier.weight(1f).padding(start = 12.dp, top = 4.dp)) {
            Text(text, fontSize = 14.sp, lineHeight = 20.sp)
            more()
        }
    }
}

@Composable
internal fun ClaudeLinked(actions: List<ClaudeAction>, onCut: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(40.dp).background(AppColors.Bg, CircleShape), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Check, null, tint = UpToDate, modifier = Modifier.size(20.dp))
        }
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Text("Claude est connecté", fontSize = 15.sp, fontWeight = FontWeight.Bold)
            Text("À ton compte SB'Music", color = AppColors.TextMuted, fontSize = 13.sp)
        }
        SoftButton("Déconnecter", onCut)
    }
    if (actions.isEmpty()) return
    Text("Ses dernières actions", fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(top = 18.dp, bottom = 4.dp))
    for (a in actions) Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        val icon = when (a.kind) {
            "play" -> Icons.Filled.PlayArrow
            "list" -> Icons.AutoMirrored.Filled.QueueMusic
            "heart" -> Icons.Filled.FavoriteBorder
            "tune" -> Icons.Filled.Tune
            else -> Icons.Filled.Check
        }
        Icon(icon, null, tint = AppColors.TextMuted, modifier = Modifier.size(18.dp))
        Text(a.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(horizontal = 12.dp))
        Text(moment(a.at), color = AppColors.TextMuted, fontSize = 13.sp)
    }
}

/** L'heure aujourd'hui, sinon le jour. */
private fun moment(at: Long): String {
    val day = SimpleDateFormat("yyyyMMdd", Locale.FRANCE)
    return SimpleDateFormat(if (day.format(Date(at)) == day.format(Date())) "HH:mm" else "d MMM", Locale.FRANCE).format(Date(at))
}
