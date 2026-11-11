package com.entrosana.voiceroom

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import io.livekit.android.room.Room
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.security.SecureRandom
import java.util.concurrent.TimeUnit

/**
 * The website hands out join tokens (join.php) and join notifications
 * (notify.php). The room itself runs here, in the app, through the LiveKit SDK.
 */
object Site {
    const val HOST = "voice.entrosana.com"
    const val BASE = "https://$HOST"
    const val JOIN = "$BASE/join.php"
    const val NOTIFY = "$BASE/notify.php"
}

/** English only. Same texts as the web page (app.js T), worded for an app where a browser differs. */
object T {
    const val CHECKING = "Checking…"
    const val CONNECTING = "Connecting…"
    const val CONNECTED = "Connected"
    const val RECONNECTING = "Reconnecting…"
    const val MUTE = "Mute"
    const val UNMUTE = "Unmute"
    const val YOU = "you"
    const val MUTED = "muted"
    const val LEAVE = "Leave"
    const val WRONG_PW = "Wrong password."
    const val LIMITED = "Too many wrong attempts. Try again in 15 minutes."
    const val BAD_NAME = "Please enter a name (32 characters max)."
    const val SERVER = "Something went wrong on the server. Please try again."
    const val NETWORK = "No connection to the server."
    const val FULL = "The room is full."
    const val CONNECT_FAIL = "Couldn't connect to the room. Some work or school Wi-Fi blocks the ports it needs; mobile data usually works."
    const val MIC_NEEDED = "Voice Room needs the microphone so the others can hear you. Tap Join and allow it."
    const val MIC_SETTINGS = "The microphone is switched off for Voice Room. Tap here to open the settings and allow it."
    const val MIC_DENIED = "No microphone access, so the others can't hear you. Allow the microphone for Voice Room in your phone's settings and join again."
    const val MIC_BUSY = "Another app is using the microphone, so the others can't hear you. Close it, then tap Unmute."
    const val LEFT_SELF = "You left the room."
    const val REMOVED = "You were removed from the room."
    const val LOST = "Connection lost."
    const val LOGGED_OUT = "Your login no longer works, so you were logged out. Log in again, or join with name and room password."
    const val BAD_LOGIN = "Wrong name or password."
    const val BAD_LINK = "That personal link doesn't work. Ask the owner for a new one."
    const val LINK_USED = "This link was already used to choose a password. Log in with your name and that password."
    const val PW_SHORT = "Please enter a password."
    const val PW_MISMATCH = "The two passwords don't match."
    const val PW_SAVED = "Password saved. You are logged in."
    const val NAME_TAKEN = "Someone already has that name. Choose another one."
    const val NEED_CURRENT = "Enter your current password to save changes."
    const val WRONG_CURRENT = "Wrong current password."
    const val SAVED = "Saved."
    const val SAVED_PW = "Saved. On your other devices, log in again with the new password."
}

/** Your own microphone quality, as on the web page: the bitrate, and the fallback on a weak link. */
enum class Quality(val id: String, val high: Int, val low: Int) {
    SAVER("saver", 24_000, 16_000),
    STANDARD("standard", 48_000, 24_000),
    HIGH("high", 96_000, 48_000);

    companion object {
        fun of(id: String?): Quality = values().firstOrNull { it.id == id } ?: STANDARD
    }
}

/** What this phone remembers (the web page keeps the same things in localStorage). */
class Prefs(ctx: Context) {
    private val sp = ctx.applicationContext.getSharedPreferences("voice", Context.MODE_PRIVATE)

    /** Random id for this install, sent with each join (notifications are per device). */
    val device: String
        get() = sp.getString("device", null) ?: newDevice().also { sp.edit().putString("device", it).apply() }

    var name: String
        get() = sp.getString("name", "") ?: ""
        set(v) = sp.edit().putString("name", v).apply()

    var quality: Quality
        get() = Quality.of(sp.getString("quality", null))
        set(v) = sp.edit().putString("quality", v.id).apply()

    /** Notifications and Bluetooth are asked for once; the microphone whenever it is missing. */
    var askedOptional: Boolean
        get() = sp.getBoolean("askedOptional", false)
        set(v) = sp.edit().putBoolean("askedOptional", v).apply()

    fun savedLogin(): Pair<String, String>? {
        val t = sp.getString("login", null) ?: return null
        return t to (sp.getString("loginName", "") ?: "")
    }

    fun saveLogin(token: String, name: String) = sp.edit().putString("login", token).putString("loginName", name).apply()

    fun clearLogin() = sp.edit().remove("login").remove("loginName").apply()

    /** The link-as-login of the first 2.0 build, before people chose their own passwords. */
    fun dropOldKey() = sp.edit().remove("key").remove("keyName").apply()

    private fun newDevice(): String {
        val b = ByteArray(12)
        SecureRandom().nextBytes(b)
        return b.joinToString("") { "%02x".format(it) }
    }
}

