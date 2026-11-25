package com.entrosana.voiceroom

import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.IntentCompat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

/**
 * Updates from inside the app (Gianson 2026-11-09, «also add update function in app itself»). The app reads
 * download/version.json next to the APK on voice.entrosana.com and offers a newer version.
 *
 * ONE-TAP TEST VERSION, NOT PUBLISHED (owner 2026-11-23, «create task for one tap»; UPDATES.md, way B).
 * The app installs its update itself again, as it did until 2.15: it downloads the APK, checks its size and
 * SHA-256 against version.json and hands it to Android's PackageInstaller. New against 2.15:
 *  - Android 12 and later: no question from Android (setRequireUserAction(USER_ACTION_NOT_REQUIRED)), so after
 *    the one-time "install unknown apps" permission an update is one tap. Android skips its question only when
 *    the app updates itself, holds that permission, declares UPDATE_PACKAGES_WITHOUT_USER_ACTION and is built
 *    for a recent enough Android (the least target per Android version: 12: 29, 13: 30, 14: 31, 15: 33, 16: 34,
 *    17: 35; AOSP PackageInstallerSession), and not twice within 30 seconds. In every other case, and always
 *    before Android 12, it asks "Update this app?" (STATUS_PENDING_USER_ACTION), which is handled as before.
 *  - the request is written down ([remember]), so the update goes on by itself after the permission page;
 *  - the size is checked as well as the SHA-256, and what Android refuses is said in words ([refused]);
 *  - Android ends the app when it replaces it, so the new version says "Voice Room was updated" ([replaced]).
 *
 * Why this is only a test: Google Play Protect blocked 2.15 as harmful (2026-11-23) and the trigger was never
 * found, so 2.16 took the permission to install apps out and let the browser download the update (way A,
 * which is what is published). Whether Play Protect accepts an app that installs its own updates is what
 * this version is there to find out. Android itself installs an update only when it carries the same signing
 * key as the app and is not older, so nothing else can be slipped in; the SHA-256 catches a broken download.
 *
 * Server side: android/publish.sh uploads the APK first, then version.json.
 */
object Updater {
    private const val TAG = "VoiceRoomUpdate"

    /** https://voice.entrosana.com/download/ (a debug build pointed at a test server asks that one instead;
     *  a test build can be given a folder of its own, -Pupdates=, so that only it is offered what lies there). */
    val BASE = Site.BASE + "/" + BuildConfig.UPDATES
    const val ACTION_STATUS = "com.entrosana.voiceroom.INSTALL_STATUS"

    /** Android 16 QPR2 (SDK 36.1) names the reason when Google's developer verification stops an install:
     *  PackageInstaller.EXTRA_DEVELOPER_VERIFICATION_FAILURE_REASON, by its value because this is built with SDK 34.
     *  0 = unknown (the verifier timed out), 1 = no network, 2 = the developer is not verified. */
    private const val EXTRA_DEVELOPER = "android.content.pm.extra.DEVELOPER_VERIFICATION_FAILURE_REASON"

    data class Remote(val code: Long, val name: String, val apk: String, val sha256: String, val size: Long)

    private val http = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .build()
    private val loader = http.newBuilder().readTimeout(60, TimeUnit.SECONDS).build()

    val installedCode: Long get() = BuildConfig.VERSION_CODE.toLong()

    /** What the server offers. */
    suspend fun check(): Remote = withContext(Dispatchers.IO) {
        val req = Request.Builder().url(BASE + "version.json")
            .header("Cache-Control", "no-cache")
            .header("User-Agent", "VoiceRoom-Android/" + BuildConfig.VERSION_NAME)
            .build()
        http.newCall(req).execute().use { r ->
            if (!r.isSuccessful) error("version.json: HTTP ${r.code}")
            val j = JSONObject(r.body?.string() ?: error("empty version.json"))
            val apk = j.optString("apk", "VoiceRoom.apk")
            require(Regex("^[A-Za-z0-9._-]+\\.apk$").matches(apk)) { "bad apk name" }
            val name = j.getString("versionName")
            require(versionLike(name)) { "bad version name" } // the card shows it: a version, never a message
            Remote(j.getLong("versionCode"), name, apk, j.getString("sha256").lowercase(), j.optLong("size", -1))
        }
    }

