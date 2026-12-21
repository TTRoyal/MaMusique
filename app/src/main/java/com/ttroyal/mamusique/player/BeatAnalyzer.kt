package com.ttroyal.mamusique.player

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.net.Uri
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import com.ttroyal.mamusique.api.SbApi
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.File
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.roundToInt

/** Grille rythmique d'un titre : tempo et position du premier temps. */
data class BeatGrid(val bpm: Double, val offsetMs: Double) {
    val periodMs: Double get() = 60_000.0 / bpm
}

/**
 * Analyse le tempo des titres sur le téléphone : le fichier est lu via le cache des flux
 * (il sert ensuite au lecteur), décodé, puis on cherche le BPM et la phase des temps à partir
 * des attaques dans les basses (grosse caisse).
 */
@OptIn(UnstableApi::class)
class BeatAnalyzer(private val context: Context, private val dataSource: DataSource.Factory) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val mutex = Mutex()
    private val results = ConcurrentHashMap<String, BeatGrid>()
    private val pending = ConcurrentHashMap.newKeySet<String>()
    private val prefs = context.getSharedPreferences("beats", Context.MODE_PRIVATE)

    fun get(id: String): BeatGrid? = results[id] ?: prefs.getString(id, null)?.let { s ->
        val (b, o) = s.split(',').map { it.toDouble() }
        BeatGrid(b, o).also { results[id] = it }
    }

    /**
     * Fin de la musique « audible » (ms) : après ce point, le titre n'est plus qu'un fondu de
     * sortie ou un silence. Règle commune avec le PC : niveau par fenêtres de 1 s, référence =
     * médiane des fenêtres non silencieuses, fin = fin de la dernière fenêtre à ≥ référence − 10 dB.
     */
    fun musicEnd(id: String): Long? = ends[id] ?: prefs.getLong("end:$id", -1L).takeIf { it > 0 }?.also { ends[id] = it }
    private val ends = ConcurrentHashMap<String, Long>()

    /** Début audible (ms) : première fenêtre de 50 ms à moins de 30 dB de la référence (comme sur PC). */
    fun musicStart(id: String): Long = prefs.getLong("start:$id", 0L)
    private fun done(id: String) = prefs.contains("end:$id") && (get(id) != null || prefs.contains("fail:$id"))

    /** Lance l'analyse en arrière-plan si elle n'est pas déjà faite ou en cours. */
    fun request(id: String) {
        if (id.isEmpty() || done(id) || !pending.add(id)) return
        scope.launch {
            try {
                mutex.withLock {
                    val (grid, end) = analyze(id) ?: (null to null)
                    prefs.edit().putLong("end:$id", end?.first ?: 0L).putLong("start:$id", end?.second ?: 0L).apply()
                    if (end != null) { ends[id] = end.first; Log.d(TAG, "$id : musique audible de ${end.second} à ${end.first} ms") }
                    if (grid != null) {
                        results[id] = grid
                        prefs.edit().putString(id, "${grid.bpm},${grid.offsetMs}").apply()
                        Log.d(TAG, "$id : ${"%.1f".format(grid.bpm)} BPM, 1er temps à ${grid.offsetMs.roundToInt()} ms")
                    } else {
                        prefs.edit().putBoolean("fail:$id", true).apply()
                    }
                }
            } catch (e: Exception) {
                Log.w(TAG, "analyse impossible pour $id", e)
            } finally {
                pending.remove(id)
            }
        }
    }

    private fun analyze(id: String): Pair<BeatGrid?, Pair<Long, Long>?>? {
        val file = File(context.cacheDir, "analyse-$id.ogg")
        try {
            download(id, file)
            val (env, levels) = envelope(file) ?: return null
            return grid(env) to musicEndOf(levels)
        } finally {
            file.delete()
        }
    }

    private fun download(id: String, file: File) {
        val ds = dataSource.createDataSource()
        try {
            ds.open(DataSpec(Uri.parse(SbApi.streamUrl(id))))
            file.outputStream().use { out ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    val n = ds.read(buf, 0, buf.size)
                    if (n < 0) break
                    out.write(buf, 0, n)
                }
            }
        } finally {
            ds.close()
        }
    }

    /** Fin audible d'après la puissance (toutes bandes) par pas de 10 ms. */
    /** (fin audible, début audible) en ms. */
    private fun musicEndOf(levels: FloatArray): Pair<Long, Long>? {
        val win = 100 // 1 s
        val n = levels.size / win
        if (n < 20) return null
        val db = DoubleArray(n) { w ->
            var s = 0.0
            for (k in w * win until (w + 1) * win) s += levels[k]
            10 * kotlin.math.log10(s / win + 1e-9)
        }
        // Silence numérique (≈ −60 dBFS sur des échantillons 16 bits) exclu de la référence.
        val silence = 10 * kotlin.math.log10((32768.0 * 0.001).let { it * it })
        val loud = db.filter { it > silence }.sorted()
        if (loud.isEmpty()) return null
        val threshold = loud[loud.size / 2] - 10.0
        val last = (n - 1 downTo 0).firstOrNull { db[it] >= threshold } ?: return null
        // Début : première fenêtre de 50 ms (5 pas de 10 ms) à ≥ référence − 30 dB.
        val ref = loud[loud.size / 2]
        var start = 0L
        var k = 0
        while (k + 5 <= levels.size) {
            var p = 0.0
            for (j in k until k + 5) p += levels[j]
            if (10 * kotlin.math.log10(p / 5 + 1e-9) >= ref - 30.0) { start = k * 10L; break }
            k += 5
        }
        return (last + 1) * 1000L to start.coerceAtMost(30_000L)
    }

    /** Courbe des attaques dans les basses, une valeur toutes les 10 ms, et puissance toutes bandes. */
    private fun envelope(file: File): Pair<FloatArray, FloatArray>? {
        val ex = MediaExtractor()
        var codec: MediaCodec? = null
        try {
            ex.setDataSource(file.path)
            val track = (0 until ex.trackCount).firstOrNull {
                ex.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true
            } ?: return null
            ex.selectTrack(track)
            val fmt = ex.getTrackFormat(track)
            var rate = fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE)
            var channels = fmt.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
            val c = MediaCodec.createDecoderByType(fmt.getString(MediaFormat.KEY_MIME)!!)
            codec = c
            c.configure(fmt, null, null, 0)
            c.start()

            val energies = ArrayList<Float>(20_000)
            val levels = ArrayList<Float>(20_000)
            var full = 0f
            var lp = 0f
            var acc = 0f
            var count = 0
            var hop = rate / 100
            var alpha = (2 * Math.PI * 150 / rate).toFloat()
            val info = MediaCodec.BufferInfo()
            var inputDone = false
            while (true) {
                if (!inputDone) {
                    val i = c.dequeueInputBuffer(5_000)
                    if (i >= 0) {
                        val buf = c.getInputBuffer(i)!!
                        val n = ex.readSampleData(buf, 0)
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
                if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    rate = c.outputFormat.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                    channels = c.outputFormat.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                    hop = rate / 100
                    alpha = (2 * Math.PI * 150 / rate).toFloat()
                } else if (o >= 0) {
                    val out = c.getOutputBuffer(o)!!
                    out.position(info.offset); out.limit(info.offset + info.size)
                    val sb = out.order(ByteOrder.nativeOrder()).asShortBuffer()
                    while (sb.remaining() >= channels) {
                        var m = 0f
                        repeat(channels) { m += sb.get() }
                        m /= channels
                        lp += alpha * (m - lp) // passe-bas ~150 Hz : la grosse caisse
                        acc += lp * lp
                        full += m * m
                        if (++count >= hop) {
                            energies.add(acc / count)
                            levels.add(full / count)
                            acc = 0f; full = 0f; count = 0
                        }
                    }
                    c.releaseOutputBuffer(o, false)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                }
            }
            if (energies.size < 1000) return null
            // Attaques : hausse du log de l'énergie, partie positive.
            val env = FloatArray(energies.size)
            var prev = ln(1f + energies[0])
            for (k in 1 until energies.size) {
                val e = ln(1f + energies[k])
                env[k] = (e - prev).coerceAtLeast(0f)
                prev = e
            }
            return env to levels.toFloatArray()
        } finally {
            runCatching { codec?.stop() }
            runCatching { codec?.release() }
            ex.release()
        }
    }

    /** Tempo par autocorrélation (60 à 190 BPM, préférence autour de 120), phase par peigne. */
    private fun grid(env: FloatArray): BeatGrid? {
        val n = env.size
        val mean = env.average().toFloat()
        val x = FloatArray(n) { env[it] - mean }
        val minLag = 32 // 187 BPM
        val maxLag = 100 // 60 BPM
        val ac = DoubleArray(maxLag + 2)
        for (lag in minLag - 1..maxLag + 1) {
            var s = 0.0
            var i = 0
            while (i + lag < n) { s += x[i] * x[i + lag]; i++ }
            ac[lag] = s / (n - lag)
        }
        var best = -1
        var bestScore = Double.NEGATIVE_INFINITY
        for (lag in minLag..maxLag) {
            val bpm = 6000.0 / lag
            val w = exp(-0.5 * (ln(bpm / 120.0) / ln(2.0) / 0.9).let { it * it })
            val score = ac[lag] * w
            if (score > bestScore) { bestScore = score; best = lag }
        }
        if (best < 0 || ac[best] <= 0) return null
        // Interpolation parabolique pour un tempo au centième de BPM près.
        val y0 = ac[best - 1]; val y1 = ac[best]; val y2 = ac[best + 1]
        val d = (y0 - 2 * y1 + y2).let { if (abs(it) < 1e-12) 0.0 else 0.5 * (y0 - y2) / it }
        val lag = best + d.coerceIn(-0.5, 0.5)
        val bpm = 6000.0 / lag

        // Phase : décalage qui fait tomber le plus d'attaques sur la grille.
        var bestPhase = 0
        var bestSum = -1.0
        for (phase in 0 until lag.toInt() + 1) {
            var s = 0.0
            var t = phase.toDouble()
            while (t < n) { s += env[t.roundToInt().coerceAtMost(n - 1)]; t += lag }
            if (s > bestSum) { bestSum = s; bestPhase = phase }
        }
        return BeatGrid(bpm, bestPhase * 10.0)
    }

    fun release() {
        scope.cancel()
    }

    companion object { const val TAG = "BeatAnalyzer" }
}
