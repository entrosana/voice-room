package com.entrosana.voiceroom

import android.media.AudioFormat
import io.livekit.android.audio.AudioBufferCallback
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/**
 * A private room's microphone seal: sound passes only while the publication in the room is the confirmed
 * one; a recording that starts while sealed waits, one already running does not; what was recorded while
 * waiting is dropped. Each test thread stands for one recording thread of WebRTC's.
 */
class MicSealTest {
    private val pcm16 = AudioFormat.ENCODING_PCM_16BIT
    private val logged = ArrayList<String>()

    /** A recorded buffer: every byte 0x11, so silence (all 0) is told apart from sound that passed. */
    private fun recorded(): ByteBuffer = ByteBuffer.allocateDirect(960).also { b -> repeat(960) { b.put(it, 0x11) } }

    private fun all(b: ByteBuffer, v: Int) = (0 until b.capacity()).all { b.get(it) == v.toByte() }

    /** One buffer as WebRTC hands it over: 960 bytes, 10 ms of 48 kHz mono 16-bit. */
    private fun MicSeal.feed(b: ByteBuffer, format: Int = pcm16, channels: Int = 1) = onBuffer(b, format, channels, 48000, b.capacity(), 777L)

    private fun MicSeal.passes() = recorded().let { feed(it); all(it, 0x11) }

    /** A seal on a clock the test moves; holdMs 0, so a waiting buffer comes back at once. */
    private fun seal(clock: AtomicLong, room: () -> Any?) =
        MicSeal(holdMs = 0, clock = { clock.get() }, log = { logged.add(it) }).also { it.current = room }

    private fun realTime(holdMs: Long, room: () -> Any?) =
        MicSeal(holdMs = holdMs, clock = { System.nanoTime() / 1_000_000 }, log = { synchronized(logged) { logged.add(it) } }).also { it.current = room }

    /** WebRTC starts a new thread whenever recording starts. */
    private fun <T> newRecording(block: () -> T): T {
        val out = AtomicReference<Result<T>>()
        Thread { out.set(runCatching(block)) }.apply { start(); join(20_000) }
        return out.get().getOrThrow()
    }

    private fun millis(block: () -> Unit): Long {
        val t0 = System.nanoTime()
        block()
        return (System.nanoTime() - t0) / 1_000_000
    }

    @Test
    fun sealedBeforeAnythingIsConfirmed() {
        val pub = Any()
        val s = seal(AtomicLong(1000)) { pub }
        val b = recorded()
        assertEquals(0L, s.feed(b))
        assertTrue("silence", all(b, 0))
        assertEquals("position untouched", 0, b.position())
    }

    @Test
    fun sealedBeforeTheRoomIsSet() {
        val s = MicSeal(holdMs = 0, clock = { 5L }, log = {})
        s.confirm(Any())
        assertFalse(s.passes())
    }

    @Test
    fun passesOnceTheCurrentPublicationIsConfirmed() {
        val pub = Any()
        val s = seal(AtomicLong(1000)) { pub }
        s.confirm(pub)
        val b = recorded()
        assertEquals("capture time handed on", 777L, s.feed(b))
        assertTrue("sound untouched", all(b, 0x11))
        assertTrue(s.isConfirmed(pub))
        assertFalse(s.isConfirmed(Any()))
        assertFalse(s.isConfirmed(null))
        assertTrue("never seen closed: nothing to report", logged.isEmpty())
    }

    @Test
    fun sealedWhileThereIsNoPublication() {
        val clock = AtomicLong(1000)
        val pub = Any()
        var inRoom: Any? = pub
        val s = seal(clock) { inRoom }
        s.confirm(pub)
        assertTrue(s.passes())
        inRoom = null // unpublished, or a full reconnect cleared it
        clock.addAndGet(10)
        assertFalse(s.passes())
    }

    @Test
    fun aNewPublicationIsSealedUntilItIsConfirmedItself() {
        val clock = AtomicLong(1000)
        val first = Any()
        val second = Any()
        var inRoom: Any? = first
        val s = seal(clock) { inRoom }
        s.confirm(first)
        assertTrue(s.passes())
        inRoom = second // published again: a new sender, no encryptor yet
        clock.addAndGet(10)
        assertFalse(s.passes())
        s.confirm(first) // a report for the old one opens nothing
        clock.addAndGet(10)
        assertFalse(s.passes())
        s.confirm(second)
        clock.addAndGet(10)
        assertTrue("this recording never waited, so nothing of it is from before", s.passes())
        assertEquals(listOf("microphone sealed for 20 ms until its encryption was on"), logged)
    }

    @Test
    fun aRecordingThatStartsSealedWaitsUntilConfirmed() {
        val pub = Any()
        val s = realTime(10_000) { pub }
        Thread { Thread.sleep(80); s.confirm(pub) }.start()
        val b = recorded()
        val ms = millis { assertEquals(0L, s.feed(b)) }
        assertTrue("waited $ms ms", ms in 60..3000)
        assertTrue("the buffer it waited with is not sent", all(b, 0))
        // about 80 ms were recorded meanwhile: dropped, then sound passes
        var silent = 0
        while (silent < 60 && !s.passes()) silent++
        assertTrue("dropped $silent buffers after opening", silent in 6..40)
        assertTrue(s.passes())
    }

