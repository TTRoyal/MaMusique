package com.ttroyal.mamusique.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.core.graphics.ColorUtils
import androidx.palette.graphics.Palette
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.util.concurrent.ConcurrentHashMap

private val colorCache = ConcurrentHashMap<String, Color>()

/**
 * Couleur d'ambiance tirée de la pochette (DA « Pochette ») : la teinte de l'album,
 * mêlée au bleu nuit et assez sombre pour que le texte clair reste lisible.
 */
@Composable
fun rememberArtworkColor(url: String?, fallback: Color = AppColors.Header): State<Color> {
    // La couleur n'est pas remise à zéro au changement d'image : on garde l'ancienne jusqu'à
    // ce que la nouvelle soit prête, puis on passe de l'une à l'autre en fondu.
    var target by remember { mutableStateOf(url?.let { colorCache[it] } ?: fallback) }
    LaunchedEffect(url, fallback) {
        val cached = url?.let { colorCache[it] }
        if (cached != null) target = cached else if (url.isNullOrBlank()) target = fallback
    }
    val context = LocalContext.current
    LaunchedEffect(url) {
        if (url.isNullOrBlank() || colorCache.containsKey(url)) return@LaunchedEffect
        val result = runCatching {
            SingletonImageLoader.get(context).execute(
                ImageRequest.Builder(context).data(url).allowHardware(false).size(96).build(),
            )
        }.getOrNull() as? SuccessResult ?: return@LaunchedEffect
        val color = withContext(Dispatchers.Default) {
            val palette = Palette.from(result.image.toBitmap()).generate()
            val swatch = palette.darkVibrantSwatch ?: palette.vibrantSwatch ?: palette.darkMutedSwatch ?: palette.dominantSwatch
            swatch?.let { tint(it.rgb) }
        } ?: return@LaunchedEffect
        colorCache[url] = color
        target = color
    }
    return animateColorAsState(target, tween(450, easing = { t -> t * t * (3f - 2f * t) }), label = "artworkColor")
}

private fun tint(rgb: Int): Color {
    var c = ColorUtils.blendARGB(rgb, AppColors.Header.toArgb(), 0.45f)
    // Contraste : le texte #F2F6FF doit rester lisible.
    while (ColorUtils.calculateLuminance(c) > 0.08) c = ColorUtils.blendARGB(c, 0xFF000000.toInt(), 0.15f)
    return Color(c)
}
