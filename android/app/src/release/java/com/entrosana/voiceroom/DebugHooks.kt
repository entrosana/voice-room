package com.entrosana.voiceroom

import android.content.Context
import io.livekit.android.audio.AudioBufferCallback
import io.livekit.android.audio.AudioProcessorInterface
import io.livekit.android.room.Room
import io.livekit.android.room.track.LocalAudioTrack
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job

/** Release builds: the debug build's test aids (src/debug/.../DebugHooks.kt) do nothing here. */
object DebugHooks {
    @Suppress("UNUSED_PARAMETER")
    fun onMic(ctx: Context, track: LocalAudioTrack) {}

    @Suppress("UNUSED_PARAMETER")
    fun stats(scope: CoroutineScope, room: Room): Job? = null

    /** No fake microphone behind a private room's seal (MicSeal), and the seal is never off. */
    @Suppress("UNUSED_PARAMETER")
    fun micSource(ctx: Context): AudioBufferCallback? = null

    @Suppress("UNUSED_PARAMETER")
    fun sealOff(ctx: Context): Boolean = false

    @Suppress("UNUSED_PARAMETER", "RedundantSuspendModifier")
    suspend fun beforeUnseal(ctx: Context, track: LocalAudioTrack?) {}

    @Suppress("UNUSED_PARAMETER")
    fun whistle(who: String, hz: Float, on: Boolean) {}

    /** On the way to the loudspeaker: the playout limiter alone, no bench probe. */
    @Suppress("UNUSED_PARAMETER")
    fun render(ctx: Context, limiter: PlayoutLimiter): AudioProcessorInterface = limiter
}
