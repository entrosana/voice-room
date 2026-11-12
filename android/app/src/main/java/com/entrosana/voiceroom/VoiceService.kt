package com.entrosana.voiceroom

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.LifecycleService
import androidx.lifecycle.lifecycleScope
import com.twilio.audioswitch.AudioDevice
import io.livekit.android.AudioOptions
import io.livekit.android.AudioType
import io.livekit.android.LiveKit
import io.livekit.android.LiveKitOverrides
import io.livekit.android.RoomOptions
import io.livekit.android.audio.AudioSwitchHandler
import io.livekit.android.e2ee.BaseKeyProvider
import io.livekit.android.e2ee.E2EEOptions
import io.livekit.android.e2ee.E2EEState
import io.livekit.android.events.DisconnectReason
import io.livekit.android.events.RoomEvent
import io.livekit.android.events.collect
import io.livekit.android.room.Room
import io.livekit.android.room.participant.AudioTrackPublishDefaults
import io.livekit.android.room.participant.ConnectionQuality
import io.livekit.android.room.track.LocalAudioTrack
import io.livekit.android.room.track.LocalAudioTrackOptions
import io.livekit.android.room.track.Track
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import livekit.org.webrtc.FrameCryptorKeyDerivationAlgorithm
import org.json.JSONObject

/**
 * Holds the room: a foreground service (type microphone), so the call keeps
 * going with the app in the background or the screen off, with Mute and
 * Leave in its notification. The screen only reads Voice and sends actions.
 */
class VoiceService : LifecycleService() {

    companion object {
        private const val TAG = "VoiceRoom"
        private const val CHANNEL = "room"
        private const val NOTE = 7
        const val ACTION_JOIN = "com.entrosana.voiceroom.JOIN"
        const val ACTION_MUTE = "com.entrosana.voiceroom.MUTE"
        const val ACTION_LEAVE = "com.entrosana.voiceroom.LEAVE"
        const val ACTION_QUALITY = "com.entrosana.voiceroom.QUALITY"
        const val ACTION_OUTPUT = "com.entrosana.voiceroom.OUTPUT"
        private const val EXTRA_DEVICE = "device"

        /** Enter the room with what join.php answered. */
        fun join(ctx: Context, j: JSONObject) {
            val i = Intent(ctx, VoiceService::class.java).setAction(ACTION_JOIN)
                .putExtra("url", j.optString("url"))
                .putExtra("token", j.optString("token"))
                .putExtra("red", j.optBoolean("red"))
                .putExtra("grant", j.optString("grant"))
            ContextCompat.startForegroundService(ctx, i)
        }

        fun send(ctx: Context, action: String) {
            runCatching { ctx.startService(Intent(ctx, VoiceService::class.java).setAction(action)) }
        }

        /** Use this device (one of Voice.outputs) for your microphone and the sound. */
        fun pickOutput(ctx: Context, device: String) {
            runCatching {
                ctx.startService(Intent(ctx, VoiceService::class.java).setAction(ACTION_OUTPUT).putExtra(EXTRA_DEVICE, device))
            }
        }
    }

