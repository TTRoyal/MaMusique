package com.ttroyal.mamusique.update

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.SystemUpdate
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Bandeau affiché dès qu'une version sort : son téléchargement, puis le bouton Installer. Un appui
 * sur le texte déplie la liste des nouveautés. Au redémarrage, le titre reprend à la même position
 * (PlaybackMemory).
 */
@Composable
fun UpdateBanner(modifier: Modifier = Modifier) {
    val updater = MaMusiqueApp.instance.updater
    val ready by updater.ready.collectAsState()
    val status by updater.status.collectAsState()
    if (ready == null && status.startsWith("Téléchargement du build")) {
        Row(modifier.card().padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(color = AppColors.Accent, strokeWidth = 2.5.dp, modifier = Modifier.padding(end = 12.dp).size(20.dp))
            Text("Nouvelle version : " + status.removePrefix("Téléchargement du "), fontSize = 13.sp, color = AppColors.Text)
        }
        return
    }
    val (update, file) = ready ?: return
    var installing by remember(update.build) { mutableStateOf(false) }
    var error by remember(update.build) { mutableStateOf<String?>(null) }
    var open by rememberSaveable(update.build) { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val install: () -> Unit = {
        error = null
        if (!updater.canInstall()) {
            error = "Autorise l'installation d'applis, puis reviens"
            updater.openInstallPermissionSettings()
        } else {
            installing = true
            scope.launch {
                try {
                    updater.install(file) // Android prend le relais, puis l'app redémarre.
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    error = e.message ?: "Erreur"
                    installing = false
                }
            }
        }
    }
    Column(modifier.card()) {
        Row(Modifier.padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier
                    .weight(1f)
                    .then(
                        if (update.notes.isEmpty()) Modifier
                        else Modifier.clickable(onClickLabel = if (open) "Replier les nouveautés" else "Voir les nouveautés") { open = !open },
                    )
                    .padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Filled.SystemUpdate, null, tint = AppColors.Accent, modifier = Modifier.padding(end = 12.dp))
                Column(Modifier.weight(1f)) {
                    Text("Mise à jour prête (${update.build})", fontSize = 14.sp, fontWeight = FontWeight.Bold)
                    val failure = error
                    if (failure != null) {
                        Text(failure, fontSize = 12.sp, color = AppColors.Danger)
                    } else if (update.notes.isNotEmpty()) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("Nouveautés", fontSize = 12.sp, color = AppColors.TextMuted)
                            Icon(
                                Icons.Filled.KeyboardArrowDown, null, tint = AppColors.TextMuted,
                                modifier = Modifier.size(18.dp).rotate(if (open) 180f else 0f),
                            )
                        }
                    }
                }
            }
            Button(
                enabled = !installing,
                onClick = install,
                colors = ButtonDefaults.buttonColors(containerColor = AppColors.Accent, contentColor = AppColors.OnAccent),
            ) { Text(if (installing) "…" else "Installer", fontWeight = FontWeight.Bold) }
        }
        AnimatedVisibility(open && update.notes.isNotEmpty()) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .heightIn(max = 200.dp)
                    .verticalScroll(rememberScrollState())
                    .padding(start = 18.dp, end = 16.dp, bottom = 14.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                update.notes.forEach { note ->
                    Row {
                        Text("•", fontSize = 13.sp, color = AppColors.Accent, modifier = Modifier.padding(end = 8.dp))
                        Text(note, fontSize = 13.sp, color = AppColors.Text)
                    }
                }
            }
        }
    }
}

private fun Modifier.card() = fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(AppColors.MiniPlayer)
