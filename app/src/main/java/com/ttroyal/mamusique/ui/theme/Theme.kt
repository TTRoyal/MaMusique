package com.ttroyal.mamusique.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object AppColors {
    val Bg = Color(0xFF121212)
    val Surface = Color(0xFF1E1E1E)
    val SurfaceAlt = Color(0xFF2A2A2A)
    val Text = Color(0xFFFFFFFF)
    val TextMuted = Color(0xFFA7A7A7)
    val Accent = Color(0xFF7C5CFF)
    val Danger = Color(0xFFFF5A5F)
}

private val scheme = darkColorScheme(
    primary = AppColors.Accent,
    onPrimary = Color.Black,
    background = AppColors.Bg,
    onBackground = AppColors.Text,
    surface = AppColors.Bg,
    onSurface = AppColors.Text,
    surfaceVariant = AppColors.Surface,
    onSurfaceVariant = AppColors.TextMuted,
    surfaceContainer = AppColors.Surface,
    error = AppColors.Danger,
)

@Composable
fun MaMusiqueTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme, content = content)
}

fun formatDuration(seconds: Double?): String {
    if (seconds == null || seconds.isNaN() || seconds < 0) return ""
    val s = seconds.toLong()
    return "%d:%02d".format(s / 60, s % 60)
}
