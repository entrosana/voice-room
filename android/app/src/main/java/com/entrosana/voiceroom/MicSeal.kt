package com.entrosana.voiceroom

import android.media.AudioFormat
import android.os.SystemClock
import android.util.Log
import io.livekit.android.audio.AudioBufferCallback
import livekit.org.webrtc.audio.JavaAudioDeviceModule
import java.nio.ByteBuffer

/**
 * A private room's microphone seal (2.14): nothing the microphone picks up leaves this phone unencrypted.
 * livekit-android 2.28.1 leaves two gaps (2.30.0 has the same code, so updating it changes nothing):
 *
 * At the start. It publishes a microphone and negotiates its sender at the same time, and attaches the
 * frame encryptor only once the server's answer to the publish request is in
 * (LocalParticipant.publishTrackImpl, then Room.onTrackPublished). When the sender was up first, the
 * first frames went out unencrypted. On e14's bench (2026-11-18) the sender had sent something before
 * its encryptor at 9 of 20 publications on joining, and at each of 4 noise suppression changes, there
 * about 0.24 s; a listener without the key got up to 0.4 s of it, and the web page showed "can't be
 * decrypted".
 *
 * At the end. When a microphone is unpublished while the room stays (a noise suppression change, a
 * connection rebuilt from scratch), it switches the encryptor off first (E2EEManager.removePublishedTrack)
 * while the sender still runs until the connection is renegotiated. A switched-off encryptor does not
 * drop frames, it hands them on as they are (WebRTC's frame_crypto_transformer.cc, encryptFrame). So the
 * last frames left unencrypted: 20 to 60 ms at each of 4 noise suppression changes on the bench
 * (2026-11-18), sound a listener without the key could decode.
 *
 * How. The seal is the audio module's buffer callback: it sits where WebRTC reads the microphone, on
 * its recording thread, before any of it reaches the encoder. Sound passes only while the microphone
 * publication that is in the room right now is the one VoiceService confirmed (it confirms one when
 * the SDK reports it published, which the SDK does after attaching the encryptor) and VoiceService has
 * not retired it. Otherwise only silence is handed on. On top of that:
 *
 *  - A recording that STARTS while sealed is kept waiting here. That is a microphone being published
 *    (WebRTC starts a new recording thread for each): waiting means WebRTC gets no sound at all and
 *    sends nothing, not even silence, until the encryptor is there. Every [holdMs] it hands on one
 *    buffer of silence all the same, so the thread can still be stopped (WebRTC waits 2 s for that, on
 *    the thread that also handles the voices coming in). What the microphone recorded while its
 *    thread waited is dropped, not sent late: Android queues it meanwhile, so after opening as much
 *    as the thread waited for is dropped too (at most [DROP_MAX_MS]; Android's queue is shorter).
 *
 *  - Before VoiceService unpublishes a microphone it retires the seal ([retire]), waits until the last
 *    sound has left, encrypted (its encryptor is still on), and stops the sender; only then the
 *    unpublish (VoiceService.unpublishMic). The recording runs on with silence and is never kept
 *    waiting: WebRTC is about to stop it.
 *
 *  - When the publication vanishes without that (the SDK rebuilding the connection by itself, with no
 *    time to prepare), the last piece of sound may still sit in the encoder waiting for the next buffer
 *    to fill its frame. So the recording is kept waiting once, for [holdMs]: the SDK takes the old
 *    connection down meanwhile and that piece is never sent. A frame already on its way at that very
 *    moment can still leave unencrypted; that one this app cannot stop.
 *
 * Whoever changes the SDK version: run the bench's listener without the key again
 * (backups/voice-room/e2ee-cross-test-20261118), it is what shows whether all this still holds.
 */
