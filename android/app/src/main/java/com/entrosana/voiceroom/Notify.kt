package com.entrosana.voiceroom

import android.annotation.SuppressLint
import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.util.Base64
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.google.android.gms.tasks.Task
import com.google.firebase.FirebaseApp
import com.google.firebase.installations.FirebaseInstallations
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/**
 * "Tell me when someone joins" for the app (2026-11-09), the counterpart of the
 * web page's Web Push: this phone's Firebase Cloud Messaging token is
 * registered with notify.php, which sends through FCM when someone joins
 * (voice-data/fcm.php). Like on the web, registering needs the "grant" from
 * the last join (valid 30 days), so the switch lives in the room.
 *
 * 2.18, calls (CALLS.md): the same registration also rings for calls to the account logged in here ("Calls
 * ring here": on unless switched off, owner 2026-11-24 «Standard is on for call switch», after «Add option to let
 * calls ring»; so a phone logged in with calls on registers at login), so it is there while join notes are on,
 * or while an account is logged in with calls on; notify.php keeps both choices with it ("joins", "calls") and that this app draws its own
 * ring screen ("caps": ["call"]). Logged in, the account's own proof ("listen", join.php) registers, so no
 * join is needed first; a guest still needs the proof of a join. [sync] brings it in line after every change.
 */
object Notify {
    private const val TAG = "VoiceRoomNotify"
    // 2.9: join notes sound the plop (res/raw/plopp_join; owner 2026-11-17 «create plopp sound for some one
    // joining», «use this as plop sound»). A channel's sound can't be changed once it exists, so a new id;
    // the old one is deleted, and FCM's notes, which still name "joins", fall back to the manifest's
    // default channel, which is this one. Apps up to 2.8 keep "joins" with the phone's sound.
    private const val CHANNEL = "joins_plopp"
    private const val OLD_CHANNEL = "joins"
    // A join to the room you are in (owner 2026-11-17: «Make notifications when someone enters the room i am in»):
    // shown like the others but without a sound, because the room plays its plop. FCM's notes name it when the
    // server knows you are in that room (fcm.php "quiet"); older apps don't have it and fall back to the default.
    private const val QUIET_CHANNEL = "joins_quiet"
    /** "Calls ring here" before it is switched on or off on this phone: on, as in every app (owner 2026-11-24:
     *  «Standard is on for call switch», after «Add option to let calls ring»: the switch, under "Name and
     *  password", turns it off). On means the phone registers with Firebase at login. One place to change it. */
    const val CALLS_DEFAULT = true
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val lock = Mutex() // one sync at a time

    class Fail(val text: String) : Exception(text)

    private fun sp(ctx: Context) = ctx.getSharedPreferences("notify", Context.MODE_PRIVATE)

    /** Firebase is built into this APK (res/values/firebase.xml). */
    fun available(ctx: Context): Boolean = runCatching { FirebaseApp.getApps(ctx).isNotEmpty() }.getOrDefault(false)

    /** Join notes ("Tell me when someone joins") are switched on here. */
    fun isOn(ctx: Context) = sp(ctx).getBoolean("on", false)

    /** "Calls ring here" (2.18): on unless switched off on this phone ([CALLS_DEFAULT]). */
    fun callsOn(ctx: Context) = sp(ctx).getBoolean("calls", CALLS_DEFAULT)

    /** Notifications allowed for the app (Android 13+ asks; the user can switch them off on any version). */
    fun allowed(ctx: Context) = NotificationManagerCompat.from(ctx).areNotificationsEnabled()

    private fun wantCalls(ctx: Context) = Login.token != null && callsOn(ctx) && allowed(ctx)

    /** This phone wants to be registered: join notes on, or calls for an account logged in here. */
    fun wanted(ctx: Context) = isOn(ctx) || wantCalls(ctx)

    /** Registered with the server for calls (the account's rings reach this phone when the app is closed). */
    fun callsRegistered(ctx: Context) = sp(ctx).getString("flags", "").orEmpty().contains('c') && sp(ctx).getString("sid", "").orEmpty().isNotEmpty()

    /** The proof of the last join, from join.php. */
    fun saveGrant(ctx: Context, grant: String) {
        if (grant.isNotEmpty()) sp(ctx).edit().putString("grant", grant).putLong("grantAt", System.currentTimeMillis()).apply()
    }

    private fun grant(ctx: Context): String {
        val p = sp(ctx)
        val fresh = System.currentTimeMillis() - p.getLong("grantAt", 0) < 29L * 24 * 3600 * 1000
        return if (fresh) p.getString("grant", "").orEmpty() else ""
    }

