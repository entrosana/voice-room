package com.entrosana.voiceroom

import io.livekit.android.room.Room
import io.livekit.android.room.participant.Participant
import io.livekit.android.room.track.AudioTrack
import io.livekit.android.room.track.Track
import livekit.org.webrtc.AudioTrackSink
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * One person's frequency bars, computed the way the web page's AnalyserNode
 * does (256-point FFT, Blackman window, 0.7 smoothing, -100..-30 dB, then
 * app.js's speech-band mapping and slow decay). It listens only to that
 * person's own audio track, so your ring moves with your voice and theirs
 * with theirs. Nothing is sent anywhere.
 *
 * Samples arrive on WebRTC's audio thread; the bars are computed on the UI thread.
 */
class Meter : AudioTrackSink {
    companion object {
        const val N = 256
        const val HALF = 20 // bars per side, mirrored left/right (app.js BARS / 2)
        private const val AWAKE = 0.15f // bars below this: silence (birds.js AWAKE)
        private val WINDOW = FloatArray(N) { n ->
            (0.42 - 0.5 * cos(2 * PI * n / N) + 0.08 * cos(4 * PI * n / N)).toFloat()
        }
        // ~190 Hz .. 7.5 kHz at 48 kHz, log-spaced (app.js draw())
        private val BIN = IntArray(HALF) { k -> 1 + ((k / (HALF - 1.0)).pow(1.7) * 39).roundToInt() }
    }

    private val ring = FloatArray(N)
    private var pos = 0
    @Volatile
    private var fed = false
    private val re = FloatArray(N)
    private val im = FloatArray(N)
    private val mag = FloatArray(N / 2)

    /** 0..1 per bar, read by the views. */
    val lvl = FloatArray(HALF)
    var avg = 0f
        private set

    /** 2.15: hears whether this person whistles (Whistle.kt), from the same samples as the bars. */
    internal val whistle = Whistle()

    override fun onData(
        audioData: ByteBuffer, bitsPerSample: Int, sampleRate: Int,
        numberOfChannels: Int, numberOfFrames: Int, absoluteCaptureTimestampMs: Long,
    ) {
        if (bitsPerSample != 16 || numberOfChannels < 1 || numberOfFrames <= 0) return
        val s = audioData.duplicate().order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
        val n = minOf(numberOfFrames, s.remaining() / numberOfChannels)
        synchronized(ring) {
            for (i in 0 until n) {
                ring[pos] = s.get(i * numberOfChannels) / 32768f // first channel
                pos = (pos + 1) and (N - 1)
            }
        }
        fed = true
        // your own microphone under "Strong" noise suppression: its ear listens behind RNNoise instead
        if (Whistle.sent !== whistle) whistle.feed(audioData, numberOfFrames, numberOfChannels, sampleRate)
    }

    /** About 30 times a second. Muted: the bars fall to rest. */
    fun update(muted: Boolean) {
        if (muted) {
            lvl.fill(0f)
            mag.fill(0f)
            avg = 0f
            fed = false
            whistle.rest()
            return
        }
        if (fed) {
            fed = false
            synchronized(ring) {
                for (i in 0 until N) {
                    re[i] = ring[(pos + i) and (N - 1)] * WINDOW[i]
                    im[i] = 0f
                }
            }
            fft(re, im)
            for (k in 0 until N / 2) {
                val m = sqrt(re[k] * re[k] + im[k] * im[k]) / N
                mag[k] = 0.7f * mag[k] + 0.3f * m
            }
        } else {
            for (k in 0 until N / 2) mag[k] *= 0.7f // nothing new arrived: silence
        }
        var sum = 0f
        var top = 0f
        for (k in 0 until HALF) {
            val db = 20f * log10(max(mag[BIN[k]], 1e-10f))
            val byte = ((db + 100f) / 70f).coerceIn(0f, 1f)
            val v = max(0f, (byte - 0.2f) / 0.8f)
            lvl[k] = max(v, lvl[k] * 0.84f)
            sum += lvl[k]
            if (lvl[k] > top) top = lvl[k]
        }
        avg = sum / HALF
        if (top > AWAKE) whistle.look() else whistle.rest() // silence is not worth a look
    }

    /** In-place radix-2 FFT. */
    private fun fft(x: FloatArray, y: FloatArray) {
        val n = x.size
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
            val wr = cos(ang).toFloat()
            val wi = sin(ang).toFloat()
            var i = 0
            while (i < n) {
                var cr = 1f
                var ci = 0f
                for (k in 0 until half) {
                    val a = i + k
                    val b = a + half
                    val vr = x[b] * cr - y[b] * ci
                    val vi = x[b] * ci + y[b] * cr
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

/** One meter per person, kept in step with their microphone track. UI thread only. */
object Meters {
    private class Tap(val track: AudioTrack, val meter: Meter)

    private val taps = HashMap<String, Tap>()

    fun sync(room: Room) {
        val want = HashMap<String, AudioTrack>()
        val all = listOf<Participant>(room.localParticipant) + room.remoteParticipants.values
        for (p in all) {
            val id = p.identity?.value ?: continue
            val t = p.getTrackPublication(Track.Source.MICROPHONE)?.track as? AudioTrack ?: continue
            want[id] = t
        }
        val it = taps.entries.iterator()
        while (it.hasNext()) {
            val e = it.next()
            if (want[e.key] !== e.value.track) { // left, or the track was replaced
                runCatching { e.value.track.removeSink(e.value.meter) }
                it.remove()
            }
        }
        for ((id, t) in want) {
            if (taps.containsKey(id)) continue
            val m = Meter()
            if (runCatching { t.addSink(m) }.isSuccess) taps[id] = Tap(t, m)
        }
    }

    fun meter(id: String): Meter? = taps[id]?.meter

    fun clear() {
        for (t in taps.values) runCatching { t.track.removeSink(t.meter) }
        taps.clear()
        Whistle.sent = null
    }
}
