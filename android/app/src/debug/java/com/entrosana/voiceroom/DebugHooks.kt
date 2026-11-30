package com.entrosana.voiceroom

import android.content.Context
import android.media.AudioFormat
import android.os.SystemClock
import android.util.Log
import io.livekit.android.audio.AudioBufferCallback
import io.livekit.android.audio.AudioProcessorInterface
import io.livekit.android.room.Room
import io.livekit.android.room.track.AudioTrack
import io.livekit.android.room.track.LocalAudioTrack
import io.livekit.android.room.track.Track
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import livekit.org.webrtc.RTCStatsReport
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.pow
import kotlin.math.sin

/**
 * Debug builds only (src/release has empty stand-ins): test aids for e14's emulator bench.
 *  - fake voice: the emulator's microphone delivers only silence, so with this on the app sends
 *    a voice-like test sound (220 Hz buzz, syllables, 2.5 s talking / 1.5 s pause) instead.
 *    am start -n com.entrosana.voiceroom/.DebugJoinActivity --ez fake_voice true|false
 *  - stats: every 3 s in the room, what arrives from each person after decryption and decoding
 *    (WebRTC inbound-rtp: kbit/s, output level, energy, concealed share) and what goes out.
 *  - selfTest: the private-room key derivation against the server side's vectors, with timings.
 */
object DebugHooks {
    private const val TAG = "VoiceRoomDebug"

    private fun sp(ctx: Context) = ctx.getSharedPreferences("debug", Context.MODE_PRIVATE)

    fun setFakeVoice(ctx: Context, on: Boolean) = sp(ctx).edit().putBoolean("fakeVoice", on).apply()

    /** What the fake microphone plays (2.9, noise suppression tests): "voice" (as before), "noise" (pink
     *  noise, like a fan) or "mix" (the voice over that noise). Also turns the fake microphone on.
     *  am start -n com.entrosana.voiceroom/.DebugJoinActivity --es fake_sound noise|mix|voice */
    fun setFakeSound(ctx: Context, sound: String) = sp(ctx).edit().putBoolean("fakeVoice", true).putString("fakeSound", sound).apply()

    fun onMic(ctx: Context, track: LocalAudioTrack) {
        track.setAudioBufferCallback(fake(ctx) ?: return)
        Log.i(TAG, "fake voice on the microphone")
    }

    /** A private room's microphone goes through MicSeal (2.14), which takes the fake microphone as its
     *  source: there from the first buffer, so the bench's listener without the key would hear any sound
     *  that left unencrypted. (In other rooms onMic puts it on the track once that is published.) */
    fun micSource(ctx: Context): AudioBufferCallback? = fake(ctx)?.also { Log.i(TAG, "fake voice behind the microphone seal") }

    /** Bench control run: the seal lets everything through, as 2.13 did (the fake microphone stays on).
     *  am start -n com.entrosana.voiceroom/.DebugJoinActivity --ez no_seal true|false */
    fun setSealOff(ctx: Context, off: Boolean) = sp(ctx).edit().putBoolean("sealOff", off).apply()

    fun sealOff(ctx: Context): Boolean = sp(ctx).getBoolean("sealOff", false).also { if (it) Log.i(TAG, "microphone seal OFF (control run)") }

    /** Bench probe (2.14): called when the SDK reports the microphone published (its encryptor is attached
     *  by then), BEFORE the seal is told, so the seal is still closed while this reads how much the
     *  microphone's sender has sent so far. Behind the seal that must be 0; with the seal off (control) it is
     *  what went out before the encryptor was attached, plus what went out in the few ms the reading took.
     *  --ei seal_probe_ms N: wait N ms more before reading (the sender is live all that time: sealed, the
     *  count stays 0; unsealed, it grows by a packet every 20 ms). 0 is the default; -1 turns the probe off,
     *  so the seal opens as early as in a release build.
     *  What a sender sends before its encryptor is attached leaves unencrypted, to the media server at
     *  least: a listener only gets what the server forwards once it is subscribed, so it sees less. */
    suspend fun beforeUnseal(ctx: Context, track: LocalAudioTrack?) {
        val t0 = SystemClock.elapsedRealtime()
        val wait = sp(ctx).getInt("sealProbeMs", 0)
        if (wait < 0) return
        if (wait > 0) delay(wait.toLong())
        val out = runCatching { track?.getRTCStats() }.getOrNull()?.let { first(it, "outbound-rtp") }
        Log.i(
            TAG,
            "seal probe: the sender had sent %.0f packets, %.0f bytes, %d ms after the published report".format(
                out?.let { num(it, "packetsSent") } ?: 0.0, out?.let { num(it, "bytesSent") } ?: 0.0, SystemClock.elapsedRealtime() - t0,
            ),
        )
    }

