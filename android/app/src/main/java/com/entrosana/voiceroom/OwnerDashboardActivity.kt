package com.entrosana.voiceroom

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.os.Build
import android.provider.Settings
import android.graphics.Typeface
import android.net.Uri
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.google.android.material.materialswitch.MaterialSwitch
import kotlinx.coroutines.launch

/**
 * The owner dashboard inside the app (2.17.1; owner 2026-11-23: «the owner dashboard should be in the app
 * also»). Until 2.17 the account menu's "Owner dashboard" opened https://voice.entrosana.com/owner in the
 * browser, where the owner had to sign in again.
 *
 * It is that very page (site/switch.php), shown in Android's own WebView, so it always matches the web
 * dashboard: who is in the rooms, rooms and their passwords (an encrypted room's password is turned into
 * its proof on this phone, by the page's owner.js), private rooms, usage, the media server, people.
 * It is signed in with the owner sign-in this app already holds (the vr_owner cookie that join.php set
 * when the owner logged in here); a renewed cookie comes back to the app, and "Sign out" on the dashboard
 * signs the app out as owner too ([RESULT_SIGNED_OUT]).
 *
 * Only the dashboard opens in here: /owner and /switch on this app's own site. The link back to the room
 * page closes the dashboard; every other link opens in the browser. No file access, no bridge from the
 * page into the app.
 *
 * 2.18.1: above the page, the owner's "Calls ring here" for this phone (owner 2026-11-24: «I said the switch should
 * be only on the page where account is modified»; an individual login has it under "Name and password"). Native,
 * not part of the page: it is this phone's setting (Notify, Calls.switchState), the page knows nothing of it.
 */
class OwnerDashboardActivity : AppCompatActivity() {
    companion object {
        const val RESULT_SIGNED_OUT = RESULT_FIRST_USER
        private const val COOKIE = "vr_owner" // lib.php OWNER_COOKIE
    }