    @Test
    fun aWaitingBufferComesBackAfterTheHoldTime() {
        val pub = Any()
        val s = realTime(60) { pub }
        val b = recorded()
        val ms = millis { s.feed(b) }
        assertTrue("held $ms ms", ms in 50..2000)
        assertTrue(all(b, 0))
    }

    @Test
    fun retiredMeansSilenceWithoutWaiting() {
        val pub = Any()
        val s = realTime(10_000) { pub }
        s.confirm(pub)
        assertTrue(s.passes()) // it has handed on sound
        assertEquals(0L, s.retiredFor())
        s.retire() // the app is about to unpublish it
        assertTrue("came back at once", millis { assertFalse(s.passes()) } < 1000)
        s.resume() // the connection is back with the same publication
        assertTrue("nothing waited, nothing dropped", s.passes())
        assertEquals(0L, s.retiredFor())
    }

    @Test
    fun aConfirmedPublicationEndsTheRetirement() {
        val clock = AtomicLong(1000)
        val first = Any()
        val second = Any()
        var inRoom: Any? = first
        val s = seal(clock) { inRoom }
        s.confirm(first)
        assertTrue(s.passes())
        s.retire()
        clock.addAndGet(500)
        assertEquals(500L, s.retiredFor())
        assertFalse(s.passes())
        s.confirm(first) // a report for the one that was retired would open it again
        assertTrue(s.passes())
        s.retire()
        inRoom = second
        assertFalse(s.passes())
        s.confirm(second)
        assertTrue(s.passes())
        assertEquals(0L, s.retiredFor())
    }

    @Test
    fun unpublishedAfterTheSilenceHasDrainedIsNotKeptWaiting() {
        val pub = Any()
        var inRoom: Any? = pub
        val s = realTime(10_000) { inRoom }
        s.confirm(pub)
        assertTrue(s.passes())
        s.retire()
        assertFalse(s.passes()) // silence from here
        Thread.sleep(130) // the app waits before it unpublishes
        assertFalse(s.passes())
        inRoom = null // unpublished: WebRTC is about to stop this thread
        val b = recorded()
        assertTrue("came back at once", millis { s.feed(b) } < 1000)
        assertTrue(all(b, 0))
    }

    @Test
    fun aPublicationThatVanishesWithoutWarningKeepsTheRecordingWaitingOnce() {
        val pub = Any()
        var inRoom: Any? = pub
        val s = realTime(150) { inRoom }
        s.confirm(pub)
        assertTrue(s.passes())
        inRoom = null // the SDK is rebuilding the connection
        val first = millis { assertFalse(s.passes()) }
        assertTrue("waited $first ms", first in 130..2000)
        val second = millis { assertFalse(s.passes()) }
        assertTrue("not a second time ($second ms)", second < 100)
    }

    @Test
    fun vanishingRightAfterRetiringStillWaitsOnce() {
        val pub = Any()
        var inRoom: Any? = pub
        val s = realTime(150) { inRoom }
        s.confirm(pub)
        assertTrue(s.passes())
        s.retire() // "reconnecting" and the vanishing publication came together
        inRoom = null
        val first = millis { assertFalse(s.passes()) }
        assertTrue("waited $first ms", first in 130..2000)
        assertTrue(millis { assertFalse(s.passes()) } < 100)
    }

    @Test
    fun theNextRecordingStartsSealedAndWaits() {
        val first = Any()
        val second = Any()
        var inRoom: Any? = first
        val s = realTime(10_000) { inRoom }
        s.confirm(first)
        assertTrue(s.passes())
        inRoom = second // noise suppression changed: published again
        assertTrue("the old recording is not kept", millis { assertFalse(s.passes()) } < 1000)
        newRecording {
            Thread { Thread.sleep(80); s.confirm(second) }.start()
            val ms = millis { assertFalse(s.passes()) }
            assertTrue("the new recording waited $ms ms", ms in 60..3000)
            var silent = 0
            while (silent < 60 && !s.passes()) silent++
            assertTrue("dropped $silent buffers after opening", silent in 6..40)
            assertTrue(s.passes())
        }
    }

    @Test
    fun aRecordingThatStartsOpenPassesAtOnce() {
        val first = Any()
        val second = Any()
        var inRoom: Any? = first
        val clock = AtomicLong(1000)
        val s = seal(clock) { inRoom }
        s.confirm(first)
        assertTrue(s.passes())
        inRoom = second
        clock.addAndGet(10)
        assertFalse(s.passes())
        clock.addAndGet(500)
        s.confirm(second) // the encryptor was there before the new recording's first buffer
        assertTrue(newRecording { s.passes() })
        assertEquals(listOf("microphone sealed for 500 ms until its encryption was on"), logged)
    }

