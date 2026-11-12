package com.entrosana.voiceroom

import android.content.Context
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
}
