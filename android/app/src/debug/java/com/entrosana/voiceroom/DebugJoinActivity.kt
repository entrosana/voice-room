package com.entrosana.voiceroom

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import org.json.JSONObject

/** Debug builds only: join a test room with a given LiveKit URL and token (and optionally a notify grant), skipping join.php. */
class DebugJoinActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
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
