package com.ttroyal.mamusique.player

import kotlin.math.ceil
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.pow
import kotlin.math.sqrt

/*
 * Analyse d'un titre pour le mode DJ (même méthode que beats.rs sur PC : garder les deux identiques).
 * On étudie séparément le début et la fin du titre (64 s chacun), là où les mix ont lieu :
 * tempo et temps calés à quelques millisecondes, premier temps des mesures, début des phrases
 * de 4 mesures, énergie de chaque mesure et tonalité.
 * Fichier sans dépendance Android : il se teste sur un ordinateur.
 */

internal const val DJ_RATE = 48_000
private const val SR = 48_000.0

/** Pas de la courbe des attaques : 5 ms. */
private const val HOP = 240
private const val HOP_S = 0.005

/** Durée étudiée au début et à la fin. */
private const val ZONE_S = 64.0

/** En dessous, le rythme est trop flou pour caler quoi que ce soit dessus. */
private const val MIN_CONF = 1.8

/** Rythme et énergie d'un bout du titre. */
class Zone(
    val bpm: Double,
    /** Un premier temps de phrase (4 mesures), en secondes depuis le début du titre. */
    val phrase0: Double,
    /** Netteté du rythme : attaques sur les temps / attaques moyennes. */
    val conf: Double,
    /** Tonalité : 0-11 majeur (do = 0), 12-23 mineur, -1 inconnue. */
    val key: Int,
    /** Énergie par mesure (dB) à partir de `bars0` : toutes fréquences et basses. */
    val bars0: Double,
    val full: FloatArray,
    val low: FloatArray,
) {
    val beat get() = 60.0 / bpm
    val bar get() = 240.0 / bpm
    val steady get() = bpm > 0.0 && conf >= MIN_CONF
}

class Analysis(
    val duration: Double,
    /** Où le titre est vraiment audible : après le silence du début, avant le fondu de fin. */
    val start: Double,
    val end: Double,
    /** Fin du plein volume : juste avant que le titre commence à baisser. */
    val loud: Double,
    /** Niveau de référence (médiane), en dBFS. */
    val level: Double,
    val head: Zone,
    val tail: Zone,
) {
    fun encode(): String {
        fun z(z: Zone) = listOf(z.bpm, z.phrase0, z.conf, z.key, z.bars0).joinToString(" ") +
            "/" + z.full.joinToString(" ") + "/" + z.low.joinToString(" ")
        return listOf(duration, start, end, loud, level).joinToString(" ") + "|" + z(head) + "|" + z(tail)
    }

    companion object {
        fun decode(s: String): Analysis? = runCatching {
            fun floats(t: String) = if (t.isEmpty()) FloatArray(0) else t.split(' ').map { it.toFloat() }.toFloatArray()
            fun zone(t: String): Zone {
                val (a, full, low) = t.split('/')
                val v = a.split(' ')
                return Zone(v[0].toDouble(), v[1].toDouble(), v[2].toDouble(), v[3].toInt(), v[4].toDouble(), floats(full), floats(low))
            }
            val (g, head, tail) = s.split('|')
            val v = g.split(' ').map { it.toDouble() }
            Analysis(v[0], v[1], v[2], v[3], v[4], zone(head), zone(tail))
        }.getOrNull()
    }
}

/**
 * Reçoit le titre décodé au fur et à mesure (48 kHz stéréo) et n'en garde que ce qu'il faut :
 * le niveau partout, et le son du début et de la fin en mono.
 */
class DjListener {
    private val head = ShortArray(96 * DJ_RATE)
    private val tail = ShortArray(130 * DJ_RATE) // tourne sur elle-même
    private var frames = 0

    private val seconds = ArrayList<Double>()
    private val slices = ArrayList<Double>() // 50 ms
    private var second = 0.0
    private var slice = 0.0

    fun feed(pcm: ShortArray, count: Int) {
        for (i in 0 until count) {
            val sum = pcm[i * 2] + pcm[i * 2 + 1]
            val mono = (sum shr 1).toShort()
            if (frames < head.size) head[frames] = mono
            tail[frames % tail.size] = mono
            val m = sum / 65_536.0
            second += m * m
            slice += m * m
            frames++
            if (frames % DJ_RATE == 0) { seconds.add(db(second / DJ_RATE)); second = 0.0 }
            if (frames % 2400 == 0) { slices.add(db(slice / 2400)); slice = 0.0 }
        }
    }

