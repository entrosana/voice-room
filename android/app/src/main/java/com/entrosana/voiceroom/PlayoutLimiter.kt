package com.entrosana.voiceroom

import io.livekit.android.audio.AudioProcessorInterface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min

/**
 * The volume row's boost above 50 % and a limiter for everything the app plays (audio plan 2026-11-25, measure 2;
 * Gianson: «add the limiter»), from 2.21.
 *
 * Up to 2.20 the volume row's gain went straight into WebRTC's volume for each voice, which multiplies and then
 * saturates at full scale, so a loud syllable at 100 % came out cut flat. Now each voice gets at most its own level
 * (setVolume no higher than 1) and the boost is applied here, to the mixed sound just before the loudspeaker, followed by
 * a limiter: no sample goes above [CEILING] (about -1 dBFS). A peak lowers the gain at once, and the gain comes back with
 * a time constant of [RELEASE_S]. This runs as LiveKit's render pre-processor, so WebRTC's echo canceller gets the same
 * limited signal as its reference, and what comes out of the processor is what plays.
 *
 * WebRTC hands over 10 ms at a time, and each block is complete before any of it plays. So the gain can already be down
 * when a peak comes, without adding delay. The block is cut into [PIECES] pieces of about 1 ms. Each piece gets the gain
 * that keeps its loudest sample under the ceiling, and the gain glides linearly from one piece boundary to the next: down
 * within the piece before a peak, up at the release rate. A boundary is never above the gain either of its two pieces
 * allows, so a glide never takes a sample over the ceiling. Only a peak in a block's first piece meets a gain that steps
 * down at the block's start.
 *
 * What reaches the processor (LiveKit's WebRTC, sdk/android/src/jni/pc/external_audio_processor.cc of m144_release): the
 * first channel of WebRTC's full-band render buffer, `numFrames` frames of 10 ms, floats on the 16-bit scale (±32768),
 * in a buffer that can be longer than that (160 floats at 8 kHz, where 80 frames are real). The playout is mono
 * (neither LiveKit nor this app turns on WebRTC's stereo output), so that first channel is everything that plays.
 *
 * [onInit] reports the format the processor was started with. The debug build can put a bench probe around it
 * (DebugHooks.render).
 */
class PlayoutLimiter(
    private val onInit: ((sampleRateHz: Int, channels: Int) -> Unit)? = null,
) : AudioProcessorInterface {

    /** The volume row's gain above 50 %: 1 to 2 (at 100 %). Written from any thread, read once per block. */
    @Volatile
    var boost = 1f

    private var rate = 48000
    private var g = 1f   // the gain at the end of the last block, where the next one starts
    private val bound = FloatArray(PIECES + 1)
    private val allow = FloatArray(PIECES)

    override fun isEnabled() = true

    override fun getName() = "playout-limiter"

    override fun initializeAudioProcessing(sampleRateHz: Int, numChannels: Int) {
        rate = sampleRateHz
        g = 1f
        onInit?.invoke(sampleRateHz, numChannels)
    }

    override fun resetAudioProcessing(newRate: Int) {
        rate = newRate
        g = 1f
    }

    override fun processAudio(numBands: Int, numFrames: Int, buffer: ByteBuffer) {
        process(buffer.duplicate().order(ByteOrder.nativeOrder()).also { it.clear() }.asFloatBuffer(), numFrames)
    }

    /** One block: the first [numFrames] samples of [f]. Internal for the tests. */
    internal fun process(f: FloatBuffer, numFrames: Int) {
        val frames = min(numFrames, f.limit())
        if (frames <= 0) return
        val b = boost.coerceIn(0f, MAX_BOOST)
        val pieces = min(PIECES, frames)
        val len = frames / pieces   // the last piece also takes the remainder
        for (k in 0 until pieces) {
            val to = if (k == pieces - 1) frames else (k + 1) * len
            var peak = 0f
            for (i in k * len until to) peak = max(peak, abs(f.get(i)))
            allow[k] = if (peak * b > CEILING) CEILING / (peak * b) else 1f
        }
        // how far the gain may rise towards 1 over one piece
        val up = (1.0 - exp(-len.toDouble() / max(1, rate) / RELEASE_S)).toFloat()
        bound[0] = min(g, allow[0])
        for (k in 1..pieces) {
            val prev = bound[k - 1]
            var x = min(prev + (1f - prev) * up, allow[k - 1])
            if (k < pieces) x = min(x, allow[k])
            bound[k] = x
        }
        for (k in 0 until pieces) {
            val from = k * len
            val to = if (k == pieces - 1) frames else from + len
            val a = bound[k]
            val step = (bound[k + 1] - a) / (to - from)
            for (i in from until to) f.put(i, (f.get(i) * b * (a + step * (i - from))).coerceIn(-CEILING, CEILING))
        }
        g = bound[pieces]
    }

    companion object {
        /** About -1 dBFS on the 16-bit scale. */
        const val CEILING = 29204f
        const val RELEASE_S = 0.15
        const val PIECES = 10
        const val MAX_BOOST = 2f
    }
}