    /** Whose a proof is ("p": a person id, "owner", "" for the room password). */
    private fun grantWho(g: String): String = runCatching {
        JSONObject(String(Base64.decode(g.substringBefore('.'), Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP), Charsets.UTF_8)).optString("p")
    }.getOrDefault("")

    private fun loginKey(token: String?): String = if (token == null) "" else
        MessageDigest.getInstance("SHA-256").digest(token.toByteArray()).joinToString("") { "%02x".format(it) }.take(16)

    /** The account's own proof for notify.php (2.18, join.php "listen"): kept with the login it belongs to,
     *  asked again after 20 days (notify.php takes proofs up to 30 days old). "" without one. */
    suspend fun listenGrant(ctx: Context): String {
        val token = Login.token ?: return ""
        val p = sp(ctx)
        val k = loginKey(token)
        val have = p.getString("listen", "").orEmpty()
        if (have.isNotEmpty() && p.getString("listenFor", "") == k && System.currentTimeMillis() - p.getLong("listenAt", 0) < 20L * 86_400_000) return have
        val j = try {
            Api.post(Site.JOIN, Calls.acct(JSONObject().put("listen", true).put("device", Prefs(ctx).device)))
        } catch (e: Exception) {
            Log.w(TAG, "listen proof", e)
            return ""
        }
        val g = j.optString("grant")
        if (g.isNotEmpty()) p.edit().putString("listen", g).putLong("listenAt", System.currentTimeMillis()).putString("listenFor", k).apply()
        return g
    }

    private suspend fun <R> Task<R>.done(): R = suspendCancellableCoroutine { cont ->
        addOnCompleteListener { t ->
            if (t.isSuccessful) cont.resume(t.result) else cont.resumeWithException(t.exception ?: IllegalStateException("task failed"))
        }
    }

    private suspend fun token(): String = FirebaseMessaging.getInstance().token.done() ?: throw IllegalStateException("no FCM token")

    // ---------------------------------------- registered with Google only while wanted (2.7, 2.18)
    // Gianson 2026-11-11 (approved in his other session): the app must not register with Google
    // (Firebase) before notifications are switched on, and must drop the registration when they
    // are switched off. Until 2.6, Firebase's auto-init fetched a token at every app start. Now the
    // manifest switches auto-init (and analytics) off; sync turns auto-init on (Firebase keeps
    // that setting) once the server took the phone, and when nothing is wanted any more it turns it off
    // again and deletes the token and the Firebase installation. 2.18: "wanted" includes calls for an
    // account logged in here while "Calls ring here" is on (on unless switched off, [CALLS_DEFAULT]).

    /** At every app start (VoiceApp): wanted, keep the registration fresh and in line (an update from 2.17 or
     *  older subscribes again, now with calls); not wanted, unsubscribe and drop a registration that is left. */
    fun startup(ctx: Context) {
        if (!available(ctx)) return
        val app = ctx.applicationContext
        val p = sp(app)
        if (wanted(app)) {
            runCatching { FirebaseMessaging.getInstance().isAutoInitEnabled = true }.onFailure { Log.w(TAG, "auto-init", it) }
            if (!p.getBoolean("fcm27", false)) p.edit().putBoolean("fcm27", true).apply()
            scope.launch { runCatching { sync(app) }.onFailure { Log.w(TAG, "startup sync", it) } }
        } else if (p.getString("sid", "").orEmpty().isNotEmpty() || !p.getBoolean("fcm27", false) || p.getBoolean("fcmDrop", false)) {
            scope.launch { runCatching { sync(app) }.onFailure { Log.w(TAG, "startup sync", it) } }
        } else {
            Log.i(TAG, "notifications and calls off: no Firebase registration")
        }
    }

    /** Firebase forgets this phone: no automatic token any more, the token deleted (with Google too), the
     *  installation deleted. Neither call creates anything when there is nothing (deleteToken() returns at
     *  once without a stored token; delete() only asks the server when the installation was registered). */
    private suspend fun dropRegistration(app: Context) {
        val p = sp(app)
        p.edit().putBoolean("fcmDrop", true).apply()
        val ok = runCatching {
            val fm = FirebaseMessaging.getInstance()
            fm.isAutoInitEnabled = false
            fm.deleteToken().done()
            FirebaseInstallations.getInstance().delete().done()
        }
        ok.onFailure { Log.w(TAG, "dropping the Firebase registration failed, again at the next start", it) }
        if (ok.isSuccess) {
            p.edit().putBoolean("fcmDrop", false).putBoolean("fcm27", true).apply()
            Log.i(TAG, "Firebase registration dropped: auto-init off, token and installation deleted")
        }
    }

