package com.entrosana.voiceroom

import android.content.Context
import android.content.Intent
import android.net.Uri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/**
 * Update check (Gianson 2026-11-09, «also add update function in app itself»). The app reads
 * download/version.json next to the APK on voice.entrosana.com and offers a newer version.
 *
 * Since 2.16 the browser downloads it, as on the first install, and Android's installer installs it when
 * you open the download. Until 2.15 the app downloaded the APK itself and handed it to PackageInstaller,
 * which needs the permission to install apps (REQUEST_INSTALL_PACKAGES); an app that can install apps it
 * fetched from the internet is what Play Protect looks for in droppers, and it blocked 2.15 as harmful
 * (2026-11-23). Android installs an update only when it carries the same signing key as the app installed,
 * so nothing else can be slipped in either way.
 *
 * Server side: android/publish.sh uploads the APK first, then version.json.
 */
object Updater {
    /** https://voice.entrosana.com/download/ (a debug build pointed at a test server asks that one instead). */
    val BASE = Site.BASE + "/download/"

    data class Remote(val code: Long, val name: String, val apk: String, val sha256: String, val size: Long)

    private val http = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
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

    /** The new version's download, in the browser; ?v= so that no cache hands out the old one. */
    fun open(ctx: Context, rem: Remote): Boolean = runCatching {
        ctx.startActivity(
            Intent(Intent.ACTION_VIEW, Uri.parse(BASE + rem.apk + "?v=" + Uri.encode(rem.name)))
                .addCategory(Intent.CATEGORY_BROWSABLE)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }.isSuccess
}