    private fun db(power: Double) = 10.0 * log10(max(power, 1e-12))

    /**
     * Fin du plein volume. On part de la dernière seconde forte et on remonte le temps tant que
     * c'était plus fort juste avant : on arrive ainsi en haut de la baisse, avant le fondu du titre.
     */
    private fun loudEnd(end: Double, level: Double): Double {
        val n = min(ceil(end).toInt(), seconds.size)
        // Niveau moyen sur 3 s : un coup de batterie manquant ne compte pas.
        val l = DoubleArray(n) { k ->
            val from = max(k - 2, 0)
            10.0 * log10((from..k).sumOf { 10.0.pow(seconds[it] / 10.0) } / (k - from + 1))
        }
        // Une fin calme peut durer : on ne coupe pas plus de 25 s de musique, 45 s avec la baisse.
        val strong = l.indexOfLast { it >= level - 4.0 }
        var k = max(if (strong < 0) n - 1 else strong, n - 26)
        val floor = max(n - 46, 0)
        while (true) {
            var best = k
            for (j in max(k - 4, floor) until k) if (l[j] >= l[k] + 0.5 && l[j] > l[best]) best = j
            if (best == k) return min(k + 1.0, end)
            k = best
        }
    }

    fun finish(): Analysis? {
        if (frames % DJ_RATE != 0) seconds.add(db(second / (frames % DJ_RATE)))
        if (frames % 2400 != 0) slices.add(db(slice / (frames % 2400)))
        val total = frames / SR
        if (total < 10.0) return null
        // Sous −60 dBFS : silence, ignoré ; référence = médiane des autres secondes.
        val loud = seconds.filter { it >= -60.0 }.sorted()
        if (loud.isEmpty()) return null
        val level = loud[loud.size / 2]
        // Fin audible : fin de la dernière seconde à au moins référence − 10 dB.
        val last = seconds.indexOfLast { it >= level - 10.0 }
        if (last < 0) return null
        var end = min(last + 1.0, total)
        if (end > total - 1.0 || end < total / 2.0) end = total
        // Début audible : première tranche de 50 ms à moins de 30 dB de la référence.
        val start = max(slices.indexOfFirst { it >= level - 30.0 }, 0) * 0.05
        val from = if (start > 30.0) 0.0 else start

        fun part(a: Double, b: Double): Zone {
            val i = (max(a, 0.0) * SR).toInt().coerceAtMost(frames)
            val j = (max(b, 0.0) * SR).toInt().coerceIn(i, frames)
            if (j <= head.size) return zone(head, i, j, i / SR)
            val kept = max(frames - tail.size, 0)
            val lo = max(i, kept)
            if (j - lo < 12 * DJ_RATE) return none(i / SR)
            val piece = ShortArray(j - lo) { tail[(lo + it) % tail.size] }
            return zone(piece, 0, piece.size, lo / SR)
        }
        return Analysis(total, from, end, loudEnd(end, level), level, part(from, min(from + ZONE_S, end)), part(max(end - ZONE_S, from), end))
    }
}

private fun none(at: Double) = Zone(0.0, at, 0.0, -1, at, FloatArray(0), FloatArray(0))

