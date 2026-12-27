package com.ttroyal.mamusique.ui.components

import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToLong
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * L'aurore du bilan : le temps écouté heure par heure, un voile de lumière par artiste, au-dessus de l'horizon.
 * Même calcul, point par point, que web/public/js/aurora.js, pc/src/aurora.rs et server/src/aurora.rs.
 */
object Aurora {
    /** L'instant des images fixes (cases). */
    const val STILL = 4.0

    /** Une couche : sa couleur (0xRRGGBB) et ses 24 valeurs cumulées, l'heure la plus écoutée valant 1. */
    class Layer(val color: Int, val v: DoubleArray)

    private fun fract(x: Double) = x - floor(x)
    private fun hash(x: Double, y: Double): Double {
        val a = fract(x * 123.34)
        val b = fract(y * 456.21)
        val d = a * (a + 45.32) + b * (b + 45.32)
        return fract((a + d) * (b + d))
    }
    private fun noise(x: Double, y: Double): Double {
        val i = floor(x); val j = floor(y)
        val u = x - i; val v = y - j
        val s = u * u * (3 - 2 * u); val t = v * v * (3 - 2 * v)
        val a = hash(i, j); val b = hash(i + 1, j); val c = hash(i, j + 1); val d = hash(i + 1, j + 1)
        return a + (b - a) * s + (c + (d - c) * s - a - (b - a) * s) * t
    }
    private fun cloud(x: Double, y: Double) = noise(x, y) * 0.55 + noise(x * 2.1 + 3.7, y * 2.1 + 3.7) * 0.3 + noise(x * 4.3 + 9.1, y * 4.3 + 9.1) * 0.15
    private fun ramp(a: Double, b: Double, x: Double): Double { val t = ((x - a) / (b - a)).coerceIn(0.0, 1.0); return t * t * (3 - 2 * t) }

    // Les trois courbes du voile, calculées une fois : sous l'horizon, au-dessus, et l'éclat final.
    private fun table(to: Double, f: (Double) -> Double) = DoubleArray(513) { f(it / 512.0 * to) }
    private val UNDER = table(0.1) { exp(-it * it / 0.0011) }
    private val OVER = table(4.0) { exp(-it.pow(1.25) * 1.9) }
    private val SHINE = table(6.0) { 1 - exp(-it * 1.55) }
    // Le dosage « Lignes dans l'aurore » : force du voile, des autres, de la ligne de crête (et sa largeur) et de la lumière sous la crête.
    private const val VEIL = 0.95
    private const val OTHERS = 0.4
    private const val LINE = 1.008
    private const val WIDE = 0.014
    private const val BODY = 0.5

    private fun read(tab: DoubleArray, x: Double, to: Double): Double {
        val p = min(511.999, x / to * 512)
        val i = p.toInt()
        return tab[i] + (tab[i + 1] - tab[i]) * (p - i)
    }

    /** La part de chaque artiste, heure par heure, adoucie : 256 points par couche, l'artiste le plus écouté d'abord. */
    fun veils(layers: List<Layer>): List<DoubleArray> = layers.indices.reversed().map { n ->
        val own = DoubleArray(24) { max(0.0, layers[n].v[it] - (layers.getOrNull(n + 1)?.v?.get(it) ?: 0.0)) }
        DoubleArray(256) { i ->
            val h = i / 256.0 * 24
            var v = 0.0
            var w = 0.0
            for (j in floor(h).toInt() - 3..floor(h).toInt() + 3) {
                val g = exp(-((h - j - 0.5) / 1.15).pow(2))
                v += own[(j + 24) % 24] * g
                w += g
            }
            min(0.5, v / w)
        }
    }

