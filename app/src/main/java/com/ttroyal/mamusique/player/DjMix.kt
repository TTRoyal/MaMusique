package com.ttroyal.mamusique.player

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sign
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.tan

/*
 * Mode DJ : choisit le geste (échange des basses, scratch, rembobinage, montée, écho) et fabrique
 * le son du mix d'un seul tenant, à l'échantillon près. Le lecteur n'a plus qu'à jouer ce morceau
 * de son à la place des deux titres. Même code que dj.rs sur PC : garder les deux identiques.
 * Fichier sans dépendance Android : il se teste sur un ordinateur.
 */

private const val SR = 48_000.0

/** Écart de tempo rattrapable sans que ça s'entende. */
private const val MAX_STRETCH = 0.08

/** Après la transition : retour au tempo et au niveau d'origine, puis un peu de marge. */
private const val GLIDE_S = 8.0
private const val REST_S = 2.5

/** Le titre suivant s'ouvre un souffle avant le temps : l'attaque de la grosse caisse passe entière. */
private const val AHEAD_S = 0.012

enum class Gesture(val label: String) {
    /** Les deux titres calés ensemble, basses échangées d'un coup. */
    Blend("Échange des basses"),
    /** Le titre suivant est scratché avant de tomber. */
    Scratch("Scratch"),
    /** Boucles de plus en plus courtes, filtre et souffle qui montent. */
    Rise("Montée"),
    /** Rembobinage du vinyle. */
    Spin("Rembobinage"),
    /** Le titre part en écho pendant que le suivant tombe. */
    Echo("Écho"),
    /** Simple fondu enchaîné. */
    Fade("Fondu"),
}

/** Une transition prévue. Temps en secondes ; sauf `start` et `bIn`, ils partent du début du mix. */
data class DjPlan(
    val gesture: Gesture,
    /** Position du titre en cours où le mix commence. */
    val start: Double,
    /** Durée d'un temps. */
    val beat: Double,
    /** Le titre suivant prend le dessus. */
    val drop: Double,
    /** Le titre sortant est fini. */
    val over: Double,
    /** Entrée du titre suivant, et sa position à ce moment-là. */
    val bAt: Double,
    val bIn: Double,
    /** Vitesse du titre suivant pour coller au tempo. */
    val rate: Double,
    /** Correction de volume du titre suivant. */
    val gain: Double,
) {
    val total get() = over + GLIDE_S + REST_S

    /** Où en est le disque du titre sortant à l'instant `at` du mix (s), pour l'animation. */
    fun platterA(at: Double): Double =
        if (gesture == Gesture.Fade) at else Two().also { head(gesture, at / beat, drop / beat, beat * SR, it) }.x * beat

    /** Où en est le disque du titre suivant. */
    fun platterB(at: Double): Double =
        if (gesture == Gesture.Scratch && at < drop) {
            // Geste agrandi : à l'échelle réelle, on le verrait à peine.
            Two().also { hand((at - drop) / beat + 4.0, it) }.x * 2.5
        } else max(at - bAt, 0.0) * rate

    /** Niveau du scratch à l'instant `at` du mix (s), pour l'animation. */
    fun scratchLevel(at: Double): Double = Two().also { hand((at - drop) / beat + 4.0, it) }.y
}

/** Un bout de titre : 48 kHz stéréo, à partir de la trame `from`. */
class Pcm(val from: Int, val data: ShortArray) {
    val end get() = from + data.size / 2
}

/** Le son du mix, et où en est le titre suivant quand il prend le dessus et à la fin (s). */
class DjMix(val pcm: ShortArray, val bDrop: Double, val bEnd: Double)

/** Deux valeurs rendues d'un coup, sans rien allouer à chaque trame. */
private class Two { var x = 0.0; var y = 0.0 }

/* ---------- Choix de la transition ---------- */

/**
 * Prévoit la transition, commencée après `after` (s). `turn` fait tourner les gestes ; null si un
 * titre est trop court ou s'il est trop tard.
 */
fun planMix(a: Analysis, b: Analysis, dj: Boolean, secs: Double, turn: Int, after: Double): DjPlan? {
    fun fits(p: DjPlan) = p.start > max(a.start + 5.0, after) && p.bIn + p.total - p.bAt < b.duration - 3.0
    // Jamais de simple fondu en mode DJ : au pire, le titre part en écho.
    if (dj) return planDj(a, b, secs, turn, after)?.takeIf(::fits) ?: echoOut(a, b, after)?.takeIf(::fits)
    val s = min(secs, a.end / 3.0)
    return DjPlan(Gesture.Fade, a.end - s - 0.1, 0.5, s / 2.0, s, 0.0, b.start, 1.0, 1.0).takeIf(::fits)
}