internal class MicSeal(
    /** Debug builds, the bench's control run: let everything through, as 2.13 did. */
    private val passAll: Boolean = false,
    private val holdMs: Long = 300,
    private val clock: () -> Long = { SystemClock.elapsedRealtime() },
    private val log: (String) -> Unit = { Log.i("VoiceRoom", it) },
) : JavaAudioDeviceModule.AudioBufferCallback {

    private companion object {
        const val DROP_MAX_MS = 400L // after opening: never more than this dropped (WebRTC asks Android for a queue of two "minimum buffers", 80 to 320 ms)
        const val DRAINED_MS = 100L // this long on silence, and none of the sound before is left in the encoder
    }

    /** The bench's control run: no seal at all. */
    val off: Boolean get() = passAll

    /** The microphone publication in the room right now, or null. Set once the room exists; sealed before. */
    @Volatile
    var current: (() -> Any?)? = null

    /** Debug builds: the fake microphone, which fills in the samples that pass. */
    @Volatile
    var source: AudioBufferCallback? = null

    @Volatile
    private var confirmed: Any? = null

    @Volatile
    private var retired = false

    @Volatile
    private var retiredAt = 0L

    @Volatile
    private var closed = false
    private val lock = Object()

    // The recording thread's own. WebRTC makes a new thread whenever recording starts, one after the
    // other, never two at once; volatile so the next one sees what the last one left.
    @Volatile private var thread: Thread? = null
    @Volatile private var passed = false // this thread has handed on sound: it was recording before the seal closed
    @Volatile private var waitingSince = 0L // this thread is, or was, kept waiting since
    @Volatile private var sealedSince = 0L // the seal was first seen closed at
    @Volatile private var dropMs = 0L // after opening: this much more is from before
    @Volatile private var silentSince = 0L // only silence handed on since
    @Volatile private var keptOnce = false // kept waiting once already for a publication that vanished
    @Volatile private var quiet = ByteArray(0)

    /** The SDK reported this publication published: its encryptor is attached. */
    fun confirm(publication: Any) {
        confirmed = publication
        retired = false
        synchronized(lock) { lock.notifyAll() }
    }

    /** The microphone is about to be unpublished, or the connection is being rebuilt: only silence from
     *  now on, until a publication is confirmed or [resume]. */
    fun retire() {
        if (retired) return
        retiredAt = clock()
        retired = true
    }

    /** The connection is back with the publication it had. */
    fun resume() {
        if (retired) log("microphone on silence for ${clock() - retiredAt} ms while the connection was rebuilt")
        retired = false
        synchronized(lock) { lock.notifyAll() }
    }

    /** How long the seal has been retired, 0 if it is not. */
    fun retiredFor(): Long = if (retired) clock() - retiredAt else 0L

    fun isConfirmed(publication: Any?) = publication != null && confirmed === publication

    /** Leaving the room: nothing passes any more, and the recording thread is not kept waiting. */
    fun close() {
        closed = true
        synchronized(lock) { lock.notifyAll() }
    }

    private fun open(): Boolean {
        if (closed || retired) return false
        val c = confirmed ?: return false
        return current?.invoke() === c
    }

    override fun onBuffer(
        buffer: ByteBuffer, audioFormat: Int, channelCount: Int, sampleRate: Int, bytesRead: Int, captureTimeNs: Long,
    ): Long {
        if (passAll) return pass(buffer, audioFormat, channelCount, sampleRate, bytesRead, captureTimeNs)
        val me = Thread.currentThread()
        if (me !== thread) { // a new recording
            thread = me
            passed = false
            waitingSince = 0L
            dropMs = 0L
            silentSince = 0L
            keptOnce = false
        }
        val now = clock()
        if (!open()) {
            if (sealedSince == 0L) sealedSince = now
            dropMs = 0L
            val wait = when {
                closed -> false
                // this recording started while sealed: a microphone is being published. Wait for its encryptor.
                !passed -> true
                // its publication is still in the room (retired) or was replaced: silence, and the sound before it drains
                current?.invoke() != null -> false
                // its publication is gone. Long enough on silence: nothing of the sound is left, WebRTC stops this thread next
                silentSince != 0L && now - silentSince >= DRAINED_MS -> false
                // gone without warning: wait once, so the piece of sound still in the encoder is not pushed out
                else -> !keptOnce.also { keptOnce = true }
            }
            if (wait) {
                if (waitingSince == 0L) waitingSince = now
                synchronized(lock) {
                    val until = now + holdMs
                    while (!closed && !open()) {
                        val left = until - clock()
                        if (left <= 0) break
                        try {
                            lock.wait(left)
                        } catch (e: InterruptedException) {
                            Thread.currentThread().interrupt()
                            break
                        }
                    }
                }
            }
            if (silentSince == 0L) silentSince = clock()
            return silence(buffer, audioFormat)
        }
        silentSince = 0L
        keptOnce = false
        if (sealedSince != 0L || waitingSince != 0L) {
            // Just opened. Android queued what the microphone recorded while this thread waited: as much
            // as it waited for is from before the encryption was on, and goes the same way.
            val waited = if (waitingSince != 0L) now - waitingSince else 0L
            dropMs = waited.coerceIn(0L, DROP_MAX_MS)
            log(
                "microphone sealed" + (if (sealedSince != 0L) " for ${now - sealedSince} ms" else "") + " until its encryption was on" +
                    if (waited > 0L) "; the recording waited $waited ms, and the next $dropMs ms recorded are dropped too" else "",
            )
            sealedSince = 0L
            waitingSince = 0L
        }
        if (dropMs > 0L) {
            dropMs -= millis(audioFormat, channelCount, sampleRate, bytesRead)
            return silence(buffer, audioFormat)
        }
        passed = true
        return pass(buffer, audioFormat, channelCount, sampleRate, bytesRead, captureTimeNs)
    }

    /** How long one buffer is: 10 ms from WebRTC, worked out from its size all the same. */
    private fun millis(audioFormat: Int, channelCount: Int, sampleRate: Int, bytes: Int): Long {
        val sample = when (audioFormat) {
            AudioFormat.ENCODING_PCM_8BIT -> 1
            AudioFormat.ENCODING_PCM_FLOAT -> 4
            else -> 2
        }
        val perSecond = sample.toLong() * channelCount * sampleRate
        return if (perSecond > 0 && bytes > 0) (bytes * 1000L / perSecond).coerceAtLeast(1L) else 10L
    }

    private fun pass(
        buffer: ByteBuffer, audioFormat: Int, channelCount: Int, sampleRate: Int, bytesRead: Int, captureTimeNs: Long,
    ): Long = source?.onBuffer(buffer, audioFormat, channelCount, sampleRate, bytesRead, captureTimeNs) ?: captureTimeNs

    /** The whole buffer to digital silence, its position untouched. Returns 0: no capture time for it. */
    private fun silence(buffer: ByteBuffer, audioFormat: Int): Long {
        val d = buffer.duplicate()
        d.clear()
        val n = d.capacity()
        if (quiet.size != n) {
            quiet = ByteArray(n)
            if (audioFormat == AudioFormat.ENCODING_PCM_8BIT) quiet.fill(0x80.toByte()) // unsigned: silence is the middle
        }
        d.put(quiet, 0, n)
        return 0L
    }
}