    /**
     * L'image, en points ARGB opaques sur [bg] (0xRRGGBB), ligne du haut d'abord. [layers] : de la plus large à la
     * plus étroite. [t] : l'instant, en secondes (l'aurore ondule). [x] : l'endroit pointé, de 0 à 1, et [on] sa
     * force, de 0 (rien de pointé) à 1 : la lumière monte là et baisse ailleurs. [out] : un tableau à réutiliser.
     */
    fun pixels(layers: List<Layer>, w: Int, h: Int, t: Double, x: Double, on: Double, bg: Int, out: IntArray = IntArray(w * h)): IntArray {
        val n = layers.size
        val data = veils(layers)
        val colors = layers.reversed().map { c -> DoubleArray(3) { (c.color shr (16 - 8 * it) and 0xFF) / 255.0 } }
        val back = DoubleArray(3) { (bg shr (16 - 8 * it) and 0xFF) / 255.0 }
        val base = DoubleArray(n); val tall = DoubleArray(n); val gain = DoubleArray(n)
        val top = DoubleArray(n); val line = DoubleArray(n); val body = DoubleArray(n)
        val ratio = w.toDouble() / h
        val blink = t * 1.3
        for (px in 0 until w) {
            val u = (px + 0.5) / w
            val near = exp(-((u - x) / 0.11).pow(2)) * on
            val dim = 1 - on * 0.42 * (1 - near)
            // Près des bords et du haut, la lumière se fond dans la nuit : jamais de coupure nette.
            val edge = ramp(0.0, 0.1, u) * ramp(0.0, 0.1, 1 - u)
            for (a in 0 until n) {
                val wave = sin(u * 9 + t * 0.5 + a * 1.9) * 0.5 + sin(u * 21 - t * 0.35 + a) * 0.25
                val p = (u + wave * 0.03 + (a - 1.5) * 0.03).coerceIn(0.004, 0.996) * 256 - 0.5
                val i = floor(p).toInt().coerceIn(0, 254)
                val f = (p - i).coerceIn(0.0, 1.0)
                val v = data[a][i] + (data[a][i + 1] - data[a][i]) * f
                val fold = u * ratio + sin(u * 13 + t * 0.3 + a * 2) * 0.08 + wave * 0.06
                val ray = 0.8 + 0.35 * cloud(fold * 16 + a * 5, t * 0.22)
                base[a] = 0.25 + (1.5 - a) * 0.035 + wave * 0.05
                tall[a] = (0.045 + v * 1.15) * (1 + 0.4 * near) * (0.9125 + 0.15 * ray)
                // « Les autres » (le dernier voile) restent en retrait, pour laisser voir les artistes.
                val others = a == n - 1 && n > 1
                val lit = (1 + 0.6 * near) * dim * edge * (if (others) OTHERS else 1.0)
                gain[a] = (0.3 + v * 2.3) * ray * lit * VEIL
                // La crête de chaque artiste : une ligne douce en haut de son voile, et sa lumière en dessous.
                val s = if (others) 0.0 else ramp(0.004, 0.05, v * lit)
                top[a] = tall[a] * 0.78
                line[a] = s * (0.7 + v * lit * 3) * LINE
                body[a] = s * (0.6 + v * lit * 1.6) * (0.7 + 0.3 * ray) * BODY
            }
            val sx = u * ratio * 46
            val si = floor(sx)
            val sf = sx - si
            for (py in 0 until h) {
                val q = (h - py - 0.5) / h
                val lid = ramp(0.0, 0.28, 1 - q)
                var red = 0.0; var green = 0.0; var blue = 0.0
                for (a in 0 until n) {
                    val d = q - base[a]
                    var m = (if (d < 0) read(UNDER, -d, 0.1) else read(OVER, d / tall[a], 4.0)) * gain[a] * lid
                    if (line[a] > 0) {
                        val e = (d - top[a]) / WIDE
                        if (e > -3 && e < 3) m += line[a] * exp(-e * e)
                        if (d > -0.01 && d < top[a]) m += body[a] * (0.12 + 0.75 * (max(0.0, d) / top[a]).pow(2.2))
                    }
                    val c = colors[a]
                    red += c[0] * m; green += c[1] * m; blue += c[2] * m
                }
                if (q > 0.35) {
                    val sy = q * 46
                    val sj = floor(sy)
                    val r = hash(si, sj)
                    if (r >= 0.9) {
                        val dx = sf - hash(si + 7, sj + 7) * 0.7 - 0.15
                        val dy = sy - sj - hash(si + 13, sj + 13) * 0.7 - 0.15
                        val s = (1 - ramp(0.0, 0.075, sqrt(dx * dx + dy * dy))) * (0.35 + 0.45 * sin(blink + r * 90)) * ramp(0.35, 0.9, q) * 0.6
                        red += 0.8 * s; green += 0.88 * s; blue += s
                    }
                }
                fun byte(c: Double, b: Double) = ((b + read(SHINE, max(0.0, c), 6.0) * (1 - b)) * 255).toInt()
                out[py * w + px] = (0xFF shl 24) or (byte(red, back[0]) shl 16) or (byte(green, back[1]) shl 8) or byte(blue, back[2])
            }
        }
        return out
    }

    /** « 1 h 24 », « 38 min ». */
    fun span(secs: Double): String {
        val m = (secs / 60).roundToLong()
        return when {
            m < 60 -> "$m\u00a0min"
            m % 60 == 0L -> "${m / 60}\u00a0h"
            else -> "${m / 60}\u00a0h\u00a0${(m % 60).toString().padStart(2, '0')}"
        }
    }

    /** Secondes de la couche [i] à une heure, ou sur toute la période. Les couches sont cumulées. */
    fun part(layers: List<Layer>, max: Double, i: Int, hour: Int?): Double {
        fun at(h: Int) = (layers[i].v[h] - (layers.getOrNull(i + 1)?.v?.get(h) ?: 0.0)) * max
        return hour?.let(::at) ?: (0 until 24).sumOf(::at)
    }

    /**
     * Ce qu'on lit en grand au-dessus de l'aurore : le total, ou l'heure pointée et l'artiste qui y domine.
     * Sans [max] (ancien serveur), pas de durée.
     */
    fun told(layers: List<Layer>, names: List<String>, max: Double, hour: Int?, slots: List<String>? = null): Pair<String, String> {
        if (hour == null) return if (max > 0) span(layers[0].v.sum() * max) to "au total" else "" to ""
        fun own(i: Int) = layers[i].v[hour] - (layers.getOrNull(i + 1)?.v?.get(hour) ?: 0.0)
        var lead = 0
        for (i in 1 until layers.size) if (own(i) > (if (lead > 0) own(lead) else 0.0)) lead = i
        val secs = layers[0].v[hour] * max
        val big = if (max <= 0) "" else if (secs < 30) "Silence" else span(secs)
        // L'aurore d'une année : le serveur donne le nom de chaque tranche (« du 14 au 31 décembre »).
        val whenText = slots?.getOrNull(hour) ?: "de $hour\u00a0h à ${(hour + 1) % 24}\u00a0h"
        return big to whenText + if (lead > 0) ", surtout ${names[lead]}" else ""
    }

    /** L'heure la plus écoutée. */
    fun best(layers: List<Layer>): Int = (0 until 24).maxByOrNull { layers[0].v[it] } ?: 0
}
