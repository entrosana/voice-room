package com.entrosana.voiceroom

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Random
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin

/**
 * The birds' ear (2.15; quicker since 2.17): one pure tone in a whistle's range, held for three looks, is a whistle; a voice,
 * noise, a hum, a faint tone are not. Sound goes in as WebRTC hands it over, 10 ms at a time, and the
 * ear looks 30 times a second, as MainActivity does.
 */
class WhistleTest {
    /** Plays [seconds] of [sound] (time in s -> -1..1) into [w] and returns what each look said. */
    private fun play(w: Whistle, seconds: Double, rate: Int = 48000, from: Double = 0.0, sound: (Double) -> Double): List<Boolean> {
        val looks = ArrayList<Boolean>()
        val chunk = rate / 100
        val b = ByteBuffer.allocate(chunk * 2).order(ByteOrder.LITTLE_ENDIAN)
        var n = 0L
        var due = rate / 30.0
        while (n < seconds * rate) {
            for (i in 0 until chunk) {
                val v = sound(from + (n + i).toDouble() / rate)
                b.putShort(2 * i, (v * 32767).toInt().coerceIn(-32768, 32767).toShort())
            }
            w.feed(b, chunk, 1, rate)
            n += chunk
            if (n >= due) {
                looks += w.look()
                due += rate / 30.0
            }
        }
        return looks
    }

    private fun tone(hz: Double, amp: Double = 0.1): (Double) -> Double = { t -> amp * sin(2 * PI * hz * t) }

    /** A voice-like sound: a 210 Hz buzz with 30 harmonics, louder around 700 and 1200 Hz (formants). */
    private fun voice(t: Double): Double {
        var v = 0.0
        for (k in 1..30) {
            val f = 210.0 * k
            val formant = 1.0 + 3.0 / (1 + ((f - 700) / 120).let { it * it }) + 2.0 / (1 + ((f - 1200) / 150).let { it * it })
            v += formant * sin(2 * PI * f * t) / k
        }
        return 0.05 * v
    }

    @Test
    fun `a steady whistle is heard at the third look`() {
        val w = Whistle()
        val looks = play(w, 1.0, sound = tone(1500.0))
        assertEquals(2, looks.indexOf(true))
        assertTrue(looks.drop(2).all { it })
        assertTrue("pitch ${w.hz}", abs(w.hz - 1500f) < 50f)
    }

    @Test
    fun `a whistled tune that slides and trembles stays heard`() {
        val w = Whistle()
        var phase = 0.0
        var last = 0.0
        val tune: (Double) -> Double = { t ->
            val hz = 1000 + 1000 * (t / 2.0) + 30 * sin(2 * PI * 6 * t) // up an octave in 2 s, with a tremble
            phase += 2 * PI * hz * (t - last)
            last = t
            0.1 * sin(phase)
        }
        val looks = play(w, 2.0, sound = tune)
        assertEquals(2, looks.indexOf(true))
        assertTrue(looks.drop(2).all { it })
        assertTrue("pitch ${w.hz}", w.hz > 1800f)
    }

    @Test
    fun `a voice is not a whistle`() {
        assertFalse(play(Whistle(), 5.0, sound = ::voice).any { it })
    }

    @Test
    fun `a voice with one loud harmonic is not a whistle`() {
        val one: (Double) -> Double = { t -> voice(t) + 0.12 * sin(2 * PI * 840 * t) } // its 4th harmonic, much louder
        assertFalse(play(Whistle(), 5.0, sound = one).any { it })
    }

    @Test
    fun `noise is not a whistle`() {
        val r = Random(3)
        assertFalse(play(Whistle(), 5.0) { 0.2 * r.nextGaussian() }.any { it })
    }

    @Test
    fun `a hum below and a squeal above a whistle's range are not whistles`() {
        assertFalse(play(Whistle(), 2.0, sound = tone(300.0)).any { it })
        assertFalse(play(Whistle(), 2.0, sound = tone(600.0)).any { it })
        assertFalse(play(Whistle(), 2.0, sound = tone(5200.0)).any { it })
    }

    @Test
    fun `the range is 650 to 4500 Hz`() {
        assertTrue(play(Whistle(), 1.0, sound = tone(720.0)).last())
        assertTrue(play(Whistle(), 1.0, sound = tone(4300.0)).last())
    }

    @Test
    fun `a faint tone is not a whistle and a quiet one is`() {
        assertFalse(play(Whistle(), 2.0, sound = tone(1500.0, amp = 0.0015)).any { it }) // about -68 dB
        assertTrue(play(Whistle(), 2.0, sound = tone(1500.0, amp = 0.005)).last()) // about -57 dB: quiet, still a whistle since 2.17
    }

    @Test
    fun `a whistle over a room's noise is heard, one drowned in it is not`() {
        val r = Random(5)
        assertTrue(play(Whistle(), 2.0) { t -> 0.1 * sin(2 * PI * 1800 * t) + 0.004 * r.nextGaussian() }.last())
        assertFalse(play(Whistle(), 2.0) { t -> 0.02 * sin(2 * PI * 1800 * t) + 0.1 * r.nextGaussian() }.any { it })
    }

    @Test
    fun `it stops five looks after the whistle ends`() {
        val w = Whistle()
        assertTrue(play(w, 1.0, sound = tone(2000.0)).last())
        val after = play(w, 1.0, from = 1.0) { 0.0 }
        // the first look still has the whistle's tail in its 21 ms, then five silent looks end it
        assertTrue("stopped at look ${after.indexOf(false)}", after.indexOf(false) in 4..6)
        assertFalse(after.drop(7).any { it })
    }