    /** Brings the registration in line with what is wanted now. [former]: the proof of an account just logged
     *  out here, to switch its calls off when no proof for the new state is there. Throws [Fail] with a text
     *  for the screen when join notes are wanted but can't be registered. */
    suspend fun sync(ctx: Context, former: String? = null) = lock.withLock {
        try {
            syncNow(ctx.applicationContext, former)
            lastFail = null
        } catch (e: Fail) {
            lastFail = e.text
            throw e
        } finally {
            synced.value = synced.value + 1 // the screen shows the new state
        }
    }

    /** Why the last sync could not register this phone (the calls row says it), null after one that worked. */
    @Volatile
    var lastFail: String? = null
        private set

    /** Counts finished syncs: the screen redraws its switches when it changes. */
    val synced = MutableStateFlow(0)

    private suspend fun syncNow(app: Context, former: String?) {
        if (!available(app)) return
        val p = sp(app)
        val joins = isOn(app)
        val calls = wantCalls(app)
        val sid = p.getString("sid", "").orEmpty()
        val g = if (Login.token != null) listenGrant(app) else grant(app)
        val any = g.ifEmpty { former ?: grant(app) } // update and unsubscribe take any proof of this device
        if (!joins && !calls) {
            if (sid.isNotEmpty() && any.isNotEmpty()) {
                runCatching { Api.post(Site.NOTIFY, JSONObject().put("action", "unsubscribe").put("grant", any).put("sid", sid)) }
            }
            p.edit().remove("sid").remove("token").remove("flags").remove("for").remove("caps").apply()
            if (sid.isNotEmpty() || !p.getBoolean("fcm27", false) || p.getBoolean("fcmDrop", false)) dropRegistration(app)
            return
        }
        val flags = (if (joins) "j" else "") + (if (calls) "c" else "")
        if (g.isEmpty()) { // no proof for this state: a guest without a recent join, or the account's could not be had
            if (sid.isNotEmpty() && any.isNotEmpty() && p.getString("flags", "") != flags) {
                val ok = runCatching {
                    Api.post(Site.NOTIFY, JSONObject().put("action", "update").put("grant", any).put("sid", sid).put("joins", joins).put("calls", calls)).optBoolean("ok")
                }.getOrDefault(false)
                if (ok) p.edit().putString("flags", flags).apply()
            }
            if (sid.isEmpty() && (joins || calls)) {
                // logged in: the account's proof could not be had (no connection, or the login ended); a guest: no recent join
                throw Fail(if (Login.token != null) T.NETWORK else "Join the room once on this phone, then switch this on.")
            }
            return
        }
        val t = try { token() } catch (e: Exception) {
            Log.w(TAG, "token", e)
            if (sid.isEmpty()) dropRegistration(app)
            throw Fail("This phone can't get push messages (Google Play services missing or blocked?).")
        }
        val who = grantWho(g)
        if (sid.isNotEmpty() && p.getString("for", null) == who && p.getString("token", null) == t && p.getBoolean("caps", false)) {
            if (p.getString("flags", "") == flags) return
            val ok = runCatching {
                Api.post(Site.NOTIFY, JSONObject().put("action", "update").put("grant", g).put("sid", sid).put("joins", joins).put("calls", calls)).optBoolean("ok")
            }.getOrDefault(false)
            if (ok) { p.edit().putString("flags", flags).apply(); return }
        }
        Log.i(TAG, "FCM token fetched, subscribing at ${Site.NOTIFY} (joins $joins, calls $calls)")
        val j = try {
            Api.post(
                Site.NOTIFY,
                JSONObject().put("action", "subscribe").put("grant", g).put("fcm", t).put("joins", joins).put("calls", calls)
                    .put("caps", JSONArray().put("call")),
            )
        } catch (e: ApiError) {
            Log.w(TAG, "subscribe refused: HTTP ${e.status} ${e.code}")
            if (sid.isEmpty()) dropRegistration(app) // not taken: Google doesn't keep this phone either
            throw Fail(
                when {
                    e.status == 401 -> "Join the room once on this phone, then switch this on."
                    e.status == 503 && e.code == "fcm" -> "Not available on the server yet."
                    e.status == 503 -> "Too many devices have notifications on."
                    e.status == 410 -> "Couldn't reach this phone. Please try again."
                    else -> T.SERVER
                },
            )
        } catch (e: Exception) {
            if (sid.isEmpty()) dropRegistration(app)
            throw Fail(T.NETWORK)
        }
        p.edit().putString("sid", j.optString("sid")).putString("token", t).putString("flags", flags).putString("for", who)
            .putBoolean("caps", true).putBoolean("fcm27", true).apply()
        runCatching { FirebaseMessaging.getInstance().isAutoInitEnabled = true } // kept by Firebase: token renewals go on
        channel(app)
        Calls.channels(app)
    }