/** Volume du titre suivant ramené vers celui du titre en cours. */
private fun matchGain(a: Analysis, b: Analysis) = 10.0.pow((a.level - b.level).coerceIn(-4.0, 4.0) / 20.0)

/** Sans rythme à suivre : le titre part en écho et le suivant tombe dessus. */
private fun echoOut(a: Analysis, b: Analysis, after: Double): DjPlan? {
    val drop = 4.0
    val start = max(a.loud - drop - 0.2, after + 0.05)
    if (start + drop > a.end) return null
    return DjPlan(Gesture.Echo, start, 0.5, drop, drop, drop - AHEAD_S, slamEntry(b), 1.0, matchGain(a, b))
}

private fun planDj(a: Analysis, b: Analysis, secs: Double, turn: Int, after: Double): DjPlan? {
    val ta = a.tail
    val hb = b.head
    val gain = matchGain(a, b)
    if (!ta.steady) return null
    val beat = ta.beat
    val exit = outPoint(a)
    // Même tempo, au double ou à la moitié près.
    val rate = doubleArrayOf(1.0, 2.0, 0.5).map { ta.bpm / (max(hb.bpm, 1.0) * it) }.firstOrNull { abs(it - 1.0) <= MAX_STRETCH }
    val together = hb.steady && rate != null && keysMatch(ta.key, hb.key)
    if (rate != null && together && turn % 2 == 0) {
        val want = secs / beat
        val n = doubleArrayOf(16.0, 32.0, 64.0).minByOrNull { abs(ln(it / want)) } ?: return null
        val half = n / 2.0 * beat
        // L'échange tombe sur une phrase, avec assez de titre après pour finir.
        var swap = exit
        while (swap + half > a.duration) swap -= 4.0 * ta.bar
        // Tu as avancé dans le titre : on recule d'autant de mesures qu'il faut, s'il en reste.
        while (swap - half <= after) swap += ta.bar
        if (swap + half <= a.duration) {
            return DjPlan(Gesture.Blend, swap - half, beat, half, 2.0 * half, 0.0, blendEntry(b, half * rate), rate, gain)
        }
    }
    val slams = arrayOf(Gesture.Scratch, Gesture.Rise, Gesture.Spin, Gesture.Echo)
    var gesture = slams[(if (together) turn / 2 else turn) % slams.size]
    if (gesture == Gesture.Scratch && !hb.steady) gesture = Gesture.Rise
    val drop = beat * if (gesture == Gesture.Rise) 16.0 else 8.0
    var out = exit
    while (out - drop <= after) out += ta.bar
    if (out > a.end + 0.1) return null
    return DjPlan(gesture, out - drop, beat, drop, drop, drop - AHEAD_S, slamEntry(b), 1.0, gain)
}

/** Où quitter le titre : à la fin d'une phrase, avant que le volume commence à baisser. */
private fun outPoint(a: Analysis): Double {
    val z = a.tail
    // La fin du plein volume est connue à une seconde près.
    val t = min(a.loud + 1.2, a.end + 0.3 * z.beat)
    val phrase = 4.0 * z.bar
    return z.phrase0 + floor((t - z.phrase0) / phrase) * phrase
}

/** Premier début de phrase où les basses sont là (le « drop », le couplet…). */
private fun firstDrop(b: Analysis): Double {
    val z = b.head
    val low = z.low.sorted().getOrElse(z.low.size * 7 / 10) { -99f }
    var k = ((z.phrase0 - z.bars0) / z.bar).roundToInt()
    while (k < z.full.size) {
        if (z.low[k] >= low - 4f && z.full[k] >= b.level - 5.0) return z.bars0 + k * z.bar
        k += 4
    }
    return z.phrase0
}

/** Entrée d'un titre qui tombe d'un coup : son drop, sans sauter plus de 16 s d'intro. */
private fun slamEntry(b: Analysis): Double {
    if (!b.head.steady) return b.start
    val d = firstDrop(b)
    return max((if (d - b.start <= 16.0) d else b.head.bars0) - AHEAD_S, 0.0)
}

