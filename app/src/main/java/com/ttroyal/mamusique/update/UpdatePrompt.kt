package com.ttroyal.mamusique.update

import androidx.compose.foundation.layout.Column
import androidx.compose.material.icons.filled.SystemUpdate
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.ttroyal.mamusique.ui.theme.AppColors
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Vérifie les mises à jour à chaque retour dans l'app et télécharge l'APK en arrière-plan,
 * sans toucher à la musique, puis propose l'installation (même pendant l'écoute : sinon on ne
 * la voyait jamais). Au redémarrage, le titre reprend à la même position (PlaybackMemory).
 */
@Composable
fun UpdatePrompt(updater: Updater) {
    val ready by updater.ready.collectAsState()
    var dismissedBuild by rememberSaveable { mutableStateOf(0) }
    var installing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val manual by updater.manualChecks.collectAsState()
    LaunchedEffect(manual) { if (manual > 0) dismissedBuild = 0 }
    val scope = rememberCoroutineScope()
    val lifecycle = LocalLifecycleOwner.current.lifecycle

    LaunchedEffect(Unit) {
        // Recherche automatique à chaque retour au premier plan (et toutes les 15 min via Updater).
        // Au premier plan : vérification toutes les 5 s (ETag), arrêtée quand l'app passe en fond.
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            updater.setForeground(true)
            try { kotlinx.coroutines.awaitCancellation() } finally { updater.setForeground(false) }
        }
    }

    val (update, file) = ready ?: return
    if (update.build == dismissedBuild && !installing) return
    AlertDialog(
        onDismissRequest = { if (!installing) dismissedBuild = update.build },
        containerColor = AppColors.Surface,
        title = { Text("Mise à jour prête") },
        text = {
            Column {
                Text("Build ${update.build} (tu as le build ${updater.currentBuild}). Déjà téléchargée : l'installation prend quelques secondes, puis tu reprends ton titre là où tu l'as laissé.", color = AppColors.TextMuted, fontSize = 13.sp)
                if (update.notes.isNotBlank()) {
                    Spacer(Modifier.height(10.dp))
                    Column(Modifier.heightIn(max = 200.dp).verticalScroll(rememberScrollState())) {
                        Text(update.notes, fontSize = 14.sp)
                    }
                }
                if (installing) {
                    Spacer(Modifier.height(14.dp))
                    LinearProgressIndicator(modifier = Modifier.fillMaxWidth(), color = AppColors.Accent, trackColor = AppColors.SurfaceAlt)
                }
                error?.let {
                    Spacer(Modifier.height(10.dp))
                    Text(it, color = AppColors.Danger, fontSize = 13.sp)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !installing,
                onClick = {
                    error = null
                    if (!updater.canInstall()) {
                        error = "Autorise MaMusique à installer des applis, puis reviens ici."
                        updater.openInstallPermissionSettings()
                        return@TextButton
                    }
                    installing = true
                    scope.launch {
                        try {
                            updater.install(file)
                            // Android prend le relais (confirmation éventuelle puis redémarrage).
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            error = e.message ?: "Erreur"
                            installing = false
                        }
                    }
                },
            ) { Text(if (installing) "Installation…" else "Installer", color = AppColors.Accent) }
        },
        dismissButton = {
            if (!installing) {
                TextButton(onClick = { dismissedBuild = update.build }) { Text("Plus tard", color = AppColors.TextMuted) }
            }
        },
    )
}

/**
 * Bandeau en haut de l'accueil dès qu'une mise à jour est téléchargée : bouton Installer,
 * sans recherche manuelle.
 */
@Composable
fun UpdateBanner(modifier: Modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 14.dp)) {
    val updater = com.ttroyal.mamusique.MaMusiqueApp.instance.updater
    val ready by updater.ready.collectAsState()
    val status by updater.status.collectAsState()
    // Dès qu'une version sort, on l'annonce pendant son téléchargement, puis bouton Installer.
    val downloading = ready == null && status?.startsWith("Téléchargement du build") == true
    if (downloading) {
        androidx.compose.foundation.layout.Row(
            modifier
                .fillMaxWidth()
                .clip(androidx.compose.foundation.shape.RoundedCornerShape(18.dp))
                .background(AppColors.MiniPlayer)
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = androidx.compose.ui.Alignment.CenterVertically,
        ) {
            androidx.compose.material3.CircularProgressIndicator(color = AppColors.Accent, strokeWidth = 2.5.dp, modifier = Modifier.padding(end = 12.dp).size(20.dp))
            Text("Nouvelle version : " + status.orEmpty().removePrefix("Téléchargement du ").replaceFirstChar { it.lowercase() }, fontSize = 13.sp, color = AppColors.Text)
        }
        return
    }
    val (update, file) = ready ?: return
    var installing by remember(update.build) { mutableStateOf(false) }
    var error by remember(update.build) { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    androidx.compose.foundation.layout.Row(
        modifier
            .fillMaxWidth()
            .clip(androidx.compose.foundation.shape.RoundedCornerShape(18.dp))
            .background(AppColors.MiniPlayer)
            .padding(start = 16.dp, end = 8.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = androidx.compose.ui.Alignment.CenterVertically,
    ) {
        androidx.compose.material3.Icon(
            androidx.compose.material.icons.Icons.Filled.SystemUpdate, null,
            tint = AppColors.Accent, modifier = Modifier.padding(end = 12.dp),
        )
        Column(Modifier.weight(1f)) {
            Text("Mise à jour disponible", fontSize = 14.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.Bold)
            Text(
                error ?: "Build ${update.build}, déjà téléchargée",
                fontSize = 12.sp, color = if (error != null) AppColors.Danger else AppColors.TextMuted,
            )
        }
        androidx.compose.material3.Button(
            enabled = !installing,
            onClick = {
                error = null
                if (!updater.canInstall()) {
                    error = "Autorise l'installation d'applis, puis reviens"
                    updater.openInstallPermissionSettings()
                    return@Button
                }
                installing = true
                scope.launch {
                    try { updater.install(file) } catch (e: CancellationException) { throw e } catch (e: Exception) {
                        error = e.message ?: "Erreur"; installing = false
                    }
                }
            },
            colors = androidx.compose.material3.ButtonDefaults.buttonColors(containerColor = AppColors.Accent, contentColor = AppColors.OnAccent),
        ) { Text(if (installing) "…" else "Installer", fontWeight = androidx.compose.ui.text.font.FontWeight.Bold) }
    }
}
