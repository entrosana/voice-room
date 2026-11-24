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
    /** The host of the links people share: personal (#k=...) and rooms (#games, #annas-room-x0123456789, #r=<id>). */
    const val LINK_HOST = "voice.entrosana.com"
    /** https://voice.entrosana.com. Only a debug build can be pointed at a test server
     *  (gradle -Psite=http://10.0.2.2:8791, build.gradle.kts); release builds have this fixed. */
    val BASE: String = BuildConfig.SITE.trimEnd('/')
    val HOST: String = BASE.toHttpUrl().host
    val JOIN = "$BASE/join.php"
    val NOTIFY = "$BASE/notify.php"
    /** The owner's in-room controls (2.14): GET = whom the owner muted, POST = mute, unmute, remove. */
    val OWNER = "$BASE/owner.php"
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
    const val NAME_TAKEN = "That name is taken. Choose another one."
    const val NEED_CURRENT = "Enter your current password to save changes."
    const val WRONG_CURRENT = "Wrong current password."
    const val SAVED = "Saved."
    const val SAVED_PW = "Saved. On your other devices, log in again with the new password."

    // rooms (2.7)
    const val UNLOCKING = "Unlocking…"
    const val ROOM_GONE = "That room is closed or no longer exists."
    const val OPEN_ROOM = "Open room: no password needed."
    const val NAME_LOGIN = "That name belongs to an individual login. Log in with it, or choose another name."
    const val NAME_USED = "Someone already uses that name right now. Choose another one."
    const val NAME_ROOM = "That name belongs to a room. Choose another one."
    const val BAD_ROOM_NAME = "The name must be 1 to 32 characters."
    const val DIDNT_WORK = "That didn't work."
    const val OWNER_ENDED = "Your owner sign-in has ended on this phone. Log out and log in again to mute or remove."
    const val PRIV_NOTE = "Private room, end-to-end encrypted: its password never leaves this device."
    const val ENC_NOTE = "End-to-end encrypted: its password never leaves this device."
    // what a room is, in the picker (the web page's badges)
    const val B_PRIVATE = "Private"
    const val B_ENCRYPTED = "Encrypted"
    const val B_OPEN = "Open"
    const val B_PASSWORD = "Password"
    const val B_UNLISTED = "Unlisted"
    const val B_YOURS = "Yours"
    const val PRIV_IS_LISTED = "Everyone sees it in the room list."
    const val PRIV_IS_UNLISTED = "Only people with its link find it."
    const val PRIV_LIST = "Show it in the room list"
    const val PRIV_UNLIST = "Hide it from the room list"
    const val PRIV_LISTED_NOW = "Your room is in the room list now: everyone sees it."
    const val PRIV_UNLISTED_NOW = "Your room is hidden from the room list now: only people with its link find it."

    fun linkCopied(name: String) = "Link to $name copied."
    const val OPEN_PRIV_NOTE = "Open room: no password needed. Not end-to-end encrypted."
    const val E2EE_FAIL = "Encryption isn't working, so the others can't hear you. Leave and join again."
    const val PRIV_ABOUT = "With a password, only people who have it can hear your room, the owner included: the password never leaves your device, and the audio is end-to-end encrypted. Without one, your room is open: anyone with its link can join, and it is not encrypted. Send the link (and the password) to whoever you want in it."
    const val PRIV_IS_OPEN = "Right now your room is open: no password, not encrypted."
    const val PRIV_IS_LOCKED = "Right now your room has a password and is end-to-end encrypted."
    const val PRIV_ASK_OPEN = "Without a password, anyone with the link can join your room and listen, and it is not end-to-end encrypted. Make it open?"
    const val PRIV_CREATED = "Your private room is ready. Send its link and password to whoever you want in it."
    const val PRIV_MADE_OPEN = "Your open room is ready. Anyone with its link can join."
    const val PRIV_NOW_OPEN = "Your room is open now. Everyone who was in it was disconnected."
    const val PRIV_LOCKED = "Your room has a password now and is end-to-end encrypted. Everyone who was in it was disconnected."
    const val PRIV_CHANGED = "New password set. Everyone who was in your room was disconnected."
    const val NOTHING_CHANGED = "Nothing changed."

    fun privNamed(name: String) = "Saved. Your room is called $name now; its link changed with it, and the old link still works."
    const val PRIV_DELETED = "Your private room is deleted."
    const val COPIED = "Link copied."

    fun inIt(n: Int) = when (n) { 0 -> "Nobody in it"; 1 -> "1 person in it"; else -> "$n people in it" } // as the web page

    // noise suppression (2.9, the web page's words)
    const val NS_OFF = "Nothing is filtered: for music or a quiet room."
    const val NS_STANDARD = "The standard filter: steady noise like a fan."
    const val NS_STRONG = "Keeps your voice, drops typing, fans and traffic. Runs on this phone."

    // contacts and calls (2.18, the web page's words)
    const val CALL_OVER = "This call is over."
    const val MIC_NEEDED_CALL = "Voice Room needs the microphone to answer: allow it, then tap Answer again."
    fun cSent(name: String) = "Request sent to $name. Once they accept, you're in each other's contacts."
    fun cConnected(name: String) = "$name had asked you too: you are connected now."
    fun cAccepted(name: String) = "$name is in your contacts now."
    fun cRemoved(name: String) = "$name is no longer in your contacts."
    fun cAskRemove(name: String) = "Remove $name from your contacts? You go from theirs too."
    const val C_SELF = "That's your own name."
    const val C_ALREADY = "You are connected already."
    const val C_FULL = "Too many: at most 200 contacts and 20 open requests."
    const val C_GONE = "That request is no longer there."
    const val C_NOT_PAIR = "you're not in their contacts" // the owner sees every account (owner, 2026-11-24: «Owner sees all also»)
    const val C_OWNER = "As the owner you see everyone with an individual login here, and you can call any of them. They see you once you are in each other's contacts."
    const val CALLS_TOO_MANY = "You have rung 30 times in the last hour. Please try again later."
    const val CALL_NOT_IN = "You can call only from inside this room, logged in as yourself."
    const val CALL_BUSY = "Couldn't check the room just now. Please try again."
    const val CALL_NONE = "No contacts yet. Add people under Contacts in your menu, outside the room; once they accept, you can call them here."
    val CALL_STATE = mapOf(
        "ringing" to "Ringing…", "answering" to "Answering…", "answered" to "Joined", "declined" to "Declined",
        "missed" to "No answer", "cancelled" to "Hung up", "gone" to "Over", "here" to "Already in this room",
        "not_contact" to "Not in your contacts",
    )
}