/** Entrée d'un titre mixé : son drop doit tomber sur l'échange des basses, `lead` secondes plus loin. */
private fun blendEntry(b: Analysis, lead: Double): Double {
    val z = b.head
    var t = firstDrop(b) - lead
    while (t > b.start + 16.0) t -= 4.0 * z.bar
    while (t < z.bars0 - 0.01) t += z.bar
    return t
}

/* ---------- Fabrication du son ---------- */

private class Tune(hz: Double, val k: Double) {
    private val g = tan(PI * hz.coerceIn(10.0, 18_000.0) / SR)
    val a1 = 1.0 / (1.0 + g * (g + k))
    val a2 = g * a1
    val a3 = g * g * a1
}

/** Filtre à variable d'état (12 dB/octave), stable même quand la fréquence bouge vite. */
private class Svf {
    private var s1 = 0.0
    private var s2 = 0.0
    private var v1 = 0.0

    fun high(x: Double, t: Tune): Double {
        val v3 = x - s2
        v1 = t.a1 * s1 + t.a2 * v3
        val v2 = s2 + t.a2 * s1 + t.a3 * v3
        s1 = 2.0 * v1 - s1
        s2 = 2.0 * v2 - s2
        return x - t.k * v1 - v2
    }

    fun band(x: Double, t: Tune): Double { high(x, t); return v1 }
}

/** Réglages d'une voie de la table de mixage. */
private class Knobs(
    var gain: Double = 1.0,
    /** Basses coupées (0 à 1). */
    var kill: Double = 0.0,
    /** Filtre passe-haut, en Hz (0 = ouvert). */
    var hp: Double = 0.0,
    /** Envoi vers l'écho. */
    var send: Double = 0.0,
)

/** Une voie stéréo : deux passe-haut pour couper les basses, un pour le filtre. */
private class Channel(k: Knobs) {
    private var gain = k.gain
    private var kill = k.kill
    var send = k.send
        private set
    private var wet = 0.0
    private val f = Array(6) { Svf() }
    private val low = Tune(190.0, 1.3)
    private var swept = Tune(k.hp, 1.1)
    var left = 0.0
    var right = 0.0

    /** Une fois toutes les 16 trames. */
    fun retune(k: Knobs) {
        swept = Tune(k.hp, 1.1)
        wet = ((k.hp - 10.0) / 30.0).coerceIn(0.0, 1.0)
    }

    fun run(l: Double, r: Double, k: Knobs) {
        // Boutons rejoints en 1 ms environ : net, mais sans clic.
        gain += (k.gain - gain) * 0.02
        kill += (k.kill - kill) * 0.02
        send += (k.send - send) * 0.02
        left = side(l, 0)
        right = side(r, 3)
    }

    private fun side(x: Double, at: Int): Double {
        var v = x
        val cut = f[at + 1].high(f[at].high(v, low), low)
        v += kill * (cut - v)
        val hp = f[at + 2].high(v, swept)
        v += wet * (hp - v)
        return v * gain
    }
}

internal fun smoothstep(e0: Double, e1: Double, x: Double): Double {
    val t = ((x - e0) / (e1 - e0)).coerceIn(0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)
}

/** Balayage de fréquence régulier à l'oreille. */
private fun sweep(lo: Double, hi: Double, x: Double) = lo * (hi / lo).pow(x.coerceIn(0.0, 1.0))

/** Tête de lecture du titre sortant (x), en temps depuis le début du mix, et son niveau (y). */
private fun head(g: Gesture, b: Double, drop: Double, frames: Double, out: Two) {
    out.x = b
    out.y = 1.0
    if (b >= drop) return
    // Boucle : `len` temps répétés à partir de `from`, bords adoucis sur 2 ms.
    fun loop(from: Double, len: Double) {
        val p = (b - from).mod(len)
        out.x = from + p
        out.y = min(min(p, len - p) * frames / 96.0, 1.0)
    }
    when (g) {
        Gesture.Blend -> if (b >= drop - 2.0) loop(drop - 2.0, 0.5)
        Gesture.Echo -> if (b >= drop - 1.0) loop(drop - 1.0, 0.5)
        Gesture.Scratch -> if (b >= drop - 4.0) loop(drop - 4.0, 1.0)
        Gesture.Rise -> if (b >= drop - 8.0) {
            val from = drop - 8.0
            val left = drop - b
            when {
                left > 4.0 -> loop(from, 1.0)
                left > 2.0 -> loop(from, 0.5)
                left > 1.0 -> loop(from, 0.25)
                left > 0.5 -> loop(from, 0.125)
                else -> out.y = 0.0
            }
        }
        Gesture.Spin -> if (b >= drop - 2.0) {
            // Le plateau part en arrière d'un coup, puis ralentit jusqu'à l'arrêt.
            val u = (b - drop + 2.0) / 1.75
            if (u >= 1.0) out.y = 0.0
            else {
                val v = 1.0 - u
                out.x = drop - 2.0 - 4.0 * 1.75 * (1.0 - v * v * v) / 3.0
                out.y = 1.0 - 0.4 * u
            }
        }
        Gesture.Fade -> {}
    }
}

