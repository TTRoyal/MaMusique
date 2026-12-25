package com.ttroyal.mamusique.playlists

import androidx.core.graphics.ColorUtils
import kotlin.math.abs

/** Couleurs des playlists. Mêmes valeurs et mêmes calculs que pc/src/playlists.rs. */
object PlaylistColors {
    val ALL = listOf(
        "Bleu" to 0xFF3D78C2.toInt(),
        "Turquoise" to 0xFF2E7D6B.toInt(),
        "Vert" to 0xFF4E7F37.toInt(),
        "Ambre" to 0xFFA87820.toInt(),
        "Orange" to 0xFFB5562B.toInt(),
        "Rouge" to 0xFF983A3A.toInt(),
        "Ardoise" to 0xFF4A5A8A.toInt(),
        "Graphite" to 0xFF56606F.toInt(),
    )
    const val DARK = 0xFF0B1018.toInt()

    fun hex(c: Int) = "#%06X".format(c and 0xFFFFFF)

    fun parse(s: String): Int? = s.takeIf { it.length == 7 && it[0] == '#' }?.substring(1)?.toIntOrNull(16)?.let { it or (0xFF shl 24) }

    /** Couleur de départ d'une cover dessinée, choisie d'après la playlist. */
    fun startFor(id: String) = ALL[id.toByteArray().sumOf { it.toInt() and 0xFF } % ALL.size].second

    fun hsl(c: Int) = FloatArray(3).also { ColorUtils.colorToHSL(c, it) }

    /** Version claire de la couleur, pour les boutons et le titre en cours. */
    fun vivid(c: Int): Int {
        val (h, s) = hsl(c)
        return ColorUtils.HSLToColor(floatArrayOf(h, (s * 1.35f).coerceAtMost(0.9f), 0.68f))
    }

    fun header(c: Int) = ColorUtils.blendARGB(c, DARK, 0.48f)
    /** Fond d'une tuile de style (page Recherche). */
    fun tile(c: Int) = ColorUtils.blendARGB(c, DARK, 0.18f)
    fun playerBar(c: Int) = ColorUtils.blendARGB(c, DARK, 0.40f)

    /**
     * Couleur dominante d'une image : la teinte la plus présente et la plus vive, ramenée à une
     * clarté qui va avec du texte blanc. Même calcul que sur PC.
     */
    fun dominant(pixels: IntArray): Int {
        val bins = Array(13) { FloatArray(4) }
        val hsl = FloatArray(3)
        for (p in pixels) {
            ColorUtils.colorToHSL(p, hsl)
            val vivid = hsl[1] * (1 - abs(2 * hsl[2] - 1))
            // Dernière case : les gris, qui ne gagnent que si l'image n'a pas de couleur.
            val gray = vivid < 0.12f
            val w = if (gray) 0.02f else vivid * vivid
            val b = bins[if (gray) 12 else (hsl[0] / 30f).toInt().coerceAtMost(11)]
            b[0] += (p shr 16 and 0xFF) * w
            b[1] += (p shr 8 and 0xFF) * w
            b[2] += (p and 0xFF) * w
            b[3] += w
        }
        val b = bins.maxBy { it[3] }
        if (b[3] <= 0f) return ALL[7].second
        fun mean(i: Int) = (b[i] / b[3]).toInt().coerceIn(0, 255)
        val (h, s, l) = hsl((0xFF shl 24) or (mean(0) shl 16) or (mean(1) shl 8) or mean(2))
        return ColorUtils.HSLToColor(floatArrayOf(h, s.coerceAtMost(0.6f), l.coerceIn(0.32f, 0.46f)))
    }
}