/**
 * Personal login (join.php since 2026-11-09): someone the owner invites gets a
 * personal link that works once, to choose their own password; after that
 * they log in with name + password on any device. Each login is a device
 * login (a token) with no expiry: it lasts until they log out here or the
 * owner removes them. "Remember me" keeps it on this phone (Prefs); without
 * it the login lasts until the app is closed, like sessionStorage on the web.
 */
object Login {
    var token: String? = null
        private set
    var name: String? = null
        private set
    var remembered = false
        private set
    private var loaded = false

    fun load(p: Prefs) {
        if (loaded) return
        loaded = true
        p.dropOldKey()
        p.savedLogin()?.let { (t, n) -> token = t; name = n; remembered = true }
    }

    fun set(p: Prefs, newToken: String?, newName: String?, remember: Boolean) {
        p.clearLogin()
        token = newToken
        name = if (newToken != null) newName.orEmpty() else null
        remembered = newToken != null && remember
        if (newToken != null && remember) p.saveLogin(newToken, name.orEmpty())
    }

    private val link = Regex("#k=([A-Za-z0-9_-]{20,64})")

    /** The key of a personal link (https://voice.entrosana.com/#k=...) pasted somewhere. */
    fun linkKey(s: String): String? = link.find(s)?.groupValues?.get(1)
}

/** Sets up what every part of the app needs, also when Firebase starts the process. */
class VoiceApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Cookies.init(this)
        Notify.channel(this) // exists before the first join note, which Android may draw itself
    }
}

/**
 * Cookies for voice.entrosana.com only: the owner's sign-in (vr_owner,
 * HttpOnly) that join.php sets when the owner logs in through the corner.
 * Kept on the phone when the server makes it a lasting cookie (Remember me),
 * otherwise only while the app runs, like a browser session cookie.
 */
object Cookies : CookieJar {
    private val jar = LinkedHashMap<String, Cookie>()
    private var sp: SharedPreferences? = null
    private val home = Site.BASE.toHttpUrl()

    @Synchronized
    fun init(ctx: Context) {
        if (sp != null) return
        val p = ctx.applicationContext.getSharedPreferences("cookies", Context.MODE_PRIVATE)
        sp = p
        val now = System.currentTimeMillis()
        for (v in p.getStringSet("kept", emptySet()).orEmpty()) {
            Cookie.parse(home, v)?.takeIf { it.expiresAt > now }?.let { jar[it.name] = it }
        }
    }

    @Synchronized
    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        if (url.host != Site.HOST) return
        val now = System.currentTimeMillis()
        for (c in cookies) if (c.expiresAt <= now) jar.remove(c.name) else jar[c.name] = c
        persist()
    }

    @Synchronized
    override fun loadForRequest(url: HttpUrl): List<Cookie> {
        if (url.host != Site.HOST) return emptyList()
        val now = System.currentTimeMillis()
        return jar.values.filter { it.expiresAt > now && it.matches(url) }
    }

    @Synchronized
    fun clear() {
        jar.clear()
        persist()
    }

    private fun persist() {
        sp?.edit()?.putStringSet("kept", jar.values.filter { it.persistent }.map { it.toString() }.toSet())?.apply()
    }
}

class ApiError(val status: Int, val code: String, val body: JSONObject) : Exception("HTTP $status $code")

object Api {
    private val http = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(15, TimeUnit.SECONDS)
        .callTimeout(20, TimeUnit.SECONDS)
        .cookieJar(Cookies) // the owner's sign-in cookie
        .build()
    private val json = "application/json".toMediaType()

    /** POST JSON, answer JSON. Not on the main thread: OkHttp's execute() blocks. */
    suspend fun post(url: String, body: JSONObject): JSONObject = withContext(Dispatchers.IO) {
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", "VoiceRoom-Android/" + BuildConfig.VERSION_NAME)
            .post(body.toString().toRequestBody(json))
            .build()
        http.newCall(req).execute().use { r ->
            val text = r.body?.string().orEmpty()
            val j = try { JSONObject(text) } catch (e: Exception) { JSONObject() }
            if (!r.isSuccessful) throw ApiError(r.code, j.optString("error"), j)
            j
        }
    }
}

/** State shared by the room service and the screen (same process). */
object Voice {
    enum class Phase { IDLE, JOINING, LIVE, RECONNECTING }

    data class Msg(val text: String, val error: Boolean)

    val phase = MutableStateFlow(Phase.IDLE)
    val joinMsg = MutableStateFlow<Msg?>(null)
    val roomMsg = MutableStateFlow<Msg?>(null)
    val muted = MutableStateFlow(false)
    /** "Your microphone": the device in use, readable ("Bluetooth · <name>", "Phone mic +
     *  loudspeaker", ...), and every device the phone offers now. */
    val output = MutableStateFlow("")
    val outputs = MutableStateFlow<List<String>>(emptyList())
    /** What your microphone sends now, and whether that is the weak-link fallback. */
    val bitrate = MutableStateFlow(0)
    val degraded = MutableStateFlow(false)

    @Volatile
    var room: Room? = null
}
