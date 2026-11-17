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
 * sound instead of the emulator's silent microphone), --ez selftest true (key derivation check) and
 * --ez clip true (logs what the clipboard holds: Android 10+ lets only the focused app read it).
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
        if (intent.hasExtra("fake_voice")) DebugHooks.setFakeVoice(this, intent.getBooleanExtra("fake_voice", false))
        intent.getStringExtra("fake_sound")?.let { DebugHooks.setFakeSound(this, it) } // noise | mix | voice (2.9)
        intent.getStringExtra("ns")?.let { Prefs(this).ns = NoiseMode.of(it) } // off | standard | strong, before joining (2.9)
        if (intent.getBooleanExtra("selftest", false)) Thread { DebugHooks.selfTest() }.start()
        val url = intent.getStringExtra("lk_url")
        val token = intent.getStringExtra("lk_token")
        if (url != null && token != null && Voice.phase.value == Voice.Phase.IDLE) {
            Voice.phase.value = Voice.Phase.JOINING
            VoiceService.join(this, JSONObject().put("url", url).put("token", token).put("red", false).put("grant", intent.getStringExtra("lk_grant").orEmpty()))
        }
        startActivity(Intent(this, MainActivity::class.java))
        finish()
    }
}