/** Boutons des deux voies au temps `b`. */
private fun knobs(p: DjPlan, b: Double, a: Knobs, n: Knobs) {
    val drop = p.drop / p.beat
    val over = p.over / p.beat
    a.gain = 1.0; a.kill = 0.0; a.hp = 0.0; a.send = 0.0
    n.gain = 1.0; n.kill = 0.0; n.hp = 0.0; n.send = 0.0
    when (p.gesture) {
        Gesture.Fade -> {
            val x = (b / over).coerceIn(0.0, 1.0) * PI / 2.0
            a.gain = cos(x)
            n.gain = sin(x)
            return
        }
        Gesture.Blend -> {
            // Un peu de marge pendant que les deux titres s'additionnent.
            val room = 1.0 - 0.08 * smoothstep(0.0, drop / 2.0, b) * (1.0 - smoothstep(over - 2.0, over + 8.0, b))
            // Le suivant s'ouvre peu à peu, sans basses.
            n.gain = room * smoothstep(0.0, drop / 2.0, b)
            n.kill = if (b < drop - AHEAD_S / p.beat) 1.0 else 0.0
            n.hp = if (b < drop - 1.0) sweep(1200.0, 40.0, b / (drop - 2.0)) else 0.0
            // Un temps de vide dans les basses, puis elles changent de titre.
            a.gain = room * (1.0 - 0.25 * smoothstep(drop - 0.1, drop, b)) * (1.0 - smoothstep(over - drop / 2.0, over, b))
            a.kill = if (b >= drop - 1.0) 1.0 else 0.0
            a.hp = if (b >= drop) sweep(150.0, 4000.0, (b - drop) / (over - drop)) else 0.0
            a.send = 0.5 * smoothstep(over - 6.0, over - 2.0, b)
        }
        Gesture.Echo -> {
            val x = (b - drop + 4.0) / 4.0
            a.hp = if (x > 0.0) sweep(30.0, 900.0, x) else 0.0
            a.send = 0.75 * smoothstep(drop - 4.0, drop - 0.5, b)
        }
        Gesture.Rise -> {
            a.hp = sweep(10.0, 1800.0, b / drop)
            a.send = 0.4 * smoothstep(drop - 3.0, drop - 0.6, b)
        }
        Gesture.Spin -> {
            a.kill = 0.6 * smoothstep(drop - 2.0, drop - 1.5, b)
            a.send = 0.35 * smoothstep(drop - 1.5, drop - 0.5, b)
        }
        Gesture.Scratch -> {
            val on = b >= drop - 4.0
            a.kill = if (on) 1.0 else 0.0
            a.gain = if (on) 0.5 else 1.0
            a.send = if (b >= drop - 1.0) 0.3 else 0.0
        }
    }
    if (b >= over) {
        a.gain = 0.0
        a.send = 0.0
    }
}

/** Main du DJ : décalage du disque (x, en s) et niveau du scratch (y), `s` temps après son début (4 temps). */
private fun hand(s: Double, out: Two) {
    out.x = 0.0
    out.y = 0.0
    if (s < 0.0 || s >= 3.75) return
    val perBeat = when (s.toInt()) { 0 -> 1.0; 3 -> 4.0; else -> 2.0 }
    val f = (s * perBeat).mod(1.0)
    // Pousse vite, ramène ; le retour est à moitié caché par le fader.
    val depth = if (perBeat > 3.0) 0.10 else 0.17
    val cut = if (f < 0.5) 1.0 else 0.55
    out.x = depth * 0.5 * (1.0 - cos(2.0 * PI * f))
    out.y = cut * min(min(f, 1.0 - f) * 40.0, 1.0)
}

