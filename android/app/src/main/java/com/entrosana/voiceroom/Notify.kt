package com.entrosana.voiceroom

import android.annotation.SuppressLint
import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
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
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONObject
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/**
 * "Tell me when someone joins" for the app (2026-11-09), the counterpart of the
 * web page's Web Push: this phone's Firebase Cloud Messaging token is
 * registered with notify.php, which sends through FCM when someone joins
 * (voice-data/fcm.php). Like on the web, registering needs the "grant" from
 * the last join (valid 30 days), so the switch lives in the room.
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
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    class Fail(val text: String) : Exception(text)

    private fun sp(ctx: Context) = ctx.getSharedPreferences("notify", Context.MODE_PRIVATE)

    /** Firebase is built into this APK (res/values/firebase.xml). */
    fun available(ctx: Context): Boolean = runCatching { FirebaseApp.getApps(ctx).isNotEmpty() }.getOrDefault(false)

    fun isOn(ctx: Context) = sp(ctx).getBoolean("on", false)

    /** The proof of the last join, from join.php. */
    fun saveGrant(ctx: Context, grant: String) {
        if (grant.isNotEmpty()) sp(ctx).edit().putString("grant", grant).putLong("grantAt", System.currentTimeMillis()).apply()
    }

    private fun grant(ctx: Context): String {
        val p = sp(ctx)
        val fresh = System.currentTimeMillis() - p.getLong("grantAt", 0) < 29L * 24 * 3600 * 1000
        return if (fresh) p.getString("grant", "").orEmpty() else ""
    }

    private suspend fun <R> Task<R>.done(): R = suspendCancellableCoroutine { cont ->
        addOnCompleteListener { t ->
            if (t.isSuccessful) cont.resume(t.result) else cont.resumeWithException(t.exception ?: IllegalStateException("task failed"))
        }
    }

    private suspend fun token(): String = FirebaseMessaging.getInstance().token.done() ?: throw IllegalStateException("no FCM token")

    // ---------------------------------------- registered with Google only while on (2.7)
    // Gianson 2026-11-11 (approved in his other session): the app must not register with Google
    // (Firebase) before notifications are switched on, and must drop the registration when they
    // are switched off. Until 2.6, Firebase's auto-init fetched a token at every app start. Now the
    // manifest switches auto-init (and analytics) off; enable() turns auto-init on (Firebase keeps
    // that setting) once the server took the phone, and switching off turns it off again and
    // deletes the token and the Firebase installation.

    /** At every app start (VoiceApp): on, keep the registration fresh (also for phones updating from
     *  2.6, where auto-init was never stored); off, drop a registration left from 2.6 or older, once,
     *  or one a switch-off could not drop (no network). */
    fun startup(ctx: Context) {
        if (!available(ctx)) return
        val app = ctx.applicationContext
        val p = sp(app)
        if (isOn(app)) {
            runCatching { FirebaseMessaging.getInstance().isAutoInitEnabled = true }.onFailure { Log.w(TAG, "auto-init", it) }
            if (!p.getBoolean("fcm27", false)) p.edit().putBoolean("fcm27", true).apply()
        } else if (!p.getBoolean("fcm27", false) || p.getBoolean("fcmDrop", false)) {
            scope.launch { dropRegistration(app) }
        } else {
            Log.i(TAG, "notifications off: no Firebase registration")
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

    /** Switch on: register this phone. Throws [Fail] with a text for the screen. */
    suspend fun enable(ctx: Context) {
        val g = grant(ctx).ifEmpty { throw Fail("Join the room once on this phone, then switch this on.") }
        val app = ctx.applicationContext
        val t = try { token() } catch (e: Exception) {
            Log.w(TAG, "token", e)
            if (!isOn(app)) dropRegistration(app)
            throw Fail("This phone can't get push messages (Google Play services missing or blocked?).")
        }
        Log.i(TAG, "FCM token fetched, subscribing at ${Site.NOTIFY}")
        val j = try {
            Api.post(Site.NOTIFY, JSONObject().put("action", "subscribe").put("grant", g).put("fcm", t))
        } catch (e: ApiError) {
            Log.w(TAG, "subscribe refused: HTTP ${e.status} ${e.code}")
            if (!isOn(app)) dropRegistration(app) // still off: Google doesn't keep this phone either (refresh(): on, keep it)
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
            if (!isOn(app)) dropRegistration(app)
            throw Fail(T.NETWORK)
        }
        sp(ctx).edit().putBoolean("on", true).putString("sid", j.optString("sid")).putString("token", t).putBoolean("fcm27", true).apply()
        runCatching { FirebaseMessaging.getInstance().isAutoInitEnabled = true } // kept by Firebase: token renewals go on
        channel(ctx)
    }

    /** Switch off: the server forgets this phone, and so does Google (Firebase). Off locally even when
     *  neither can be reached (then the Firebase part is tried again at the next start). */
    suspend fun disable(ctx: Context) {
        val p = sp(ctx)
        val sid = p.getString("sid", "").orEmpty()
        p.edit().putBoolean("on", false).remove("sid").remove("token").apply()
        val g = grant(ctx)
        if (sid.isNotEmpty() && g.isNotEmpty()) {
            runCatching { Api.post(Site.NOTIFY, JSONObject().put("action", "unsubscribe").put("grant", g).put("sid", sid)) }
        }
        dropRegistration(ctx.applicationContext)
    }

    /** After a join, or when Firebase hands out a new token: register again if the token changed. */
    fun refresh(ctx: Context) {
        if (!isOn(ctx) || !available(ctx)) return
        val app = ctx.applicationContext
        scope.launch {
            val t = runCatching { token() }.getOrNull() ?: return@launch
            if (t == sp(app).getString("token", null)) return@launch
            runCatching { enable(app) }.onFailure { Log.w(TAG, "re-register", it) }
        }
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

    /** Brands with their own switch for starting closed apps, and where it lives
     *  (it can't be read, only opened). Packages are listed in the manifest's <queries>. */
    private val AUTOSTART = listOf(
        "xiaomi|redmi|poco" to listOf(
            "com.miui.securitycenter/com.miui.permcenter.autostart.AutoStartManagementActivity",
        ),
        "huawei|honor" to listOf(
            "com.huawei.systemmanager/.startupmgr.ui.StartupNormalAppListActivity",
            "com.hihonor.systemmanager/.startupmgr.ui.StartupNormalAppListActivity",
            "com.huawei.systemmanager/.optimize.process.ProtectActivity",
            "com.huawei.systemmanager/.appcontrol.activity.StartupAppControlActivity",
        ),
        "oppo|realme|oneplus" to listOf(
            "com.coloros.safecenter/.permission.startup.StartupAppListActivity",
            "com.coloros.safecenter/.startupapp.StartupAppListActivity",
            "com.oppo.safe/.permission.startup.StartupAppListActivity",
            "com.oneplus.security/.chainlaunch.view.ChainLaunchAppListActivity",
        ),
        "vivo|iqoo" to listOf(
            "com.vivo.permissionmanager/.activity.BgStartUpManagerActivity",
            "com.iqoo.secure/.ui.phoneoptimize.BgStartUpManager",
            "com.iqoo.secure/.ui.phoneoptimize.AddWhiteListActivity",
        ),
        "asus" to listOf("com.asus.mobilemanager/.autostart.AutoStartActivity", "com.asus.mobilemanager/.entry.FunctionActivity"),
        "letv|leeco" to listOf("com.letv.android.letvsafe/.AutobootManageActivity"),
    )

    private fun autostartScreens(): List<String>? {
        val b = (Build.MANUFACTURER + " " + Build.BRAND).lowercase()
        return AUTOSTART.firstOrNull { (brands, _) -> Regex(brands).containsMatchIn(b) }?.second
    }

    fun hasAutostart() = autostartScreens() != null

    /** The brand's Autostart page; the app's settings page when this phone has none of them. */
    fun openAutostart(act: Activity) {
        for (c in autostartScreens().orEmpty()) {
            val cn = ComponentName.unflattenFromString(c) ?: continue
            if (runCatching { act.startActivity(Intent().setComponent(cn)) }.isSuccess) return
        }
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
        val open = PendingIntent.getActivity(
            ctx, 10, Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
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
            nm.notify(if (tag == "voice-room-hello") 11 else 12, n) // one join note at a time, like the web's tag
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
