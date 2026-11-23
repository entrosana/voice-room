package com.entrosana.voiceroom

import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * Hears whether one person whistles (2.15). An Easter egg, the web page's birds.js: whoever whistles has
 * little birds fly out of their ring (owner 2026-11-23: «If someone whistles in the voice room, make like
 * little bird animations flow out of the speaking bubble that moves anyways»). Nothing in the app
 * mentions it.
 *
 * The rule, the same as on the web page. A whistle is nearly one pure tone: the loudest frequency of the
 * sound lies between 650 and 4500 Hz, and at least 92 % of the sound's energy sits within 190 Hz of it.
 * A voice does not look like that for long, its energy is spread over its harmonics. Three such looks in
 * a row (0.07 s, MainActivity looks about 30 times a second) are a whistle; a flute or a high, pure sung
 * note passes as one too. Measured on e14 (2026-11-23) with 20 recordings of people whistling and 38
 * minutes of seven people reading aloud, each also through Opus: every whistle found, no reading mistaken
 * for one (never more than 1 look in a row of the 3 needed). Until 2.17 it took six looks at 90 % and
 * -55 dB (owner, 2026-11-23: «it works but it could be more reactive still»).
 *
 * A look is the spectrum of the last 21 ms (1024 samples at 48 kHz, Blackman window), as the web page's
 * analyser gives it. Samples arrive on WebRTC's audio threads ([feed], [feedFloats]); [look] runs on the
 * UI thread. Nothing is recorded, stored or sent.
 */
internal class Whistle {
    companion object {
        const val F_LO = 650f // where a whistle's tone can be (Hz)
        const val F_HI = 4500f
        private const val B_LO = 150f // the sound it is weighed against
        private const val B_HI = 8000f
        private const val LOBE = 190f // this far around the tone still counts as the tone (Hz)
        private const val PURE = 0.92 // the tone's share of the energy
        private const val LOUD = -62.0 // and its level in dB (a full-scale tone is about -11): a faint tone far away is no whistle
        private const val ON = 3 // looks in a row to start
        private const val OFF = 5 // and to stop
        private const val RING = 1024

        /**
         * Your own microphone's ear while "Strong" noise suppression is on, else null. RNNoise takes most
         * whistles out before the sound is sent, so then the ear listens to what RNNoise hands on
         * (RnnoiseProcessor), not to the microphone itself: birds fly for a whistle the others can hear,
         * on your screen as on theirs. Set by MainActivity.
         */
        @Volatile
        var sent: Whistle? = null

        private val windows = HashMap<Int, FloatArray>() // by length; [look]'s thread only

        private fun window(n: Int) = windows.getOrPut(n) {
            FloatArray(n) { (0.42 - 0.5 * cos(2 * PI * it / n) + 0.08 * cos(4 * PI * it / n)).toFloat() }
        }
    }

    private val ring = FloatArray(RING) // the newest samples, -1..1; guarded by itself, as are pos, rate, fed
    private var pos = 0
    private var rate = 48000
    private var fed = false
    private val re = FloatArray(RING)
    private val im = FloatArray(RING)
    private val pw = FloatArray(RING / 2)
    private var run = 0
    private var miss = 0

    /** They whistle now. */
    var on = false
        private set

    /** The whistle's pitch at the last look that heard it. */
    var hz = 0f
        private set

    /** 16-bit samples as WebRTC hands them to a track's sink; the first channel counts. Any thread. */
    fun feed(audio: ByteBuffer, frames: Int, channels: Int, sampleRate: Int) {
        if (channels < 1 || sampleRate <= 0) return
        val s = audio.duplicate().order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
        val n = min(frames, s.remaining() / channels)
        synchronized(ring) {
            tune(sampleRate)
            for (i in 0 until n) {
                ring[pos] = s.get(i * channels) / 32768f
                pos = (pos + 1) and (RING - 1)
            }
            fed = fed || n > 0
        }
    }

