package com.ttroyal.mamusique.player

import android.os.SystemClock
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import java.nio.ByteBuffer

/**
 * Sortie audio du lecteur, avec le montage des mix DJ juste avant (voir [DjTape]). Comme tout se
 * passe dans la même sortie, un mix se met en pause, se coupe et se décale avec la musique.
 */
@OptIn(UnstableApi::class)
class DjSink(private val out: AudioSink) : ForwardingAudioSink(out) {
    private val tape = DjTape { buffer, ptsUs -> out.handleBuffer(buffer, ptsUs, 1) }

    /** Où en est le mix, à un instant donné. */
    class Clock(val job: DjJob, private val at: Double, private val stamp: Long) {
        fun now(running: Boolean) =
            if (running) at + (SystemClock.elapsedRealtime() - stamp).coerceIn(0, 100) / 1000.0 else at
    }

    /** Le mix qu'on entend en ce moment. */
    @Volatile var clock: Clock? = null
        private set

    /** Le son est-il dans le format du montage ? (48 kHz stéréo 16 bits : tous les titres en Opus) */
    @Volatile private var plain = false
    private var format: Format? = null

    fun arm(job: DjJob?): Boolean {
        tape.arm(job?.takeIf { plain })
        return plain
    }

    fun holds(job: DjJob) = tape.holds(job)

    override fun configure(inputFormat: Format, specifiedBufferSize: Int, outputChannels: IntArray?) {
        val before = format
        format = inputFormat
        plain = inputFormat.sampleRate == DJ_RATE && inputFormat.channelCount == 2 && inputFormat.pcmEncoding == C.ENCODING_PCM_16BIT
        // Le titre suivant arrive pendant le mix, dans le même format : la sortie ne change pas.
        if (tape.busy && plain && before != null && before.sampleRate == DJ_RATE && before.channelCount == 2) return
        super.configure(inputFormat, specifiedBufferSize, outputChannels)
    }

    override fun setOutputStreamOffsetUs(outputStreamOffsetUs: Long) {
        tape.offsetUs = outputStreamOffsetUs
        super.setOutputStreamOffsetUs(outputStreamOffsetUs)
    }

    override fun handleBuffer(buffer: ByteBuffer, presentationTimeUs: Long, encodedAccessUnitCount: Int): Boolean =
        tape.handle(buffer, presentationTimeUs)

    /** Le mix doit continuer même si le titre suivant tarde à arriver. */
    private fun pump() {
        if (!tape.busy) return
        try {
            tape.pump()
        } catch (e: Exception) {
            // La même erreur reviendra au prochain tampon, là où le lecteur sait la traiter.
            Log.w("DjSink", "envoi du mix", e)
        }
    }

    override fun getCurrentPositionUs(sourceEnded: Boolean): Long {
        pump()
        val inside = super.getCurrentPositionUs(sourceEnded)
        if (inside == AudioSink.CURRENT_POSITION_NOT_SET) return inside
        clock = tape.mixAt(inside)?.let { (job, at) -> Clock(job, at, SystemClock.elapsedRealtime()) }
        return tape.outside(inside)
    }

    override fun handleDiscontinuity() {
        // Pendant le mix, la sortie reçoit un son continu.
        if (!tape.busy) super.handleDiscontinuity()
    }

    override fun hasPendingData() = tape.busy || super.hasPendingData()

    override fun isEnded() = !tape.busy && super.isEnded()

    override fun playToEndOfStream() {
        if (tape.busy) tape.abandon()
        super.playToEndOfStream()
    }

    override fun flush() {
        tape.reset()
        clock = null
        super.flush()
    }

    override fun reset() {
        tape.reset()
        clock = null
        super.reset()
    }
}
