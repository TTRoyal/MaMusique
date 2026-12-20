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
import androidx.compose.runtime.mutableFloatStateOf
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
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Vérifie les mises à jour à chaque retour dans l'app et propose de l'installer. */
@Composable
fun UpdatePrompt(updater: Updater) {
    var info by remember { mutableStateOf<UpdateInfo?>(null) }
    var dismissedBuild by rememberSaveable { mutableStateOf(0) }
    var progress by remember { mutableStateOf<Float?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val lifecycle = LocalLifecycleOwner.current.lifecycle

    LaunchedEffect(Unit) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            if (progress == null) updater.check()?.let { if (it.build != dismissedBuild) info = it }
        }
    }

    val update = info ?: return
    AlertDialog(
        onDismissRequest = { if (progress == null) { dismissedBuild = update.build; info = null } },
        containerColor = AppColors.Surface,
        title = { Text("Mise à jour disponible") },
        text = {
            Column {
                Text("Build ${update.build} (tu as le build ${updater.currentBuild}).", color = AppColors.TextMuted, fontSize = 13.sp)
                if (update.notes.isNotBlank()) {
                    Spacer(Modifier.height(10.dp))
                    Column(Modifier.heightIn(max = 200.dp).verticalScroll(rememberScrollState())) {
                        Text(update.notes, fontSize = 14.sp)
                    }
                }
                progress?.let {
                    Spacer(Modifier.height(14.dp))
                    LinearProgressIndicator(progress = { it }, modifier = Modifier.fillMaxWidth(), color = AppColors.Accent, trackColor = AppColors.SurfaceAlt)
                }
                error?.let {
                    Spacer(Modifier.height(10.dp))
                    Text(it, color = AppColors.Danger, fontSize = 13.sp)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = progress == null,
                onClick = {
                    error = null
                    if (!updater.canInstall()) {
                        error = "Autorise MaMusique à installer des applis, puis reviens ici."
                        updater.openInstallPermissionSettings()
                        return@TextButton
                    }
                    progress = 0f
                    scope.launch {
                        try {
                            updater.downloadAndInstall(update) { p -> progress = p }
                            // Android prend le relais (confirmation puis redémarrage de l'app).
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            error = e.message ?: "Erreur"
                            progress = null
                        }
                    }
                },
            ) { Text(if (progress == null) "Installer" else "Téléchargement…", color = AppColors.Accent) }
        },
        dismissButton = {
            if (progress == null) {
                TextButton(onClick = { dismissedBuild = update.build; info = null }) { Text("Plus tard", color = AppColors.TextMuted) }
            }
        },
    )
}