/** Étudie les trames `lo` à `hi` ; `at` est la position de `lo` dans le titre (s). */
private fun zone(pcm: ShortArray, lo: Int, hi: Int, at: Double): Zone {
    val n = (hi - lo) / HOP
    if (n * HOP_S < 12.0) return none(at)
    // Énergie par pas de 5 ms : basses (< 150 Hz), aigus (> 2 kHz), tout.
    val al = 1.0 - exp(-2.0 * PI * 150.0 / SR)
    val ah = 1.0 - exp(-2.0 * PI * 2000.0 / SR)
    var l1 = 0.0
    var l2 = 0.0
    var h1 = 0.0
    val low = DoubleArray(n)
    val high = DoubleArray(n)
    val full = DoubleArray(n)
    for (k in 0 until n) {
        var el = 0.0
        var eh = 0.0
        var ef = 0.0
        for (i in lo + k * HOP until lo + (k + 1) * HOP) {
            val m = pcm[i].toDouble()
            l1 += al * (m - l1)
            l2 += al * (l1 - l2)
            h1 += ah * (m - h1)
            el += l2 * l2
            eh += (m - h1) * (m - h1)
            ef += m * m
        }
        low[k] = el / HOP
        high[k] = eh / HOP
        full[k] = ef / HOP
    }
    // Lissage sur 20 ms : une note grave tenue ne doit pas ressembler à des attaques.
    fun flat(e: DoubleArray) = DoubleArray(n) { k ->
        var s = 0.0
        for (i in max(k - 2, 0) until min(k + 2, n)) s += e[i]
        ln(1.0 + s / 4.0)
    }
    val lowsE = flat(low)
    val highsE = flat(high)
    // Attaques, grosse caisse d'abord.
    val on = DoubleArray(n) { rise(lowsE, it) + 0.5 * rise(highsE, it) }
    val raw = on.average()
    // Presque aucune attaque : une nappe, pas un rythme.
    if (raw < 0.02) return none(at)
    for (i in 0 until n) on[i] = min(on[i] / raw, 12.0)
    val mean = on.average()
    val (period, phase0, conf) = tempo(on, mean) ?: return none(at)
    var phase = phase0
    // Premier temps de la mesure : là où l'accord change et où la grosse caisse appuie.
    val sound = Sound(pcm, lo, hi)
    var found = downbeat(sound, lowsE, phase, period)
    // Tempo lu à la moitié du vrai : les temps d'à côté sont aussi forts, on garde les plus logiques.
    fun weight(from: Double): Double {
        var s = 0.0
        var k = 0
        while (true) {
            val i = (from + k * period).roundToInt()
            if (i >= n) return s
            s += on[i]
            k++
        }
    }
    val other = (phase + period / 2.0) % period
    if (weight(other) > 0.5 * weight(phase)) {
        val alt = downbeat(sound, lowsE, other, period)
        if (sharpness(sound, other, alt.down, period) > sharpness(sound, phase, found.down, period)) {
            phase = other
            found = alt
        }
    }
    val down = found.down
    val changes = found.changes
    if (changes.size < 16) return none(at)

    // Énergie par mesure, puis début des phrases de 4 mesures : là où l'énergie ou l'accord bouge.
    val bar = period * 4.0
    val bars0 = phase + down * period
    val nb = max(floor((n - bars0) / bar), 0.0).toInt()
    fun db(e: DoubleArray, k: Int): Float {
        val i = (bars0 + k * bar).toInt()
        val j = min((bars0 + (k + 1) * bar).toInt(), n)
        var s = 0.0
        for (x in i until j) s += e[x]
        return (10.0 * log10(max(s / max(j - i, 1) / (32_768.0 * 32_768.0), 1e-12))).toFloat()
    }
    val fulls = FloatArray(nb) { db(full, it) }
    val lows = FloatArray(nb) { db(low, it) }
    val moves = DoubleArray(nb) { k ->
        val jump = if (k == 0) 0.0 else max(min(abs(fulls[k] - fulls[k - 1]), 12f) + min(abs(lows[k] - lows[k - 1]), 12f) - 1.5f, 0f) / 6.0
        jump + 0.1 * (changes.getOrNull(down + k * 4) ?: 0.0)
    }
    val phrase = if (nb >= 8) bestOf(4) { share(moves, 4, it) } else 0
    return Zone(60.0 / (period * HOP_S), at + (bars0 + phrase * bar) * HOP_S, conf, keyOf(found.chroma), at + bars0 * HOP_S, fulls, lows)
}

/** Un morceau de son mono. */
private class Sound(val pcm: ShortArray, val lo: Int, hi: Int) {
    val frames = hi - lo
}

private class Bars(
    /** Numéro du temps (0 à 3) qui ouvre les mesures. */
    val down: Int,
    /** Changement d'accord à chaque temps. */
    val changes: DoubleArray,
    /** Notes présentes sur toute la zone. */
    val chroma: DoubleArray,
)

/** Attaque : hausse du log de l'énergie sur 15 ms. */
private fun rise(e: DoubleArray, k: Int) = if (k < 4) 0.0 else max(e[k] - e[k - 3], 0.0)

/** Part de `v` qui tombe tous les `step` à partir de `p` (1 = ni plus ni moins qu'ailleurs). */
private fun share(v: DoubleArray, step: Int, p: Int): Double {
    var s = 0.0
    for (i in p until v.size step step) s += v[i]
    return s / max(v.sum(), 1e-9) * step
}