    fun setSealProbe(ctx: Context, ms: Int) = sp(ctx).edit().putInt("sealProbeMs", ms).apply()

    /** Bench: asks the media server to do to this connection what it can do in real life (LiveKit's own
     *  test switch): full_reconnect = it tells the app to rebuild the connection from scratch while the old
     *  one still works, node_failure = its node is gone, migration, server_leave.
     *  am start -n com.entrosana.voiceroom/.DebugJoinActivity --es simulate full_reconnect */
    fun simulate(what: String) {
        val r = Voice.room
        val s = when (what) {
            "full_reconnect" -> Room.SimulateScenario.SERVER_LEAVE_FULL_RECONNECT
            "node_failure" -> Room.SimulateScenario.NODE_FAILURE
            "migration" -> Room.SimulateScenario.MIGRATION
            "server_leave" -> Room.SimulateScenario.SERVER_LEAVE
            else -> null
        }
        if (r == null || s == null) {
            Log.i(TAG, "simulate $what: " + if (r == null) "not in a room" else "unknown")
            return
        }
        Log.i(TAG, "simulate $what: asking the server")
        runCatching { r.sendSimulateScenario(s) }.onFailure { Log.w(TAG, "simulate $what failed", it) }
    }

    /** 2.15, the birds: a line whenever someone's whistle starts and ends, for the bench to count. */
    fun whistle(who: String, hz: Float, on: Boolean) {
        Log.i(TAG, if (on) "whistle from $who at ${hz.toInt()} Hz" else "whistle from $who over")
    }

    /** Bench switch for the probe around the playout limiter ([render]), read when a room is joined.
     *  am start -n com.entrosana.voiceroom/.DebugJoinActivity --ez render_probe true|false */
    fun setRenderProbe(ctx: Context, on: Boolean) = sp(ctx).edit().putBoolean("renderProbe", on).apply()

    /**
     * What goes to the loudspeaker: the playout limiter (PlayoutLimiter, 2.21), with the bench probe around it when
     * switched on. LiveKit's render pre-processor sees every 10 ms of the incoming, mixed sound just before WebRTC
     * writes it into Android's AudioTrack. The probe changes no sample; it logs
     *  - the wall-clock time of each click in what comes out (the first sample above 0.12 after 250 ms below 0.03, the
     *    web bench's rule; audio plan 2026-11-25), for the bench to set against the sender's clicks. From there to the
     *    loudspeaker is the AudioTrack's own latency (dumpsys media.audio_flinger);
     *  - once a second while there is sound: the peak going in, how many samples the volume's boost would have taken
     *    over full scale without the limiter (what 2.20's per-voice volume cut flat), and the peak coming out with the
     *    samples above the limiter's ceiling (none expected).
     */
    fun render(ctx: Context, limiter: PlayoutLimiter): AudioProcessorInterface {
        if (!sp(ctx).getBoolean("renderProbe", false)) return limiter
        Log.i(TAG, "render probe on")
        return object : AudioProcessorInterface {
            private var rate = 48000
            private var quiet = 1e9
            private var frames = 0
            private var inPeak = 0f
            private var outPeak = 0f
            private var wouldClip = 0
            private var overCeiling = 0

            override fun isEnabled() = true

            override fun getName() = "probe+limiter"

            override fun initializeAudioProcessing(sampleRateHz: Int, numChannels: Int) {
                rate = sampleRateHz
                limiter.initializeAudioProcessing(sampleRateHz, numChannels)
            }

            override fun resetAudioProcessing(newRate: Int) {
                rate = newRate
                limiter.resetAudioProcessing(newRate)
            }

            override fun processAudio(numBands: Int, numFrames: Int, buffer: ByteBuffer) {
                val f = buffer.duplicate().order(ByteOrder.nativeOrder()).also { it.clear() }.asFloatBuffer()
                val n = minOf(numFrames, f.remaining())
                val boost = limiter.boost
                for (i in 0 until n) {
                    val v = abs(f.get(i))
                    if (v > inPeak) inPeak = v
                    if (v * boost > 32767f) wouldClip++
                }
                limiter.processAudio(numBands, numFrames, buffer)
                val now = System.currentTimeMillis()
                var at = -1
                var pk = 0f
                for (i in 0 until n) {
                    val a = abs(f.get(i))
                    if (a > PlayoutLimiter.CEILING) overCeiling++
                    if (a > outPeak) outPeak = a
                    val v = a / 32768f
                    if (v > 0.12f && at < 0) at = i
                    if (v > pk) pk = v
                }
                if (at >= 0 && quiet > 0.25) {
                    Log.i(TAG, "render onset %.1f".format(now + at * 1000.0 / rate))
                    quiet = 0.0
                } else if (pk < 0.03f) {
                    quiet += numFrames.toDouble() / rate
                } else {
                    quiet = 0.0
                }
                frames += numFrames
                if (frames >= rate) {
                    if (inPeak > 33f) {   // above -60 dBFS: there was sound
                        Log.i(TAG, "render level: boost x%.2f, in peak %.2f dBFS, %d samples over full scale without the limiter; out peak %.2f dBFS, %d over the ceiling"
                            .format(boost, db(inPeak), wouldClip, db(outPeak), overCeiling))
                    }
                    frames = 0; inPeak = 0f; outPeak = 0f; wouldClip = 0; overCeiling = 0
                }
            }

            private fun db(v: Float) = 20 * log10(maxOf(v, 1e-3f) / 32768f)
        }
    }