    @Test
    fun `one look that fails does not break a run, two do`() {
        val r = Random(9)
        val w = Whistle()
        // looks at 40, 70, 100, 140 ... ms, each on the last 21 ms; a burst of noise covers the second look only
        val one = play(w, 0.5) { t -> if (t in 0.045..0.072) 0.3 * r.nextGaussian() else 0.1 * sin(2 * PI * 1500 * t) }
        assertEquals(3, one.indexOf(true)) // one look later than without the burst, not three
        val w2 = Whistle()
        // the second and the third look
        val two = play(w2, 0.5) { t -> if (t in 0.045..0.102) 0.3 * r.nextGaussian() else 0.1 * sin(2 * PI * 1500 * t) }
        assertEquals(5, two.indexOf(true)) // starts over after the burst: three good looks again
    }

    @Test
    fun `rest forgets the whistle`() {
        val w = Whistle()
        assertTrue(play(w, 0.5, sound = tone(1500.0)).last())
        w.rest()
        assertFalse(w.on)
        assertEquals(2, play(w, 0.5, from = 0.5, sound = tone(1500.0)).indexOf(true))
    }

    @Test
    fun `no new sound is no whistle`() {
        val w = Whistle()
        assertTrue(play(w, 0.5, sound = tone(1500.0)).last())
        val looks = List(8) { w.look() } // nothing fed in between
        assertFalse(looks.last())
    }

    @Test
    fun `floats at 16 kHz from the noise filter are heard too`() {
        val w = Whistle()
        val b = ByteBuffer.allocateDirect(160 * 4).order(ByteOrder.nativeOrder())
        val looks = ArrayList<Boolean>()
        var n = 0
        var due = 16000 / 30.0
        while (n < 16000) {
            for (i in 0 until 160) b.putFloat(4 * i, (3276.7 * sin(2 * PI * 1500 * (n + i) / 16000.0)).toFloat()) // 16-bit scale
            b.position(100) // wherever the buffer's position is, the sound starts at its beginning
            w.feedFloats(b, 160, 16000)
            n += 160
            if (n >= due) {
                looks += w.look()
                due += 16000 / 30.0
            }
        }
        assertEquals(2, looks.indexOf(true))
        assertTrue(looks.last())
        assertTrue("pitch ${w.hz}", abs(w.hz - 1500f) < 50f)
    }

    @Test
    fun `changing the source starts with a clean ear`() {
        val w = Whistle()
        assertTrue(play(w, 0.5, sound = tone(1500.0)).last())
        // the same ear now gets 16 kHz sound: what it held at 48 kHz must not count as a tone three times lower or higher
        val looks = play(w, 0.5, rate = 16000, sound = ::voice)
        assertFalse(looks.drop(6).any { it })
    }

    /**
     * Not part of the build's own tests: the bench's recordings through this ear, to compare with the web
     * page's birds.js on the same files. WHISTLE_WAVS = folders of 48 kHz mono 16-bit WAVs, separated by
     * ':'; WHISTLE_OUT = where to write the result.
     */
    @Test
    fun `the bench's recordings`() {
        val dirs = System.getenv("WHISTLE_WAVS").orEmpty().split(':').filter { it.isNotBlank() }
        assumeTrue(dirs.isNotEmpty())
        val out = StringBuilder()
        for (dir in dirs) {
            var files = 0
            var withStart = 0
            var total = 0
            var onLooks = 0
            var starts = 0
            for (f in File(dir).listFiles { x -> x.name.endsWith(".wav") }.orEmpty().sortedBy { it.name }) {
                val raw = f.readBytes()
                var o = 12
                while (o < raw.size - 8 && String(raw, o, 4, Charsets.ISO_8859_1) != "data") {
                    o += 8 + ByteBuffer.wrap(raw, o + 4, 4).order(ByteOrder.LITTLE_ENDIAN).int
                }
                val pcm = ByteBuffer.wrap(raw, o + 8, raw.size - o - 8).order(ByteOrder.LITTLE_ENDIAN).slice().order(ByteOrder.LITTLE_ENDIAN)
                val samples = pcm.remaining() / 2
                val w = Whistle()
                var fed = 0
                var i = 0
                var s = 0
                var was = false
                while (true) {
                    val upTo = (i * 1600L).toInt() + 1024 // check.js: the look at i sees the 1024 samples from i / 30 s on
                    if (upTo > samples) break
                    val part = pcm.duplicate().order(ByteOrder.LITTLE_ENDIAN)
                    part.position(fed * 2).limit(upTo * 2)
                    w.feed(part.slice().order(ByteOrder.LITTLE_ENDIAN), upTo - fed, 1, 48000)
                    fed = upTo
                    val on = w.look()
                    if (on) onLooks++
                    if (on && !was) s++
                    was = on
                    i++
                }
                files++
                total += i
                starts += s
                if (s > 0) withStart++
            }
            out.append("%-18s files %d  with a start %d  total %.1f s  on %.1f s  starts %d\n".format(File(dir).parentFile.name + "/" + File(dir).name, files, withStart, total / 30.0, onLooks / 30.0, starts))
        }
        System.getenv("WHISTLE_OUT")?.let { File(it).writeText(out.toString()) }
        print(out)
    }
}
