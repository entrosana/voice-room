package com.entrosana.voiceroom

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaRecorder
import android.media.SoundPool
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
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
import io.livekit.android.audio.AudioProcessorOptions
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
import io.livekit.android.room.participant.LocalParticipant
import io.livekit.android.room.participant.Participant
import io.livekit.android.room.track.AudioTrack
import io.livekit.android.room.track.LocalAudioTrack
import io.livekit.android.room.track.LocalAudioTrackOptions
import io.livekit.android.room.track.RemoteAudioTrack
import io.livekit.android.room.track.Track
import kotlinx.coroutines.Dispatchers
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
        // the space bar of an attached keyboard, held to talk (MicKeys)
        const val ACTION_TALK_DOWN = "com.entrosana.voiceroom.TALK_DOWN"
        const val ACTION_TALK_UP = "com.entrosana.voiceroom.TALK_UP"
        const val ACTION_LEAVE = "com.entrosana.voiceroom.LEAVE"
        const val ACTION_QUALITY = "com.entrosana.voiceroom.QUALITY"
        const val ACTION_OUTPUT = "com.entrosana.voiceroom.OUTPUT"
        const val ACTION_NS = "com.entrosana.voiceroom.NS"
        const val ACTION_VOLUME = "com.entrosana.voiceroom.VOLUME"
        /** 2.18: a call rings (or stopped ringing) for you while you are in a room (Calls): the ring once every 7 s. */
        const val ACTION_RING = "com.entrosana.voiceroom.RING"
        private const val EXTRA_DEVICE = "device"
        private const val SEAL_DRAIN_MS = 120L // silence for this long, and the last sound has left the encoder (MicSeal)

        /** Enter the room with what join.php answered. */
        fun join(ctx: Context, j: JSONObject) {
            val i = Intent(ctx, VoiceService::class.java).setAction(ACTION_JOIN)
                .putExtra("url", j.optString("url"))
                .putExtra("token", j.optString("token"))
                .putExtra("red", j.optBoolean("red"))
                // 2.20: Opus DTX as join.php says (false since 2026-11-25); a server without the field: on, as before
                .putExtra("dtx", j.optBoolean("dtx", true))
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
    private var rnn: RnnoiseProcessor? = null // the room's RNNoise ("Strong" noise suppression)
    private var limiter: PlayoutLimiter? = null // the room's boost above 50 % volume and limiter on what plays (2.21)
    private var red = false
    private var dtx = true
    private var grant = ""
    private var events: Job? = null
    private var watch: Job? = null
    private var upgrade: Job? = null
    private var debugStats: Job? = null
    private val mic = Mutex() // one microphone change at a time
    private val hold = MicHold() // the space bar holding the microphone open (talk); only inside mic.withLock, and in teardown

    // A private room's microphone seal (2.14, MicSeal): no sound leaves this phone unencrypted.
    private var seal: MicSeal? = null
    private var sealJob: Job? = null
    private var sealSeen: Any? = null

    // The plop when someone joins the room you are in, and the same plop backwards when someone leaves
    // (owner 2026-11-17: «create plopp sound for some one joining», «play it in reverse when someone
    // leaves», «use this as plop sound», «keep it high quality»): res/raw/plopp_join and plopp_leave,
    // 44.1 kHz 16-bit stereo as delivered (made by voice-room/sounds/make.py). Played on the call's
    // own audio path, so it comes out where the voices do (headset or loudspeaker) at the call volume.
    private var sfx: SoundPool? = null
    private var sfxJoin = 0
    private var sfxLeave = 0
    private var sfxLast = 0L
    private var sfxQuietUntil = 0L // just connected or reconnected: the room fills in, nobody new arrives

    private fun sfxLoad() {
        if (sfx != null) return
        val pool = SoundPool.Builder()
            .setMaxStreams(2)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build(),
            )
            .build()
        sfxJoin = pool.load(this, R.raw.plopp_join, 1)
        sfxLeave = pool.load(this, R.raw.plopp_leave, 1)
        sfxRing = pool.load(this, R.raw.ring, 1)
        sfxMs = intArrayOf(wavMillis(R.raw.plopp_join), wavMillis(R.raw.plopp_leave))
        ringMs = wavMillis(R.raw.ring)
        sfx = pool
    }

    private fun sfxRelease() {
        sfxWatch?.cancel()
        sfxWatch = null
        ringJob?.cancel()
        ringJob = null
        micGateJob?.cancel()
        micGateJob = null
        sfx?.release()
        sfx = null
    }

    // The leave plop at once when someone drops out (owner 2026-11-17: «make it sound immeaditly when some one
    // drops out»), as on the web page (app.js sfx*). The media server keeps a vanished participant for about
    // 20 s; their audio stops at once. While their microphone is on, packets keep coming even in silence
    // (Opus sends a little every 400 ms), so 2.5 s without any means gone; the server's "lost" counts too.
    // Only for people seen alive since this phone joined (they joined meanwhile, or their audio arrived),
    // so a ghost from before gets no plop; when everyone's audio stops at once it is this phone's own
    // connection, and nobody is plopped out.
    private val sfxAlive = HashSet<String>()
    private val sfxGone = HashSet<String>() // plopped out already, not yet dropped by the server
    private var sfxWatch: Job? = null

    private fun sfxId(p: Participant) = p.identity?.value ?: ""

    private fun sfxArrived(p: Participant) {
        val id = sfxId(p)
        sfxGone.remove(id)
        sfxAlive.add(id)
        sfxPlay(sfxJoin, "joined")
    }

    private fun sfxLeft(p: Participant) {
        val id = sfxId(p)
        val wasAlive = sfxAlive.remove(id)
        if (sfxGone.remove(id) || !wasAlive) return // played when the connection was lost, or a ghost
        sfxPlay(sfxLeave, "left")
    }

    private fun sfxDropped(id: String, why: String) {
        if (sfxAlive.remove(id)) {
            sfxGone.add(id)
            sfxPlay(sfxLeave, "dropped ($why)")
        }
    }

    private fun sfxSeen(id: String) {
        if (sfxGone.remove(id)) sfxPlay(sfxJoin, "back")
        sfxAlive.add(id)
    }

    private fun sfxQuality(p: Participant, q: ConnectionQuality) {
        val id = sfxId(p)
        if (q == ConnectionQuality.LOST) {
            sfxDropped(id, "lost")
        } else if (id in sfxGone && (q == ConnectionQuality.EXCELLENT || q == ConnectionQuality.GOOD || q == ConnectionQuality.POOR)) {
            sfxSeen(id)
        }
    }

    private fun sfxWatchStart(r: Room) {
        sfxWatch?.cancel()
        sfxAlive.clear()
        sfxGone.clear()
        sfxWatch = lifecycleScope.launch {
            val seen = HashMap<String, Pair<Double, Long>>() // identity -> packets received, when that last grew
            while (isActive && room === r) {
                delay(1000)
                if (Voice.phase.value != Voice.Phase.LIVE) continue
                val now = SystemClock.elapsedRealtime()
                val stalled = ArrayList<String>()
                var live = 0
                for (p in r.remoteParticipants.values) {
                    val id = sfxId(p)
                    val pub = p.getTrackPublication(Track.Source.MICROPHONE)
                    val t = pub?.track as? AudioTrack
                    if (pub == null || t == null || pub.muted) { // nothing to check: taken as alive
                        seen.remove(id)
                        if (id !in sfxGone) sfxAlive.add(id)
                        continue
                    }
                    val rep = runCatching { t.getRTCStats() }.getOrNull() ?: continue
                    val n = (rep.statsMap.values.firstOrNull { it.type == "inbound-rtp" }?.members?.get("packetsReceived") as? Number)
                        ?.toDouble() ?: continue
                    val prev = seen[id]
                    if (prev == null || n != prev.first) {
                        seen[id] = n to now
                        live++
                        if (prev != null) sfxSeen(id) // audio flowing since we started watching: alive (again)
                    } else if (now - prev.second > 2500) {
                        stalled.add(id)
                    }
                }
                if (room !== r || (stalled.size > 1 && live == 0)) continue // all at once: our own connection
                for (id in stalled) sfxDropped(id, "no audio")
            }
        }
    }

    /** One plop at a time: two people arriving together, or a burst after a network change, play once. */
    private fun sfxPlay(id: Int, what: String) {
        val now = SystemClock.elapsedRealtime()
        if (Voice.phase.value != Voice.Phase.LIVE || now < sfxQuietUntil || now - sfxLast < 700) return
        sfxLast = now
        // follows the volume row like the voices, as on the web page (2.13): 0 % is silent, and then no gate either
        val vol = 0.6f * (Prefs(this).volume / 50f).coerceAtMost(1f)
        if (vol <= 0f) return
        val gated = micGate((if (id == sfxLeave) sfxMs[1] else sfxMs[0]) + 300L)
        sfx?.play(id, vol, vol, 1, 0, 1f)
        Log.i(TAG, "sound: $what" + if (gated > 0) " (microphone off for $gated ms)" else "")
    }

    // The plop must never reach the others through the microphone (owner 2026-11-17: «make sure the entry sound
    // can not echo up»). SoundPool plays outside WebRTC, so its echo canceller has no reference for it, and on the
    // loudspeaker the microphone would pick it up. So the microphone track sends silence for the plop's length +
    // 300 ms of echo tail (no mute is signalled, nobody sees one), then it is back, unless you muted meanwhile.
    private var sfxMs = intArrayOf(300, 300) // join, leave: their length in ms, from the WAV headers
    private var micGateJob: Job? = null

    /** Returns the gate's length in ms, 0 if the microphone was off anyway. */
    private fun micGate(ms: Long): Long {
        val lp = room?.localParticipant ?: return 0
        if (!lp.isMicrophoneEnabled) return 0 // muted: nothing goes out anyway
        val t = lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack ?: return 0
        if (runCatching { t.enabled = false }.isFailure) return 0
        micGateJob?.cancel()
        micGateJob = lifecycleScope.launch {
            delay(ms)
            if (room?.localParticipant?.isMicrophoneEnabled == true) runCatching { t.enabled = true } // a mute meanwhile stays a mute
        }
        return ms
    }

    // 2.18, a call for you while you are in a room (Calls): its note is silent there, and the ring sounds here
    // once every 7 s like a call waiting, at the room's volume, with the microphone sending silence while it
    // plays and for its echo (micGate), so the others never hear it (owner's ring: sounds/ring.wav, 2.4 s).
    private var sfxRing = 0
    private var ringMs = 2400
    private var ringJob: Job? = null

    private fun ringChime() {
        val want = Calls.rings.value.isNotEmpty() && room != null
        if (!want) {
            ringJob?.cancel()
            ringJob = null
            return
        }
        if (ringJob?.isActive == true) return
        ringJob = lifecycleScope.launch {
            while (isActive && room != null && Calls.rings.value.isNotEmpty()) {
                chimeOnce()
                delay(7000)
            }
            ringJob = null
        }
    }

    private fun chimeOnce() {
        val pool = sfx ?: return
        if (Voice.phase.value != Voice.Phase.LIVE) return
        val vol = 0.5f * (Prefs(this).volume / 50f).coerceAtMost(1f)
        if (vol <= 0f) return
        val gated = micGate(ringMs + 300L)
        val stream = pool.play(sfxRing, vol, vol, 1, 0, 1f)
        Log.i(TAG, "sound: a call rings" + (if (stream == 0) " (not loaded yet)" else "") + if (gated > 0) " (microphone off for $gated ms)" else "")
    }

    /** A PCM WAV's length in ms from its 44-byte header (make.py writes plain ones); 300 if it can't be read. */
    private fun wavMillis(res: Int): Int = runCatching {
        resources.openRawResource(res).use { inp ->
            val h = ByteArray(44)
            var n = 0
            while (n < 44) {
                val k = inp.read(h, n, 44 - n)
                if (k < 0) break
                n += k
            }
            val b = java.nio.ByteBuffer.wrap(h).order(java.nio.ByteOrder.LITTLE_ENDIAN)
            val byteRate = b.getInt(28)
            val dataLen = b.getInt(40)
            if (n == 44 && byteRate > 0 && dataLen > 0) (dataLen * 1000L / byteRate).toInt() else 300
        }
    }.getOrDefault(300)
    private var wake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var shown = ""

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        super.onStartCommand(intent, flags, startId)
        when (intent?.action) {
            ACTION_JOIN -> join(intent)
            ACTION_MUTE -> toggleMute()
            ACTION_TALK_DOWN -> talk(true)
            ACTION_TALK_UP -> talk(false)
            ACTION_LEAVE -> if (active) end(T.LEFT_SELF, false)
            ACTION_QUALITY -> room?.let { applyBitrate(it) }
            ACTION_OUTPUT -> pickOutput(intent.getStringExtra(EXTRA_DEVICE))
            ACTION_NS -> room?.let { applyNs(it) }
            ACTION_VOLUME -> room?.let { applyVolume(it) }
            ACTION_RING -> ringChime()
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
        // DTX: no packets in pauses. Off since 2.20 when join.php says so (audio plan 2026-11-25), as on the page
        dtx = i.getBooleanExtra("dtx", true)
        grant = i.getStringExtra("grant").orEmpty()
        hold()
        Voice.phase.value = Voice.Phase.JOINING
        Voice.roomMsg.value = null
        Voice.degraded.value = false
        val r = createRoom(key.takeIf { Voice.where.value.e2ee })
        room = r
        Voice.room = r
        events = lifecycleScope.launch { r.events.collect { onEvent(r, it) } }
        // The seal's own listener, off the main thread, so a busy screen does not keep the microphone
        // waiting. The SDK reports a microphone published after attaching its encryptor.
        sealJob = seal?.let { s ->
            lifecycleScope.launch(Dispatchers.Default) {
                r.events.collect { ev ->
                    when {
                        ev is RoomEvent.TrackPublished && ev.participant === r.localParticipant &&
                            ev.publication.source == Track.Source.MICROPHONE -> {
                            // debug builds: the bench's probe; nothing in a release build
                            DebugHooks.beforeUnseal(applicationContext, ev.publication.track as? LocalAudioTrack)
                            s.confirm(ev.publication)
                        }
                        // Only silence while the connection is rebuilt: should the SDK have to publish the
                        // microphone again, it switches the old encryptor off first (MicSeal, "At the end").
                        ev is RoomEvent.Reconnecting -> s.retire()
                        // Back with the same publication; a new one opens with its own report above.
                        ev is RoomEvent.Reconnected -> s.resume()
                    }
                }
            }
        }
        lifecycleScope.launch { connect(r, url, token) }
    }

    /** The microphone's WebRTC settings; its noise filter only for Standard (2.9). */
    private fun captureOptions(ns: NoiseMode) = LocalAudioTrackOptions(
        echoCancellation = true,
        noiseSuppression = ns == NoiseMode.STANDARD,
        autoGainControl = true,
        highPassFilter = true,
    )

    private fun createRoom(key: String?): Room {
        val ns = Prefs(this).ns
        // RNNoise sits in every room's audio processing; Strong just doesn't bypass it (applyNs)
        val proc = if (Rnnoise.loaded) RnnoiseProcessor() else null
        rnn = proc
        // the boost above 50 % volume and the limiter, just before the loudspeaker (PlayoutLimiter); in the debug build with
        // the bench probe around it when switched on (DebugHooks.render)
        val lim = PlayoutLimiter { hz, ch -> Log.i(TAG, "playout limiter: $hz Hz, $ch channel(s)") }
        lim.boost = boost()
        limiter = lim
        // a private room: the microphone stays sealed until its frame encryption is on (MicSeal)
        val s = if (key != null) MicSeal(DebugHooks.sealOff(this)).also { it.source = DebugHooks.micSource(this) } else null
        seal = s
        sealSeen = null
        val r = LiveKit.create(
            applicationContext,
            options = RoomOptions(audioTrackCaptureDefaults = captureOptions(ns)),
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
                        // No low-latency playback (setUseLowLatency stays off, as up to 2.18.3). Tried for 2.20 (audio plan
                        // 2026-11-25): on the pp34 emulator WebRTC's shrinking AudioTrack buffer ran dry (370 underruns at
                        // first, then 103 at once in minute 8 of 10) where the normal path had none. Owner 2026-11-25:
                        // «quality is more worth than latency». Back only as an opt-in after a clean test on real phones.
                        // 2.17 test (owner 2026-11-23, a Sony Xperia: no whistle birds on the loudspeaker, birds with
                        // the earpiece, noise suppression Off). LiveKit records with the call source
                        // (VOICE_COMMUNICATION); on the loudspeaker some phones process that themselves, beyond what
                        // the app can switch off, and take a whistle out like feedback. With noise suppression Off the
                        // microphone is recorded with the speech-recognition source instead, which Android's
                        // compatibility rules keep without noise reduction and without gain control. WebRTC's own echo
                        // canceller stays on; the phone's own echo handling on the loudspeaker is then gone. Chosen
                        // when the room is joined: switching to Off counts from the next join.
                        if (ns == NoiseMode.OFF) {
                            b.setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
                            Log.i(TAG, "microphone: speech-recognition source (noise suppression Off)")
                        }
                        // runs after the SDK's own setup, so the seal is the one callback on the microphone
                        if (s != null) b.setAudioBufferCallback(s)
                    },
                    // RNNoise after the recording (bypassed unless Strong), the limiter before the loudspeaker
                    audioProcessorOptions = AudioProcessorOptions(
                        capturePostProcessor = proc, capturePostBypass = ns != NoiseMode.STRONG,
                        renderPreProcessor = DebugHooks.render(this, lim),
                    ),
                ),
            ),
        )
        // 48 kbit/s Opus by default; RED (a backup copy of the previous packet) and DTX as join.php says.
        r.audioTrackPublishDefaults = AudioTrackPublishDefaults(target(), dtx, red, false)
        // The loudspeaker first (owner 2026-11-17: «make the standard selection accesed by phone the
        // loudspeaker»): a room, not a phone call. A headset is one tap away under "Your microphone and
        // loudspeaker"; until 2.9 a connected headset or Bluetooth device came first.
        (r.audioHandler as? AudioSwitchHandler)?.preferredDeviceList = listOf<Class<out AudioDevice>>(
            AudioDevice.Speakerphone::class.java,
            AudioDevice.BluetoothHeadset::class.java,
            AudioDevice.WiredHeadset::class.java,
            AudioDevice.Earpiece::class.java,
        )
        if (key != null) r.e2eeOptions = E2EEOptions(keyProvider = sharedKey(key))
        s?.current = { r.localParticipant.getTrackPublication(Track.Source.MICROPHONE) }
        return r
    }

    /**
     * A private room is end-to-end encrypted (2.7): every frame with AES-GCM under a key only the
     * people with the room's password have. The same settings as the web page, which uses
     * livekit-client 2.22.2's ExternalE2EEKeyProvider with setKey(key): one shared key (sharedKey),
     * no ratcheting (ratchetWindowSize 0), a key that fails never thrown away (failureTolerance -1),
     * the SDKs' salt "LKFrameEncryptionKey" and magic bytes "LK-ROCKS", and PBKDF2 from the key
     * string to the AES key. (livekit-android 2.28.1's defaults differ in ratchetWindowSize: 16.)
     * An encryptor without its key drops frames. That is all discardFrameWhenCryptorNotReady covers
     * in this WebRTC build: a microphone that has no encryptor yet, or whose encryptor is switched off,
     * sends its frames unencrypted. MicSeal and unpublishMic close those two gaps (2.14). Set on the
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
        sfxQuietUntil = SystemClock.elapsedRealtime() + 1500
        sfxLoad()
        sfxWatchStart(r)
        Voice.phase.value = Voice.Phase.LIVE
        reportJoined()
        Notify.saveGrant(applicationContext, grant) // lets "Tell me when someone joins" register for 30 days
        Notify.refresh(applicationContext) // Firebase may have handed out a new token since
        openMic(r)
        debugStats = DebugHooks.stats(lifecycleScope, r) // debug builds: what arrives from whom, in the log
        watch = lifecycleScope.launch {
            while (isActive && room === r) {
                refresh(r)
                sealWatch(r)
                delay(1000)
            }
        }
    }

    /** Should the SDK's "published" report ever be missed, the microphone must not stay silent for good:
     *  a publication still in the room a second later (two rounds of the watch; its encryptor is attached
     *  in the same moment it appears) is confirmed here. */
    private fun sealWatch(r: Room) {
        val s = seal ?: return
        val pub = r.localParticipant.getTrackPublication(Track.Source.MICROPHONE)
        if (pub != null && pub === sealSeen && !s.isConfirmed(pub)) {
            Log.w(TAG, "microphone seal: confirmed late, the published report did not arrive")
            s.confirm(pub)
        }
        sealSeen = pub
        // the same for a seal retired for a reconnect whose "reconnected" was missed
        if (Voice.phase.value == Voice.Phase.LIVE && s.retiredFor() > 3000) {
            Log.w(TAG, "microphone seal: was still retired, the room is connected")
            s.resume()
        }
    }

    /**
     * Takes the microphone out of the room, to publish it again. In a private room with care: the SDK
     * switches a microphone's encryptor off when it is unpublished, a switched-off encryptor hands frames
     * on unencrypted, and the sender runs on until the connection is renegotiated (MicSeal, "At the
     * end"). So first only silence, until the last sound has left encrypted; then the sender is stopped;
     * then the unpublish. Caller holds [mic].
     */
    private suspend fun unpublishMic(lp: LocalParticipant, track: LocalAudioTrack) {
        val s = seal
        if (s != null && !s.off) {
            s.retire()
            delay(SEAL_DRAIN_MS)
            if (!Sender.setActive(track, false)) Log.w(TAG, "microphone: its sender could not be stopped before unpublishing")
        }
        lp.unpublishTrack(track, true)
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
                sfxQuietUntil = SystemClock.elapsedRealtime() + 2000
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
                if (ev.participant === r.localParticipant) adapt(r, ev.quality) else sfxQuality(ev.participant, ev.quality)
            is RoomEvent.ParticipantConnected -> {
                sfxArrived(ev.participant)
                refresh(r)
            }
            is RoomEvent.ParticipantDisconnected -> {
                sfxLeft(ev.participant)
                refresh(r)
            }
            is RoomEvent.TrackE2EEStateEvent -> onEncryption(r, ev)
            is RoomEvent.TrackSubscribed -> (ev.track as? RemoteAudioTrack)?.setVolume(voiceGain()) // Volume (2.9, 2.21)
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
                if (seal == null) (lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack)?.let { DebugHooks.onMic(this, it) }
            }
            Voice.muted.value = !lp.isMicrophoneEnabled
        }
        refresh(r)
    }

    /** The Mute button, and M on an attached keyboard: the microphone the other way round. */
    private fun toggleMute() {
        val r = room ?: return
        if (Voice.phase.value == Voice.Phase.JOINING) return
        lifecycleScope.launch {
            mic.withLock {
                hold.clear() // the microphone is the button's now: a space bar still held changes nothing when it comes up
                micTo(r, !r.localParticipant.isMicrophoneEnabled)
            }
            refresh(r)
        }
    }

    /** The space bar of an attached keyboard (MicKeys): down opens a muted microphone, up mutes it
     *  again, and only a microphone the press opened (MicHold). In the order the keys came, one after
     *  the other, so a short tap ends muted. */
    private fun talk(down: Boolean) {
        val r = room ?: return
        if (Voice.phase.value == Voice.Phase.JOINING) return
        lifecycleScope.launch {
            mic.withLock {
                val open = r.localParticipant.isMicrophoneEnabled
                if (down) {
                    if (hold.down(open)) micTo(r, true)
                } else if (hold.up() && open) {
                    micTo(r, false)
                }
            }
            refresh(r)
        }
    }

    /** The microphone on or off. Only inside `mic.withLock`. */
    private suspend fun micTo(r: Room, on: Boolean) {
        val lp = r.localParticipant
        if (on && !hasMic()) {
            Voice.roomMsg.value = Voice.Msg(T.MIC_DENIED, true)
            return
        }
        if (on && nsPending) {
            // noise suppression changed while muted: unmute with a fresh microphone (applyNs)
            nsPending = false
            (lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack)?.let { unpublishMic(lp, it) }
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

    /** Your quality level, stepped down while LiveKit rates your link poor. */
    private fun target(): Int {
        val q = Prefs(this).quality
        return if (Voice.degraded.value) q.low else q.high
    }

    private fun applyBitrate(r: Room) {
        lifecycleScope.launch { mic.withLock { setSenderBitrate(r) } }
    }

    private var nsPending = false // WebRTC's filter changed while muted: a fresh microphone on unmute

    /** Noise suppression as picked (Prefs.ns, 2.9). RNNoise is switched at once (its bypass). WebRTC's
     *  own filter is fixed when a microphone track is made, so for a change there the microphone is
     *  published again (a moment of silence); while muted, that waits for the unmute (toggleMute). */
    private fun applyNs(r: Room) {
        lifecycleScope.launch {
            mic.withLock {
                val ns = Prefs(this@VoiceService).ns
                if (rnn != null) r.audioProcessingController.setBypassForCapturePostProcessing(ns != NoiseMode.STRONG)
                val want = captureOptions(ns)
                if (r.audioTrackCaptureDefaults.noiseSuppression == want.noiseSuppression) {
                    Log.i(TAG, "noise suppression ${ns.id}")
                    return@withLock
                }
                r.audioTrackCaptureDefaults = want
                val lp = r.localParticipant
                val track = lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack
                if (track == null || !lp.isMicrophoneEnabled) {
                    nsPending = track != null
                    Log.i(TAG, "noise suppression ${ns.id}: WebRTC filter ${if (want.noiseSuppression) "on" else "off"} with the next microphone")
                    return@withLock
                }
                unpublishMic(lp, track)
                lp.setMicrophoneEnabled(true)
                var waited = 0
                while (room === r && lp.getTrackPublication(Track.Source.MICROPHONE) == null && waited < 5000) {
                    delay(250)
                    waited += 250
                }
                setSenderBitrate(r)
                if (seal == null) (lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack)?.let { DebugHooks.onMic(this@VoiceService, it) }
                Log.i(TAG, "noise suppression ${ns.id}: WebRTC filter ${if (want.noiseSuppression) "on" else "off"}, microphone published again")
            }
            refresh(r)
        }
    }

    /** How loud the others are (Prefs.volume, 2.9, as on the web page): 50 % is the level before (gain 1),
     *  100 % twice as loud. Up to 50 % WebRTC lowers each voice received ([voiceGain]). Above it each voice stays at
     *  its own level and [PlayoutLimiter] raises what plays ([boost]) and keeps it under full scale (2.21): WebRTC's
     *  own volume above 1 cut loud syllables flat. */
    private fun gain() = Prefs(this).volume / 50.0
    private fun voiceGain() = gain().coerceAtMost(1.0)
    private fun boost() = gain().coerceAtLeast(1.0).toFloat()

    private fun applyVolume(r: Room) {
        val g = voiceGain()
        limiter?.boost = boost()
        var n = 0
        for (p in r.remoteParticipants.values) {
            for ((_, t) in p.audioTrackPublications) {
                (t as? RemoteAudioTrack)?.let { it.setVolume(g); n++ }
            }
        }
        Log.i(TAG, "volume ${Prefs(this).volume}% (each voice x$g, then x${boost()} with the limiter) on $n voice(s)")
    }

    /** Caller holds [mic]. The next publish and the live sender both follow [target]. */
    private suspend fun setSenderBitrate(r: Room) {
        val bps = target()
        r.audioTrackPublishDefaults = AudioTrackPublishDefaults(bps, dtx, red, false)
        Voice.bitrate.value = bps
        val lp = r.localParticipant
        val track = lp.getTrackPublication(Track.Source.MICROPHONE)?.track as? LocalAudioTrack ?: return
        if (Sender.setMaxBitrate(track, bps)) {
            Log.i(TAG, "microphone bitrate now $bps")
            return
        }
        Log.w(TAG, "live bitrate change failed, publishing the microphone again at $bps")
        val on = lp.isMicrophoneEnabled
        unpublishMic(lp, track)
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
        seal?.close() // first: the recording thread must not wait on it while the room is taken apart
        seal = null
        sealSeen = null
        sealJob?.cancel()
        sealJob = null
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
            val proc = rnn
            Handler(Looper.getMainLooper()).postDelayed({ runCatching { r.release() }; proc?.release() }, 1500)
        }
        rnn = null
        limiter = null
        nsPending = false
        hold.clear()
        runCatching { (getSystemService(Context.AUDIO_SERVICE) as AudioManager).mode = AudioManager.MODE_NORMAL }
        letGo()
        sfxRelease()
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
