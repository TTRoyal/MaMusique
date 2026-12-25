package com.ttroyal.mamusique.ui.components

import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.roundToLong
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * L'aurore du bilan : le temps écouté heure par heure, une bande de lumière par artiste.
 * Même calcul, point par point, que web/public/js/aurora.js, pc/src/aurora.rs et server/src/aurora.rs.
 */
object Aurora {
    /** Hauteur de l'heure la plus écoutée, en part de la hauteur de l'image : le reste est pour la lueur. */
    const val PEAK = 0.84

    /** Une couche : sa couleur (0xRRGGBB) et ses 24 valeurs cumulées, l'heure la plus écoutée valant 1. */
    class Layer(val color: Int, val v: DoubleArray)

    /** Courbe douce qui passe par chaque heure sans la dépasser (cubique monotone, minuit rejoint 23 h). */
    class Smooth(private val v: DoubleArray) {
        private val m = DoubleArray(24) { i ->
            val a = v[i] - v[(i + 23) % 24]
            val b = v[(i + 1) % 24] - v[i]
            if (a * b <= 0) 0.0 else 2 * a * b / (a + b)
        }

        fun at(u: Double): Double {
            val x = ((u * 24 - 0.5) % 24 + 24) % 24
            val i = floor(x).toInt() % 24
            val t = x - floor(x)
            val j = (i + 1) % 24
            val a = t * t
            val b = a * t
            return max(0.0, (2 * b - 3 * a + 1) * v[i] + (b - 2 * a + t) * m[i] + (3 * a - 2 * b) * v[j] + (b - a) * m[j])
        }
    }

    private fun hash(n: Double): Double { val x = sin(n * 127.1) * 43758.5453; return x - floor(x) }
    private fun noise(x: Double): Double { val i = floor(x); val f = x - i; return hash(i) + (hash(i + 1) - hash(i)) * (f * f * (3 - 2 * f)) }
    private fun step(t: Double): Double { val x = ((t + 0.6) / 1.2).coerceIn(0.0, 1.0); return x * x * (3 - 2 * x) }
    private fun byte(v: Double) = (v * 255).roundToInt().coerceIn(0, 255)

    /**
     * L'image, en points ARGB opaques sur [bg] (0xRRGGBB), ligne du haut d'abord. [layers] : de la plus
     * large à la plus étroite. [k] : points de l'image par point d'écran.
     */
    fun pixels(layers: List<Layer>, w: Int, h: Int, k: Double, bg: Int): IntArray {
        val n = layers.size
        val out = IntArray(w * h) { bg or (0xFF shl 24) }
        if (n == 0) return out
        val curves = layers.reversed().map { Smooth(it.v) }
        val colors = layers.reversed().map { c -> DoubleArray(3) { (c.color shr (16 - 8 * it) and 0xFF) / 255.0 } }
        val back = DoubleArray(3) { (bg shr (16 - 8 * it) and 0xFF) / 255.0 }
        val glow = DoubleArray(3) { colors[n - 1][it] + (1 - colors[n - 1][it]) * 0.15 }
        val px = h * PEAK
        val c = DoubleArray(n)
        val sum = DoubleArray(3)
        for (x in 0 until w) {
            val u = (x + 0.5) / w
            val r = x / (437.5 * k)
            val rays = 0.5 * noise(r * 46) + 0.32 * noise(r * 110) + 0.18 * noise(r * 230)
            for (i in 0 until n) c[i] = max(curves[i].at(u), if (i > 0) c[i - 1] else 0.0)
            val top = c[n - 1]
            if (top < 0.004) continue
            val slope = (curves[n - 1].at(u + 1.5 / w) - top) * px / 1.5
            val lean = 1 / sqrt(1 + slope * slope)
            val rows = min(h, ceil(top * px + 64 * k).toInt())
            for (j in 0 until rows) {
                val y = j + 0.5
                var a = 0.0
                var cover = 0.0
                sum.fill(0.0)
                for (i in 0 until n) {
                    val b = c[i]
                    if ((b - a) * px > 0.4) {
                        val low = (y - a * px) * lean
                        val high = (b * px - y) * lean
                        val m = step(low - if (i > 0) 0.9 * k else 0.0) * step(high)
                        if (m > 0) {
                            val t = ((y / px - a) / (b - a)).coerceIn(0.0, 1.0)
                            val up = max(high, 0.0)
                            val body = 0.46 + 0.42 * t * t + 0.42 * (rays - 0.35) * (0.35 + 0.65 * t)
                            val rim = exp(-up / (1.6 * k)) * 0.75 + exp(-up / (7 * k)) * 0.28
                            val p = colors[i]
                            for (ch in 0..2) sum[ch] += (p[ch] * body + (p[ch] + (1 - p[ch]) * 0.28) * rim) * m
                            cover += m
                        }
                    }
                    a = b
                }
                val o = (y - top * px) * lean
                val halo = if (o > 0) exp(-o / (9 * k)) * 0.26 * (0.5 + rays) else 0.0
                val mix = min(1.0, cover)
                val div = max(1.0, cover)
                var argb = 0xFF
                for (ch in 0..2) argb = argb shl 8 or byte(back[ch] + (sum[ch] / div - back[ch]) * mix + glow[ch] * halo)
                out[(h - 1 - j) * w + x] = argb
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

    /** Les repères de l'échelle, en secondes : deux ou trois lignes rondes sous l'heure la plus écoutée. */
    fun ticks(max: Double): List<Double> {
        val size = listOf(5, 10, 15, 30, 60, 120, 180, 360, 720, 1440, 2880).map { it * 60.0 }.firstOrNull { max / it < 3.5 } ?: (5760 * 60.0)
        return generateSequence(size) { it + size }.takeWhile { it <= max }.toList()
    }

    /** Secondes de la couche [i] à une heure, ou sur toute la période. Les couches sont cumulées. */
    fun part(layers: List<Layer>, max: Double, i: Int, hour: Int?): Double {
        fun at(h: Int) = (layers[i].v[h] - (layers.getOrNull(i + 1)?.v?.get(h) ?: 0.0)) * max
        return hour?.let(::at) ?: (0 until 24).sumOf(::at)
    }

    /** L'heure la plus écoutée. */
    fun best(layers: List<Layer>): Int = (0 until 24).maxByOrNull { layers[0].v[it] } ?: 0
}