    private var active = false // from JOIN until teardown
    private var room: Room? = null
    private var red = false
    private var grant = ""
    private var events: Job? = null
    private var watch: Job? = null
    private var upgrade: Job? = null
    private var debugStats: Job? = null
    private val mic = Mutex() // one microphone change at a time
    private var wake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var shown = ""

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        super.onStartCommand(intent, flags, startId)
        when (intent?.action) {
            ACTION_JOIN -> join(intent)
            ACTION_MUTE -> toggleMute()
            ACTION_LEAVE -> if (active) end(T.LEFT_SELF, false)
            ACTION_QUALITY -> room?.let { applyBitrate(it) }
            ACTION_OUTPUT -> pickOutput(intent.getStringExtra(EXTRA_DEVICE))
        }
        if (!active) stopSelf() // nothing to hold (e.g. restarted without a room)
        return START_NOT_STICKY
    }

    // ------------------------------------------------------------------ join

    private fun join(i: Intent) {
        // First, always: Android stops a service started this way that does not go foreground.
        goForeground(T.CONNECTING)
        if (active) return
        val url = i.getStringExtra("url").orEmpty()
        val token = i.getStringExtra("token").orEmpty()
        if (url.isEmpty() || token.isEmpty()) {
            Voice.joinMsg.value = Voice.Msg(T.SERVER, true)
            Voice.phase.value = Voice.Phase.IDLE
            return
        }
        // a private room: its frame key, from memory (MainActivity derived it from the password)
        val key = Voice.key
        Voice.key = null
        if (Voice.where.value.e2ee && key.isNullOrEmpty()) {
            Voice.joinMsg.value = Voice.Msg(T.SERVER, true) // never into a private room unencrypted
            Voice.phase.value = Voice.Phase.IDLE
            return
        }
        active = true
        // RED (a backup copy of the previous packet) as join.php says, but never with encryption: the
        // web page and livekit-client leave it off there too (the SFU can't read encrypted RED blocks)
        red = i.getBooleanExtra("red", false) && !Voice.where.value.e2ee
        grant = i.getStringExtra("grant").orEmpty()
        hold()
        Voice.phase.value = Voice.Phase.JOINING
        Voice.roomMsg.value = null
        Voice.degraded.value = false
        val r = createRoom(key.takeIf { Voice.where.value.e2ee })
        room = r
        Voice.room = r
        events = lifecycleScope.launch { r.events.collect { onEvent(r, it) } }
        lifecycleScope.launch { connect(r, url, token) }
    }

    private fun createRoom(key: String?): Room {
        val r = LiveKit.create(
            applicationContext,
            options = RoomOptions(
                audioTrackCaptureDefaults = LocalAudioTrackOptions(
                    echoCancellation = true,
                    noiseSuppression = true,
                    autoGainControl = true,
                    highPassFilter = true,
                ),
            ),
            overrides = LiveKitOverrides(
                audioOptions = AudioOptions(
                    // Call audio (voice-communication mode), so echo cancellation has the
                    // loudspeaker as reference and the earpiece can be used. WebRTC's own
                    // echo canceller and noise suppression instead of the vendor's
                    // hardware ones, which let voices back into the mic on some phones.
                    audioOutputType = AudioType.CallAudioType(),
                    javaAudioDeviceModuleCustomizer = { b ->
                        b.setUseHardwareAcousticEchoCanceler(false)
                        b.setUseHardwareNoiseSuppressor(false)
                    },
                ),
            ),
        )
        // 48 kbit/s Opus by default; RED (a backup copy of the previous packet) as join.php says.
        r.audioTrackPublishDefaults = AudioTrackPublishDefaults(target(), true, red, false)
        // A headset when there is one, else the loudspeaker: a room, not a phone call.
        (r.audioHandler as? AudioSwitchHandler)?.preferredDeviceList = listOf<Class<out AudioDevice>>(
            AudioDevice.BluetoothHeadset::class.java,
            AudioDevice.WiredHeadset::class.java,
            AudioDevice.Speakerphone::class.java,
            AudioDevice.Earpiece::class.java,
        )
        if (key != null) r.e2eeOptions = E2EEOptions(keyProvider = sharedKey(key))
        return r
    }

    /**
     * A private room is end-to-end encrypted (2.7): every frame with AES-GCM under a key only the
     * people with the room's password have. The same settings as the web page, which uses
     * livekit-client 2.22.2's ExternalE2EEKeyProvider with setKey(key): one shared key (sharedKey),
     * no ratcheting (ratchetWindowSize 0), a key that fails never thrown away (failureTolerance -1),
     * the SDKs' salt "LKFrameEncryptionKey" and magic bytes "LK-ROCKS", and PBKDF2 from the key
     * string to the AES key. (livekit-android 2.28.1's defaults differ in ratchetWindowSize: 16.)
     * Frames are dropped, never sent in the clear, while the encryption is not ready. Set on the
     * room after LiveKit.create(): the key provider is native WebRTC code.
     */
    private fun sharedKey(key: String) = BaseKeyProvider(
        ratchetSalt = "LKFrameEncryptionKey",
        uncryptedMagicBytes = "LK-ROCKS",
        ratchetWindowSize = 0,
        enableSharedKey = true,
        failureTolerance = -1,
        keyRingSize = 16,
        discardFrameWhenCryptorNotReady = true,
        keyDerivationAlgorithm = FrameCryptorKeyDerivationAlgorithm.PBKDF2,
    ).also { it.setSharedKey(key) }

    private suspend fun connect(r: Room, url: String, token: String) {
        try {
            r.connect(url, token)
        } catch (t: Throwable) {
            Log.w(TAG, "connect failed", t)
            if (room === r) {
                val full = Regex("full|limit", RegexOption.IGNORE_CASE).containsMatchIn(t.message.orEmpty())
                end(if (full) T.FULL else T.CONNECT_FAIL, true)
            }
            return
        }
        // connect() can return before the state says CONNECTED; judge it after it settles.
        var waited = 0
        while (room === r && r.state != Room.State.CONNECTED && waited < 15_000) {
            delay(100)
            waited += 100
        }
        if (room !== r) return
        if (r.state != Room.State.CONNECTED) {
            end(T.CONNECT_FAIL, true)
            return
        }
        Voice.phase.value = Voice.Phase.LIVE
        reportJoined()
        Notify.saveGrant(applicationContext, grant) // lets "Tell me when someone joins" register for 30 days
        Notify.refresh(applicationContext) // Firebase may have handed out a new token since
        openMic(r)
        debugStats = DebugHooks.stats(lifecycleScope, r) // debug builds: what arrives from whom, in the log
        watch = lifecycleScope.launch {
            while (isActive && room === r) {
                refresh(r)
                delay(1000)
            }
        }
    }

    /** Tell the others we're here (notify.php checks with LiveKit that we really are). */
    private fun reportJoined() {
        val g = grant
        if (g.isEmpty()) return
        lifecycleScope.launch {
            runCatching { Api.post(Site.NOTIFY, JSONObject().put("action", "joined").put("grant", g)) }
        }
    }

    private fun onEvent(r: Room, ev: RoomEvent) {
        if (room !== r) return
        when (ev) {
            is RoomEvent.Reconnecting -> {
                Voice.phase.value = Voice.Phase.RECONNECTING
                refresh(r)
            }
            is RoomEvent.Reconnected -> {
                Voice.phase.value = Voice.Phase.LIVE
                refresh(r)
            }
            is RoomEvent.Disconnected -> {
                val joining = Voice.phase.value == Voice.Phase.JOINING
                val text = when (ev.reason) {
                    DisconnectReason.CLIENT_INITIATED -> T.LEFT_SELF
                    DisconnectReason.PARTICIPANT_REMOVED, DisconnectReason.ROOM_DELETED -> T.REMOVED
                    else -> if (joining) T.CONNECT_FAIL else T.LOST
                }
                end(text, ev.reason != DisconnectReason.CLIENT_INITIATED)
            }
            is RoomEvent.ConnectionQualityChanged ->
                if (ev.participant === r.localParticipant) adapt(r, ev.quality)
            is RoomEvent.ParticipantConnected, is RoomEvent.ParticipantDisconnected -> refresh(r)
            is RoomEvent.TrackE2EEStateEvent -> onEncryption(r, ev)
            else -> {}
        }
    }

    /** A private room: the SDK reports per track when encrypting / decrypting starts to work (OK) or
     *  fails. (With failureTolerance -1, as on the web page, a remote key that doesn't fit is never
     *  reported: its frames are just dropped, so that person stays silent.) */
    private fun onEncryption(r: Room, ev: RoomEvent.TrackE2EEStateEvent) {
        val me = ev.participant === r.localParticipant
        Log.i(TAG, "e2ee ${if (me) "own microphone" else ev.participant.identity?.value}: ${ev.state}")
        if (me && (ev.state == E2EEState.ENCRYPTION_FAILED || ev.state == E2EEState.MISSING_KEY || ev.state == E2EEState.INTERNAL_ERROR)) {
            Voice.roomMsg.value = Voice.Msg(T.E2EE_FAIL, true)
        }
    }

    // ------------------------------------------------------------ microphone

    private fun hasMic() = ContextCompat.checkSelfPermission(
        this, android.Manifest.permission.RECORD_AUDIO,
    ) == PackageManager.PERMISSION_GRANTED

    private suspend fun openMic(r: Room) {
        mic.withLock {
            val lp = r.localParticipant
            if (!hasMic()) {
                Voice.roomMsg.value = Voice.Msg(T.MIC_DENIED, true)
                Voice.muted.value = true
                return@withLock
            }
            try {
                lp.setMicrophoneEnabled(true)
            } catch (t: Throwable) {
                Log.w(TAG, "microphone", t)
            }
            // Enabling is a request, not a result: when another app holds the mic the
            // SDK can return without an error and publish nothing. Wait for the track.
            var waited = 0
            while (room === r && lp.getTrackPublication(Track.Source.MICROPHONE) == null && waited < 5000) {
                delay(250)
                waited += 250
            }
            if (lp.getTrackPublication(Track.Source.MICROPHONE) == null) {
                Voice.roomMsg.value = Voice.Msg(T.MIC_BUSY, true)
            } else {
                setSenderBitrate(r)
                (lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack)?.let { DebugHooks.onMic(this, it) }
            }
            Voice.muted.value = !lp.isMicrophoneEnabled
        }
        refresh(r)
    }

    private fun toggleMute() {
        val r = room ?: return
        if (Voice.phase.value == Voice.Phase.JOINING) return
        lifecycleScope.launch {
            mic.withLock {
                val lp = r.localParticipant
                val on = !lp.isMicrophoneEnabled
                if (on && !hasMic()) {
                    Voice.roomMsg.value = Voice.Msg(T.MIC_DENIED, true)
                    return@withLock
                }
                try {
                    lp.setMicrophoneEnabled(on)
                    Voice.roomMsg.value = null
                } catch (t: Throwable) {
                    Log.w(TAG, "mute", t)
                    Voice.roomMsg.value = Voice.Msg(if (on) T.MIC_BUSY else T.SERVER, true)
                }
                if (on) setSenderBitrate(r)
                Voice.muted.value = !lp.isMicrophoneEnabled
            }
            refresh(r)
        }
    }

    /** Your quality level, stepped down while LiveKit rates your link poor. */
    private fun target(): Int {
        val q = Prefs(this).quality
        return if (Voice.degraded.value) q.low else q.high
    }

    private fun applyBitrate(r: Room) {
        lifecycleScope.launch { mic.withLock { setSenderBitrate(r) } }
    }

    /** Caller holds [mic]. The next publish and the live sender both follow [target]. */
    private suspend fun setSenderBitrate(r: Room) {
        val bps = target()
        r.audioTrackPublishDefaults = AudioTrackPublishDefaults(bps, true, red, false)
        Voice.bitrate.value = bps
        val lp = r.localParticipant
        val track = lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack ?: return
        if (Sender.setMaxBitrate(track, bps)) {
            Log.i(TAG, "microphone bitrate now $bps")
            return
        }
        Log.w(TAG, "live bitrate change failed, publishing the microphone again at $bps")
        val on = lp.isMicrophoneEnabled
        lp.unpublishTrack(track, true)
        if (on) lp.setMicrophoneEnabled(true)
    }

    /** On a weak link step down at once; after 15 s of good/excellent go back up (app.js adapt()). */
    private fun adapt(r: Room, q: ConnectionQuality) {
        when (q) {
            ConnectionQuality.POOR, ConnectionQuality.LOST -> {
                upgrade?.cancel()
                upgrade = null
                if (!Voice.degraded.value) {
                    Voice.degraded.value = true
                    applyBitrate(r)
                }
            }
            ConnectionQuality.GOOD, ConnectionQuality.EXCELLENT ->
                if (Voice.degraded.value && upgrade?.isActive != true) {
                    upgrade = lifecycleScope.launch {
                        delay(15_000)
                        if (room === r) {
                            Voice.degraded.value = false
                            applyBitrate(r)
                        }
                    }
                }
            else -> {}
        }
    }

    // ---------------------------------------------------------------- output

    private fun audio(): AudioSwitchHandler? = room?.audioHandler as? AudioSwitchHandler

    /** The device picked in the "Your microphone" list, found by its label (the list
     *  may have changed while it was open: then nothing happens). */
    private fun pickOutput(name: String?) {
        val h = audio() ?: return
        val d = h.availableAudioDevices.firstOrNull { label(it) == name } ?: return
        if (d != h.selectedAudioDevice) h.selectDevice(d)
        room?.let { refresh(it) }
    }

    /** How a device reads under "Your microphone". On Android the mic goes with the
     *  sound (a headset's own mic, else the phone's), so the phone's two entries
     *  also say where you hear the room. */
    private fun label(d: AudioDevice?): String = when (d) {
        is AudioDevice.BluetoothHeadset -> d.name.trim().let {
            if (it.isEmpty() || it.equals("Bluetooth", ignoreCase = true)) "Bluetooth headset" else "Bluetooth · $it"
        }
        is AudioDevice.WiredHeadset -> "Wired headset"
        is AudioDevice.Speakerphone -> "Phone mic + loudspeaker"
        is AudioDevice.Earpiece -> "Phone mic + earpiece"
        else -> ""
    }

    // ------------------------------------------------------------- leaving

    private fun end(text: String, error: Boolean) {
        Voice.joinMsg.value = Voice.Msg(text, error)
        teardown()
    }

    private fun teardown() {
        val r = room
        room = null
        Voice.room = null
        active = false
        events?.cancel()
        watch?.cancel()
        upgrade?.cancel()
        debugStats?.cancel()
        events = null
        watch = null
        upgrade = null
        debugStats = null
        if (r != null) {
            runCatching { r.disconnect() }
            // Let the leave message go out before the connection is taken apart.
            Handler(Looper.getMainLooper()).postDelayed({ runCatching { r.release() } }, 1500)
        }
        runCatching { (getSystemService(Context.AUDIO_SERVICE) as AudioManager).mode = AudioManager.MODE_NORMAL }
        letGo()
        Voice.phase.value = Voice.Phase.IDLE
        Voice.muted.value = false
        Voice.degraded.value = false
        Voice.bitrate.value = 0
        Voice.roomMsg.value = null
        Voice.output.value = ""
        Voice.outputs.value = emptyList()
        Voice.where.value = Voice.Where.MAIN
        Voice.key = null
        shown = ""
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        if (active) end(T.LOST, true)
        super.onDestroy()
    }

    // ----------------------------------------------------- locks, notification

    @Suppress("DEPRECATION")
    private fun hold() {
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        wake = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "voiceroom:room").apply {
            setReferenceCounted(false)
            acquire(4 * 60 * 60 * 1000L) // a ceiling, so a bug cannot flatten the battery
        }
        // Wi-Fi power saving delays packets with the screen off; keep the radio awake.
        val wm = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        wifi = wm.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "voiceroom:room").apply {
            setReferenceCounted(false)
            acquire()
        }
    }

    private fun letGo() {
        runCatching { if (wake?.isHeld == true) wake?.release() }
        wake = null
        runCatching { if (wifi?.isHeld == true) wifi?.release() }
        wifi = null
    }

    private var outputsSeen = ""

    private fun refresh(r: Room) {
        if (room !== r) return
        // Read back, not remembered: the state settles after publishing, and the
        // owner can mute you from the dashboard.
        if (Voice.phase.value != Voice.Phase.JOINING) Voice.muted.value = !r.localParticipant.isMicrophoneEnabled
        val h = audio()
        val all = h?.availableAudioDevices.orEmpty()
        Voice.output.value = label(h?.selectedAudioDevice)
        Voice.outputs.value = all.map { label(it) }
        val seen = all.joinToString { label(it) } + " -> " + label(h?.selectedAudioDevice)
        if (seen != outputsSeen) {
            outputsSeen = seen
            Log.i(TAG, "audio outputs: $seen")
        }
        val n = 1 + r.remoteParticipants.size
        val w = Voice.where.value
        val text = when (Voice.phase.value) {
            Voice.Phase.JOINING -> T.CONNECTING
            Voice.Phase.RECONNECTING -> T.RECONNECTING
            else -> (if (n == 1) "Just you" else "$n people") + " in " + (if (w.id == RoomInfo.MAIN) "the room" else w.name) +
                (if (Voice.muted.value) " · you're muted" else "")
        }
        if (text != shown) {
            shown = text
            manager().notify(NOTE, note(text))
        }
    }

    private fun goForeground(text: String) {
        makeChannel()
        shown = text
        val n = note(text)
        if (Build.VERSION.SDK_INT >= 30) {
            startForeground(NOTE, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
        } else {
            startForeground(NOTE, n)
        }
    }

    private fun manager() = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    private fun makeChannel() {
        val ch = NotificationChannel(CHANNEL, "In the room", NotificationManager.IMPORTANCE_LOW).apply {
            description = "Shown while you are in the Voice Room, so it keeps working with the screen off."
            setShowBadge(false)
        }
        manager().createNotificationChannel(ch)
    }

    private fun note(text: String): Notification {
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), flags,
        )
        val mute = PendingIntent.getService(this, 1, Intent(this, VoiceService::class.java).setAction(ACTION_MUTE), flags)
        val leave = PendingIntent.getService(this, 2, Intent(this, VoiceService::class.java).setAction(ACTION_LEAVE), flags)
        val b = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(getColor(R.color.seal))
            .setContentTitle("Voice Room")
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setSilent(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
        if (Voice.phase.value == Voice.Phase.LIVE || Voice.phase.value == Voice.Phase.RECONNECTING) {
            b.addAction(0, if (Voice.muted.value) T.UNMUTE else T.MUTE, mute)
        }
        b.addAction(0, T.LEAVE, leave)
        return b.build()
    }
}
