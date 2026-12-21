package com.ttroyal.mamusique.update

import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.ttroyal.mamusique.player.PlaybackStatus
import com.ttroyal.mamusique.ui.theme.AppColors
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Vérifie les mises à jour à chaque retour dans l'app et télécharge l'APK en arrière-plan,
 * sans toucher à la musique. L'installation (qui redémarre l'app) n'est proposée que quand
 * rien ne joue : en pause, ou au lancement suivant. Au redémarrage, le titre reprend à la
 * même position (PlaybackMemory).
 */
@Composable
fun UpdatePrompt(updater: Updater) {
    var ready by remember { mutableStateOf<Pair<UpdateInfo, File>?>(null) }
    var dismissedBuild by rememberSaveable { mutableStateOf(0) }
    var installing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val playing by PlaybackStatus.playing.collectAsState()
    val scope = rememberCoroutineScope()
    val lifecycle = LocalLifecycleOwner.current.lifecycle

    LaunchedEffect(Unit) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            if (installing) return@repeatOnLifecycle
            val info = updater.check() ?: return@repeatOnLifecycle
            if (info.build == dismissedBuild || ready?.first?.build == info.build) return@repeatOnLifecycle
            runCatching { updater.download(info) }
                .onSuccess { ready = info to it }
                .onFailure { if (it is CancellationException) throw it }
        }
    }

    val (update, file) = ready ?: return
    if (update.build == dismissedBuild || (playing && !installing)) return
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
