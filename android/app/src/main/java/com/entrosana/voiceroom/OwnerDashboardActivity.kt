package com.entrosana.voiceroom

import android.annotation.SuppressLint
import android.content.Intent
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
import androidx.appcompat.app.AppCompatActivity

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
 */
class OwnerDashboardActivity : AppCompatActivity() {
    companion object {
        const val RESULT_SIGNED_OUT = RESULT_FIRST_USER
        private const val COOKIE = "vr_owner" // lib.php OWNER_COOKIE
    }

    private lateinit var web: WebView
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
