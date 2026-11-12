package com.entrosana.voiceroom

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

/**
 * In-app update (Gianson 2026-11-09, «also add update function in app itself»).
 * The app reads download/version.json next to the APK on voice.entrosana.com,
 * downloads the newer APK itself, checks its SHA-256 against version.json and
 * hands it to Android's PackageInstaller, which asks to confirm. Android only
 * accepts it when it carries the same signing key, so nothing else can be
 * slipped in. Pattern taken from sygnif-call's Updater (in use since 2026-10).
 *
 * Server side: android/publish.sh uploads the APK first, then version.json.
 */
object Updater {
    private const val TAG = "VoiceRoomUpdate"
    /** https://voice.entrosana.com/download/ (a debug build pointed at a test server asks that one instead). */
    val BASE = Site.BASE + "/download/"
    const val ACTION_STATUS = "com.entrosana.voiceroom.INSTALL_STATUS"

    data class Remote(val code: Long, val name: String, val apk: String, val sha256: String, val size: Long)

    private val http = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .build()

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
            Remote(j.getLong("versionCode"), j.getString("versionName"), apk,
                j.getString("sha256").lowercase(), j.optLong("size", -1))
        }
    }

    /** Download into the app's cache and verify. [progress] gets 0..100. */
    suspend fun download(ctx: Context, rem: Remote, progress: (Int) -> Unit): File = withContext(Dispatchers.IO) {
        val out = File(ctx.cacheDir, "update.apk")
        val req = Request.Builder().url(BASE + rem.apk).build()
        http.newCall(req).execute().use { r ->
            if (!r.isSuccessful) error("APK: HTTP ${r.code}")
            val body = r.body ?: error("empty APK")
            val total = body.contentLength().takeIf { it > 0 } ?: rem.size
            val md = MessageDigest.getInstance("SHA-256")
            body.byteStream().use { inp ->
                out.outputStream().use { o ->
                    val buf = ByteArray(64 * 1024)
                    var done = 0L
                    var last = -1
                    while (true) {
                        val n = inp.read(buf)
                        if (n < 0) break
                        o.write(buf, 0, n)
                        md.update(buf, 0, n)
                        done += n
                        if (total > 0) {
                            val p = (done * 100 / total).toInt()
                            if (p != last) {
                                last = p
                                progress(p)
                            }
                        }
                    }
                }
            }
            val got = md.digest().joinToString("") { "%02x".format(it) }
            if (got != rem.sha256) {
                out.delete()
                error("the download was damaged, please try again")
            }
        }
        out
    }

    /** Android asks once per app: "Allow from this source". */
    fun canInstall(ctx: Context): Boolean = ctx.packageManager.canRequestPackageInstalls()

    fun openInstallPermission(ctx: Context) {
        ctx.startActivity(
            Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + ctx.packageName))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    /** Hand the verified APK to PackageInstaller; Android shows its own confirm screen. */
    fun install(ctx: Context, apk: File) {
        val pi = ctx.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setAppPackageName(ctx.packageName)
        params.setSize(apk.length())
        val id = pi.createSession(params)
        pi.openSession(id).use { s ->
            s.openWrite("VoiceRoom.apk", 0, apk.length()).use { o ->
                apk.inputStream().use { it.copyTo(o) }
                s.fsync(o)
            }
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
            val status = PendingIntent.getBroadcast(ctx, id, Intent(ACTION_STATUS).setPackage(ctx.packageName), flags)
            s.commit(status.intentSender)
        }
        Log.i(TAG, "install session $id committed (${apk.length()} bytes)")
    }

    /** PackageInstaller's verdict; opens the system confirm screen when it asks for one. */
    class StatusReceiver(private val report: (String, Boolean) -> Unit) : BroadcastReceiver() {
        override fun onReceive(ctx: Context, intent: Intent) {
            when (val st = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                    @Suppress("DEPRECATION")
                    val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                    if (confirm != null) {
                        ctx.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                        report("Confirm the update…", false)
                    }
                }
                PackageInstaller.STATUS_SUCCESS -> report("Updated.", false)
                PackageInstaller.STATUS_FAILURE_ABORTED -> report("Update cancelled.", false)
                else -> report(
                    "The update didn't install: " +
                        (intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "status $st"),
                    true,
                )
            }
        }
    }
}
