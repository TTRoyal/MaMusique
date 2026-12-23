package com.ttroyal.mamusique.player

import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToLong
import kotlin.math.sqrt

/** Un mix prêt à jouer entre deux titres. */
class DjJob(
    val plan: DjPlan,
    val fromId: String,
    val toId: String,
    val mix: DjMix,
    /** Le titre en cours juste avant le mix, et le suivant juste avant la fin du mix : ils servent de repère. */
    val before: Pcm,
    val after: Pcm,
    /** Durée du titre en cours (s). */
    val fromLength: Double,
)

/**
 * Le montage : laisse passer le son du lecteur, et le remplace par le mix à l'échantillon près.
 * La fin du titre sortant et le début du suivant, déjà dans le mix, sont avalés au passage ;
 * le lecteur enchaîne donc les deux titres sans rien savoir du mix.
 *
 * La sortie reçoit un son continu (temps « dedans »), le lecteur garde ses propres temps
 * (temps « dehors ») : [outside] fait la traduction, pour que la position affichée soit juste.
 *
 * Tout se passe sur le fil de lecture, sauf [arm]. PCM 16 bits, 48 kHz, stéréo.
 * Fichier sans dépendance Android : il se teste sur un ordinateur.
 */
class DjTape(
    /** Envoie du son à la sortie ; faux si elle est pleine : on lui redonnera le même tampon. */
    private val write: (ByteBuffer, Long) -> Boolean,
) {
    @Volatile private var armed: DjJob? = null

    /** Décalage entre les temps du lecteur et la position dans le titre (µs). */
    var offsetUs = 0L

    /** Un tampon que la sortie n'a pas fini d'avaler. */
    private class Flying(val key: ByteBuffer, val piece: ByteBuffer, val pts: Long, val thenMix: Boolean)
    private var flying: Flying? = null

    /** Le mix en train de passer. */
    private class Playing(val job: DjJob, val from: Long, val a: Long) {
        val frames = job.mix.pcm.size / 2
        val end = from + us(frames.toLong())
        val drop = from + (job.plan.drop * 1e6).toLong()
        var written = 0
        var chunk = 0
    }
    private var playing: Playing? = null
    private var probe: Probe? = null
    private val block: ByteBuffer = ByteBuffer.allocateDirect(CHUNK * 4).order(ByteOrder.LITTLE_ENDIAN)

    /** Le dernier mix commencé, tant qu'on n'est pas revenu en arrière. */
    private var last: Playing? = null

    /** À partir de `inside`, la position dehors vaut `outside` et avance à la vitesse `rate`. */
    private class Mark(val inside: Long, val outside: Long, val rate: Double)
    private val marks = ArrayList<Mark>()
    private var shift = 0L

    val busy get() = playing != null

    /** Prépare un mix (depuis n'importe quel fil) ; null l'annule s'il n'a pas commencé. */
    fun arm(job: DjJob?) { armed = job }

    /** Le mix est-il encore prévu ou en cours ? */
    fun holds(job: DjJob) = armed === job || playing?.job === job || last?.job === job

    /** Il n'y a rien après le titre sortant : le mix s'arrête là. */
    fun abandon() {
        flying = null
        playing = null
        probe = null
    }

    /** Le lecteur se déplace : tout ce qui était prévu tombe. */
    fun reset() {
        armed = null
        flying = null
        playing = null
        probe = null
        last = null
        marks.clear()
        shift = 0
    }

    /** Son venu du lecteur. Faux : redonner le même tampon plus tard. */
    fun handle(buf: ByteBuffer, pts: Long): Boolean {
        flying?.let { f ->
            if (f.key === buf) return land(f)
            flying = null
        }
        val p = playing
        return if (p != null) swallow(p, buf, pts) else pass(buf, pts)
    }

    private fun fly(key: ByteBuffer, piece: ByteBuffer, pts: Long, thenMix: Boolean = false) =
        land(Flying(key, piece, pts, thenMix).also { flying = it })

    private fun land(f: Flying): Boolean {
        if (f.piece.hasRemaining() && !write(f.piece, f.pts)) return false
        flying = null
        if (f.thenMix) {
            f.key.position(f.key.limit())
            pump()
        }
        return true
    }

    private fun pass(buf: ByteBuffer, pts: Long): Boolean {
        val job = armed ?: return fly(buf, buf, pts + shift)
        val at = frame(pts - offsetUs)
        val n = buf.remaining() / 4
        val start = floor(job.plan.start * DJ_RATE).toLong()
        val pr = probe?.takeIf { it.key === job } ?: Probe(job, job.before, start - LEAD).also { probe = it }
        pr.feed(buf, at)
        if (at + n < start - LEAD + PROBE) return fly(buf, buf, pts + shift)
        val slip = pr.slip()
        val cut = start + (slip ?: 0L) - at
        if (slip == null || cut < 0) {
            // Autre titre, ou trop tard : pas de mix, la lecture continue.
            armed = null
            probe = null
            return fly(buf, buf, pts + shift)
        }
        if (cut >= n) return fly(buf, buf, pts + shift)
        // Le mix commence dans ce tampon : on n'en garde que le début.
        val piece = buf.duplicate().order(ByteOrder.LITTLE_ENDIAN)
        piece.limit(piece.position() + (cut * 4).toInt())
        val p = Playing(job, pts + shift + us(cut), offsetUs)
        armed = null
        probe = null
        playing = p
        last = p
        // Le lecteur n'ouvre le titre suivant qu'à l'approche de la fin de celui-ci. Si le mix le
        // coupe bien avant, sa position glisse donc jusqu'au bout pendant que le mix joue.
        val left = job.fromLength * 1e6 - EDGE - (pts + us(cut) - offsetUs)
        marks.add(Mark(p.from, pts + us(cut), max(left / (p.drop - p.from), 1.0)))
        return fly(buf, piece, pts + shift, thenMix = true)
    }

    private fun swallow(p: Playing, buf: ByteBuffer, pts: Long): Boolean {
        val done = pump()
        // La fin du titre sortant est déjà dans le mix.
        if (offsetUs == p.a) {
            buf.position(buf.limit())
            return true
        }
        val end = (p.job.mix.bEnd * DJ_RATE).roundToLong()
        if (marks.lastOrNull()?.inside != p.drop) {
            val rate = (p.job.mix.bEnd - p.job.mix.bDrop) * 1e6 / (p.end - p.drop)
            marks.add(Mark(p.drop, offsetUs + (p.job.mix.bDrop * 1e6).toLong(), rate))
        }
        val at = frame(pts - offsetUs)
        val n = buf.remaining() / 4
        val pr = probe ?: Probe(p.job, p.job.after, end - LEAD).also { probe = it }
        pr.feed(buf, at)
        val resume = if (at + n < end - LEAD + PROBE) Long.MAX_VALUE else end + (pr.slip() ?: 0L)
        if (at + n <= resume) {
            buf.position(buf.limit())
            return true
        }
        // Le titre suivant reprend ici, une fois tout le mix envoyé.
        if (!done) return false
        val skip = max(resume - at, 0L)
        buf.position(buf.position() + (skip * 4).toInt())
        val from = pts + us(skip)
        shift = p.end - from
        marks.add(Mark(p.end, from, 1.0))
        while (marks.size > 6) marks.removeAt(0)
        playing = null
        probe = null
        return fly(buf, buf, p.end)
    }

    /** Envoie du mix tant que la sortie en prend ; vrai quand tout est parti. */
    fun pump(): Boolean {
        val p = playing ?: return true
        // Le début du tampon coupé n'est pas encore passé.
        if (flying != null) return false
        while (true) {
            if (p.chunk == 0) {
                val n = min(CHUNK, p.frames - p.written)
                if (n == 0) return true
                block.clear()
                block.asShortBuffer().put(p.job.mix.pcm, p.written * 2, n * 2)
                block.limit(n * 4)
                p.chunk = n
            }
            if (!write(block, p.from + us(p.written.toLong()))) return false
            p.written += p.chunk
            p.chunk = 0
        }
    }

    /** Position du lecteur correspondant à ce que la sortie joue. */
    fun outside(inside: Long): Long {
        // Titre suivant pas encore arrivé : on attend au bord.
        val p = playing
        val t = if (p != null && marks.lastOrNull()?.inside != p.drop) min(inside, p.drop) else inside
        val m = marks.lastOrNull { it.inside <= t } ?: return t
        return m.outside + ((t - m.inside) * m.rate).toLong()
    }

    /** Où en est le mix (s) quand la sortie joue `inside` ; null hors du mix. */
    fun mixAt(inside: Long): Pair<DjJob, Double>? {
        val p = last ?: return null
        if (inside < p.from || inside >= p.end) return null
        return p.job to (inside - p.from) / 1e6
    }

    /** Compare le son qui passe avec celui qu'on attend, pour trouver l'écart exact entre les deux décodages. */
    private class Probe(val key: DjJob, private val ref: Pcm, private val from: Long) {
        private val heard = IntArray(PROBE)
        private var got = 0
        private var found: Long? = null
        private var searched = false

        fun feed(buf: ByteBuffer, at: Long) {
            val s = buf.position()
            val n = buf.remaining() / 4
            while (got < PROBE) {
                val i = from + got - at
                if (i < 0 || i >= n) return
                val b = s + i.toInt() * 4
                heard[got++] = short(buf, b) + short(buf, b + 2)
            }
        }

        private fun short(b: ByteBuffer, i: Int) = ((b.get(i + 1).toInt() shl 8) or (b.get(i).toInt() and 0xFF))

        /** Retard du son entendu, en trames ; null si ce n'est pas le même son. */
        fun slip(): Long? {
            if (got == PROBE && !searched) {
                found = search()
                searched = true
            }
            return found
        }

        private fun search(): Long? {
            var energy = 0.0
            for (v in heard) energy += v.toDouble() * v
            // Presque du silence : rien à comparer, rien à entendre non plus.
            if (energy / PROBE < 400.0) return 0L
            // Souvent, pas d'écart du tout. Sinon, on cherche de plus en plus loin.
            var top = 0.0
            var best = 0
            var stop = REACH * 2
            var k = 0
            while (k <= stop) {
                val d = if (k % 2 == 0) k / 2 else -(k + 1) / 2
                var dot = 0.0
                var e = 1.0
                var i = 0
                while (i < PROBE) {
                    val r = ref(from - d + i)
                    dot += r.toDouble() * heard[i]
                    e += r.toDouble() * r
                    i += 2
                }
                val s = dot / sqrt(e * energy / 2)
                if (s > top + 1e-6) { top = s; best = d }
                // Trouvé : on regarde encore juste à côté, deux décalages voisins se ressemblent.
                if (top > 0.99995 && stop > k + 6) stop = k + 6
                k++
            }
            return if (top > 0.9) best.toLong() else null
        }

        private fun ref(at: Long): Int {
            val i = (at - ref.from).toInt() * 2
            return if (i < 0 || i + 1 >= ref.data.size) 0 else ref.data[i] + ref.data[i + 1]
        }
    }

    companion object {
        /** Trames envoyées d'un coup : 50 ms. */
        private const val CHUNK = 2400
        /** La position s'arrête juste avant la fin du titre sortant (µs). */
        private const val EDGE = 50_000.0
        /** On écoute 3072 trames, 0,3 s avant l'endroit voulu. */
        const val LEAD = 14_400L
        const val PROBE = 3072
        /** Écart cherché : 60 ms de chaque côté. */
        const val REACH = 2880

        private fun us(frames: Long) = frames * 1_000_000 / DJ_RATE
        private fun frame(us: Long) = (us * DJ_RATE / 1e6).roundToLong()
    }
}