/** Son à la position `pos` (trames du titre), entre deux échantillons. */
private fun read(p: Pcm, pos: Double, out: Two) {
    out.x = 0.0
    out.y = 0.0
    val at = pos - p.from
    if (at < 0.0) return
    val i = at.toInt()
    val d = p.data
    if ((i + 1) * 2 + 1 >= d.size) return
    val t = at - i
    out.x = (d[i * 2] * (1.0 - t) + d[i * 2 + 2] * t) / 32_768.0
    out.y = (d[i * 2 + 1] * (1.0 - t) + d[i * 2 + 3] * t) / 32_768.0
}

private const val BLOCK = 1024

/**
 * Étire un titre sans changer sa hauteur (WSOLA) : `rate(i)` = vitesse à la trame de sortie i.
 * Tant que la vitesse vaut exactement 1, le son est recopié tel quel.
 */
private class Stretched(src: Pcm, from: Double, len: Int, rate: (Int) -> Double) {
    val out = FloatArray(len * 2)
    /** Position (trames) lue à chaque bloc. */
    val segs = IntArray((len + BLOCK - 1) / BLOCK)

    init {
        val window = DoubleArray(BLOCK * 2) { 0.5 - 0.5 * cos(PI * it / BLOCK) }
        val d = src.data
        val first = src.from
        val last = src.end - 1
        fun mono(i: Int) = if (i < first || i > last) 0 else d[(i - first) * 2] + d[(i - first) * 2 + 1]
        fun add(at: Int, seg: Int) {
            for (j in 0 until BLOCK * 2) {
                val o = at + j
                val i = seg + j
                if (o in 0 until len && i in first..last) {
                    val w = window[j] / 32_768.0
                    out[o * 2] += (w * d[(i - first) * 2]).toFloat()
                    out[o * 2 + 1] += (w * d[(i - first) * 2 + 1]).toFloat()
                }
            }
        }
        var seg = from.roundToInt() - BLOCK
        add(-BLOCK, seg)
        var want = from
        for (n in segs.indices) {
            val natural = seg + BLOCK
            val r = rate(n * BLOCK)
            seg = natural
            if (r != 1.0) {
                // Le morceau le plus ressemblant à la suite naturelle, à 8 ms près de la bonne place.
                val center = want.roundToInt()
                fun score(d: Int, step: Int): Double {
                    var dot = 0.0
                    var e = 1.0
                    for (j in 0 until BLOCK step step) {
                        val x = mono(natural + j).toDouble()
                        val y = mono(center + d + j).toDouble()
                        dot += x * y
                        e += y * y
                    }
                    return dot / sqrt(e)
                }
                fun pick(lo: Int, hi: Int, by: Int, step: Int): Int {
                    var best = lo
                    var top = Double.NEGATIVE_INFINITY
                    for (o in lo..hi step by) {
                        val s = score(o, step)
                        if (s >= top) { top = s; best = o }
                    }
                    return best
                }
                val near = pick(-384, 384, 8, 4)
                seg = center + pick(near - 7, near + 7, 1, 2)
            }
            add(n * BLOCK, seg)
            segs[n] = seg
            want += r * BLOCK
        }
    }
}

/** Fin du titre suivant dont le mix a besoin (s), avec un peu de marge. */
internal fun mixReach(p: DjPlan) = p.bIn + (p.total - p.bAt) * max(p.rate, 1.0) + 1.0