private fun downbeat(sound: Sound, lows: DoubleArray, phase: Double, period: Double): Bars {
    val n = lows.size
    val beats = max(floor((n - 1.0 - phase) / period), 0.0).toInt()
    val total = DoubleArray(12)
    val kick = DoubleArray(beats)
    val chroma = Array(beats) { b ->
        val t = phase + b * period
        val c = chromaAt(sound, (t * HOP).toInt() + 960)
        for (i in 0 until 12) total[i] += c[i]
        val i = t.roundToInt()
        for (k in max(i - 2, 0) until min(i + 4, n)) kick[b] = max(kick[b], rise(lows, k))
        c
    }
    val changes = DoubleArray(beats) { b ->
        if (b < 2 || b + 2 > beats) 0.0
        else 1.0 - cosine(DoubleArray(12) { chroma[b - 2][it] + chroma[b - 1][it] }, DoubleArray(12) { chroma[b][it] + chroma[b + 1][it] })
    }
    return Bars(bestOf(4) { share(changes, 4, it) + 0.7 * share(kick, 4, it) }, changes, total)
}

/** Les accords changent-ils pile au début des mesures ? (juste avant comparé à juste après) */
private fun sharpness(sound: Sound, phase: Double, down: Int, period: Double): Double {
    val n = sound.frames / HOP
    var t = phase + down * period
    var s = 0.0
    while (t < n) {
        val before = max((t - period / 2.0) * HOP, 0.0).toInt() + 960
        s += 1.0 - cosine(chromaAt(sound, before), chromaAt(sound, (t * HOP).toInt() + 960))
        t += period * 4.0
    }
    return s
}

private inline fun bestOf(n: Int, score: (Int) -> Double): Int {
    var best = 0
    var top = Double.NEGATIVE_INFINITY
    for (p in 0 until n) {
        val s = score(p)
        if (s > top + 1e-9) { top = s; best = p }
    }
    return best
}

/** Tempo (60 à 187 BPM, préférence autour de 120), phase et netteté. Unités : pas de 5 ms. */
private fun tempo(on: DoubleArray, mean: Double): Triple<Double, Double, Double>? {
    val n = on.size
    // Attaques un peu élargies : l'autocorrélation tolère le jeu humain.
    val soft = DoubleArray(n) { (on[max(it - 1, 0)] + 2.0 * on[it] + on[min(it + 1, n - 1)]) / 4.0 - mean }
    var best = 0
    var top = 0.0
    for (lag in 64..200) {
        var s = 0.0
        for (i in 0 until n - lag) s += soft[i] * soft[i + lag]
        val z = ln(12_000.0 / lag / 120.0) / ln(2.0) / 0.9
        val score = s / (n - lag) * exp(-0.5 * z * z)
        if (score > top) { top = score; best = lag }
    }
    if (best == 0) return null
    // Période affinée sur toute la zone : on garde le peigne qui ramasse le plus d'attaques.
    fun comb(period: Double, phase: Double): Double {
        var s = 0.0
        var k = 0
        var t = phase
        while (t < n - 1) {
            val i = t.toInt()
            val f = t - i
            s += soft[i] * (1.0 - f) + soft[i + 1] * f
            k++
            t += period
        }
        return s / max(k, 1)
    }
    var score = Double.NEGATIVE_INFINITY
    var period = 0.0
    var phase = 0.0
    fun search(lo: Double, hi: Double, dp: Double, from: Double, to: (Double) -> Double, step: Double) {
        score = Double.NEGATIVE_INFINITY
        var p = lo
        while (p <= hi) {
            var ph = from
            while (ph < to(p)) {
                val s = comb(p, ph)
                if (s > score) { score = s; period = p; phase = ph }
                ph += step
            }
            p += dp
        }
    }
    search(best - 1.0, best + 1.0, 0.02, 0.0, { it }, 1.0)
    val coarse = period
    val around = phase
    search(coarse - 0.02, coarse + 0.02, 0.004, max(around - 2.0, 0.0), { min(around + 2.0, it) }, 0.25)
    return Triple(period, phase, (score + mean) / mean)
}

