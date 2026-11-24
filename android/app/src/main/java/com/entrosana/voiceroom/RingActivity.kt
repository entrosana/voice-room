package com.entrosana.voiceroom

import android.Manifest
import android.app.KeyguardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * 2.18: a call ringing for you (Calls), also over the lock screen: "<name> is calling you", the room, Decline
 * and Answer. Answer asks join.php for the room (the call is the invitation: no password, except for an
 * end-to-end encrypted room, whose password is typed here and turned into its proof and key on the phone,
 * as for joining it), then MainActivity enters it, leaving the room you are in first.
 */
class RingActivity : AppCompatActivity() {
    companion object {
        const val SHOW = "com.entrosana.voiceroom.RING_SHOW"
        const val ANSWER = "com.entrosana.voiceroom.RING_ANSWER"
    }

    private var id = ""
    private var salt = ""
    private var iter = 0
    private var busy = false
    private var picked = false // answered here: the ring's end is our own doing, the screen stays for the password
    private lateinit var nameV: TextView
    private lateinit var roomV: TextView
    private lateinit var msgV: TextView
    private lateinit var pwBox: View
    private lateinit var pwIn: EditText
    private lateinit var acts: View

    private val askMic = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) answer(null, null) else say(T.MIC_NEEDED_CALL, true)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        } else {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        setContentView(R.layout.activity_ring)
        Login.load(Prefs(this))
        nameV = findViewById(R.id.ringName)
        roomV = findViewById(R.id.ringRoom)
        msgV = findViewById(R.id.ringMsg)
        pwBox = findViewById(R.id.ringPwBox)
        pwIn = findViewById(R.id.ringPw)
        acts = findViewById(R.id.ringActs)
        findViewById<View>(R.id.ringDecline).setOnClickListener { decline() }
        findViewById<View>(R.id.ringAnswer).setOnClickListener { answerTapped() }
        findViewById<View>(R.id.ringJoin).setOnClickListener { unlock() }
        pwIn.setOnEditorActionListener { _, a, _ -> if (a == EditorInfo.IME_ACTION_GO) { unlock(); true } else false }
        take(intent)
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                launch { Calls.ended.collect { if (it == id && !picked) finish() } } // over elsewhere, or missed
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        take(intent)
    }

    private fun take(i: Intent?) {
        val call = i?.getStringExtra("call").orEmpty()
        if (call.isEmpty()) { finish(); return }
        if (call != id) {
            id = call
            salt = ""
            picked = false
            busy = false
            pwBox.visibility = View.GONE
            acts.visibility = View.VISIBLE
            say(null)
        }
        val answer = i?.action == ANSWER
        val r = Calls.rings.value[id]
        if (r != null) {
            fill(r)
            if (answer) answerTapped()
            return
        }
        // not known in this process (Android may have restarted the app since the ring): join.php knows
        nameV.text = ""
        roomV.text = ""
        lifecycleScope.launch {
            val f = runCatching { Calls.incoming() }.getOrNull()?.firstOrNull { it.id == id }
            if (f == null) { // over already
                say(T.CALL_OVER, false)
                acts.visibility = View.GONE
                delay(1800)
                finish()
                return@launch
            }
            fill(f)
            if (answer) answerTapped()
        }
    }

    private fun fill(r: Calls.Ring) {
        nameV.text = r.who
        roomV.text = r.where
    }

    private fun say(text: String?, err: Boolean = false) {
        msgV.visibility = if (text.isNullOrEmpty()) View.GONE else View.VISIBLE
        msgV.text = text.orEmpty()
        msgV.setTextColor(getColor(if (err) R.color.warn else R.color.muted))
    }

    private fun answerTapped() {
        if (busy) return
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            askMic.launch(Manifest.permission.RECORD_AUDIO)
            return
        }
        answer(null, null)
    }

    private fun answer(auth: String?, key: String?) {
        if (busy || id.isEmpty()) return
        busy = true
        picked = true
        val r = Calls.rings.value[id]
        if (r != null) Calls.gone(this, id, "answered") // the ring stops while it connects
        say(if (auth != null) T.UNLOCKING else T.CHECKING)
        lifecycleScope.launch {
            try {
                val j = Calls.answer(id, Prefs(this@RingActivity).device, auth)
                Calls.answered = Calls.Answered(j, key)
                (getSystemService(KEYGUARD_SERVICE) as KeyguardManager).let { km ->
                    if (Build.VERSION.SDK_INT >= 26 && km.isKeyguardLocked) km.requestDismissKeyguard(this@RingActivity, null)
                }
                startActivity(
                    Intent(this@RingActivity, MainActivity::class.java).setAction(MainActivity.ACTION_ENTER)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
                )
                finish()
            } catch (e: ApiError) {
                busy = false
                when {
                    e.status == 401 && e.code == "auth" && e.body.has("salt") -> { // an encrypted room: its password here
                        salt = e.body.optString("salt")
                        iter = e.body.optInt("iter")
                        if (!PrivateKey.acceptable(salt, iter)) { say(T.SERVER, true); return@launch }
                        acts.visibility = View.GONE
                        pwBox.visibility = View.VISIBLE
                        say(null)
                        pwIn.requestFocus()
                    }
                    e.status == 401 && e.code == "auth" -> { say(T.WRONG_PW, true); pwIn.selectAll() }
                    e.status == 401 -> { say(T.LOGGED_OUT, true); over() }
                    e.status == 409 && e.code == "over" -> { say(T.CALL_OVER, false); over() }
                    e.status == 409 -> say(T.FULL, true)
                    e.status == 404 -> { say(T.ROOM_GONE, true); over() }
                    e.status == 429 -> say(T.LIMITED, true)
                    else -> say(T.SERVER, true)
                }
            } catch (e: Exception) {
                busy = false
                say(T.NETWORK, true)
            }
        }
    }

    private fun over() {
        acts.visibility = View.GONE
        pwBox.visibility = View.GONE
        lifecycleScope.launch { delay(2500); finish() }
    }

    private fun unlock() {
        if (busy || salt.isEmpty()) return
        val pw = pwIn.text.toString()
        if (pw.isEmpty()) { pwIn.requestFocus(); return }
        say(T.UNLOCKING)
        lifecycleScope.launch {
            val k = withContext(Dispatchers.Default) { PrivateKey.derive(pw, salt, iter) } // PBKDF2, about a second
            answer(k.auth, k.key)
        }
    }

    private fun decline() {
        if (id.isEmpty()) { finish(); return }
        Calls.declineNow(this, id)
        finish()
    }
}