/** Fabrique le son du mix. */
fun renderMix(p: DjPlan, a: Pcm, b: Pcm): DjMix {
    val len = (p.total * SR).toInt()
    val beat = p.beat * SR
    val drop = p.drop / p.beat
    val over = p.over / p.beat
    val start = p.start * SR
    val bAt = (p.bAt * SR).roundToInt()
    fun back(i: Int) = smoothstep(p.over * SR, p.over * SR + GLIDE_S * SR, i.toDouble())
    val next = Stretched(b, p.bIn * SR, len - bAt) { i ->
        val x = back(i + bAt)
        if (x >= 1.0) 1.0 else p.rate + (1.0 - p.rate) * x
    }
    fun place(at: Int): Double {
        val i = max(at - bAt, 0)
        val n = min(i / BLOCK, next.segs.size - 1)
        return (next.segs[n] + (i - n * BLOCK)) / SR
    }

    val ka = Knobs()
    val kn = Knobs()
    knobs(p, 0.0, ka, kn)
    val ca = Channel(ka)
    val cn = Channel(kn)
    // Écho à trois quarts de temps, qui rebondit d'une oreille à l'autre.
    val delay = max((beat * 0.75).toInt(), 1)
    val echo = DoubleArray(delay * 2)
    val thinL = Svf()
    val thinR = Svf()
    val thinT = Tune(300.0, 1.4)
    val ring = over + 10.0
    // Souffle de la montée.
    var noise = 0x9E3779B9.toInt()
    val airL = Svf()
    val airR = Svf()
    var airT = Tune(500.0, 0.7)
    fun hiss(): Double {
        noise = noise xor (noise shl 13)
        noise = noise xor (noise ushr 17)
        noise = noise xor (noise shl 5)
        return (noise.toLong() and 0xFFFFFFFFL) / 4_294_967_295.0 * 2.0 - 1.0
    }
    val grain = Svf()
    val grainT = Tune(140.0, 1.2)
    var boom = 0.0
    val s = Two()
    val h = Two()

    val pcm = ShortArray(len * 2)
    for (i in 0 until len) {
        val t = i / beat
        if (i % 16 == 0) {
            knobs(p, t, ka, kn)
            ca.retune(ka)
            cn.retune(kn)
            if (p.gesture == Gesture.Rise) airT = Tune(sweep(400.0, 7000.0, t / drop), 0.7)
        }
        var xl = 0.0
        var xr = 0.0
        if (t < over + 1.0) {
            head(p.gesture, t, drop, beat, h)
            read(a, start + h.x * beat, s)
            ca.run(s.x * h.y, s.y * h.y, ka)
            xl = ca.left
            xr = ca.right
        }
        var yl = 0.0
        var yr = 0.0
        if (i >= bAt) {
            val g = p.gain + (1.0 - p.gain) * back(i)
            val j = (i - bAt) * 2
            cn.run(next.out[j] * g, next.out[j + 1] * g, kn)
            yl = cn.left
            yr = cn.right
        }
        // Écho
        if (t < ring) {
            val e = i % delay * 2
            val el = echo[e]
            val er = echo[e + 1]
            val fade = 1.0 - smoothstep(ring - 2.0, ring, t)
            echo[e] = thinL.high(xl * ca.send + er * 0.58, thinT)
            echo[e + 1] = thinR.high(xr * ca.send + el * 0.58, thinT)
            xl += el * fade
            xr += er * fade
        }
        // Scratch du titre suivant
        if (p.gesture == Gesture.Scratch && t < drop) {
            hand(t - (drop - 4.0), h)
            if (h.y > 0.0) {
                read(b, (p.bIn + AHEAD_S + h.x) * SR, s)
                // La même main sur les deux oreilles, sans les grosses basses.
                val m = grain.high((s.x + s.y) * 0.5 * p.gain, grainT) * h.y
                yl += m
                yr += m
            }
        }
        // Souffle qui monte, puis coup grave quand le titre tombe
        if (p.gesture == Gesture.Rise) {
            if (t < drop) {
                val up = smoothstep(0.0, drop - 0.5, t)
                val level = 0.16 * up * up * (1.0 - smoothstep(drop - 0.5, drop - 0.3, t))
                yl += airL.band(hiss(), airT) * level
                yr += airR.band(hiss(), airT) * level
            } else if (t < drop + 4.0) {
                val u = (t - drop) * p.beat
                boom += 2.0 * PI * (42.0 + 60.0 * exp(-u * 14.0)) / SR
                val v = sin(boom) * 0.28 * exp(-u * 5.0)
                yl += v
                yr += v
            }
        }
        pcm[i * 2] = sample(xl + yl)
        pcm[i * 2 + 1] = sample(xr + yr)
    }
    return DjMix(pcm, place((p.drop * SR).toInt()), place(len))
}

/** Limiteur doux : linéaire jusqu'à 0,9, puis courbe qui tend vers 1 sans jamais le dépasser. */
private fun sample(x: Double): Short {
    val a = abs(x)
    val over = (a - 0.9) / 0.1
    val y = if (a <= 0.9) x else (0.9 + 0.1 * over / (1.0 + over)) * sign(x)
    return (y * 32_768.0).roundToInt().coerceIn(-32_768, 32_767).toShort()
}