    /** Floats in 16-bit scale from the start of [audio], as WebRTC's audio processing hands them to
     *  RNNoise; the first channel counts. Any thread. */
    fun feedFloats(audio: ByteBuffer, frames: Int, sampleRate: Int) {
        if (sampleRate <= 0) return
        val d = audio.duplicate().order(ByteOrder.nativeOrder())
        d.clear()
        val f = d.asFloatBuffer()
        val n = min(frames, f.remaining())
        synchronized(ring) {
            tune(sampleRate)
            for (i in 0 until n) {
                ring[pos] = f.get(i) / 32768f
                pos = (pos + 1) and (RING - 1)
            }
            fed = fed || n > 0
        }
    }

    private fun tune(sampleRate: Int) {
        if (sampleRate == rate) return
        rate = sampleRate // another source: what the ring holds is at the old rate
        ring.fill(0f)
    }

    /** One look at the newest sound. True while they whistle; one look that fails in between does not
     *  break a run. */
    fun look(): Boolean {
        var n = 0
        var binHz = 0f
        synchronized(ring) {
            if (fed) {
                fed = false
                n = if (rate > 24000) RING else RING / 2 // 21 ms at 48 kHz, 32 ms at 16 kHz
                binHz = rate.toFloat() / n
                val w = window(n)
                for (i in 0 until n) {
                    re[i] = ring[(pos - n + i) and (RING - 1)] * w[i]
                    im[i] = 0f
                }
            }
        }
        val tone = if (n > 0) tone(n, binHz) else 0f // nothing new arrived: no whistle in it
        if (tone > 0f) {
            run++
            miss = 0
            hz = tone
            if (run >= ON) on = true
        } else if (++miss >= (if (on) OFF else 2)) {
            run = 0
            on = false
        }
        return on
    }

    /** Muted, or silence: nothing to look at. */
    fun rest() {
        run = 0
        miss = 0
        on = false
    }

    /** The tone's frequency when the windowed sound in re/im is one pure tone in a whistle's range, else 0. */
    private fun tone(n: Int, binHz: Float): Float {
        fft(re, im, n)
        val k0 = max(1, ceil(B_LO / binHz).toInt())
        val k1 = min(n / 2 - 1, floor(B_HI / binHz).toInt())
        var kp = k0
        var total = 0.0
        for (k in k0..k1) {
            val p = re[k] * re[k] + im[k] * im[k]
            pw[k] = p
            total += p
            if (p > pw[kp]) kp = k
        }
        val f = kp * binHz
        if (total <= 0.0 || f < F_LO || f > F_HI) return 0f // the loudest thing must be the whistle itself
        val w = max(2, (LOBE / binHz).roundToInt())
        var t = 0.0
        for (k in max(k0, kp - w)..min(k1, kp + w)) t += pw[k]
        // the level as the web page's analyser scales it: magnitude / n
        return if (t >= PURE * total && 10 * log10(t / (n.toDouble() * n)) >= LOUD) f else 0f
    }

    /** In-place radix-2 FFT of the first [n] values. */
    private fun fft(x: FloatArray, y: FloatArray, n: Int) {
        var j = 0
        for (i in 1 until n) {
            var bit = n shr 1
            while ((j and bit) != 0) {
                j = j xor bit
                bit = bit shr 1
            }
            j = j xor bit
            if (i < j) {
                val tx = x[i]; x[i] = x[j]; x[j] = tx
                val ty = y[i]; y[i] = y[j]; y[j] = ty
            }
        }
        var len = 2
        while (len <= n) {
            val half = len / 2
            val ang = -2.0 * PI / len
            val wr = cos(ang)
            val wi = sin(ang)
            var i = 0
            while (i < n) {
                var cr = 1.0
                var ci = 0.0
                for (k in 0 until half) {
                    val a = i + k
                    val b = a + half
                    val vr = (x[b] * cr - y[b] * ci).toFloat()
                    val vi = (x[b] * ci + y[b] * cr).toFloat()
                    x[b] = x[a] - vr
                    y[b] = y[a] - vi
                    x[a] += vr
                    y[a] += vi
                    val t = cr * wr - ci * wi
                    ci = cr * wi + ci * wr
                    cr = t
                }
                i += len
            }
            len = len shl 1
        }
    }
}
