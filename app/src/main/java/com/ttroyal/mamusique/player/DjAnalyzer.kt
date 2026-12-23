package com.ttroyal.mamusique.player

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.SystemClock
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap

/**
 * Prépare les mix sur le téléphone : analyse des titres (gardée d'une fois sur l'autre) et
 * fabrication du son. Les titres sont lus via le cache des flux, qui sert ensuite au lecteur.
 */
class DjAnalyzer(private val context: Context, private val fetch: (id: String, to: File) -> Unit) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val mutex = Mutex()
    private val results = ConcurrentHashMap<String, Analysis>()
    private val pending = ConcurrentHashMap.newKeySet<String>()
    /** Analyses ratées (réseau…) : on réessaie une minute plus tard. */
    private val retryAt = ConcurrentHashMap<String, Long>()
    // Changer ce nom quand l'analyse change : les titres sont réanalysés.
    private val prefs = context.getSharedPreferences("dj-2", Context.MODE_PRIVATE)

    init {
        context.deleteSharedPreferences("beats") // l'ancienne analyse
    }

    fun get(id: String): Analysis? =
        results[id] ?: prefs.getString(id, null)?.let(Analysis::decode)?.also { results[id] = it }

    /** Lance l'analyse en arrière-plan si elle n'est pas déjà faite ou en cours. */
    fun request(id: String) {
        if (id.isEmpty() || get(id) != null || prefs.getString(id, null) == NONE) return
        if (SystemClock.elapsedRealtime() < (retryAt[id] ?: 0L) || !pending.add(id)) return
        scope.launch {
            try {
                val a = mutex.withLock {
                    withFile(id) { file ->
                        val ear = DjListener()
                        if (decode(file) { pcm, n -> ear.feed(pcm, n); true }) ear.finish() else null
                    }
                }
                if (a != null) results[id] = a
                prefs.edit().putString(id, a?.encode() ?: NONE).apply()
                Log.d(TAG, "$id : ${a?.let { "%.1f BPM, de %.1f à %.1f s".format(it.tail.bpm, it.start, it.end) }}")
            } catch (e: Exception) {
                Log.w(TAG, "analyse impossible pour $id", e)
                retryAt[id] = SystemClock.elapsedRealtime() + 60_000
            } finally {
                pending.remove(id)
            }
        }
    }

    /** Fabrique le mix prévu ; null si un des titres ne se lit pas. */
    suspend fun make(plan: DjPlan, from: String, to: String, fromLength: Double): DjJob? = withContext(Dispatchers.Default) {
        mutex.withLock {
            val a = withFile(from) { piece(it, plan.start - 1.5, plan.start + plan.over + 2 * plan.beat) } ?: return@withLock null
            val b = withFile(to) { piece(it, 0.0, mixReach(plan)) } ?: return@withLock null
            val mix = renderMix(plan, a, b)
            DjJob(plan, from, to, mix, a.around(plan.start), b.around(mix.bEnd), fromLength)
        }
    }

    /** La demi-seconde qui précède `at`, là où le montage prend ses repères. */
    private fun Pcm.around(at: Double): Pcm {
        val lo = ((at - 0.5) * DJ_RATE).toInt().coerceIn(from, end)
        val hi = (at * DJ_RATE).toInt().coerceIn(lo, end)
        return Pcm(lo, data.copyOfRange((lo - from) * 2, (hi - from) * 2))
    }

    /** Un bout de titre, décodé depuis le début du fichier pour tomber à l'échantillon près. */
    internal fun piece(file: File, from: Double, to: Double): Pcm? {
        val lo = (from * DJ_RATE).toInt().coerceAtLeast(0)
        val hi = (to * DJ_RATE).toInt()
        val data = ShortArray((hi - lo) * 2)
        var at = 0
        val ok = decode(file) { pcm, n ->
            val a = maxOf(lo - at, 0)
            val b = minOf(hi - at, n)
            if (b > a) System.arraycopy(pcm, a * 2, data, (at + a - lo) * 2, (b - a) * 2)
            at += n
            at < hi
        }
        return if (ok) Pcm(lo, data) else null
    }

    private fun <T> withFile(id: String, use: (File) -> T): T {
        val file = File.createTempFile("dj-", ".ogg", context.cacheDir)
        try {
            fetch(id, file)
            return use(file)
        } finally {
            file.delete()
        }
    }

    /**
     * Décode le titre et donne le son au fur et à mesure (48 kHz stéréo) à `sink`, qui rend faux pour
     * arrêter. Faux si le titre n'est pas dans ce format (tous les titres de SB'Music le sont).
     */
    private fun decode(file: File, sink: (ShortArray, Int) -> Boolean): Boolean {
        val ex = MediaExtractor()
        var codec: MediaCodec? = null
        try {
            ex.setDataSource(file.path)
            val track = (0 until ex.trackCount).firstOrNull {
                ex.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true
            } ?: return false
            ex.selectTrack(track)
            val fmt = ex.getTrackFormat(track)
            fun fits(f: MediaFormat) =
                f.getInteger(MediaFormat.KEY_SAMPLE_RATE) == DJ_RATE && f.getInteger(MediaFormat.KEY_CHANNEL_COUNT) == 2
            val c = MediaCodec.createDecoderByType(fmt.getString(MediaFormat.KEY_MIME)!!)
            codec = c
            c.configure(fmt, null, null, 0)
            c.start()
            var pcm = ShortArray(0)
            val info = MediaCodec.BufferInfo()
            var inputDone = false
            while (true) {
                if (!inputDone) {
                    val i = c.dequeueInputBuffer(5_000)
                    if (i >= 0) {
                        val n = ex.readSampleData(c.getInputBuffer(i)!!, 0)
                        if (n < 0) {
                            c.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            inputDone = true
                        } else {
                            c.queueInputBuffer(i, 0, n, ex.sampleTime, 0)
                            ex.advance()
                        }
                    }
                }
                val o = c.dequeueOutputBuffer(info, 5_000)
                if (o < 0) continue
                if (info.size > 0) {
                    if (!fits(c.outputFormat)) return false
                    val out = c.getOutputBuffer(o)!!
                    out.position(info.offset)
                    out.limit(info.offset + info.size)
                    val shorts = out.order(ByteOrder.nativeOrder()).asShortBuffer()
                    val n = shorts.remaining()
                    if (pcm.size < n) pcm = ShortArray(n)
                    shorts.get(pcm, 0, n)
                    if (!sink(pcm, n / 2)) return true
                }
                c.releaseOutputBuffer(o, false)
                if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return true
            }
        } finally {
            runCatching { codec?.stop() }
            runCatching { codec?.release() }
            ex.release()
        }
    }

    fun release() = scope.cancel()

    private companion object {
        const val TAG = "DjAnalyzer"
        const val NONE = "-"
    }
}