    private fun fake(ctx: Context): AudioBufferCallback? {
        if (!sp(ctx).getBoolean("fakeVoice", false)) return null
        val sound = sp(ctx).getString("fakeSound", null) ?: "voice"
        // "file": real speech for the noise suppression test, 48 kHz 16-bit mono little-endian, pushed by
        // test/ns.sh to the app's own folder (/sdcard/Android/data/com.entrosana.voiceroom/files/fake.pcm)
        val pcm = if (sound == "file") runCatching {
            val b = java.io.File(ctx.getExternalFilesDir(null), "fake.pcm").readBytes()
            ShortArray(b.size / 2) { ((b[2 * it].toInt() and 0xff) or (b[2 * it + 1].toInt() shl 8)).toShort() }
        }.getOrNull() else null
        return FakeVoice(sound, pcm)
    }

    /** Bench: keeps the app's main thread busy for [ms] out of every [ms] + 100 ms, like a slow phone in a
     *  heavy moment, until the app is stopped (0 = off). The LiveKit SDK attaches the frame encryptor on the
     *  thread that published the microphone, so this shows what a busy main thread does to that.
     *  am start -n com.entrosana.voiceroom/.DebugJoinActivity --ei jank_ms 300 */
    @Volatile
    private var jankMs = 0

    fun setJank(ms: Int) {
        val was = jankMs
        jankMs = ms
        Log.i(TAG, "main thread kept busy: $ms ms of every ${ms + 100}")
        if (ms <= 0 || was > 0) return
        val h = android.os.Handler(android.os.Looper.getMainLooper())
        h.post(object : Runnable {
            override fun run() {
                val now = jankMs
                if (now <= 0) return
                SystemClock.sleep(now.toLong())
                h.postDelayed(this, 100)
            }
        })
    }

    fun stats(scope: CoroutineScope, room: Room): Job = scope.launch {
        val last = HashMap<String, DoubleArray>()
        while (isActive) {
            delay(3000)
            for (p in room.remoteParticipants.values) {
                val id = p.identity?.value ?: continue
                val t = p.getTrackPublication(Track.Source.MICROPHONE)?.track as? AudioTrack ?: continue
                val rep = runCatching { t.getRTCStats() }.getOrNull() ?: continue
                val s = first(rep, "inbound-rtp") ?: continue
                val now = doubleArrayOf(
                    num(s, "bytesReceived"), num(s, "totalAudioEnergy"), num(s, "concealedSamples"),
                    num(s, "totalSamplesReceived"), SystemClock.elapsedRealtime() / 1000.0,
                )
                val was = last.put(id, now) ?: continue
                val secs = (now[4] - was[4]).coerceAtLeast(0.001)
                val samples = (now[3] - was[3]).coerceAtLeast(1.0)
                Log.i(
                    TAG,
                    "in %s: %.1f kbit/s, level %.3f, energy +%.4f, concealed %.0f%%".format(
                        id, (now[0] - was[0]) * 8 / secs / 1000, num(s, "audioLevel"), now[1] - was[1],
                        100 * (now[2] - was[2]) / samples,
                    ),
                )
            }
            val mine = room.localParticipant.getTrackPublication(Track.Source.MICROPHONE)?.track as? AudioTrack ?: continue
            val rep = runCatching { mine.getRTCStats() }.getOrNull() ?: continue
            val out = first(rep, "outbound-rtp") ?: continue
            val src = first(rep, "media-source")
            val now = doubleArrayOf(num(out, "bytesSent"), SystemClock.elapsedRealtime() / 1000.0, num(out, "headerBytesSent"), num(out, "packetsSent"))
            val was = last.put("\u0000me", now) ?: continue
            val secs = (now[1] - was[1]).coerceAtLeast(0.001)
            // audio plan 2026-11-25: with RTP headers and packets per second too, for DTX on and off
            Log.i(
                TAG,
                "out: %.1f kbit/s (%.1f with RTP headers, %.1f packets/s), microphone level %.3f".format(
                    (now[0] - was[0]) * 8 / secs / 1000, (now[0] - was[0] + now[2] - was[2]) * 8 / secs / 1000, (now[3] - was[3]) / secs,
                    src?.let { num(it, "audioLevel") } ?: -1.0,
                ),
            )
        }
    }

