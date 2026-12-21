package com.ttroyal.mamusique.player

import org.bytedeco.ffmpeg.global.avutil
import org.bytedeco.javacv.FFmpegFrameGrabber
import org.bytedeco.javacv.FrameGrabber
import java.io.File
import java.nio.ShortBuffer
import javax.sound.sampled.AudioFormat
import javax.sound.sampled.AudioSystem
import javax.sound.sampled.SourceDataLine
import kotlin.concurrent.thread

/**
 * Lecture d'un fichier Ogg/Opus : FFmpeg décode en PCM 16 bits stéréo 48 kHz,
 * Java Sound l'envoie à la sortie audio de Windows.
 */
class AudioEngine(
    private val onPosition: (positionMs: Long, durationMs: Long) -> Unit,
    private val onEnded: () -> Unit,
    private val onError: (String) -> Unit,
) {
    @Volatile var volume: Float = 1f
    @Volatile private var paused = false
    @Volatile private var seekToMs: Long = -1
    @Volatile private var session = 0
    private val lock = Object()

    init {
        avutil.av_log_set_level(avutil.AV_LOG_ERROR)
    }

    /** Joue [file] à partir de [startMs]. Arrête la lecture précédente. */
    fun play(file: File, startMs: Long = 0, startPaused: Boolean = false) {
        val id = synchronized(lock) { ++session; lock.notifyAll(); session }
        paused = startPaused
        seekToMs = -1
        thread(isDaemon = true, name = "audio-$id") { run(id, file, startMs) }
    }

    fun stop() = synchronized(lock) { session++; lock.notifyAll() }

    fun setPaused(p: Boolean) = synchronized(lock) { paused = p; lock.notifyAll() }

    fun seek(ms: Long) = synchronized(lock) { seekToMs = ms.coerceAtLeast(0); lock.notifyAll() }

    private fun run(id: Int, file: File, startMs: Long) {
        var line: SourceDataLine? = null
        val grabber = FFmpegFrameGrabber(file)
        try {
            grabber.sampleMode = FrameGrabber.SampleMode.SHORT
            grabber.sampleFormat = avutil.AV_SAMPLE_FMT_S16
            grabber.audioChannels = 2
            grabber.sampleRate = RATE
            grabber.start()
            val duration = (grabber.lengthInTime / 1000).coerceAtLeast(0)
            if (startMs > 0) grabber.setTimestamp(startMs * 1000, true)

            val format = AudioFormat(RATE.toFloat(), 16, 2, true, false)
            line = AudioSystem.getSourceDataLine(format).apply { open(format, RATE * 4 / 5); start() } // ~200 ms de tampon
            var bytes = ByteArray(0)
            var lastReport = 0L
            while (id == session) {
                synchronized(lock) {
                    if (paused && id == session && seekToMs < 0) {
                        line.stop()
                        while (paused && id == session && seekToMs < 0) lock.wait()
                        line.start()
                    }
                }
                if (id != session) break
                val seek = seekToMs
                if (seek >= 0) {
                    seekToMs = -1
                    line.flush()
                    grabber.setTimestamp(seek * 1000, true)
                    onPosition(seek, duration)
                }
                val frame = grabber.grabSamples() ?: break
                val buf = frame.samples?.firstOrNull() as? ShortBuffer ?: continue
                val n = buf.remaining()
                if (bytes.size < n * 2) bytes = ByteArray(n * 2)
                val v = volume * volume // courbe plus naturelle
                for (i in 0 until n) {
                    val s = (buf.get(buf.position() + i) * v).toInt().coerceIn(-32768, 32767)
                    bytes[2 * i] = s.toByte()
                    bytes[2 * i + 1] = (s shr 8).toByte()
                }
                line.write(bytes, 0, n * 2)
                val pos = frame.timestamp / 1000
                if (pos - lastReport >= 250 || pos < lastReport) {
                    lastReport = pos
                    onPosition(pos, duration)
                }
            }
            if (id == session) {
                line.drain()
                onEnded()
            }
        } catch (e: Throwable) {
            if (id == session) onError(e.message ?: e.javaClass.simpleName)
        } finally {
            runCatching { line?.stop(); line?.close() }
            runCatching { grabber.stop(); grabber.release() }
        }
    }

    private companion object { const val RATE = 48_000 }
}
