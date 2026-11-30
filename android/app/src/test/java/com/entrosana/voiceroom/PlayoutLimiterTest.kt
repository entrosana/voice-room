package com.entrosana.voiceroom

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import java.util.Random
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin

/**
 * The playout limiter (2.21): the volume row's boost above 50 % applied to what plays, never above the ceiling (about -1 dBFS),
 * the gain down before a peak, back up at the release rate, and quiet sound passed exactly as before.
 */
class PlayoutLimiterTest {
    private val rate = 48000
    private val frames = 480   // 10 ms, as WebRTC hands it over

    private fun limiter(boost: Float = 1f) =
        PlayoutLimiter().also { it.initializeAudioProcessing(rate, 1); it.boost = boost }

    /** [blocks] blocks of a 440 Hz sine with peak [peak], continuous across blocks. */
    private fun sine(peak: Float, blocks: Int = 1, start: Int = 0): List<FloatArray> = (0 until blocks).map { b ->
        FloatArray(frames) { i -> (peak * sin(2 * PI * 440 * (start + b * frames + i) / rate)).toFloat() }
    }

    private fun run(l: PlayoutLimiter, block: FloatArray): FloatArray {
        val f = FloatBuffer.wrap(block.copyOf())
        l.process(f, frames)
        return FloatArray(frames) { f.get(it) }
    }

    private fun maxAbs(a: FloatArray) = a.maxOf { abs(it) }

    @Test
    fun quietSoundAtNormalVolumePassesUntouched() {
        val l = limiter(1f)
        for (b in sine(10000f, blocks = 20)) {
            val out = run(l, b)
            for (i in b.indices) assertEquals(b[i], out[i], 0f)
        }
    }

    @Test
    fun belowTheCeilingTheBoostIsExact() {
        val l = limiter(2f)
        for (b in sine(14000f, blocks = 20)) {   // 28000 after the boost: under the ceiling
            val out = run(l, b)
            for (i in b.indices) assertEquals(2f * b[i], out[i], 0.01f)
        }
    }

    @Test
    fun loudSoundAtDoubleVolumeNeverPassesTheCeiling() {
        val l = limiter(2f)
        var top = 0f
        for (b in sine(30000f, blocks = 100)) top = maxOf(top, maxAbs(run(l, b)))
        assertTrue("peak $top", top <= PlayoutLimiter.CEILING)
        assertTrue("the limiter should hold it close to the ceiling, peak $top", top > PlayoutLimiter.CEILING * 0.9f)
    }

    @Test
    fun randomBurstsNeverPassTheCeiling() {
        val rnd = Random(7)
        val l = limiter(2f)
        var top = 0f
        repeat(2000) {
            val loud = rnd.nextFloat() * 32767f
            val b = FloatArray(frames) { (rnd.nextGaussian() * loud / 3).toFloat().coerceIn(-32768f, 32767f) }
            if (rnd.nextInt(4) == 0) b[rnd.nextInt(frames)] = if (rnd.nextBoolean()) 32767f else -32768f   // a click anywhere
            top = maxOf(top, maxAbs(run(l, b)))
        }
        assertTrue("peak $top", top <= PlayoutLimiter.CEILING)
    }

    @Test
    fun theGainGoesDownJustBeforeAPeakNotEarlier() {
        val l = limiter(2f)
        val b = FloatArray(frames) { 1000f }
        b[300] = 30000f   // in the 7th piece (288 … 335)
        val out = run(l, b)
        for (i in 0 until 240) assertEquals("sample $i before the piece ahead of the peak", 2000f, out[i], 0.01f)
        assertTrue(abs(out[300]) <= PlayoutLimiter.CEILING)
        assertTrue("down by the peak", out[299] < 2000f * (PlayoutLimiter.CEILING / 60000f) * 1.01f)
    }

    @Test
    fun theGainComesBackWithTheRelease() {
        val l = limiter(2f)
        run(l, FloatArray(frames) { if (it == 240) 32000f else 100f })   // one click: the gain drops to about 0.46
        val quiet = sine(1000f, blocks = 60)   // 600 ms
        val first = run(l, quiet[0])
        assertTrue("still down right after", maxAbs(first) < 0.75f * 2000f)
        var last = first
        for (b in quiet.drop(1)) last = run(l, b)
        val gain = maxAbs(last) / 2000f
        assertTrue("back after 600 ms, gain $gain", gain > 0.97f && gain <= 1.0001f)
    }

    @Test
    fun at8kHzOnlyTheRealFramesAreTouched() {
        val l = PlayoutLimiter().also { it.initializeAudioProcessing(8000, 1); it.boost = 2f }
        val buf = FloatArray(160) { 1000f }   // the emulator's case: 80 frames in a 160-float buffer
        val f = FloatBuffer.wrap(buf)
        l.process(f, 80)
        for (i in 0 until 80) assertEquals(2000f, f.get(i), 0.01f)
        for (i in 80 until 160) assertEquals(1000f, f.get(i), 0f)
    }

    @Test
    fun theByteBufferIsChangedInPlace() {
        val l = limiter(2f)
        val bb = ByteBuffer.allocateDirect(frames * 4).order(ByteOrder.nativeOrder())   // as WebRTC hands it over
        val fb = bb.asFloatBuffer()
        for (i in 0 until frames) fb.put(i, 20000f)
        l.processAudio(3, frames, bb)
        val out = (0 until frames).maxOf { abs(fb.get(it)) }
        assertTrue("limited in place: $out", out <= PlayoutLimiter.CEILING && out > 20000f)
    }
}