private fun cosine(a: DoubleArray, b: DoubleArray): Double {
    var dot = 0.0
    var na = 0.0
    var nb = 0.0
    for (i in 0 until 12) {
        dot += a[i] * b[i]
        na += a[i] * a[i]
        nb += b[i] * b[i]
    }
    return if (na * nb <= 1e-12) 1.0 else dot / sqrt(na * nb)
}

private const val FFT = 2048
private val hann = DoubleArray(FFT) { 0.5 - 0.5 * cos(2.0 * PI * it / FFT) }
private val cosTable = DoubleArray(FFT / 2) { cos(-2.0 * PI * it / FFT) }
private val sinTable = DoubleArray(FFT / 2) { sin(-2.0 * PI * it / FFT) }
private val noteOf = IntArray(340) { k ->
    if (k < 22) 0 else (69.0 + 12.0 * ln(k * 12_000.0 / FFT / 440.0) / ln(2.0)).roundToInt().mod(12)
}

/** Notes présentes autour d'un instant (170 ms) : FFT de 2048 points à 12 kHz. */
private fun chromaAt(sound: Sound, from: Int): DoubleArray {
    val out = DoubleArray(12)
    if (from + FFT * 4 > sound.frames) return out
    val re = DoubleArray(FFT)
    val im = DoubleArray(FFT)
    for (i in 0 until FFT) {
        val j = sound.lo + from + i * 4
        val s = sound.pcm[j] + sound.pcm[j + 1] + sound.pcm[j + 2] + sound.pcm[j + 3]
        re[i] = s / 131_072.0 * hann[i]
    }
    fft(re, im)
    for (k in 22 until 340) out[noteOf[k]] += sqrt(re[k] * re[k] + im[k] * im[k])
    val sum = out.sum()
    if (sum > 1e-9) for (i in 0 until 12) out[i] /= sum
    return out
}

private fun fft(re: DoubleArray, im: DoubleArray) {
    val n = re.size
    var j = 0
    for (i in 1 until n) {
        var bit = n shr 1
        while (j and bit != 0) {
            j = j xor bit
            bit = bit shr 1
        }
        j = j xor bit
        if (i < j) {
            var t = re[i]; re[i] = re[j]; re[j] = t
            t = im[i]; im[i] = im[j]; im[j] = t
        }
    }
    var len = 2
    while (len <= n) {
        val half = len / 2
        for (k in 0 until half) {
            val c = cosTable[k * (n / len)]
            val s = sinTable[k * (n / len)]
            var i = k
            while (i < n) {
                val m = i + half
                val x = re[m] * c - im[m] * s
                val y = re[m] * s + im[m] * c
                re[m] = re[i] - x
                im[m] = im[i] - y
                re[i] += x
                im[i] += y
                i += len
            }
        }
        len = len shl 1
    }
}

private val MAJOR = doubleArrayOf(6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88)
private val MINOR = doubleArrayOf(6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17)

/** Tonalité la plus proche des profils de Krumhansl ; -1 si rien ne ressort. */
private fun keyOf(chroma: DoubleArray): Int {
    fun corr(p: DoubleArray, root: Int): Double {
        val mp = p.average()
        val mc = chroma.average()
        var a = 0.0
        var b = 0.0
        var c = 0.0
        for (i in 0 until 12) {
            val x = p[i] - mp
            val y = chroma[(i + root) % 12] - mc
            a += x * y
            b += x * x
            c += y * y
        }
        return if (b * c <= 1e-15) 0.0 else a / sqrt(b * c)
    }
    var top = 0.5
    var best = -1
    for (root in 0 until 12) {
        for (minor in 0..1) {
            val s = corr(if (minor == 1) MINOR else MAJOR, root)
            if (s > top) { top = s; best = root + 12 * minor }
        }
    }
    return best
}

/** Deux tonalités qui se superposent bien : la même, la relative, ou une quinte d'écart. Inconnue : on ne bloque pas. */
internal fun keysMatch(a: Int, b: Int): Boolean {
    if (a < 0 || b < 0) return true
    // Place sur le cercle des quintes, une mineure à la place de sa relative majeure.
    fun wheel(k: Int) = (if (k >= 12) (k - 12 + 3) % 12 else k) * 7 % 12
    val d = (wheel(a) - wheel(b)).mod(12)
    return min(d, 12 - d) <= 1
}