    @Test
    fun asMuchAsItWaitedForIsDroppedAfterOpening() {
        val clock = AtomicLong(1000)
        val pub = Any()
        val s = seal(clock) { pub }
        assertFalse(s.passes()) // waiting from here
        clock.addAndGet(300)
        assertFalse(s.passes()) // still sealed; this one comes back as it opens
        s.confirm(pub)
        clock.addAndGet(1)
        // Android queued 301 ms meanwhile: 31 buffers of 10 ms, however fast or slowly they arrive
        repeat(31) {
            clock.addAndGet(if (it % 2 == 0) 0 else 9)
            assertFalse("buffer $it after opening", s.passes())
        }
        assertTrue(s.passes())
        assertTrue(s.passes())
        assertEquals(
            listOf("microphone sealed for 301 ms until its encryption was on; the recording waited 301 ms, and the next 301 ms recorded are dropped too"),
            logged,
        )
    }

    @Test
    fun neverMoreThan400msDroppedAfterOpening() {
        val clock = AtomicLong(1000)
        val pub = Any()
        val s = seal(clock) { pub }
        assertFalse(s.passes())
        clock.addAndGet(60_000) // a publish that took very long
        s.confirm(pub)
        var silent = 0
        repeat(100) { if (!s.passes()) silent++ }
        assertEquals(40, silent)
        assertTrue(logged[0], logged[0].endsWith("the next 400 ms recorded are dropped too"))
    }

    @Test
    fun droppedByLengthNotByCount() {
        val clock = AtomicLong(1000)
        val pub = Any()
        val s = seal(clock) { pub }
        assertFalse(s.passes())
        clock.addAndGet(100)
        s.confirm(pub)
        // stereo: the same 960 bytes are 5 ms, so 100 ms are 20 buffers
        var silent = 0
        repeat(50) {
            val b = recorded()
            s.feed(b, channels = 2)
            if (all(b, 0)) silent++
        }
        assertEquals(20, silent)
    }

    @Test
    fun sealedAgainWhileDroppingStartsOver() {
        val clock = AtomicLong(1000)
        val first = Any()
        val second = Any()
        var inRoom: Any? = first
        val s = seal(clock) { inRoom }
        assertFalse(s.passes())
        clock.addAndGet(200)
        s.confirm(first)
        assertFalse(s.passes()) // dropping (200 ms to go)
        inRoom = second // published again meanwhile
        clock.addAndGet(10)
        assertFalse(s.passes())
        s.confirm(second)
        clock.addAndGet(30)
        // waited 30 ms this time, not the 200 ms left over from before
        assertFalse(s.passes())
        assertFalse(s.passes())
        assertFalse(s.passes())
        assertTrue(s.passes())
    }

    @Test
    fun closingEndsTheWaitAndNothingPassesAfterwards() {
        val pub = Any()
        val s = realTime(10_000) { pub }
        Thread { Thread.sleep(80); s.close() }.start()
        assertTrue(millis { s.feed(recorded()) } < 3000)
        s.confirm(pub) // even a confirmed publication: the room is being left
        val b = recorded()
        assertTrue("no waiting once closed", millis { s.feed(b) } < 1000)
        assertTrue(all(b, 0))
    }

    @Test
    fun theFakeMicrophoneFillsOnlyBuffersThatPass() {
        val clock = AtomicLong(1000)
        val pub = Any()
        val s = seal(clock) { pub }
        var calls = 0
        s.source = object : AudioBufferCallback {
            override fun onBuffer(buffer: ByteBuffer, audioFormat: Int, channelCount: Int, sampleRate: Int, bytesRead: Int, captureTimeNs: Long): Long {
                calls++
                repeat(buffer.capacity()) { buffer.put(it, 0x22) }
                return 4242L
            }
        }
        val a = recorded()
        s.feed(a)
        assertTrue(all(a, 0))
        assertEquals(0, calls)
        s.confirm(pub)
        clock.addAndGet(10)
        val dropped = recorded() // waited 10 ms: one more buffer is from before
        assertEquals(0L, s.feed(dropped))
        assertTrue(all(dropped, 0))
        assertEquals(0, calls)
        val b = recorded()
        assertEquals(4242L, s.feed(b))
        assertTrue(all(b, 0x22))
        assertEquals(1, calls)
    }

    @Test
    fun eightBitSilenceIsTheMiddle() {
        val s = seal(AtomicLong(1000)) { null }
        val b = recorded()
        s.feed(b, AudioFormat.ENCODING_PCM_8BIT)
        assertTrue(all(b, 0x80))
    }

    @Test
    fun theControlRunLetsEverythingThrough() {
        val s = MicSeal(passAll = true, holdMs = 10_000, clock = { 0L }, log = {})
        val b = recorded()
        assertEquals(777L, s.feed(b))
        assertTrue(all(b, 0x11))
    }
}
