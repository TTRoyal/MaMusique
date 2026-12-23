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
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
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
import androidx.activity.compose.LocalActivity
import androidx.annotation.DrawableRes
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.R
import com.ttroyal.mamusique.auth.AuthManager
import com.ttroyal.mamusique.auth.LoginProvider
import com.ttroyal.mamusique.ui.theme.AppColors

@Composable
fun LoginScreen(auth: AuthManager) {
    val activity = LocalActivity.current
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
            if (loggingIn) {
                CircularProgressIndicator(color = AppColors.Accent, modifier = Modifier.size(32.dp), strokeWidth = 3.dp)
            } else {
                val login = { provider: LoginProvider -> activity?.let { auth.startLogin(it, provider) } ?: Unit }
                Column(Modifier.widthIn(max = 340.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    // Couleurs des boutons de la page de connexion de SB'Music.
                    ProviderButton("Continuer avec Google", Color.White, Color(0xFF1F1F1F), R.drawable.ic_google) { login(LoginProvider.GOOGLE) }
                    ProviderButton("Continuer avec Discord", Color(0xFF5865F2), Color.White, R.drawable.ic_discord) { login(LoginProvider.DISCORD) }
                    ProviderButton("E-mail ou clé d'accès", AppColors.SurfaceAlt, AppColors.Text) { login(LoginProvider.EMAIL) }
                }
            }
            error?.let { Text(it, color = AppColors.Danger, textAlign = TextAlign.Center) }
        }
    }
}

@Composable
private fun ProviderButton(text: String, background: Color, color: Color, @DrawableRes logo: Int? = null, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        colors = ButtonDefaults.buttonColors(containerColor = background, contentColor = color),
        modifier = Modifier.fillMaxWidth().height(52.dp),
    ) {
        logo?.let {
            Icon(painterResource(it), null, tint = Color.Unspecified, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(10.dp))
        }
        Text(text, fontWeight = FontWeight.Bold)
    }
}
