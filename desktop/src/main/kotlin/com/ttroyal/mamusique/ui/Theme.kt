package com.ttroyal.mamusique.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.platform.Font
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** DA « Pochette · Bleu nuit » (mêmes valeurs que l'app Android). */
object AppColors {
    val Window = Color(0xFF06090F)
    val Bg = Color(0xFF0B1018)
    val Surface = Color(0xFF151C28)
    val SurfaceAlt = Color(0xFF22304A)
    val Text = Color(0xFFF2F6FF)
    val TextMuted = Color(0xFFA7B4CC)
    val Accent = Color(0xFF5AB8FF)
    val OnAccent = Color(0xFF07111D)
    val AccentText = Color(0xFF7CC6FF)
    val Header = Color(0xFF14284A)
    val OnHeaderMuted = Color(0xFFBCCBE6)
    val PlayerBar = Color(0xFF1D3A66)
    val PlayerBarMuted = Color(0xFFC3D3EE)
    val ProgressTrack = Color(0xFF2B4A7A)
    val Danger = Color(0xFFFF6B6B)
}

object AppShapes {
    val Card = 24.dp
    val Artwork = 18.dp
    val ArtworkSmall = 10.dp
    val Chip = 12.dp
}

private fun font(file: String, weight: Int) = Font(
    identity = file,
    data = AppColors::class.java.getResourceAsStream("/fonts/$file")!!.readBytes(),
    weight = FontWeight(weight),
)

val Manrope = FontFamily(
    font("Manrope-Regular.ttf", 400),
    font("Manrope-SemiBold.ttf", 600),
    font("Manrope-Bold.ttf", 700),
    font("Manrope-ExtraBold.ttf", 800),
)

private val base = TextStyle(fontFamily = Manrope, color = AppColors.Text)

private val typography = Typography(
    displayLarge = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 56.sp, lineHeight = 60.sp),
    displayMedium = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 44.sp, lineHeight = 48.sp),
    headlineLarge = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 32.sp, letterSpacing = (-0.5).sp),
    headlineMedium = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 26.sp, letterSpacing = (-0.5).sp),
    headlineSmall = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 22.sp),
    titleLarge = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 18.sp, letterSpacing = (-0.3).sp),
    titleMedium = base.copy(fontWeight = FontWeight.Bold, fontSize = 15.sp),
    titleSmall = base.copy(fontWeight = FontWeight.Bold, fontSize = 14.sp),
    bodyLarge = base.copy(fontSize = 16.sp),
    bodyMedium = base.copy(fontSize = 14.sp),
    bodySmall = base.copy(fontSize = 13.sp, color = AppColors.TextMuted),
    labelLarge = base.copy(fontWeight = FontWeight.Bold, fontSize = 14.sp),
    labelMedium = base.copy(fontWeight = FontWeight.Bold, fontSize = 13.sp),
    labelSmall = base.copy(fontWeight = FontWeight.Bold, fontSize = 12.sp),
)

private val scheme = darkColorScheme(
    primary = AppColors.Accent,
    onPrimary = AppColors.OnAccent,
    background = AppColors.Bg,
    onBackground = AppColors.Text,
    surface = AppColors.Surface,
    onSurface = AppColors.Text,
    surfaceVariant = AppColors.Surface,
    onSurfaceVariant = AppColors.TextMuted,
    surfaceContainer = AppColors.Surface,
    surfaceContainerHigh = AppColors.SurfaceAlt,
    surfaceContainerHighest = AppColors.SurfaceAlt,
    outline = AppColors.ProgressTrack,
    error = AppColors.Danger,
)

@Composable
fun MaMusiqueTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme, typography = typography, content = content)
}

fun formatMs(ms: Long): String {
    if (ms < 0) return "0:00"
    val s = ms / 1000
    return "%d:%02d".format(s / 60, s % 60)
}

fun formatDuration(seconds: Double?): String =
    if (seconds == null || seconds.isNaN() || seconds <= 0) "" else formatMs((seconds * 1000).toLong())