    /** The join-notes switch on. Throws [Fail] with a text for the screen. */
    suspend fun enable(ctx: Context) {
        val p = sp(ctx)
        p.edit().putBoolean("on", true).apply()
        try {
            sync(ctx)
        } catch (e: Fail) {
            p.edit().putBoolean("on", false).apply()
            runCatching { sync(ctx) }
            throw e
        }
        if (!p.getString("flags", "").orEmpty().contains('j')) {
            p.edit().putBoolean("on", false).apply()
            runCatching { sync(ctx) }
            throw Fail(T.SERVER)
        }
        channel(ctx)
    }

    /** The join-notes switch off: calls stay as they are; with nothing left, the server and Google forget
     *  this phone (off locally even when neither can be reached; the Firebase part is tried again at the next start). */
    suspend fun disable(ctx: Context) {
        sp(ctx).edit().putBoolean("on", false).apply()
        runCatching { sync(ctx) }.onFailure { Log.w(TAG, "join notes off", it) }
    }

    /** "Calls ring here" on or off (2.18). */
    suspend fun setCalls(ctx: Context, on: Boolean) {
        sp(ctx).edit().putBoolean("calls", on).apply()
        if (!on) Calls.clear(ctx)
        sync(ctx)
    }

    /** Logged in or out, or as someone else: the old account's rings stop here, its proof goes, and the
     *  registration follows (with the old proof, if there is no new one, to switch its calls off). */
    fun accountChanged(ctx: Context) {
        val app = ctx.applicationContext
        val p = sp(app)
        val k = loginKey(Login.token)
        val old = p.getString("listen", "").orEmpty()
        val former = old.takeIf { it.isNotEmpty() && p.getString("listenFor", "") != k }
        if (former != null) p.edit().remove("listen").remove("listenAt").remove("listenFor").apply()
        Calls.clear(app)
        scope.launch { runCatching { sync(app, former) }.onFailure { Log.w(TAG, "account changed", it) } }
    }

    /** 2.18.1: calls wanted on this phone (logged in, switch on, notifications allowed) but not registered for them,
     *  e.g. after a registration the server refused (2026-11-24 15:23-16:56 every one failed with HTTP 500; the owner,
     *  after the fix: «Also server failure», as his phone kept the old error and never tried again). Tried again when
     *  the app comes to the front, at most every 10 minutes. Not tied to Firebase's new tokens (see [refresh]): no loop. */
    fun retryCalls(ctx: Context) {
        if (!available(ctx) || !wantCalls(ctx) || callsRegistered(ctx)) return
        val p = sp(ctx)
        val now = System.currentTimeMillis()
        if (now - p.getLong("retryAt", 0L) in 0 until 10 * 60_000L) return
        p.edit().putLong("retryAt", now).apply()
        val app = ctx.applicationContext
        scope.launch { runCatching { sync(app) }.onFailure { Log.w(TAG, "calls: registering again", it) } }
    }

    /** After a join, or when Firebase hands out a new token: in line again (a new token subscribes again).
     *  Only for a phone the server has: a failed registration deletes its token, the next try makes a new one,
     *  and Firebase reports every new token here, so this would try again and again (seen on the bench). */
    fun refresh(ctx: Context) {
        if (!wanted(ctx) || !available(ctx) || sp(ctx).getString("sid", "").orEmpty().isEmpty()) return
        val app = ctx.applicationContext
        scope.launch { runCatching { sync(app) }.onFailure { Log.w(TAG, "re-register", it) } }
    }

    // ------------------------------------------------- reaching a closed app (2.6)
    // A push has to wake the app. Android's battery optimisation, and on some brands
    // their own "Autostart" switch, can keep a closed app asleep, so the note never
    // shows (16:14 on 2026-11-11: sent and accepted by Google, never on screen). Gianson:
    // «enable the background stability and assure that notifications reach».

    /** Android's battery optimisation is off for Voice Room: it may run in the background. */
    fun background(ctx: Context): Boolean =
        ctx.getSystemService(PowerManager::class.java)?.isIgnoringBatteryOptimizations(ctx.packageName) ?: true

    fun askedBackground(ctx: Context) = sp(ctx).getBoolean("bgAsked", false)

