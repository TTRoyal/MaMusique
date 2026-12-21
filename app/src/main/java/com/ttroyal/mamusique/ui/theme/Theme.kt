package com.ttroyal.mamusique.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.R

/** DA « Pochette · Bleu nuit ». */
object AppColors {
    val Bg = Color(0xFF0B1018)
    val Surface = Color(0xFF151C28)
    val SurfaceAlt = Color(0xFF22304A)
    val Text = Color(0xFFF2F6FF)
    val TextMuted = Color(0xFFA7B4CC)
    val Accent = Color(0xFF5AB8FF)
    val OnAccent = Color(0xFF07111D)
    /** Texte accentué (titre en cours dans une liste, « Meilleur résultat »). */
    val AccentText = Color(0xFF7CC6FF)
    /** En-tête album / fond du lecteur, quand la pochette ne donne pas de couleur. */
    val Header = Color(0xFF14284A)
    val OnHeaderMuted = Color(0xFFBCCBE6)
    val MiniPlayer = Color(0xFF1D3A66)
    val MiniPlayerMuted = Color(0xFFC3D3EE)
    val ProgressTrack = Color(0xFF2B4A7A)
    val Danger = Color(0xFFFF6B6B)
    /** Tuile « Titres likés » : toujours ce bleu (comme sur PC). */
    val Liked = Color(0xFF3D78C2)
    /** Couleurs des éléments sans image (pochettes manquantes, raccourcis, avatars), comme sur PC. */
    val Tiles = listOf(
        Color(0xFFC2547A), // rose
        Color(0xFFB8862E), // ambre
        Color(0xFF4A5A8A), // ardoise
        Color(0xFF2E7D6B), // vert
        Color(0xFF3D78C2), // bleu
        Color(0xFF6B4E8A), // violet
    )

    /** Variante sans rose ni violet (refusés dans la DA), pour les grands aplats : avatar et en-tête d'artiste. */
    fun tileCalm(key: String?): Color {
        val calm = listOf(Tiles[1], Tiles[2], Tiles[3], Tiles[4])
        if (key.isNullOrEmpty()) return SurfaceAlt
        var h = 0x811C9DC5.toInt()
        for (b in key.encodeToByteArray()) { h = (h xor (b.toInt() and 0xFF)) * 0x01000193 }
        return calm[((h.toLong() and 0xFFFFFFFFL) % calm.size).toInt()]
    }

    /** Couleur fixe d'un élément, tirée d'un hash de son identifiant (FNV-1a). */
    fun tile(key: String?): Color {
        if (key.isNullOrEmpty()) return SurfaceAlt
        var h = 0x811C9DC5.toInt()
        for (b in key.encodeToByteArray()) { h = (h xor (b.toInt() and 0xFF)) * 0x01000193 }
        return Tiles[((h.toLong() and 0xFFFFFFFFL) % Tiles.size).toInt()]
    }
}

object AppShapes {
    val Card = 24.dp
    val Artwork = 18.dp
    val ArtworkSmall = 9.dp
    val Chip = 12.dp
}

private fun manrope(weight: Int) = Font(
    R.font.manrope,
    weight = FontWeight(weight),
    variationSettings = FontVariation.Settings(FontVariation.weight(weight)),
)

val Manrope = FontFamily(manrope(400), manrope(500), manrope(600), manrope(700), manrope(800))

private val base = TextStyle(fontFamily = Manrope, color = AppColors.Text)

private val typography = Typography(
    displayLarge = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 40.sp),
    headlineLarge = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 28.sp, letterSpacing = (-0.5).sp),
    headlineMedium = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 26.sp, letterSpacing = (-0.5).sp),
    headlineSmall = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 22.sp),
    titleLarge = base.copy(fontWeight = FontWeight.ExtraBold, fontSize = 18.sp, letterSpacing = (-0.3).sp),
    titleMedium = base.copy(fontWeight = FontWeight.SemiBold, fontSize = 16.sp),
    titleSmall = base.copy(fontWeight = FontWeight.SemiBold, fontSize = 14.sp),
    bodyLarge = base.copy(fontSize = 16.sp),
    bodyMedium = base.copy(fontSize = 14.sp),
    bodySmall = base.copy(fontSize = 12.sp),
    labelLarge = base.copy(fontWeight = FontWeight.SemiBold, fontSize = 14.sp),
    labelMedium = base.copy(fontWeight = FontWeight.SemiBold, fontSize = 12.sp),
    labelSmall = base.copy(fontWeight = FontWeight.Bold, fontSize = 11.sp),
)

private val scheme = darkColorScheme(
    primary = AppColors.Accent,
    onPrimary = AppColors.OnAccent,
    background = AppColors.Bg,
    onBackground = AppColors.Text,
    surface = AppColors.Bg,
    onSurface = AppColors.Text,
    surfaceVariant = AppColors.Surface,
    onSurfaceVariant = AppColors.TextMuted,
    surfaceContainer = AppColors.Surface,
    surfaceContainerHigh = AppColors.SurfaceAlt,
    error = AppColors.Danger,
)

@Composable
fun MaMusiqueTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme, typography = typography, content = content)
}

fun formatDuration(seconds: Double?): String {
    if (seconds == null || seconds.isNaN() || seconds < 0) return ""
    val s = seconds.toLong()
    return "%d:%02d".format(s / 60, s % 60)
}
