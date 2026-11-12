package com.entrosana.voiceroom

import android.content.Context
import android.media.AudioFormat
import android.os.SystemClock
import android.util.Log
import io.livekit.android.audio.AudioBufferCallback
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

    fun onMic(ctx: Context, track: LocalAudioTrack) {
        if (!sp(ctx).getBoolean("fakeVoice", false)) return
        track.setAudioBufferCallback(FakeVoice())
        Log.i(TAG, "fake voice on the microphone")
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
            val now = doubleArrayOf(num(out, "bytesSent"), SystemClock.elapsedRealtime() / 1000.0)
            val was = last.put("\u0000me", now) ?: continue
            Log.i(
                TAG,
                "out: %.1f kbit/s, microphone level %.3f".format(
                    (now[0] - was[0]) * 8 / (now[1] - was[1]).coerceAtLeast(0.001) / 1000, src?.let { num(it, "audioLevel") } ?: -1.0,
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
    private class FakeVoice : AudioBufferCallback {
        private var n = 0L

        override fun onBuffer(
            buffer: ByteBuffer, audioFormat: Int, channelCount: Int, sampleRate: Int, bytesRead: Int, captureTimeNs: Long,
        ): Long {
            if (audioFormat != AudioFormat.ENCODING_PCM_16BIT || channelCount < 1 || sampleRate <= 0) return captureTimeNs
            val b = buffer.duplicate().order(ByteOrder.LITTLE_ENDIAN)
            val frames = bytesRead / 2 / channelCount
            for (i in 0 until frames) {
                val v = sample((n + i).toDouble() / sampleRate)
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
