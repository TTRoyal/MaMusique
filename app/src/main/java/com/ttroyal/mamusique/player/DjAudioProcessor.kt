package com.ttroyal.mamusique.player

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Effets de table de mixage appliqués à un lecteur : coupe des basses (shelf à 200 Hz) et
 * filtre passe-haut. Les valeurs cibles sont changées depuis le thread principal et rejointes
 * progressivement, sans clic.
 */
@OptIn(UnstableApi::class)
class DjAudioProcessor : BaseAudioProcessor() {
    /** Gain des basses en dB (0 = neutre, -24 = basses coupées). */
    @Volatile var bassDb: Float = 0f
    /** Fréquence du passe-haut en Hz (0 = désactivé). */
    @Volatile var highPassHz: Float = 0f

    private var curBass = 0f
    private var curHp = 0f
    private var channels = 2
    private var rate = 48_000

    // Deux biquads en série, état par canal (max 8 canaux).
    private val shelf = Biquad()
    private val hp = Biquad()
    private val sz1 = FloatArray(8); private val sz2 = FloatArray(8)
    private val hz1 = FloatArray(8); private val hz2 = FloatArray(8)

    fun neutral() { bassDb = 0f; highPassHz = 0f }

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT || inputAudioFormat.channelCount > 8) {
            return AudioProcessor.AudioFormat.NOT_SET
        }
        channels = inputAudioFormat.channelCount
        rate = inputAudioFormat.sampleRate
        updateCoefficients(force = true)
        return inputAudioFormat
    }

    override fun onReset() {
        sz1.fill(0f); sz2.fill(0f); hz1.fill(0f); hz2.fill(0f)
    }

    private fun updateCoefficients(force: Boolean = false) {
        val tb = bassDb
        val th = highPassHz
        // Approche progressive : au plus 2 dB / 300 Hz par bloc audio (~10-20 ms).
        val nb = if (force) tb else curBass + (tb - curBass).coerceIn(-2f, 2f)
        val nh = if (force) th else curHp + (th - curHp).coerceIn(-300f, 300f)
        if (!force && nb == curBass && nh == curHp) return
        curBass = nb; curHp = nh
        shelf.lowShelf(rate, 200.0, curBass.toDouble())
        if (curHp > 20f) hp.highPass(rate, curHp.toDouble()) else hp.passThrough()
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return
        updateCoefficients()
        val out = replaceOutputBuffer(size)
        val neutral = abs(curBass) < 0.05f && curHp <= 20f
        var ch = 0
        while (inputBuffer.remaining() >= 2) {
            val s = inputBuffer.getShort()
            if (neutral) {
                out.putShort(s)
            } else {
                var x = s.toFloat()
                // Shelf des basses
                var y = shelf.b0 * x + sz1[ch]
                sz1[ch] = shelf.b1 * x - shelf.a1 * y + sz2[ch]
                sz2[ch] = shelf.b2 * x - shelf.a2 * y
                x = y
                // Passe-haut
                y = hp.b0 * x + hz1[ch]
                hz1[ch] = hp.b1 * x - hp.a1 * y + hz2[ch]
                hz2[ch] = hp.b2 * x - hp.a2 * y
                out.putShort(y.coerceIn(-32768f, 32767f).toInt().toShort())
            }
            ch = (ch + 1) % channels
        }
        out.flip()
    }

    /** Coefficients d'un biquad (formules RBJ), normalisés par a0. */
    private class Biquad {
        var b0 = 1f; var b1 = 0f; var b2 = 0f; var a1 = 0f; var a2 = 0f

        fun passThrough() { b0 = 1f; b1 = 0f; b2 = 0f; a1 = 0f; a2 = 0f }

        fun lowShelf(rate: Int, f: Double, gainDb: Double) {
            val a = 10.0.pow(gainDb / 40)
            val w = 2 * PI * f / rate
            val cw = cos(w); val sw = sin(w)
            val alpha = sw / 2 * sqrt(2.0)
            val sa = 2 * sqrt(a) * alpha
            val a0 = (a + 1) + (a - 1) * cw + sa
            b0 = (a * ((a + 1) - (a - 1) * cw + sa) / a0).toFloat()
            b1 = (2 * a * ((a - 1) - (a + 1) * cw) / a0).toFloat()
            b2 = (a * ((a + 1) - (a - 1) * cw - sa) / a0).toFloat()
            a1 = (-2 * ((a - 1) + (a + 1) * cw) / a0).toFloat()
            a2 = (((a + 1) + (a - 1) * cw - sa) / a0).toFloat()
        }

        fun highPass(rate: Int, f: Double) {
            val w = 2 * PI * f.coerceAtMost(rate / 2.5) / rate
            val cw = cos(w); val alpha = sin(w) / (2 * 0.707)
            val a0 = 1 + alpha
            b0 = ((1 + cw) / 2 / a0).toFloat()
            b1 = (-(1 + cw) / a0).toFloat()
            b2 = ((1 + cw) / 2 / a0).toFloat()
            a1 = (-2 * cw / a0).toFloat()
            a2 = ((1 - alpha) / a0).toFloat()
        }
    }
}