    /** A version's name as publish.sh writes it ("2.18", "2.18-onetap1"). The update card shows the name from
     *  version.json, so whoever could change that file must not be able to put a message of their own there. */
    internal fun versionLike(name: String): Boolean = Regex("^[0-9A-Za-z][0-9A-Za-z._-]{0,31}$").matches(name)

    /** The update's address: the one the published app's browser link has ([open]), ?v=<version name>, so that
     *  no cache hands out the file of the version before, and so that a rule of the site that reads ?v= treats
     *  this updater's request like the published app's. The name is a version ([versionLike]): nothing to encode. */
    internal fun address(rem: Remote): String = BASE + rem.apk + "?v=" + rem.name

    // ------------------------------------------------------------ what can go wrong

    enum class Why { CONNECTION, SERVER, DAMAGED, STORAGE, CANCELLED, OTHER_KEY, OLDER, UNFIT, APP_CHECK, DEVELOPER, INVALID, UNKNOWN }

    /** An update that did not happen: [text] says why and what to do; [retry] = tapping Update again can help.
     *  In every case the version installed stays as it is. */
    class Fail(val why: Why, val text: String, val retry: Boolean = true) : Exception(text)

    private const val KEPT = "The version you have stays."

    private fun damaged() = Fail(
        Why.DAMAGED,
        "The download was damaged (it is not the published file), so it was deleted. $KEPT Tap Update to try again.",
    )

    private fun noRoom(size: Long) = Fail(
        Why.STORAGE,
        "Not enough free storage for the update" +
            (if (size > 0) " (it needs about ${(2 * size + SPARE + 999_999) / 1_000_000} MB)" else "") +
            ". $KEPT Free some space, then tap Update.",
    )

    /** The server could not be reached (for version.json or for the file). */
    fun offline() = Fail(Why.CONNECTION, "No connection: the update didn't download. $KEPT Tap Update to try again.")

    private fun full(e: Throwable): Boolean =
        generateSequence(e) { it.cause }.any { t -> t.message?.let { "ENOSPC" in it || "No space left" in it } == true }

    /**
     * Android's verdict on an install it did not carry out, in words. [status] and [message] are
     * PackageInstaller's EXTRA_STATUS and EXTRA_STATUS_MESSAGE ("INSTALL_FAILED_...: ..."), [developer] the
     * developer-verification reason (-1 when the phone names none, see [EXTRA_DEVELOPER]).
     * STATUS_FAILURE_ABORTED is three things: you said No to Android's question, the phone's app check
     * (Google Play Protect) refused the file, or Google's developer verification did.
     */
    fun refused(status: Int, message: String?, developer: Int): Fail {
        val m = message.orEmpty()
        val detail = if (m.isEmpty()) "status $status" else m.take(160)
        return when {
            developer == 2 -> Fail(
                Why.DEVELOPER,
                "Android didn't install the update: Google's developer verification doesn't accept it. $KEPT Please tell the room's owner.",
                retry = false,
            )
            developer >= 0 -> Fail(
                Why.DEVELOPER,
                "Android couldn't check this app's developer with Google" + (if (developer == 1) ": no connection" else "") +
                    ". $KEPT Try again when the phone is online.",
            )
            "VERIFICATION_FAILURE" in m || "VERIFICATION_TIMEOUT" in m -> Fail(
                Why.APP_CHECK,
                "The phone's app check (Google Play Protect) didn't let the update in. $KEPT Please tell the room's owner.",
                retry = false,
            )
            status == PackageInstaller.STATUS_FAILURE_ABORTED -> Fail(Why.CANCELLED, "Update cancelled. $KEPT")
            status == PackageInstaller.STATUS_FAILURE_STORAGE -> noRoom(-1)
            "UPDATE_INCOMPATIBLE" in m || "INCONSISTENT_CERTIFICATES" in m -> Fail(
                Why.OTHER_KEY,
                "Android refused the update: it is signed with another key than the app you have, so it is not ours. $KEPT Please tell the room's owner.",
                retry = false,
            )
            "VERSION_DOWNGRADE" in m -> Fail(Why.OLDER, "Android refused the update: it is older than the app you have. $KEPT", retry = false)
            status == PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> Fail(Why.UNFIT, "Android refused the update: it doesn't fit this phone ($detail). $KEPT", retry = false)
            status == PackageInstaller.STATUS_FAILURE_INVALID -> Fail(Why.INVALID, "Android refused the update: the file is not a valid app ($detail). $KEPT Tap Update to try again.")
            status == PackageInstaller.STATUS_FAILURE_CONFLICT || status == PackageInstaller.STATUS_FAILURE_BLOCKED ->
                Fail(Why.UNKNOWN, "Android refused the update ($detail). $KEPT", retry = false)
            else -> Fail(Why.UNKNOWN, "The update didn't install ($detail). $KEPT Tap Update to try again.")
        }
    }