    private fun first(rep: RTCStatsReport, type: String) = rep.statsMap.values.firstOrNull { it.type == type }?.members

    private fun num(m: Map<String, Any>, k: String): Double = (m[k] as? Number)?.toDouble() ?: 0.0

    /** The vectors join.php's side published, and how long 310000 rounds take here. */
    fun selfTest() {
        val cases = listOf(
            arrayOf("Anna secret ü 🔒", "AAAAAAAAAAAAAAAAAAAAAA", "310000", "LJWqhTl1mExJbpczg9kH2-dw5TWISOppa9PpMCIqX4c", "zYy6Aa_Ko926VwCVg4CYfSWzQjF9cfHSZAuNHisljic"),
            arrayOf("x", "abcdefghijklmnopqrstuv", "100000", "njyx_CZ0K59N7EjjxMZTPJef4be20JuU5uDmI5BmoHs", "_eJbr5OdSH-oJcvmQsXZTq3rKP9Ek5mBJePzPUJlV5E"),
        )
        for (run in 1..3) {
            for (c in cases) {
                val t0 = SystemClock.elapsedRealtimeNanos()
                val k = PrivateKey.derive(c[0], c[1], c[2].toInt())
                val ms = (SystemClock.elapsedRealtimeNanos() - t0) / 1_000_000
                val ok = k.auth == c[3] && k.key == c[4]
                Log.i(TAG, "selftest run $run: iter ${c[2]} ${if (ok) "OK" else "MISMATCH auth=${k.auth} key=${k.key}"} in $ms ms")
            }
        }
    }

    /** Replaces the captured microphone samples with a voice-like test sound. */
    private class FakeVoice(private val sound: String, private val pcm: ShortArray? = null) : AudioBufferCallback {
        private val rnd = java.util.Random(7)
        private var p0 = 0.0
        private var p1 = 0.0
        private var p2 = 0.0

        /** Pink noise (Paul Kellet's filter on white noise), about -26 dBFS: a fan or a busy street. */
        private fun pink(): Double {
            val w = rnd.nextGaussian() * 0.1
            p0 = 0.99765 * p0 + w * 0.0990460
            p1 = 0.96300 * p1 + w * 0.2965164
            p2 = 0.57000 * p2 + w * 1.0526913
            return (p0 + p1 + p2 + w * 0.1848) * 0.17   // ≈ -26 dBFS, as the web bench's noise.wav
        }

        private fun mixed(t: Double): Double = when (sound) {
            "file" -> pcm?.takeIf { it.isNotEmpty() }?.let { it[((t * 48000).toLong() % it.size).toInt()] / 32768.0 } ?: 0.0
            "noise" -> pink()
            "mix" -> sample(t) + 0.5 * pink()
            else -> sample(t)
        }

        private var n = 0L

        override fun onBuffer(
            buffer: ByteBuffer, audioFormat: Int, channelCount: Int, sampleRate: Int, bytesRead: Int, captureTimeNs: Long,
        ): Long {
            if (audioFormat != AudioFormat.ENCODING_PCM_16BIT || channelCount < 1 || sampleRate <= 0) return captureTimeNs
            val b = buffer.duplicate().order(ByteOrder.LITTLE_ENDIAN)
            val frames = bytesRead / 2 / channelCount
            for (i in 0 until frames) {
                val v = mixed((n + i).toDouble() / sampleRate)
                val s = (v * 32767).toInt().coerceIn(-32768, 32767).toShort()
                for (c in 0 until channelCount) b.putShort((i * channelCount + c) * 2, s)
            }
            n += frames
            return captureTimeNs
        }

        private fun sample(t: Double): Double {
            if (t % 4.0 >= 2.5) return 0.0
            val syl = 0.55 + 0.45 * sin(2 * PI * 4.2 * t).pow(2)
            val f0 = 220 + 25 * sin(2 * PI * 0.7 * t)
            var v = 0.0
            for (k in 1..11) v += sin(2 * PI * f0 * k * t) / k
            return 0.3 * syl * v * 0.6
        }
    }
}