    private lateinit var web: WebView
    private lateinit var callsBox: LinearLayout
    private lateinit var callsSwitch: MaterialSwitch
    private lateinit var callsInfo: TextView
    private lateinit var callsFix: TextView
    private val askNotify = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (!ok) openNotificationSettings()
        lifecycleScope.launch { runCatching { Notify.sync(this@OwnerDashboardActivity) }; renderCalls() }
    }
    private val home: Uri = Uri.parse(Site.BASE)
    private var hadSignIn = false // the dashboard was signed in at some point: losing it then means "Sign out"

    @SuppressLint("SetJavaScriptEnabled") // owner.js: the proof of an encrypted room's password, made on this phone
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dp = resources.displayMetrics.density
        val back = TextView(this).apply {
            text = "‹  Voice Room"
            setTextColor(getColor(R.color.seal))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            gravity = Gravity.CENTER_VERTICAL
            setPadding((16 * dp).toInt(), 0, (16 * dp).toInt(), 0)
            minHeight = (48 * dp).toInt()
            isClickable = true
            isFocusable = true
            contentDescription = "Back to Voice Room"
            setOnClickListener { leave() }
        }
        val title = TextView(this).apply {
            text = "Owner dashboard"
            setTextColor(getColor(R.color.ink2))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            typeface = Typeface.MONOSPACE
            letterSpacing = 0.06f
            gravity = Gravity.CENTER_VERTICAL or Gravity.END
            setPadding(0, 0, (16 * dp).toInt(), 0)
        }
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setBackgroundColor(getColor(R.color.ground))
            addView(back, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, (52 * dp).toInt()))
            addView(title, LinearLayout.LayoutParams(0, (52 * dp).toInt(), 1f))
        }
        // 2.18.1: the owner's "Calls ring here" for this phone, right under the bar
        val callsLabel = TextView(this).apply {
            text = "On this phone"
            setTextColor(getColor(R.color.muted))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.MONOSPACE
            letterSpacing = 0.06f
        }
        val callsName = TextView(this).apply {
            text = "Calls ring here"
            setTextColor(getColor(R.color.ink2))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        }
        callsSwitch = MaterialSwitch(this).apply { setOnClickListener { onCallsSwitch() } }
        val callsRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(callsName, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            addView(callsSwitch)
        }
        callsInfo = TextView(this).apply {
            setTextColor(getColor(R.color.muted))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.MONOSPACE
        }
        callsFix = TextView(this).apply {
            setTextColor(getColor(R.color.ink))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            gravity = Gravity.CENTER
            background = ContextCompat.getDrawable(this@OwnerDashboardActivity, R.drawable.pill_ghost)
            minHeight = (44 * dp).toInt()
            isClickable = true
            isFocusable = true
            visibility = View.GONE
            setOnClickListener { fixCalls() }
        }
        callsBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.surface))
            setPadding((16 * dp).toInt(), (8 * dp).toInt(), (16 * dp).toInt(), (10 * dp).toInt())
            addView(callsLabel)
            addView(callsRow)
            addView(callsInfo)
            addView(callsFix, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = (8 * dp).toInt() })
        }
        web = WebView(this).apply {
            setBackgroundColor(getColor(R.color.ground)) // no white flash before the page's own dark ground
            isVerticalScrollBarEnabled = true
        }
        web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = false
            allowFileAccess = false
            allowContentAccess = false
            setGeolocationEnabled(false)
            setSupportMultipleWindows(false)
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            userAgentString = "$userAgentString VoiceRoom-Android/${BuildConfig.VERSION_NAME}"
        }
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val u = request.url
                if (dashboard(u)) return false
                if (ours(u)) { // the dashboard's link back to the room page, or where "Sign out" leads: that is this app
                    leave()
                    return true
                }
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, u).addCategory(Intent.CATEGORY_BROWSABLE)) }
                return true
            }

            override fun onPageFinished(view: WebView, url: String) {
                syncBack()
            }
        }
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.ground))
            addView(bar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            addView(callsBox, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            addView(web, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        })
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (web.canGoBack()) web.goBack() else leave()
            }
        })

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        cm.setAcceptThirdPartyCookies(web, false)
        Cookies.get(COOKIE)?.let { cm.setCookie(Site.BASE, it.toString()) } // the owner sign-in the app holds
        cm.flush()
        if (savedInstanceState != null) web.restoreState(savedInstanceState) else web.loadUrl(Site.BASE + "/owner")
        renderCalls()
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                launch { Notify.synced.collect { renderCalls() } } // registered (or not) after a switch
            }
        }
    }

    override fun onResume() {
        super.onResume()
        renderCalls() // back from the notification, full-screen, battery or Autostart settings
        Notify.retryCalls(this) // 2.18.1: a calls registration that failed is tried again
    }

    private fun renderCalls() {
        val show = Notify.available(this) // a build without Firebase: no calls to ring here, as in MainActivity
        callsBox.visibility = if (show) View.VISIBLE else View.GONE
        if (!show) return
        val st = Calls.switchState(this)
        callsSwitch.isChecked = st.on
        callsInfo.text = st.text
        callsInfo.setTextColor(getColor(if (st.fix != null) R.color.warn else R.color.muted))
        callsFix.text = st.fix.orEmpty()
        callsFix.visibility = if (st.fix != null) View.VISIBLE else View.GONE
    }

    private fun onCallsSwitch() {
        val on = callsSwitch.isChecked
        callsSwitch.isEnabled = false
        lifecycleScope.launch {
            var fail: String? = null
            try {
                Notify.setCalls(this@OwnerDashboardActivity, on)
            } catch (e: Notify.Fail) {
                fail = e.text
            }
            callsSwitch.isEnabled = true
            renderCalls()
            fail?.let { callsInfo.text = it; callsInfo.setTextColor(getColor(R.color.warn)) }
            if (on && !Notify.allowed(this@OwnerDashboardActivity) && Build.VERSION.SDK_INT >= 33) askNotify.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    private fun fixCalls() {
        when (Calls.switchState(this).kind) {
            Calls.Fix.NOTIFY ->
                if (Build.VERSION.SDK_INT >= 33) askNotify.launch(Manifest.permission.POST_NOTIFICATIONS) else openNotificationSettings()
            Calls.Fix.FULL_SCREEN -> runCatching {
                startActivity(Intent("android.settings.MANAGE_APP_USE_FULL_SCREEN_INTENT", Uri.parse("package:$packageName")))
            }.onFailure { openAppSettings() }
            Calls.Fix.BACKGROUND -> Notify.askBackground(this)
            Calls.Fix.AUTOSTART -> Notify.openAutostart(this)
            null -> {}
        }
    }

    private fun openNotificationSettings() {
        runCatching {
            startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
        }.onFailure { openAppSettings() }
    }

    private fun openAppSettings() {
        runCatching { startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))) }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        web.saveState(outState)
    }

    override fun onDestroy() {
        syncBack()
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
        super.onDestroy()
    }

    /** Back to the app. The sign-in is read first: "Sign out" clears it and then leads to the room page,
     *  and the app has to know before this screen is gone (a result set after finish() never arrives). */
    private fun leave() {
        syncBack()
        if (!isFinishing) finish()
    }

    private fun ours(u: Uri) = u.scheme == home.scheme && u.authority == home.authority

    private fun dashboard(u: Uri) = ours(u) && (u.path == "/owner" || u.path == "/switch")

    /**
     * The page renews the sign-in now and then: the app keeps the newest. Signed in there (with the owner
     * link or the password, when the app's own sign-in had run out): the app has it too. Signed out there,
     * after it was signed in: signed out as owner here too. A page that never had the sign-in (no network,
     * an error) changes nothing.
     */
    private fun syncBack() {
        val all = CookieManager.getInstance().getCookie(Site.BASE).orEmpty()
        val v = all.split(';').map { it.trim() }.firstOrNull { it.startsWith("$COOKIE=") }?.substringAfter('=')
        if (!v.isNullOrEmpty()) {
            hadSignIn = true
            Cookies.keep(COOKIE, v)
        } else if (hadSignIn) {
            hadSignIn = false
            Cookies.remove(COOKIE)
            setResult(RESULT_SIGNED_OUT)
            if (!isFinishing) finish()
        }
    }
}
