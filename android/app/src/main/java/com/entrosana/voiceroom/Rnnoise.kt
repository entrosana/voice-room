package com.entrosana.voiceroom

import android.util.Log
import io.livekit.android.audio.AudioProcessorInterface
import java.nio.ByteBuffer

/**
 * "Strong" noise suppression (2.9, as on the web page since 2026-11-17): RNNoise, a small neural
 * network that keeps voice and drops typing, fans and traffic. Its C code (xiph/rnnoise v0.1.1, BSD,
 * src/main/cpp/rnnoise; the licence also in assets/licenses/rnnoise.txt) runs on this phone, inside
 * WebRTC's audio processing: after WebRTC's own steps, before the sound is encoded and, in a private
 * room, encrypted. Nothing leaves the phone for it.
 */
object Rnnoise {
    private const val TAG = "VoiceRoom"

    /** The native library is in the app (arm64-v8a, armeabi-v7a; x86_64 in emulator test builds). */
    val loaded: Boolean = runCatching { System.loadLibrary("rnnoise"); true }
        .getOrElse { Log.w(TAG, "rnnoise library missing: no Strong noise suppression", it); false }

    @JvmStatic external fun create(): Long
    @JvmStatic external fun destroy(handle: Long)

    /** Denoises [channels] x [frames] floats in [buf] in place; 1 = done, 0 = left as it was. RNNoise
     *  takes 10 ms at 48 kHz (480 frames); WebRTC's audio processing on Android runs at 16 kHz (160
     *  frames, seen on the emulator 2026-11-17), which cpp/vr_denoise.c takes up to 48 kHz and back. */
    @JvmStatic external fun process(handle: Long, buf: ByteBuffer, channels: Int, frames: Int): Int
}

/**
 * RNNoise as LiveKit's capture post-processor. Every room gets one; Strong only switches its bypass
 * (VoiceService.applyNs), so choosing it never restarts the microphone. [release] once the room is gone.
 */
class RnnoiseProcessor : AudioProcessorInterface {
    private var handle = 0L
    private var channels = 1
    private var rate = 0
    private var reported = false
    private var released = false

    override fun isEnabled() = Rnnoise.loaded

    override fun getName() = "rnnoise"

    @Synchronized
    override fun initializeAudioProcessing(sampleRateHz: Int, numChannels: Int) {
        rate = sampleRateHz
        channels = numChannels.coerceIn(1, 2)
        fresh()
    }

    @Synchronized
    override fun resetAudioProcessing(newRate: Int) {
        rate = newRate
        fresh()
    }

    @Synchronized
    override fun processAudio(numBands: Int, numFrames: Int, buffer: ByteBuffer) {
        if (released || !Rnnoise.loaded) return
        if (handle == 0L) handle = Rnnoise.create()
        if (handle == 0L) return
        val done = Rnnoise.process(handle, buffer, channels, numFrames)
        // 2.15: what goes out now is what the birds' ear listens to (Whistle.sent); 10 ms at a time
        Whistle.sent?.feedFloats(buffer, numFrames, numFrames * 100)
        if (!reported) {
            reported = true
            Log.i("VoiceRoom", "rnnoise ${if (done == 1) "denoising" else "passing through"}: $numFrames frames x $channels ch, $numBands bands, $rate Hz")
        }
    }

    @Synchronized
    fun release() {
        released = true
        fresh()
    }

    private fun fresh() {
        if (handle != 0L) Rnnoise.destroy(handle)
        handle = 0L
        reported = false
    }
}