    // ------------------------------------------------------------------ the download

    /** Room left over for Android's own copy and what it unpacks, beyond twice the file. */
    private const val SPARE = 16L * 1024 * 1024

    /** Where version.json names no size, a download still ends somewhere: ten times today's APK. */
    internal const val MOST = 200L * 1024 * 1024

    /** Downloads into the app's cache and checks what arrived. [progress] gets 0..100, not on the main thread. */
    suspend fun download(ctx: Context, rem: Remote, progress: (Int) -> Unit): File = withContext(Dispatchers.IO) {
        val out = File(ctx.cacheDir, "update.apk")
        out.delete()
        if (rem.size > 0 && ctx.cacheDir.usableSpace < 2 * rem.size + SPARE) throw noRoom(rem.size)
        val job = coroutineContext
        val req = Request.Builder().url(address(rem))
            .header("User-Agent", "VoiceRoom-Android/" + BuildConfig.VERSION_NAME)
            .build()
        try {
            loader.newCall(req).execute().use { r ->
                if (!r.isSuccessful) throw Fail(Why.SERVER, "The server didn't hand out the update (HTTP ${r.code}). $KEPT Try again later.")
                val body = r.body ?: throw Fail(Why.SERVER, "The server sent nothing. $KEPT Try again later.")
                fetch(body.byteStream(), out, rem, body.contentLength(), { job.ensureActive() }, progress)
            }
        } catch (e: IOException) {
            out.delete()
            throw if (full(e)) noRoom(rem.size) else offline()
        } catch (e: Exception) { // a Fail from above, or the update was called off (a room was joined)
            out.delete()
            throw e
        }
        out
    }