    /** Android's own question "Let Voice Room always run in the background?"; settings pages
     *  as fallbacks on phones without it. Asked once by itself, then from the card's button. */
    @SuppressLint("BatteryLife") // installed from our own site, not the Play Store
    fun askBackground(act: Activity) {
        sp(act).edit().putBoolean("bgAsked", true).apply()
        val pkg = Uri.parse("package:" + act.packageName)
        for (i in listOf(
            Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, pkg),
            Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, pkg),
        )) {
            if (runCatching { act.startActivity(i) }.isSuccess) return
        }
    }

    /** Brands with their own switch for starting closed apps (Xiaomi, Huawei, Honor, Oppo, Realme, OnePlus,
     *  Vivo, iQOO, Asus, LeEco). It can't be read. Until 2.15 the app opened each brand's own Autostart page
     *  directly, which needed those security apps listed in the manifest; since 2.16 it opens its own settings
     *  page, where these brands show the Autostart switch (or the way to it), and lists no security app. */
    private val AUTOSTART = Regex("xiaomi|redmi|poco|huawei|honor|oppo|realme|oneplus|vivo|iqoo|asus|letv|leeco")

    fun hasAutostart() = AUTOSTART.containsMatchIn((Build.MANUFACTURER + " " + Build.BRAND).lowercase())

    /** The app's own settings page (2.16): the brands above put their Autostart switch there. */
    fun openAutostart(act: Activity) {
        runCatching {
            act.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + act.packageName)))
        }
    }

    fun channel(ctx: Context) {
        val nm = ctx.getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CHANNEL) == null) {
            val ch = NotificationChannel(CHANNEL, "Someone joins", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "When someone joins the Voice Room and you are not in it."
                setSound(
                    Uri.parse("android.resource://${ctx.packageName}/raw/plopp_join"),
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_NOTIFICATION)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build(),
                )
            }
            nm.createNotificationChannel(ch)
        }
        if (nm.getNotificationChannel(QUIET_CHANNEL) == null) {
            val ch = NotificationChannel(QUIET_CHANNEL, "Someone joins your room", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "When someone joins the room you are in. No sound: the room plays its plop."
                setSound(null, null)
                enableVibration(false)
            }
            nm.createNotificationChannel(ch)
        }
        if (nm.getNotificationChannel(OLD_CHANNEL) != null) nm.deleteNotificationChannel(OLD_CHANNEL)
    }

    fun show(ctx: Context, title: String, body: String, tag: String, quiet: Boolean = false) {
        channel(ctx)
        val nm = NotificationManagerCompat.from(ctx)
        if (!nm.areNotificationsEnabled()) return
        val contact = tag == "voice-room-contact" // 2.18: "<name> wants to add you as a contact" opens the address book
        val open = PendingIntent.getActivity(
            ctx, if (contact) 14 else 10,
            Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP).apply { if (contact) putExtra("show", "contacts") },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val n = NotificationCompat.Builder(ctx, if (quiet) QUIET_CHANNEL else CHANNEL)
            .setSilent(quiet)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(ctx.getColor(R.color.seal))
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setContentIntent(open)
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_SOCIAL)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .build()
        try {
            nm.notify(if (tag == "voice-room-hello") 11 else if (contact) 14 else 12, n) // one join note at a time, like the web's tag
        } catch (e: SecurityException) {
            Log.w(TAG, "no notification permission", e)
        }
    }
}

/** Receives FCM messages (data only; this app draws the notification) and token changes. */
class PushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        Notify.refresh(applicationContext)
    }

    override fun onMessageReceived(message: RemoteMessage) {
        val d = message.data
        when (d["type"]) { // 2.18, calls (data only, with caps ["call"]): this app draws them itself
            "call" -> { Calls.onRing(applicationContext, d); return }
            "call_end" -> { Calls.onRingEnd(applicationContext, d); return }
            "contact" -> Calls.bookStale.value = true // a contact request: the address book asks again when shown
        }
        val tag = d["tag"].orEmpty()
        // Join notes also while you are in a room (owner 2026-11-17), then quiet: your room plays its plop.
        // Every room's tag starts with "voice-room-join" ("-<room id>" for rooms other than the main one).
        val join = tag.startsWith("voice-room-join")
        // switched off here but the server could not be told (e.g. no recent join): drop join notes
        if (join && !Notify.isOn(applicationContext)) return
        val quiet = join && (d["quiet"] == "1" || Voice.phase.value != Voice.Phase.IDLE)
        Notify.show(applicationContext, d["title"] ?: "Voice Room", d["body"].orEmpty(), tag, quiet)
    }
}
