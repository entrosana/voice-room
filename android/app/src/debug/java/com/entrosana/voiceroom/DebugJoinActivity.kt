package com.entrosana.voiceroom

import android.app.Activity
import android.content.ClipboardManager
import android.content.Intent
import android.os.Bundle
import android.util.Log
import org.json.JSONObject

/**
 * Debug builds only: join a test room with a given LiveKit URL and token (and optionally a notify
 * grant), skipping join.php. Also the switches of DebugHooks: --ez fake_voice true|false (a test
 * sound instead of the emulator's silent microphone), --ez selftest true (key derivation check),
 * --ei jank_ms 300 (keeps the main thread busy, 0 = off), --ez no_seal true|false (a private room's
 * microphone seal off: the bench's control run), --ei seal_probe_ms N (the seal's probe: wait N ms more, -1 = off),
 * --es simulate full_reconnect (the server rebuilds this connection, see DebugHooks.simulate),
 * --ez clip true (logs what the clipboard holds: Android 10+ lets only the focused app read it) and (2.18)
 * --es push <base64url of {"type":"call",...}> (an FCM data message as notify.php sends it, handed to the app
 * as PushService would: the bench has no Firebase; nothing else happens, no screen comes up). Base64, because
 * the device's shell takes the quotes out of JSON typed on its command line.
 * Audio plan 2026-11-25 (2.20): --ez render_probe true|false (DebugHooks.render: when incoming clicks set off for the
 * loudspeaker and, from 2.21, the playout limiter's levels, from the next join) and, for a join with lk_url and lk_token,
 * --ez dtx true|false (as join.php's field).
 */
class DebugJoinActivity : Activity() {
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus || !intent.getBooleanExtra("clip", false)) return
        val c = getSystemService(ClipboardManager::class.java)?.primaryClip
        Log.i("VoiceRoomDebug", "clipboard: " + (c?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text ?: "(empty)"))
        finish()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (intent.getBooleanExtra("clip", false)) return // read once focused (onWindowFocusChanged), then gone
        intent.getStringExtra("push")?.let { b64 ->
            val j = JSONObject(String(android.util.Base64.decode(b64, android.util.Base64.URL_SAFE or android.util.Base64.NO_WRAP), Charsets.UTF_8))
            val d = j.keys().asSequence().associateWith { j.optString(it) }
            Log.i("VoiceRoomDebug", "push: ${d["type"]}")
            when (d["type"]) {
                "call" -> Calls.onRing(applicationContext, d)
                "call_end" -> Calls.onRingEnd(applicationContext, d)
            }
            finish()
            return
        }
        if (intent.hasExtra("fake_voice")) DebugHooks.setFakeVoice(this, intent.getBooleanExtra("fake_voice", false))
        intent.getStringExtra("fake_sound")?.let { DebugHooks.setFakeSound(this, it) } // noise | mix | voice (2.9)
        intent.getStringExtra("ns")?.let { Prefs(this).ns = NoiseMode.of(it) } // off | standard | strong, before joining (2.9)
        if (intent.getBooleanExtra("selftest", false)) Thread { DebugHooks.selfTest() }.start()
        if (intent.hasExtra("jank_ms")) DebugHooks.setJank(intent.getIntExtra("jank_ms", 0)) // a busy main thread (bench)
        if (intent.hasExtra("no_seal")) DebugHooks.setSealOff(this, intent.getBooleanExtra("no_seal", false)) // control run (2.14)
        if (intent.hasExtra("seal_probe_ms")) DebugHooks.setSealProbe(this, intent.getIntExtra("seal_probe_ms", 0)) // see DebugHooks.beforeUnseal
        if (intent.hasExtra("render_probe")) DebugHooks.setRenderProbe(this, intent.getBooleanExtra("render_probe", false)) // audio plan 2026-11-25
        intent.getStringExtra("simulate")?.let { DebugHooks.simulate(it) } // full_reconnect | node_failure | migration | server_leave
        val url = intent.getStringExtra("lk_url")
        val token = intent.getStringExtra("lk_token")
        if (url != null && token != null && Voice.phase.value == Voice.Phase.IDLE) {
            Voice.phase.value = Voice.Phase.JOINING
            VoiceService.join(
                this,
                JSONObject().put("url", url).put("token", token).put("red", false).put("dtx", intent.getBooleanExtra("dtx", true))
                    .put("grant", intent.getStringExtra("lk_grant").orEmpty()),
            )
        }
        startActivity(Intent(this, MainActivity::class.java))
        finish()
    }
}