/** Noise suppression (2.9, as on the web page): Off; Standard = WebRTC's own filter (what 2.8 had);
 *  Strong = RNNoise (Rnnoise.kt) with WebRTC's filter off, so the two don't work on the same sound. */
enum class NoiseMode(val id: String, val info: String) {
    OFF("off", T.NS_OFF),
    STANDARD("standard", T.NS_STANDARD),
    STRONG("strong", T.NS_STRONG);

    companion object {
        fun of(id: String?): NoiseMode = values().firstOrNull { it.id == id } ?: STANDARD
    }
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

    /** Noise suppression (2.9); Strong only where the RNNoise library loaded. */
    var ns: NoiseMode
        get() = NoiseMode.of(sp.getString("ns", null)).let { if (it == NoiseMode.STRONG && !Rnnoise.loaded) NoiseMode.STANDARD else it }
        set(v) = sp.edit().putString("ns", v.id).apply()

    /** "Options" in the room open (2.12): remembered like the settings inside it; folded by default. */
    var optsOpen: Boolean
        get() = sp.getBoolean("optsOpen", false)
        set(v) = sp.edit().putBoolean("optsOpen", v).apply()

    /** How loud the others are, 0–100 (2.9): 50 = as before (gain 1), 100 = twice as loud. */
    var volume: Int
        get() = sp.getInt("volume", 50).coerceIn(0, 100)
        set(v) = sp.edit().putInt("volume", v.coerceIn(0, 100)).apply()

    /** The room chosen last (join.php room id); the main room when it is gone. */
    var room: String
        get() = sp.getString("room", null)?.takeIf { RoomInfo.validId(it) } ?: RoomInfo.MAIN
        set(v) = sp.edit().putString("room", v).apply()

    /** The room a link brought (2.8): the only one sent as "want", so an unlisted room stays in the list
     *  across app starts for a guest who came by its link. Forgotten on logout. "" = none. */
    var linkRoom: String
        get() = sp.getString("linkRoom", null)?.takeIf { RoomInfo.validId(it) && it != RoomInfo.MAIN }.orEmpty()
        set(v) = sp.edit().putString("linkRoom", v).apply()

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
        Login.load(Prefs(this)) // 2.18: a ring, or the registration at start, needs to know the account
        Notify.channel(this) // exists before the first join note, which Android may draw itself
        Calls.channels(this) // and the calls' channels before the first ring
        Notify.startup(this) // 2.7: registered with Google (Firebase) only while wanted (2.18: or calls for an account)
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

    /** 2.17.1, the owner dashboard in the app (OwnerDashboardActivity): the cookie [name], if it still counts. */
    @Synchronized
    fun get(name: String): Cookie? = jar[name]?.takeIf { it.expiresAt > System.currentTimeMillis() }

    @Synchronized
    fun remove(name: String) {
        if (jar.remove(name) != null) persist()
    }

    /** The dashboard page renewed the cookie [name] (or set it, signed in there): the new value, kept as the
     *  old one was (lasting or not); one the app didn't have is kept while the app runs, like a session cookie. */
    @Synchronized
    fun keep(name: String, value: String) {
        val old = jar[name]
        if (old?.value == value) return
        jar[name] = Cookie.Builder().name(name).value(value).hostOnlyDomain(Site.HOST).path(old?.path ?: "/").apply {
            if (old != null && old.persistent) expiresAt(old.expiresAt)
            if (old == null || old.secure) { if (Site.BASE.startsWith("https:")) secure() }
            httpOnly()
        }.build()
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
    suspend fun post(url: String, body: JSONObject): JSONObject = call(request(url).post(body.toString().toRequestBody(json)).build())

    /** GET, answer JSON (2.14: owner.php, whom the owner muted). */
    suspend fun get(url: String): JSONObject = call(request(url).get().build())

    private fun request(url: String) = Request.Builder().url(url).header("User-Agent", "VoiceRoom-Android/" + BuildConfig.VERSION_NAME)

    private suspend fun call(req: Request): JSONObject = withContext(Dispatchers.IO) {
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

    /** Which room you are in (join.php room_id / room_name), whether it is end-to-end encrypted, and
     *  whether it is your own private room (2.8: then you mute and remove the others in it). */
    data class Where(val id: String, val name: String, val e2ee: Boolean, val mine: Boolean = false, val link: String? = null) {
        companion object {
            val MAIN = Where(RoomInfo.MAIN, "Main room", false)
        }
    }

    val where = MutableStateFlow(Where.MAIN)

    /** A private room's frame key, handed from the screen to the room service in memory only:
     *  an Intent would carry it through Android's system server. Taken (and cleared) by the service. */
    @Volatile
    var key: String? = null

    @Volatile
    var room: Room? = null
}
