package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material3.Icon
import androidx.compose.ui.draw.clip
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.auth.AuthManager
import com.ttroyal.mamusique.ui.theme.AppColors

@Composable
fun LoginScreen(auth: AuthManager) {
    val context = LocalContext.current
    val loggingIn by auth.loggingIn.collectAsState()
    val error by auth.error.collectAsState()

    Box(
        Modifier
            .fillMaxSize()
            .systemBarsPadding()
            .padding(24.dp),
    ) {
        Column(
            Modifier.align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Box(
                Modifier
                    .size(88.dp)
                    .clip(RoundedCornerShape(24.dp))
                    .background(AppColors.Accent),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Filled.MusicNote, null, tint = AppColors.OnAccent, modifier = Modifier.size(44.dp))
            }
            Text("MaMusique", color = AppColors.Text, fontSize = 36.sp, fontWeight = FontWeight.ExtraBold)
            Text("Connecte ton compte SB'Music pour commencer.", color = AppColors.TextMuted, textAlign = TextAlign.Center)
            Spacer(Modifier.height(4.dp))
            Button(
                onClick = { auth.startLogin(context) },
                enabled = !loggingIn,
                colors = ButtonDefaults.buttonColors(containerColor = AppColors.Accent),
                modifier = Modifier.widthIn(min = 240.dp).height(52.dp),
            ) {
                if (loggingIn) CircularProgressIndicator(color = AppColors.OnAccent, modifier = Modifier.size(22.dp), strokeWidth = 2.dp)
                else Text("Se connecter avec SB'Music", color = AppColors.OnAccent, fontWeight = FontWeight.Bold)
            }
            error?.let { Text(it, color = AppColors.Danger, textAlign = TextAlign.Center) }
        }
    }
}
