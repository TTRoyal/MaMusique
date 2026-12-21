package com.ttroyal.mamusique.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.ttroyal.mamusique.BuildInfo
import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.auth.AuthManager
import com.ttroyal.mamusique.system.Settings
import com.ttroyal.mamusique.ui.components.hand

@Composable
fun LoginScreen(auth: AuthManager) {
    val loggingIn by auth.loggingIn.collectAsState()
    val error by auth.error.collectAsState()
    var clientId by remember { mutableStateOf(Settings.get("client_id").orEmpty()) }
    val windowOpen by auth.windowOpen.collectAsState()
    var browser by remember { mutableStateOf(false) }
    val needsClientId = BuildInfo.SB_CLIENT_ID.isBlank()

    Box(Modifier.fillMaxSize().background(AppColors.Window), contentAlignment = Alignment.Center) {
        Column(
            Modifier.width(440.dp).clip(RoundedCornerShape(28.dp)).background(AppColors.Bg).padding(36.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Box(Modifier.size(72.dp).clip(RoundedCornerShape(22.dp)).background(AppColors.Accent), contentAlignment = Alignment.Center) {
                Icon(Icons.Filled.MusicNote, null, tint = AppColors.OnAccent, modifier = Modifier.size(40.dp))
            }
            Text("MaMusique", style = MaterialTheme.typography.headlineLarge)
            Text("Connecte ton compte SB'Music pour retrouver ta musique sur ton PC.", style = MaterialTheme.typography.bodyMedium, color = AppColors.TextMuted, textAlign = TextAlign.Center)
            if (needsClientId) {
                OutlinedTextField(
                    clientId, { clientId = it; Settings.put("client_id", it.trim()) },
                    singleLine = true, label = { Text("client_id SB'Music") },
                    supportingText = { Text("Celui de ton app sur dev.sb-music.com/dashboard") },
                )
            }
            Spacer(Modifier.height(4.dp))
            Box(
                Modifier.clip(RoundedCornerShape(18.dp)).background(AppColors.Accent)
                    .clickable(enabled = !loggingIn) { browser = false; auth.startLogin() }.hand()
                    .padding(horizontal = 28.dp, vertical = 16.dp),
                contentAlignment = Alignment.Center,
            ) {
                if (loggingIn) CircularProgressIndicator(color = AppColors.OnAccent, strokeWidth = 2.5.dp, modifier = Modifier.size(22.dp))
                else Text("Se connecter avec SB'Music", style = MaterialTheme.typography.labelLarge, color = AppColors.OnAccent)
            }
            if (windowOpen && error == null && !loggingIn) {
                Text(
                    "Connecte-toi dans la fenêtre SB'Music qui vient de s'ouvrir.",
                    style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
                )
            }
            if (browser && error == null && !loggingIn) {
                Text(
                    "Valide la connexion dans ton navigateur. S'il te demande d'ouvrir MaMusique, accepte.",
                    style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
                )
            }
            error?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = AppColors.Danger, textAlign = TextAlign.Center) }
            Text(
                "Se connecter avec mon navigateur à la place",
                style = MaterialTheme.typography.labelMedium, color = AppColors.Accent,
                modifier = Modifier.clickable(enabled = !loggingIn) { browser = true; auth.startBrowserLogin() }.hand(),
            )
            Text("Adresse de retour à déclarer : ${Config.REDIRECT_URI}", style = MaterialTheme.typography.labelSmall, color = AppColors.TextMuted)
        }
    }
}