    /**
     * Copies [inp] to [out] and checks it against version.json: the size (where it names one; [length] is
     * what the server announced, -1 = not said) and the SHA-256. A file that is not the published one is
     * deleted, and no more than the named size is ever written ([most] where none is named). [alive] is
     * called between the pieces and throws when the download is called off.
     */
    internal fun fetch(
        inp: InputStream, out: File, rem: Remote, length: Long, alive: () -> Unit, progress: (Int) -> Unit, most: Long = MOST,
    ) {
        if (rem.size > 0 && length >= 0 && length != rem.size) throw damaged() // another file than version.json describes
        if (length > most) throw damaged() // far larger than this app could be
        val total = if (rem.size > 0) rem.size else length
        val end = if (rem.size > 0) rem.size else most
        val md = MessageDigest.getInstance("SHA-256")
        var done = 0L
        var last = -1
        inp.use { i ->
            out.outputStream().use { o ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    alive()
                    val n = i.read(buf)
                    if (n < 0) break
                    done += n
                    if (done > end) break // longer than the published file (or than any file of ours): stop here
                    o.write(buf, 0, n)
                    md.update(buf, 0, n)
                    if (total > 0) {
                        val p = (done * 100 / total).toInt().coerceAtMost(100)
                        if (p != last) {
                            last = p
                            progress(p)
                        }
                    }
                }
            }
        }
        val sha = md.digest().joinToString("") { "%02x".format(it) }
        if ((rem.size > 0 && done != rem.size) || done > end || sha != rem.sha256) {
            out.delete()
            throw damaged()
        }
    }

    // ------------------------------------------------- the permission, and what was asked for

    /** Android's "install unknown apps" switch for this app (asked once; it stays until you take it back). */
    fun canInstall(ctx: Context): Boolean = ctx.packageManager.canRequestPackageInstalls()

    /** Android's page with that switch, for this app. It gives no answer back: [canInstall] is the check. */
    fun openInstallPermission(act: Activity): Boolean = runCatching {
        act.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + act.packageName)))
    }.isSuccess

    /** Where no such page exists: the new version's download in the browser, as 2.16 and 2.17 do it. */
    fun open(ctx: Context, rem: Remote): Boolean = runCatching {
        ctx.startActivity(
            Intent(Intent.ACTION_VIEW, Uri.parse(address(rem)))
                .addCategory(Intent.CATEGORY_BROWSABLE)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }.isSuccess

    /** ASKED: Update was tapped and Android's permission page opened. INSTALLING: handed to Android's installer. */
    enum class Stage { ASKED, INSTALLING }

    /** The update that was asked for: which version, when, how far. Good for [GOOD_FOR]. */
    data class Asked(val code: Long, val name: String, val at: Long, val stage: Stage) {
        fun fresh(now: Long): Boolean = now - at in 0 until GOOD_FOR
    }

    const val GOOD_FOR = 10 * 60 * 1000L

    private fun sp(ctx: Context) = ctx.getSharedPreferences("update", Context.MODE_PRIVATE)

    /**
     * Writes the request down. It has to outlive the app: Android 11 ends the app when the permission switch
     * is turned (10 and 12 and later do not; AOSP StorageManagerService), so the next start goes on with it;
     * and Android ends the app when it replaces it, so the new version knows it was asked for ([replaced]).
     */
    fun remember(ctx: Context, rem: Remote, stage: Stage) {
        sp(ctx).edit().putLong("code", rem.code).putString("name", rem.name)
            .putLong("at", System.currentTimeMillis()).putString("stage", stage.name).apply()
    }

    /** The request, while it is good; an older one is dropped. */
    fun request(ctx: Context): Asked? {
        val p = sp(ctx)
        if (!p.contains("code")) return null
        val stage = Stage.values().firstOrNull { it.name == p.getString("stage", null) }
        val a = stage?.let { Asked(p.getLong("code", 0), p.getString("name", "").orEmpty(), p.getLong("at", 0), it) }
        if (a == null || !a.fresh(System.currentTimeMillis())) {
            forget(ctx)
            return null
        }
        return a
    }

    fun forget(ctx: Context) {
        val p = sp(ctx)
        if (p.contains("code")) p.edit().clear().apply()
    }

    // ------------------------------------------------------------------ the install

    /** Android's answer to the install, for the screen (MainActivity.onUpdateStatus). */
    sealed class Status {
        /** Android wants to ask "Update this app?" itself: [intent] opens its question. */
        class Ask(val intent: Intent) : Status()
        class Failed(val fail: Fail) : Status()
        object Done : Status()
    }

    val status = MutableStateFlow<Status?>(null)

    /** The install session handed over last, by this process; answers about any other one are not ours to show. */
    @Volatile
    private var session = -1

    /**
     * Hands the checked file to Android's installer: for this app only, and from Android 12 on without
     * Android's question where it allows that (the class comment has the conditions). Android answers through
     * [UpdateReceiver]. When it installs, it ends this app first: nothing after this call is certain to run.
     */
    suspend fun install(ctx: Context, rem: Remote, apk: File) {
        val app = ctx.applicationContext
        withContext(Dispatchers.IO) {
            val pi = app.packageManager.packageInstaller
            var id = -1
            try {
                session = -1
                // what an update left that was never answered (each holds a copy of the file)
                for (old in pi.mySessions) runCatching { pi.abandonSession(old.sessionId) }
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                params.setAppPackageName(app.packageName) // this app and no other
                params.setSize(apk.length())
                params.setInstallReason(PackageManager.INSTALL_REASON_USER) // you tapped Update
                if (Build.VERSION.SDK_INT >= 31) {
                    params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                }
                id = pi.createSession(params)
                pi.openSession(id).use { s ->
                    s.openWrite("VoiceRoom.apk", 0, apk.length()).use { o ->
                        apk.inputStream().use { it.copyTo(o, 64 * 1024) }
                        s.fsync(o)
                    }
                    coroutineContext.ensureActive() // called off meanwhile (a room was joined): nothing is handed over
                    remember(app, rem, Stage.INSTALLING)
                    session = id
                    val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                        (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0) // Android adds its answer
                    val answer = Intent(app, UpdateReceiver::class.java).setAction(ACTION_STATUS)
                    s.commit(PendingIntent.getBroadcast(app, id, answer, flags).intentSender)
                }
                Log.i(TAG, "install session $id committed: ${rem.name}, ${apk.length()} bytes")
            } catch (e: Exception) {
                session = -1 // so that the end of the session given up here is not shown as "cancelled"
                if (id >= 0) runCatching { pi.abandonSession(id) }
                forget(app)
                if (e is CancellationException) throw e
                Log.w(TAG, "handing the update to Android failed", e)
                throw if (e is IOException && full(e)) noRoom(rem.size)
                else Fail(Why.UNKNOWN, "Android didn't take the update (${e.message ?: e.javaClass.simpleName}). $KEPT Tap Update to try again.")
            } finally {
                apk.delete() // Android has its own copy now
            }
        }
    }

    /** PackageInstaller's answer (through [UpdateReceiver], which only Android and this app can reach). */
    internal fun onStatus(ctx: Context, intent: Intent) {
        val id = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1)
        val st = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        val msg = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
        Log.i(TAG, "install session $id: status $st ($msg)")
        if (st == PackageInstaller.STATUS_SUCCESS) {
            replaced(ctx) // the app that asked was ended by the install: this is the new version, started for this
            if (id == session) status.value = Status.Done
            return
        }
        if (id != session) return // a session given up in install(), or one a process before this one began
        if (st == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            val ask = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
            if (ask != null) {
                status.value = Status.Ask(ask)
                return
            }
        }
        session = -1
        forget(ctx)
        status.value = Status.Failed(refused(st, msg, intent.getIntExtra(EXTRA_DEVELOPER, -1)))
    }

    // ------------------------------------------------------- after the install

    private const val NOTE_CHANNEL = "updated"
    private const val NOTE_ID = 13 // Notify has 11, 12 and 14; Calls has 21, with a tag
    private const val OPEN_CODE = 16 // a PendingIntent of its own: 10, 13 and 14 open MainActivity for other notes

    /**
     * This app was just replaced by a newer version. Android ended the old one for that and does not start the
     * new one again, so where this app asked for the update ([remember]) and notifications are allowed, a note
     * says so and opens the app. Nothing is asked for this; an update by another way (the browser) says nothing.
     */
    internal fun replaced(ctx: Context) {
        val req = request(ctx) ?: return
        if (req.stage != Stage.INSTALLING || installedCode < req.code) return
        forget(ctx)
        Log.i(TAG, "updated to ${BuildConfig.VERSION_NAME} (versionCode $installedCode)")
        val nm = NotificationManagerCompat.from(ctx)
        if (!nm.areNotificationsEnabled()) return
        val sys = ctx.getSystemService(NotificationManager::class.java)
        if (sys.getNotificationChannel(NOTE_CHANNEL) == null) {
            sys.createNotificationChannel(
                NotificationChannel(NOTE_CHANNEL, "App updated", NotificationManager.IMPORTANCE_HIGH).apply {
                    description = "After Voice Room has updated itself: tap to open it again. No sound."
                    setSound(null, null)
                    enableVibration(false)
                },
            )
        }
        val open = PendingIntent.getActivity(
            ctx, OPEN_CODE,
            Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val n = NotificationCompat.Builder(ctx, NOTE_CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(ctx.getColor(R.color.seal))
            .setContentTitle("Voice Room was updated")
            .setContentText("Version ${BuildConfig.VERSION_NAME} is installed. Tap to open.")
            .setContentIntent(open)
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .build()
        try {
            nm.notify(NOTE_ID, n)
        } catch (e: SecurityException) {
            Log.w(TAG, "no notification permission", e)
        }
    }

    /** The app is open again: the note has done its work. */
    fun opened(ctx: Context) {
        runCatching { NotificationManagerCompat.from(ctx).cancel(NOTE_ID) }
    }
}

/**
 * Android's messages about this app's own update: the installer's answer to a session [Updater.install]
 * handed over, and "this app was replaced by a newer version". Not exported: only Android itself and this app
 * can send here. Declared in the manifest because Android ends the app for the install, so the new version
 * has to be started for the second message.
 */
class UpdateReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        when (intent.action) {
            Updater.ACTION_STATUS -> Updater.onStatus(ctx.applicationContext, intent)
            Intent.ACTION_MY_PACKAGE_REPLACED -> Updater.replaced(ctx.applicationContext)
        }
    }
}
