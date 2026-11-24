package com.entrosana.voiceroom

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.provider.Settings
import android.text.SpannableStringBuilder
import android.text.TextUtils
import android.view.Gravity
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.text.style.UnderlineSpan
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.autofill.AutofillManager
import android.view.inputmethod.EditorInfo
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.ProgressBar
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.TextView
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.text.buildSpannedString
import androidx.core.text.inSpans
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.updateLayoutParams
import com.google.android.material.checkbox.MaterialCheckBox
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.google.android.material.materialswitch.MaterialSwitch
import com.google.android.material.radiobutton.MaterialRadioButton
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import io.livekit.android.room.participant.Participant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject

/**
 * The one screen: join (name + room password, or your personal link; 2.7: which
 * room), the "Log in" corner (2.7: also your private room), and the room with
 * everyone's ring, Mute, output and Leave.
 * The room itself lives in VoiceService; this only shows it.
 */
class MainActivity : AppCompatActivity() {

    private lateinit var prefs: Prefs

    private lateinit var topbar: View
    private lateinit var acctBtn: TextView
    private lateinit var acctBadge: TextView // 2.18.3: contact requests waiting, on the pill's corner
    private lateinit var logo: LogoView
    private lateinit var birds: BirdsView
    private lateinit var fit: FitLayout // 2.16: draws the page smaller when it is slightly too tall
    private lateinit var joinCard: View
    private lateinit var asLine: TextView
    private lateinit var nameRow: View
    private lateinit var roomRow: View
    private lateinit var roomPicker: RoomPicker
    private lateinit var roomNote: TextView
    private lateinit var roomLinkBtn: View
    private lateinit var pwRow: View
    private lateinit var nameIn: EditText
    private lateinit var pwIn: EditText
    private lateinit var joinBtn: TextView
    private lateinit var joinMsg: TextView
    private lateinit var loginCard: View
    private lateinit var loginName: EditText
    private lateinit var loginPw: EditText
    private lateinit var loginRemember: CheckBox
    private lateinit var loginBtn: TextView
    private lateinit var loginMsg: TextView
    private lateinit var setupCard: View
    private lateinit var setupIntro: TextView
    private lateinit var setupUser: EditText
    private lateinit var newPw: EditText
    private lateinit var newPw2: EditText
    private lateinit var setupRemember: CheckBox
    private lateinit var setupBtn: TextView
    private lateinit var setupMsg: TextView
    private lateinit var accountCard: View
    private lateinit var accName: EditText
    private lateinit var accPw: EditText
    private lateinit var accNew: EditText
    private lateinit var accNew2: EditText
    private lateinit var accountBtn: TextView
    private lateinit var accountMsg: TextView
    private lateinit var privateCard: View
    private lateinit var privIntro: TextView
    private lateinit var privState: TextView
    private lateinit var privHave: View
    private lateinit var privName: TextView
    private lateinit var privLink: TextView
    private lateinit var privForm: View
    private lateinit var privPwLabel: TextView
    private lateinit var privPw: EditText
    private lateinit var privPw2: EditText
    private lateinit var privNote: View
    private lateinit var privSave: TextView
    private lateinit var privMsg: TextView
    private lateinit var privInfo: TextView
    private lateinit var privDelete: View
    private lateinit var privNameForm: View
    private lateinit var privNameIn: EditText
    private lateinit var privNameSave: TextView
    private lateinit var privNameMsg: TextView
    private lateinit var privListed: CheckBox
    private lateinit var privListBtn: TextView
    private lateinit var scroll: ScrollView
    private lateinit var roomCard: View
    private lateinit var roomHead: View
    private lateinit var roomTitle: TextView
    private lateinit var roomSecure: View
    private lateinit var roomCopyBtn: View
    private lateinit var status: TextView
    private lateinit var people: LinearLayout
    private lateinit var muteBtn: TextView
    private lateinit var micRow: View
    private lateinit var micBtn: TextView
    private lateinit var leaveBtn: TextView
    private lateinit var seg: List<TextView>
    private lateinit var qInfo: TextView
    private lateinit var nsSeg: List<TextView> // noise suppression and volume (2.9)
    private lateinit var nsInfo: TextView
    private lateinit var volBar: SeekBar
    private lateinit var volNum: TextView
    private lateinit var optsHead: View // "Options" above the people (2.12): the settings fold in there
    private lateinit var optsBody: View
    private lateinit var optsSum: TextView
    private lateinit var optsChev: View
    private lateinit var roomMsg: TextView
    private val dot = GradientDrawable()
    private lateinit var updateCard: View
    private lateinit var updText: TextView
    private lateinit var updBtn: TextView
    private lateinit var updBar: ProgressBar
    private lateinit var version: TextView
    private lateinit var notifyRow: View
    private lateinit var notifyCard: View
    private lateinit var notifySwitch: MaterialSwitch
    private lateinit var nInfo: TextView
    private lateinit var bgBtn: TextView
    private lateinit var autoBtn: TextView
    // contacts and calls (2.18)
    private lateinit var contactsCard: View
    private lateinit var cOwnerNote: TextView
    private lateinit var cReqHead: View
    private lateinit var cReqs: LinearLayout
    private lateinit var cList: LinearLayout
    private lateinit var cEmpty: View
    private lateinit var cWaitHead: View
    private lateinit var cWait: LinearLayout
    private lateinit var cAddName: EditText
    private lateinit var cAddBtn: TextView
    private lateinit var cMsg: TextView
    private lateinit var callBtn: View // 2.18.2: a full-width row round "Call" and its icon
    private lateinit var callFold: View
    private lateinit var callOut: LinearLayout
    private lateinit var hangBtn: TextView
    private lateinit var callMsg: TextView
    private lateinit var callsBox: View // 2.18: the calls switch, with the profile settings ("Name and password")
    private lateinit var callsSwitch: MaterialSwitch
    private lateinit var cInfo: TextView
    private lateinit var callsFixBtn: TextView
    private val outCalls = LinkedHashMap<String, Calls.Out>() // the calls you rang from the room you are in
    private var callPoll: Job? = null
    private var callFade: Job? = null

    private class Row(
        val view: View, val ring: RingView, val name: TextView, val state: TextView,
        val acts: View, val actMute: TextView, val actKick: TextView,
    ) {
        var key = ""
        var initials = ""
        var speaking: Boolean? = null
        var muted: Boolean? = null
        var identity = ""
        var display = ""
        var acting = "" // what the row's Mute / Remove show now (2.8 your own private room, 2.14 the owner)
        var nextBird = 0L // 2.15: when this row's whistle sends its next bird, 0 = not whistling
        var birdDir = 1f // which way its flock flies (BirdsView.side)
        var birdLane = 1 // and which of the flock's two lines the last bird took
    }

    // 2.8: in your own private room you mute and remove the others (join.php "moderate"); you may
    // unmute only those you muted (join.php "mutes", asked again ~0.7 s after mutes, as the web page).
    // 2.14: signed in as the owner you do the same in every room you are in (owner.php).
    private var modMuted: Set<String> = emptySet()
    private var modAsk: Job? = null

    private val rows = LinkedHashMap<String, Row>()
    private val roomLvl = FloatArray(Meter.HALF)
    private var ticker: Job? = null
    private var muteShown: Boolean? = null

    private class Pending(val login: String?, val name: String, val password: String, val room: RoomInfo)

    private val OWNER = "owner" // join.php's login for the owner (person "owner", vr_owner cookie)

    private var pending: Pending? = null
    private var micBlocked = false

    /** Outside the room one card shows at a time: join, log in, choose a password, name / password, your private
     *  room, or (2.18) your contacts. */
    private enum class Card { JOIN, LOGIN, SETUP, ACCOUNT, PRIVATE, CONTACTS }

    private var card = Card.JOIN

    // in-app update (one-tap test version: the app installs it itself again, Updater.kt)
    private var offer: Updater.Remote? = null
    private var updating = false // from the tap on Update until Android has answered
    private var upd = Upd.OFFER // what the update card shows
    private var updJob: Job? = null

    // "Tell me when someone joins": Android 13+ asks for the notification permission first
    private val askNotify = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) switchNotify(true) else {
            renderNotify()
            sayNotify("Notifications are blocked for Voice Room. Allow them in the phone's settings.", true)
        }
    }
    // 2.18 "Calls ring here": the notification permission, asked from the calls row
    private val askNotifyCalls = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (!ok) openNotificationSettings()
        lifecycleScope.launch { runCatching { Notify.sync(this@MainActivity) }; renderNotify() }
    }
    private var setupKey: String? = null // the personal link a password is being chosen with

    // rooms (2.7): join.php "rooms" for the current caller; empty while not known
    private var rooms: List<RoomInfo> = emptyList()
    private var roomsFor: String? = null // whose list it is: the login, "" for a guest
    private var roomsSeq = 0
    private var linkWant: String? = null // a room link's token waiting for join.php to say which room it means
    private var wasInRoom = false
    private var afterLeave: Job? = null // 2.18.1: the list asked again once a leave has gone through
    private var joinAfterList = false // Join was tapped before the list came: join once it is there
    // your private room (2.7): as join.php "private get" says; null = none (or not known yet)
    private var own: OwnRoom? = null
    private var ownKnown = false
    private var ownIter = 0

    private val askPerms = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        if (hasMic()) {
            doJoin()
        } else {
            pending = null
            micBlocked = !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO)
            Voice.joinMsg.value = Voice.Msg(if (micBlocked) T.MIC_SETTINGS else T.MIC_NEEDED, true)
        }
    }

    /**
     * The ground runs behind the status bar and the navigation bar (owner 2026-11-17, on a screenshot
     * of 2.8: «the colours got cut off. That shouldnt be»). Up to 2.8 the theme painted both bars flat
     * in the ground colour while the page's glow and grain stopped at their edges. Now both bars are
     * transparent, the window itself draws the ground under them, and the page keeps clear of the bars,
     * a camera cutout and the keyboard by its margins, so scrolling and the room picker work as before.
     */
    private fun edgeToEdge() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (Build.VERSION.SDK_INT >= 28) {   // into the camera notch's strip too (on its side when turned)
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= 29) {   // no grey scrim behind the gesture bar or the buttons
            window.isStatusBarContrastEnforced = false
            window.isNavigationBarContrastEnforced = false
        }
        WindowCompat.getInsetsController(window, window.decorView).run {
            isAppearanceLightStatusBars = false   // light icons on the dark ground
            isAppearanceLightNavigationBars = false
        }
        window.setBackgroundDrawableResource(R.drawable.bg_ground)
        val page = findViewById<View>(R.id.scroll)
        page.background = null   // the window draws the ground now, edge to edge
        // The page adapts to the screen (owner 2026-11-17: «Make it automatically adapt to the size of the
        // screen»; 2026-11-23: «cant you make it so it automatically adapts to the phones screeen size»):
        // FitLayout keeps the column at a readable 560dp on a wide screen (a tablet, a phone on its side, a
        // foldable, split screen) and, since 2.16, draws the page a little smaller when it is slightly taller
        // than the screen, so it scrolls only when it must.
        fit = findViewById(R.id.fit)
        // open Options, and (2.18) the calls you rang, do not make the page smaller: it scrolls
        fit.folding = listOf(findViewById(R.id.optsBody), findViewById(R.id.callFold))
        ViewCompat.setOnApplyWindowInsetsListener(page) { v, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            v.updateLayoutParams<ViewGroup.MarginLayoutParams> {
                topMargin = bars.top
                leftMargin = bars.left
                rightMargin = bars.right
                bottomMargin = maxOf(bars.bottom, ime.bottom)
            }
            fit.keyboard = (ime.bottom - bars.bottom).coerceAtLeast(0) // the keyboard takes room, it does not shrink the page
            WindowInsetsCompat.CONSUMED
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        birds = BirdsView(this) // 2.15: over everything, for whoever whistles (flock())
        addContentView(birds, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        edgeToEdge()
        prefs = Prefs(this)
        Login.load(prefs)
        bind()
        if (nameIn.text.isEmpty()) nameIn.setText(prefs.name)
        renderAccount()
        renderQuality()
        renderNs()
        renderVolume()
        renderRoomHead()
        if (savedInstanceState == null) {
            takeLink(intent)
            takeCallIntent(intent)
        }

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                when {
                    Voice.phase.value != Voice.Phase.IDLE -> moveTaskToBack(true) // stay in the room
                    card != Card.JOIN -> showCard(Card.JOIN)
                    else -> {
                        isEnabled = false
                        onBackPressedDispatcher.onBackPressed()
                    }
                }
            }
        })

        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                launch { Voice.phase.collect { renderPhase(it) } }
                launch { Voice.joinMsg.collect { m -> say(joinMsg, m?.text, m?.error ?: false) } }
                launch { Voice.roomMsg.collect { m -> say(roomMsg, m?.text, m?.error ?: false) } }
                launch { Voice.bitrate.collect { renderQuality() } }
                launch { Voice.degraded.collect { renderQuality() } }
                launch { Voice.output.collect { renderOutput() } }
                launch { Voice.outputs.collect { renderOutput() } }
                launch { Voice.where.collect { renderRoomHead() } }
                launch { Updater.status.collect { s -> if (s != null) onUpdateStatus(s) } }
                // 2.18, contacts and calls
                launch { Calls.book.collect { b -> renderContacts(b); renderAccount() } }
                launch { Calls.bookStale.collect { if (it) { Calls.bookStale.value = false; loadBook() } } }
                launch { Notify.synced.collect { renderNotify() } }
                // 2.18.1: who is where, every 30 s while the join card is in view (as the web page); an open
                // drop-down is left alone, opening it asked already
                launch {
                    while (true) {
                        delay(30_000)
                        if (Voice.phase.value == Voice.Phase.IDLE && card == Card.JOIN && !roomPicker.isOpen) loadRooms()
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        takeLink(intent)
        takeCallIntent(intent)
    }

    override fun onStart() {
        super.onStart()
        if (Voice.phase.value == Voice.Phase.IDLE && System.currentTimeMillis() - lastCheck > 30 * 60 * 1000L) checkUpdate(false)
        if (Voice.phase.value == Voice.Phase.IDLE) loadRooms() // the owner may have opened or closed rooms meanwhile
        Updater.opened(this) // the note "Voice Room was updated" has done its work
        // 2.6: notifications on but the app may not run in the background: ask once by itself
        // (also right after updating from 2.5), afterwards the card's button asks again
        if (Notify.available(this) && Notify.isOn(this) && !Notify.background(this) && !Notify.askedBackground(this)) {
            Notify.askBackground(this)
        }
        Notify.retryCalls(this) // 2.18.1: a calls registration that failed is tried again
        if (account()) loadBook() // 2.18.3: the number of requests on the name is current each time the app comes back
    }

    override fun onResume() {
        super.onResume()
        // back from Android's "always run in background?" question (a dialog over this screen:
        // only onResume runs) or from the battery / Autostart settings
        renderNotify()
        // back from Android's "install unknown apps" page: the update that was asked for goes on by itself, and
        // the card's words follow the switch; back from Android's own "Update this app?": it is installing
        if (!resumeUpdate() && offer != null && (upd == Upd.OFFER || upd == Upd.ALLOW)) offerUpdate()
        if (upd == Upd.ASKING) {
            updText.postDelayed({ // a No there arrives as "cancelled" within this moment (onUpdateStatus)
                if (upd == Upd.ASKING) offer?.let { showUpdate(Upd.INSTALLING, installing(it)) }
            }, 600)
        }
        if (account()) {
            Calls.check(this) // 2.18: a call that rings now, should its push not have arrived
            if (card == Card.CONTACTS) loadBook()
        }
    }

    override fun onStop() {
        super.onStop()
        roomPicker.close() // a popup must not outlive its window
        stopTicker()
        Meters.clear()
    }

    override fun onDestroy() {
        super.onDestroy()
    }

    private fun bind() {
        topbar = findViewById(R.id.topbar)
        acctBtn = findViewById(R.id.acctBtn)
        acctBadge = findViewById(R.id.acctBadge)
        logo = findViewById(R.id.logo)
        joinCard = findViewById(R.id.joinCard)
        asLine = findViewById(R.id.asLine)
        nameRow = findViewById(R.id.nameRow)
        roomRow = findViewById(R.id.roomRow)
        // 2.8: the web page's drop-down (RoomPicker.kt); opening it asks for fresh head counts
        roomPicker = RoomPicker(this, findViewById(R.id.roomField), findViewById(R.id.scroll), onOpen = { loadRooms() }, onChoose = { chooseRoom(it) })
        roomNote = findViewById(R.id.roomNote)
        roomLinkBtn = findViewById(R.id.roomLinkBtn)
        pwRow = findViewById(R.id.pwRow)
        nameIn = findViewById(R.id.name)
        pwIn = findViewById(R.id.password)
        joinBtn = findViewById(R.id.joinBtn)
        joinMsg = findViewById(R.id.joinMsg)
        loginCard = findViewById(R.id.loginCard)
        loginName = findViewById(R.id.loginName)
        loginPw = findViewById(R.id.loginPw)
        loginRemember = findViewById(R.id.loginRemember)
        loginBtn = findViewById(R.id.loginBtn)
        loginMsg = findViewById(R.id.loginMsg)
        setupCard = findViewById(R.id.setupCard)
        setupIntro = findViewById(R.id.setupCardIntro)
        setupUser = findViewById(R.id.setupUser)
        newPw = findViewById(R.id.newPw)
        newPw2 = findViewById(R.id.newPw2)
        setupRemember = findViewById(R.id.setupRemember)
        setupBtn = findViewById(R.id.setupBtn)
        setupMsg = findViewById(R.id.setupMsg)
        accountCard = findViewById(R.id.accountCard)
        accName = findViewById(R.id.accName)
        accPw = findViewById(R.id.accPw)
        accNew = findViewById(R.id.accNew)
        accNew2 = findViewById(R.id.accNew2)
        accountBtn = findViewById(R.id.accountBtn)
        accountMsg = findViewById(R.id.accountMsg)
        privateCard = findViewById(R.id.privateCard)
        privIntro = findViewById(R.id.privIntro)
        privState = findViewById(R.id.privState)
        privHave = findViewById(R.id.privHave)
        privName = findViewById(R.id.privName)
        privLink = findViewById(R.id.privLink)
        privForm = findViewById(R.id.privForm)
        privPwLabel = findViewById(R.id.privPwLabel)
        privPw = findViewById(R.id.privPw)
        privPw2 = findViewById(R.id.privPw2)
        privNote = findViewById(R.id.privNote)
        privSave = findViewById(R.id.privSave)
        privMsg = findViewById(R.id.privMsg)
        privInfo = findViewById(R.id.privInfo)
        privDelete = findViewById(R.id.privDelete)
        privNameForm = findViewById(R.id.privNameForm)
        privNameIn = findViewById(R.id.privNameIn)
        privNameSave = findViewById(R.id.privNameSave)
        privNameMsg = findViewById(R.id.privNameMsg)
        privListed = findViewById(R.id.privListed)
        privListBtn = findViewById(R.id.privListBtn)
        scroll = findViewById(R.id.scroll)
        roomCard = findViewById(R.id.roomCard)
        roomHead = findViewById(R.id.roomHead)
        roomTitle = findViewById(R.id.roomTitle)
        roomSecure = findViewById(R.id.roomSecure)
        roomCopyBtn = findViewById(R.id.roomCopyBtn)
        status = findViewById(R.id.status)
        people = findViewById(R.id.people)
        muteBtn = findViewById(R.id.muteBtn)
        micRow = findViewById(R.id.micRow)
        micBtn = findViewById(R.id.micBtn)
        leaveBtn = findViewById(R.id.leaveBtn)
        seg = listOf(findViewById(R.id.qSaver), findViewById(R.id.qStandard), findViewById(R.id.qHigh))
        qInfo = findViewById(R.id.qInfo)
        nsSeg = listOf(findViewById(R.id.nsOff), findViewById(R.id.nsStandard), findViewById(R.id.nsStrong))
        nsInfo = findViewById(R.id.nsInfo)
        volBar = findViewById(R.id.volBar)
        volNum = findViewById(R.id.volNum)
        optsHead = findViewById(R.id.optsHead)
        optsBody = findViewById(R.id.optsBody)
        optsSum = findViewById(R.id.optsSum)
        optsChev = findViewById(R.id.optsChev)
        roomMsg = findViewById(R.id.roomMsg)
        updateCard = findViewById(R.id.updateCard)
        updText = findViewById(R.id.updText)
        updBtn = findViewById(R.id.updBtn)
        updBar = findViewById(R.id.updBar)
        version = findViewById(R.id.version)
        notifyRow = findViewById(R.id.notifyRow)
        notifyCard = findViewById(R.id.notifyCard)
        notifySwitch = findViewById(R.id.notifySwitch)
        nInfo = findViewById(R.id.nInfo)
        bgBtn = findViewById(R.id.bgBtn)
        autoBtn = findViewById(R.id.autoBtn)
        contactsCard = findViewById(R.id.contactsCard)
        cOwnerNote = findViewById(R.id.cOwnerNote)
        cReqHead = findViewById(R.id.cReqHead)
        cReqs = findViewById(R.id.cReqs)
        cList = findViewById(R.id.cList)
        cEmpty = findViewById(R.id.cEmpty)
        cWaitHead = findViewById(R.id.cWaitHead)
        cWait = findViewById(R.id.cWait)
        cAddName = findViewById(R.id.cAddName)
        cAddBtn = findViewById(R.id.cAddBtn)
        cMsg = findViewById(R.id.cMsg)
        callBtn = findViewById(R.id.callBtn)
        callFold = findViewById(R.id.callFold)
        callOut = findViewById(R.id.callOut)
        hangBtn = findViewById(R.id.hangBtn)
        callMsg = findViewById(R.id.callMsg)
        callsBox = findViewById(R.id.callsBox)
        callsSwitch = findViewById(R.id.callsSwitch)
        cInfo = findViewById(R.id.cInfo)
        callsFixBtn = findViewById(R.id.callsFixBtn)
        cAddBtn.setOnClickListener { onContactAdd() }
        cAddName.setOnEditorActionListener { _, id, _ -> if (id == EditorInfo.IME_ACTION_SEND) { onContactAdd(); true } else false }
        findViewById<View>(R.id.cBack).setOnClickListener { showCard(Card.JOIN) }
        callBtn.setOnClickListener { pickCallees() }
        // 2.18.2: Call is a frame round its word, so the icon stays beside it on the full-width row: read as a button
        callBtn.accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                info.className = android.widget.Button::class.java.name
            }
        }
        hangBtn.setOnClickListener { hangUp() }
        callsSwitch.setOnClickListener { onCallsSwitch() }
        callsFixBtn.setOnClickListener { fixCalls() }

        acctBtn.setOnClickListener { onAccount() }
        joinBtn.setOnClickListener { onJoin() }
        pwIn.setOnEditorActionListener { _, id, _ ->
            if (id == EditorInfo.IME_ACTION_GO) { onJoin(); true } else false
        }
        loginBtn.setOnClickListener { onLogin() }
        loginPw.setOnEditorActionListener { _, id, _ ->
            if (id == EditorInfo.IME_ACTION_GO) { onLogin(); true } else false
        }
        setupBtn.setOnClickListener { onSetup() }
        newPw2.setOnEditorActionListener { _, id, _ ->
            if (id == EditorInfo.IME_ACTION_GO) { onSetup(); true } else false
        }
        accountBtn.setOnClickListener { onAccountSave() }
        accNew2.setOnEditorActionListener { _, id, _ ->
            if (id == EditorInfo.IME_ACTION_GO) { onAccountSave(); true } else false
        }
        findViewById<View>(R.id.loginCancel).setOnClickListener { showCard(Card.JOIN) }
        findViewById<View>(R.id.setupCancel).setOnClickListener { setupKey = null; showCard(Card.JOIN) }
        findViewById<View>(R.id.accountCancel).setOnClickListener { showCard(Card.JOIN) }
        roomLinkBtn.setOnClickListener { chosen().let { copyRoomLink(it.name, it.link, false) } }
        roomCopyBtn.setOnClickListener { Voice.where.value.let { copyRoomLink(it.name, it.link, true) } }
        privListBtn.setOnClickListener { onListToggle() }
        privSave.setOnClickListener { onPrivateSave() }
        privPw2.setOnEditorActionListener { _, id, _ ->
            if (id == EditorInfo.IME_ACTION_GO) { onPrivateSave(); true } else false
        }
        findViewById<View>(R.id.privShare).setOnClickListener { sharePrivate() }
        findViewById<View>(R.id.privCopy).setOnClickListener { copyPrivate() }
        privDelete.setOnClickListener { askDeletePrivate() }
        privNameSave.setOnClickListener { onPrivateName() }
        privNameIn.setOnEditorActionListener { _, id, _ ->
            if (id == EditorInfo.IME_ACTION_DONE) { onPrivateName(); true } else false
        }
        findViewById<View>(R.id.privCancel).setOnClickListener { showCard(Card.JOIN) }
        muteBtn.setOnClickListener { VoiceService.send(this, VoiceService.ACTION_MUTE) }
        micBtn.setOnClickListener { pickMic() }
        leaveBtn.setOnClickListener { VoiceService.send(this, VoiceService.ACTION_LEAVE) }
        Quality.values().forEachIndexed { i, q -> seg[i].setOnClickListener { pickQuality(q) } }
        NoiseMode.values().forEachIndexed { i, m -> nsSeg[i].setOnClickListener { pickNs(m) } }
        optsHead.setOnClickListener { prefs.optsOpen = !prefs.optsOpen; renderOpts() }
        nsSeg[2].visibility = if (Rnnoise.loaded) View.VISIBLE else View.GONE // Strong needs the RNNoise library
        volBar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(bar: SeekBar, p: Int, fromUser: Boolean) {
                if (!fromUser) return
                prefs.volume = p * 5
                renderVolume()
                if (Voice.phase.value != Voice.Phase.IDLE) VoiceService.send(this@MainActivity, VoiceService.ACTION_VOLUME)
            }

            override fun onStartTrackingTouch(bar: SeekBar) {}

            override fun onStopTrackingTouch(bar: SeekBar) {}
        })
        joinMsg.setOnClickListener { if (micBlocked) openAppSettings() }
        findViewById<View>(R.id.credit).setOnClickListener { open("https://entrosana.com") }
        renderVersion()
        version.setOnClickListener { if (Voice.phase.value == Voice.Phase.IDLE) checkUpdate(true) } // tap: check now
        updBtn.setOnClickListener { runUpdate() }
        notifySwitch.setOnClickListener { onNotifySwitch() }
        bgBtn.setOnClickListener { Notify.askBackground(this) }
        autoBtn.setOnClickListener { Notify.openAutostart(this) }

        dot.shape = GradientDrawable.OVAL
        dot.setSize(dp(7), dp(7))
        status.setCompoundDrawablesRelativeWithIntrinsicBounds(dot, null, null, null)
    }

    // ----------------------------------------------------------- who joins

    private fun renderAccount() {
        val inn = Login.token != null
        val name = Login.name?.takeIf { it.isNotEmpty() }
        val asks = if (inn) Calls.book.value.incoming.size else 0 // 2.18: contact requests waiting for you
        // 2.18.3: their number in red on the pill's top-left corner, half outside it (acctBadge; owner: «Do the
        // notification counter like telegram», «i want it like this on the left outer corner»); until 2.18.2 the
        // name was followed by "  ·  N new"
        acctBtn.text = if (inn) name ?: "Logged in" else "Log in"
        acctBadge.text = if (asks > 9) "9+" else asks.toString()
        acctBadge.visibility = if (inn && asks > 0) View.VISIBLE else View.GONE
        acctBtn.contentDescription = if (inn && asks > 0) "${name ?: "Logged in"}, $asks contact request${if (asks == 1) "" else "s"}" else null
        acctBtn.setTextColor(getColor(if (inn) R.color.seal else R.color.ink))
        asLine.visibility = if (inn) View.VISIBLE else View.GONE
        asLine.text = SpannableStringBuilder("Joining as ")
            .append(name ?: "yourself", StyleSpan(Typeface.BOLD), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        renderJoin()
    }

    /** Logged in or out, or as someone else: the rooms (and their passwords) are another list now. */
    private fun accountChanged() {
        rooms = emptyList()
        roomsFor = null
        Notify.accountChanged(this) // 2.18: the old account's calls stop here; this one's registration follows
        outCalls.clear()
        renderCalls()
        renderAccount()
        loadRooms()
        if (account()) loadBook()
        renderNotify()
    }

    private fun showCard(c: Card) {
        card = c
        if (Voice.phase.value != Voice.Phase.IDLE) return // the room shows instead; renderPhase brings it back
        if (::notifyCard.isInitialized) renderNotify()
        joinCard.visibility = if (c == Card.JOIN) View.VISIBLE else View.GONE
        loginCard.visibility = if (c == Card.LOGIN) View.VISIBLE else View.GONE
        setupCard.visibility = if (c == Card.SETUP) View.VISIBLE else View.GONE
        accountCard.visibility = if (c == Card.ACCOUNT) View.VISIBLE else View.GONE
        privateCard.visibility = if (c == Card.PRIVATE) View.VISIBLE else View.GONE
        contactsCard.visibility = if (c == Card.CONTACTS) View.VISIBLE else View.GONE
    }

    private fun showLogin(name: String? = null, note: String? = null) {
        showCard(Card.LOGIN)
        if (name != null) loginName.setText(name)
        loginPw.setText("")
        say(loginMsg, note)
        (if (loginName.text.isEmpty()) loginName else loginPw).requestFocus()
    }

    private fun showSetup(key: String, name: String) {
        setupKey = key
        showCard(Card.SETUP)
        setupIntro.text = SpannableStringBuilder("Hi ")
            .append(name.ifEmpty { "there" }, StyleSpan(Typeface.BOLD), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            .append(". With your name and this password you can log in on any device. It doesn't expire: it stays valid until the owner removes you.")
        setupUser.setText(name)
        newPw.setText("")
        newPw2.setText("")
        say(setupMsg, null)
        newPw.requestFocus()
    }

    private fun showAccount() {
        showCard(Card.ACCOUNT)
        renderCallsRow()
        accName.setText(Login.name.orEmpty())
        for (f in listOf(accPw, accNew, accNew2)) f.setText("")
        say(accountMsg, null)
        accPw.requestFocus()
    }

    private fun onAccount() {
        if (Login.token == null) {
            if (card == Card.LOGIN) showCard(Card.JOIN) else showLogin()
            return
        }
        val owner = Login.token == OWNER
        PopupMenu(this, acctBtn).apply {
            // the owner changes name and password on the dashboard, which opens in the app since 2.17.1
            menu.add(0, 1, 0, if (owner) "Owner dashboard" else "Name and password")
            if (!owner) menu.add(0, 3, 1, "Your private room") // 2.7: one per individual login, not the owner's
            val asks = Calls.book.value.incoming.size // 2.18: the address book, every account's (the owner's too)
            menu.add(0, 4, 2, if (asks > 0) "Contacts ($asks new)" else "Contacts")
            menu.add(0, 2, 3, "Log out")
            setOnMenuItemClickListener { item ->
                when {
                    item.itemId == 2 -> logout()
                    item.itemId == 3 -> showPrivate()
                    item.itemId == 4 -> showContacts()
                    owner -> dashboard.launch(Intent(this@MainActivity, OwnerDashboardActivity::class.java))
                    else -> showAccount()
                }
                true
            }
            show()
        }
    }

    /** 2.17.1: the owner dashboard in the app. Signed out there ("Sign out"): signed out as owner here too. */
    private val dashboard = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        if (r.resultCode == OwnerDashboardActivity.RESULT_SIGNED_OUT && Login.token == OWNER) logout()
        else if (Voice.phase.value == Voice.Phase.IDLE) loadRooms() // rooms opened, closed or renamed there
    }

    private fun logout() {
        val token = Login.token
        Login.set(prefs, null, null, false)
        prefs.linkRoom = "" // the next list without it: the remembered room stays only if it is listed
        accountChanged()
        setupKey = null
        showCard(Card.JOIN) // back to the public front door, whatever card was open
        Voice.joinMsg.value = null
        if (token != null) { // the server forgets this device's login ("owner": signs the owner out here)
            lifecycleScope.launch {
                runCatching { Api.post(Site.JOIN, JSONObject().put("logout", token)) }
                Cookies.clear()
            }
        }
    }

    private fun onLogin() {
        val user = loginName.text.toString().trim()
        val password = loginPw.text.toString()
        Login.linkKey(user)?.let { openLink(it); return } // a personal link pasted here instead of opened
        if (user.isEmpty()) { loginName.requestFocus(); return }
        if (password.isEmpty()) { loginPw.requestFocus(); return }
        say(loginMsg, T.CHECKING)
        loginBtn.isEnabled = false
        lifecycleScope.launch {
            try {
                val j = Api.post(Site.JOIN, JSONObject().put("user", user).put("password", password).put("remember", loginRemember.isChecked))
                Login.set(prefs, j.optString("login"), j.optString("name"), loginRemember.isChecked)
                accountChanged()
                loginPw.setText("")
                commitAutofill()
                showCard(Card.JOIN)
                Voice.joinMsg.value = null
            } catch (e: ApiError) {
                say(loginMsg, if (e.status == 429) T.LIMITED else T.BAD_LOGIN, true)
                loginPw.selectAll()
            } catch (e: Exception) {
                say(loginMsg, T.NETWORK, true)
            }
            loginBtn.isEnabled = true
        }
    }

    private fun onSetup() {
        val key = setupKey ?: return
        val name = setupUser.text.toString().trim()
        val pw = newPw.text.toString()
        if (name.isEmpty() || name.length > 32) { say(setupMsg, T.BAD_NAME, true); setupUser.requestFocus(); return }
        if (pw.isEmpty()) { say(setupMsg, T.PW_SHORT, true); newPw.requestFocus(); return }
        if (pw != newPw2.text.toString()) { say(setupMsg, T.PW_MISMATCH, true); newPw2.selectAll(); return }
        say(setupMsg, T.CHECKING)
        setupBtn.isEnabled = false
        lifecycleScope.launch {
            try {
                val j = Api.post(Site.JOIN, JSONObject().put("setup", key).put("newpw", pw).put("name", name))
                setupKey = null
                newPw.setText("")
                newPw2.setText("")
                Login.set(prefs, j.optString("login"), j.optString("name"), setupRemember.isChecked)
                accountChanged()
                commitAutofill()
                showCard(Card.JOIN)
                Voice.joinMsg.value = Voice.Msg(T.PW_SAVED, false)
            } catch (e: ApiError) {
                when {
                    e.status == 401 && e.code == "used" -> { setupKey = null; showLogin(e.body.optString("name"), T.LINK_USED) }
                    e.status == 409 -> { say(setupMsg, T.NAME_TAKEN, true); setupUser.selectAll() }
                    else -> say(
                        setupMsg,
                        when (e.status) {
                            429 -> T.LIMITED
                            400 -> if (e.code == "name") T.BAD_NAME else T.PW_SHORT
                            401 -> T.BAD_LINK
                            else -> T.SERVER
                        },
                        true,
                    )
                }
            } catch (e: Exception) {
                say(setupMsg, T.NETWORK, true)
            }
            setupBtn.isEnabled = true
        }
    }

    /** Logged in: change your own name and / or password; the current password confirms it. */
    private fun onAccountSave() {
        val token = Login.token ?: return
        val name = accName.text.toString().trim()
        val current = accPw.text.toString()
        val newpw = accNew.text.toString()
        if (name.isEmpty() || name.length > 32) { say(accountMsg, T.BAD_NAME, true); accName.requestFocus(); return }
        if (current.isEmpty()) { say(accountMsg, T.NEED_CURRENT, true); accPw.requestFocus(); return }
        if (newpw != accNew2.text.toString()) { say(accountMsg, T.PW_MISMATCH, true); accNew2.selectAll(); return }
        say(accountMsg, T.CHECKING)
        accountBtn.isEnabled = false
        lifecycleScope.launch {
            try {
                val j = Api.post(
                    Site.JOIN,
                    JSONObject().put("account", token).put("password", current).put("name", name).put("newpw", newpw),
                )
                Login.set(prefs, token, j.optString("name"), Login.remembered) // keep remembered / session as chosen
                renderAccount()
                for (f in listOf(accPw, accNew, accNew2)) f.setText("")
                val pwChanged = j.optJSONArray("changed")?.let { a -> (0 until a.length()).any { a.optString(it) == "password" } } ?: false
                if (pwChanged) commitAutofill()
                showCard(Card.JOIN)
                Voice.joinMsg.value = Voice.Msg(if (pwChanged) T.SAVED_PW else T.SAVED, false)
            } catch (e: ApiError) {
                if (e.status == 401 && e.code == "login") {
                    loggedOut()
                } else {
                    say(
                        accountMsg,
                        when (e.status) {
                            429 -> T.LIMITED
                            409 -> T.NAME_TAKEN
                            401 -> T.WRONG_CURRENT
                            400 -> if (e.code == "name") T.BAD_NAME else T.PW_SHORT
                            else -> T.SERVER
                        },
                        true,
                    )
                    if (e.status == 401) accPw.selectAll()
                }
            } catch (e: Exception) {
                say(accountMsg, T.NETWORK, true)
            }
            accountBtn.isEnabled = true
        }
    }

    /**
     * A personal link: opened on this phone (https://voice.entrosana.com/#k=...) or
     * pasted into the login. Unused, it asks for a password; used, it points to the login.
     */
    private fun openLink(key: String) {
        if (Voice.phase.value != Voice.Phase.IDLE) return
        showCard(Card.JOIN)
        Voice.joinMsg.value = Voice.Msg(T.CHECKING, false)
        lifecycleScope.launch {
            try {
                val j = Api.post(Site.JOIN, JSONObject().put("setup", key).put("check", true))
                Voice.joinMsg.value = null
                showSetup(key, j.optString("name"))
            } catch (e: ApiError) {
                if (e.status == 401 && e.code == "used") {
                    Voice.joinMsg.value = null
                    val name = e.body.optString("name")
                    if (!(Login.token != null && Login.name == name)) showLogin(name, T.LINK_USED) // else: already logged in as them
                } else {
                    Voice.joinMsg.value = Voice.Msg(if (e.status == 429) T.LIMITED else T.BAD_LINK, true)
                }
            } catch (e: Exception) {
                Voice.joinMsg.value = Voice.Msg(T.NETWORK, true)
            }
        }
    }

    /** https://voice.entrosana.com/#k=... (a personal link) or, 2.7, a room's link: #games (an owner
     *  room by its name), #annas-room-x0123456789 (a private room), or the older #r=<id>. */
    private fun takeLink(i: Intent?) {
        val u = i?.data ?: return
        if (u.host != Site.LINK_HOST && u.host != Site.HOST) return
        val frag = u.fragment.orEmpty()
        val key = Regex("(?:^|&)k=([A-Za-z0-9_-]{20,64})").find(frag)?.groupValues?.get(1)
        val room = if (key == null) Rooms.linkToken(frag) else null // #games, #annas-room-x0123456789, #r=<id>
        if (key == null && room == null) return
        i.data = null
        if (key != null) openLink(key) else openRoomLink(room!!)
    }

    /** Lets the phone's password manager offer to save what was just typed. */
    private fun commitAutofill() {
        runCatching { getSystemService(AutofillManager::class.java)?.commit() }
    }

    private fun onJoin() {
        if (Voice.phase.value != Voice.Phase.IDLE) return
        if (updating) {
            if (upd != Upd.LOADING) {
                // handed to Android already: it ends the app when it replaces it, which would be in the middle of joining
                Voice.joinMsg.value = Voice.Msg("Voice Room is installing its update and closes in a moment. Join when it is open again.", false)
                return
            }
            stopUpdate() // joining comes first: the download is called off, the offer stays
            offerUpdate()
        }
        if (roomsFor != caller() && prefs.room != RoomInfo.MAIN) {
            // the list isn't here (yet): ask for it first, so Join never goes to the main room instead of the chosen one
            joinAfterList = true
            Voice.joinMsg.value = Voice.Msg(T.CHECKING, false)
            loadRooms()
            return
        }
        val login = Login.token
        val room = chosen()
        val name = nameIn.text.toString().trim()
        val needPw = room.pw // only where the room asks this caller (open rooms: nobody)
        val pw = if (needPw) pwIn.text.toString() else ""
        if (login == null) {
            if (name.isEmpty() || name.length > 32) {
                Voice.joinMsg.value = Voice.Msg(T.BAD_NAME, true)
                nameIn.requestFocus()
                return
            }
        }
        if (needPw && pw.isEmpty()) {
            pwIn.requestFocus()
            return
        }
        pending = Pending(login, name, pw, room)
        micBlocked = false
        val need = mutableListOf(Manifest.permission.RECORD_AUDIO)
        if (!prefs.askedOptional) {
            if (Build.VERSION.SDK_INT >= 33) need += Manifest.permission.POST_NOTIFICATIONS
            if (Build.VERSION.SDK_INT >= 31) need += Manifest.permission.BLUETOOTH_CONNECT
            prefs.askedOptional = true
        }
        val missing = need.filter { ContextCompat.checkSelfPermission(this, it) != PackageManager.PERMISSION_GRANTED }
        if (missing.isEmpty()) doJoin() else askPerms.launch(missing.toTypedArray())
    }

    private fun doJoin() {
        val p = pending ?: return
        pending = null
        busy(true)
        // a locked private room: its password becomes the proof for join.php and the frame key, here (PBKDF2, ~1 s)
        Voice.joinMsg.value = Voice.Msg(if (p.room.e2ee) T.UNLOCKING else T.CHECKING, false)
        lifecycleScope.launch {
            val body = JSONObject().put("device", prefs.device).put("room", p.room.id)
            when {
                p.login == OWNER -> body.put("owner", true) // signed in as owner: the cookie proves it
                p.login != null -> body.put("login", p.login)
                else -> body.put("name", p.name)
            }
            var key: String? = null
            val j = try {
                if (p.room.e2ee) { // an open private room (2.8): a plain join, no key
                    val k = Rooms.unlock(p.room.id, p.password)
                    body.put("auth", k.auth) // the password itself never leaves the phone
                    key = k.key
                } else if (p.password.isNotEmpty()) {
                    body.put("password", p.password)
                }
                Api.post(Site.JOIN, body)
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiError) {
                busy(false)
                if (e.status == 401 && e.code == "login") {
                    // revoked, or the owner gave a new link: log out and offer the other ways in
                    loggedOut()
                } else {
                    Voice.joinMsg.value = Voice.Msg(
                        when {
                            e.status == 404 && e.code == "room" -> T.ROOM_GONE
                            e.status == 401 -> T.WRONG_PW
                            e.status == 429 -> T.LIMITED
                            e.status == 400 && e.code == "name" -> T.BAD_NAME
                            e.status == 409 && e.code == "name_login" -> T.NAME_LOGIN // guests only: names are unique
                            e.status == 409 && e.code == "name_used" -> T.NAME_USED
                            e.status == 409 && e.code == "name_room" -> T.NAME_ROOM
                            else -> T.SERVER
                        },
                        true,
                    )
                    if (e.status == 401) pwIn.selectAll()
                    if (e.status == 409 || (e.status == 400 && e.code == "name")) {
                        nameIn.requestFocus()
                        nameIn.selectAll()
                    }
                    if (e.status == 404) loadRooms() // closed or deleted meanwhile: the list without it
                }
                return@launch
            } catch (e: Exception) {
                busy(false)
                Voice.joinMsg.value = Voice.Msg(T.NETWORK, true)
                return@launch
            }
            // never into an end-to-end encrypted room without the key, nor unencrypted into one meant to be
            if (j.optBoolean("e2ee") != (key != null)) {
                busy(false)
                Voice.joinMsg.value = Voice.Msg(T.SERVER, true)
                return@launch
            }
            if (p.login != null) {
                Login.set(prefs, p.login, j.optString("name"), Login.remembered) // keep remembered / session as chosen
                renderAccount()
            } else {
                prefs.name = p.name
            }
            Voice.joinMsg.value = null
            commitAutofill() // the phone's password manager may offer to save the room password
            Voice.where.value = Voice.Where(
                j.optString("room_id", p.room.id), j.optString("room_name", p.room.name), key != null,
                mine = p.room.mine && p.login != null && p.login != OWNER, // your own private room: you moderate it
                link = p.room.link,
            )
            Voice.key = key // in memory, for VoiceService (not in the Intent)
            Voice.phase.value = Voice.Phase.JOINING // the room shows at once; the service takes over
            try {
                VoiceService.join(this@MainActivity, j)
            } catch (e: Exception) {
                Voice.key = null
                Voice.phase.value = Voice.Phase.IDLE
                Voice.joinMsg.value = Voice.Msg(T.CONNECT_FAIL, true)
            }
        }
    }

    private fun busy(on: Boolean) {
        joinBtn.isEnabled = !on
    }

    private fun hasMic() = ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
        PackageManager.PERMISSION_GRANTED

    private fun openAppSettings() {
        runCatching {
            startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }
    }

    private fun open(url: String) {
        runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
    }

    /** The server no longer knows this device's login (revoked, a new link, logged out elsewhere). */
    private fun loggedOut() {
        Login.set(prefs, null, null, false)
        prefs.linkRoom = ""
        Cookies.clear()
        accountChanged()
        showCard(Card.JOIN)
        Voice.joinMsg.value = Voice.Msg(T.LOGGED_OUT, true)
    }

    // ---------------------------------------------------------- rooms (2.7)

    private fun caller() = Login.token.orEmpty()

    private fun roomList() = if (roomsFor == caller()) rooms else emptyList()

    /** Where Join goes: the room chosen last while the list has it, else the main room. */
    private fun chosen(): RoomInfo {
        val list = roomList()
        return list.firstOrNull { it.id == prefs.room } ?: list.firstOrNull { it.id == RoomInfo.MAIN } ?: RoomInfo.main(Login.token == null)
    }

    /** Asks join.php which rooms this caller may choose from (a guest also gets the room of a link). */
    private fun loadRooms() {
        val login = Login.token
        val seq = ++roomsSeq
        val link = linkWant
        // only a link's room is asked for ("want"), never a room merely remembered (as the web page)
        val want = link ?: prefs.linkRoom.ifEmpty { null }
        lifecycleScope.launch {
            val got = try {
                Rooms.list(login, login == OWNER, want)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                null // offline: keep what was there; Join says so if it can't reach the server either
            }
            if (seq != roomsSeq || Login.token != login) return@launch // a newer question is on its way
            if (got != null) {
                rooms = got.rooms
                roomsFor = login.orEmpty()
                if (link != null && linkWant == link) { // a room link: join.php says which room it means
                    linkWant = null
                    val id = got.want?.takeIf { w -> rooms.any { it.id == w } }
                    if (id != null) {
                        prefs.room = id
                        prefs.linkRoom = id // kept across app starts (a guest has no logout)
                    } else if (Voice.phase.value == Voice.Phase.IDLE) {
                        Voice.joinMsg.value = Voice.Msg(T.ROOM_GONE, true)
                    }
                }
                if (prefs.room != RoomInfo.MAIN && rooms.none { it.id == prefs.room }) {
                    prefs.room = RoomInfo.MAIN // closed, deleted, or not for this caller: back to the main room
                }
                if (prefs.linkRoom.isNotEmpty() && rooms.none { it.id == prefs.linkRoom }) prefs.linkRoom = "" // gone
            }
            renderJoin()
            if (joinAfterList) {
                joinAfterList = false
                if (got != null) {
                    Voice.joinMsg.value = null
                    onJoin()
                } else {
                    Voice.joinMsg.value = Voice.Msg(T.NETWORK, true)
                }
            }
        }
    }

    /** 2.18.1: back from a room. Asked at once (2.18), the list still counted you: the app's leave message
     *  had not reached LiveKit yet, and join.php then kept that count for 5 s, for everyone. So: ask once
     *  the leave has gone through (the room is let go after 1.5 s, VoiceService), and again a while later. */
    private fun loadRoomsAfterLeave() {
        afterLeave?.cancel()
        afterLeave = lifecycleScope.launch {
            for (wait in longArrayOf(2_500, 7_500)) { // at about 2.5 s and 10 s
                delay(wait)
                if (Voice.phase.value != Voice.Phase.IDLE) return@launch // in a room again
                loadRooms()
            }
        }
    }

    /** A room's link: join.php resolves its token ("want"), then that room is chosen. */
    private fun openRoomLink(token: String) {
        linkWant = token
        if (Voice.phase.value == Voice.Phase.IDLE) {
            showCard(Card.JOIN)
            Voice.joinMsg.value = null
        }
        loadRooms()
    }

    /** The join card for the chosen room: the picker (when there is more than the main room), and the
     *  password field only when that room asks this caller for one (since 2026-11-11 an owner room
     *  without a password is open to everyone, guests too). */
    private fun renderJoin() {
        val guest = Login.token == null
        val r = chosen()
        roomRow.visibility = if (roomList().size > 1) View.VISIBLE else View.GONE
        roomPicker.render(roomList(), r)
        val note = when {
            r.private -> if (r.e2ee) T.PRIV_NOTE else T.OPEN_PRIV_NOTE
            r.e2ee -> T.ENC_NOTE // an owner room made encrypted (2.8)
            r.kind == "owner" && !r.own -> T.OPEN_ROOM
            else -> null
        }
        say(roomNote, note.takeIf { roomRow.visibility == View.VISIBLE })
        roomLinkBtn.visibility = if (r.link != null) View.VISIBLE else View.GONE // 2.8: a private room's only for its owner
        nameRow.visibility = if (guest) View.VISIBLE else View.GONE
        pwRow.visibility = if (r.pw) View.VISIBLE else View.GONE
    }

    /** A room's link to the clipboard (2.8): the one chosen, or the one you are in. */
    private fun copyRoomLink(name: String, link: String?, inRoom: Boolean) {
        if (link == null) return
        getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("Voice Room link", link))
        val m = Voice.Msg(T.linkCopied(name), false)
        if (inRoom) Voice.roomMsg.value = m else Voice.joinMsg.value = m
    }

    private fun chooseRoom(r: RoomInfo) {
        prefs.room = r.id
        if (Voice.joinMsg.value?.error == true) Voice.joinMsg.value = null
        renderJoin()
        if (pwRow.visibility == View.VISIBLE && Login.token != null) pwIn.requestFocus()
    }

    /** In the room: its name, the main room's too since 2.15 (owner 2026-11-20: «This view should name the
     *  roomname above options»; until then the main room went unnamed); a private room also says it is encrypted. */
    private fun renderRoomHead() {
        val w = Voice.where.value
        roomHead.visibility = if (w.name.isNotBlank() || w.e2ee) View.VISIBLE else View.GONE
        roomTitle.text = w.name
        roomSecure.visibility = if (w.e2ee) View.VISIBLE else View.GONE
        roomCopyBtn.visibility = if (w.link != null) View.VISIBLE else View.GONE
    }

    // ------------------- moderating: your own private room (2.8), or every room as the owner (2.14)

    /** The owner account mutes and removes in every room it is in, someone's private room too, as on the
     *  web page (owner, 2026-11-18: «mute and rm function should be avaiable also in the owners app»). */
    private fun asOwner() = Login.token == OWNER

    private fun moderating() = (asOwner() || (Voice.where.value.mine && Login.token != null)) &&
        (Voice.phase.value == Voice.Phase.LIVE || Voice.phase.value == Voice.Phase.RECONNECTING)

    /** Whom you muted (the only ones you may unmute), asked again shortly after mutes and unmutes. */
    private fun askMutesSoon(wait: Long = 700) {
        if (!moderating()) return
        modAsk?.cancel()
        modAsk = lifecycleScope.launch {
            delay(wait)
            val login = Login.token ?: return@launch
            val room = Voice.where.value.id
            val got = try {
                if (login == OWNER) Rooms.ownerMutes() else Rooms.mutes(login, room)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                return@launch // keep the last list
            }
            if (Voice.where.value.id == room) modMuted = got // the rows follow on the next tick
        }
    }

    /** Mute, unmute or remove someone: in your own private room (join.php), or as the owner in the room
     *  you are in (owner.php, 2.14). The server's message goes under the room. */
    private fun moderate(r: Row, action: String) {
        val login = Login.token ?: return
        if (!moderating()) return
        val owner = login == OWNER
        val room = Voice.where.value.id
        val identity = r.identity
        r.actMute.isEnabled = false
        r.actKick.isEnabled = false
        lifecycleScope.launch {
            try {
                val (ok, message) = if (owner) Rooms.ownerModerate(room, action, identity) else Rooms.moderate(login, room, action, identity)
                Voice.roomMsg.value = message.ifEmpty { if (ok) null else T.DIDNT_WORK }?.let { Voice.Msg(it, !ok) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiError) {
                Voice.roomMsg.value = Voice.Msg(
                    when {
                        e.status == 429 -> T.LIMITED
                        owner && e.status == 403 && e.code == "owner" -> T.OWNER_ENDED // the owner cookie no longer counts
                        else -> T.DIDNT_WORK
                    },
                    true,
                )
            } catch (e: Exception) {
                Voice.roomMsg.value = Voice.Msg(T.NETWORK, true)
            }
            r.actMute.isEnabled = true
            r.actKick.isEnabled = true
            askMutesSoon()
        }
    }

    // ---------------------------------------------------- your private room (2.7)

    private fun showPrivate() {
        val login = Login.token ?: return
        showCard(Card.PRIVATE)
        own = null
        ownKnown = false
        privPw.setText("")
        privPw2.setText("")
        privNameIn.setText("")
        privListed.isChecked = false // a new private room is unlisted unless ticked
        say(privInfo, null)
        say(privNameMsg, null)
        renderPrivate()
        say(privMsg, T.CHECKING)
        lifecycleScope.launch {
            try {
                val (room, iter) = Rooms.own(login)
                own = room
                ownIter = iter
                ownKnown = true
                privNameIn.setText(room?.label.orEmpty()) // its own name; empty: "<your name>'s room"
                say(privMsg, null)
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiError) {
                if (e.status == 401 && e.code == "login") { loggedOut(); return@launch }
                say(privMsg, if (e.status == 429) T.LIMITED else T.SERVER, true)
            } catch (e: Exception) {
                say(privMsg, T.NETWORK, true)
            }
            renderPrivate()
        }
    }

    private fun renderPrivate() {
        val r = own
        privIntro.text = T.PRIV_ABOUT
        // 2.8: with or without a password, in the room list or only via its link
        privState.text = (if (r?.open == true) T.PRIV_IS_OPEN else T.PRIV_IS_LOCKED) + " " +
            (if (r?.listed == true) T.PRIV_IS_LISTED else T.PRIV_IS_UNLISTED)
        privListed.visibility = if (r == null) View.VISIBLE else View.GONE // chosen when creating it; then the switch
        privListBtn.text = if (r?.listed == true) T.PRIV_UNLIST else T.PRIV_LIST
        privState.visibility = if (r != null) View.VISIBLE else View.GONE
        privHave.visibility = if (r != null) View.VISIBLE else View.GONE
        if (r != null) {
            privName.text = buildSpannedString {
                append(r.name)
                r.people?.let { n -> inSpans(ForegroundColorSpan(getColor(R.color.muted))) { append(" · " + T.inIt(n)) } }
            }
            privName.setCompoundDrawablesRelativeWithIntrinsicBounds(if (r.open) 0 else R.drawable.ic_lock, 0, 0, 0)
            privLink.text = r.link
        }
        privNameForm.visibility = if (r != null) View.VISIBLE else View.GONE // 2.8: name it
        privNameIn.hint = "${Login.name?.takeIf { it.isNotBlank() } ?: "Your"}'s room"
        privForm.visibility = if (ownKnown) View.VISIBLE else View.GONE
        privPwLabel.text = when {
            r == null -> "Password for your room (empty: an open room)"
            r.open -> "Password (empty: it stays open)"
            else -> "New password (empty: make it open)"
        }
        privNote.visibility = if (r != null) View.VISIBLE else View.GONE
        privSave.text = if (r == null) "Create private room" else "Save"
        privDelete.visibility = if (r != null) View.VISIBLE else View.GONE
    }

    /** Its own name (2.8; Gianson: «label the chat with a custom name, which is resembled in the link»):
     *  in the room list and in its link (the old link keeps working); empty: "<your name>'s room". */
    private fun onPrivateName() {
        val login = Login.token ?: return
        if (own == null) return
        val name = privNameIn.text.toString().trim()
        if (name.length > 32) { say(privNameMsg, T.BAD_ROOM_NAME, true); privNameIn.requestFocus(); return }
        say(privNameMsg, T.CHECKING)
        privNameSave.isEnabled = false
        lifecycleScope.launch {
            try {
                val room = Rooms.nameOwn(login, name)
                own = room
                privNameIn.setText(room.label)
                renderPrivate()
                say(privNameMsg, T.privNamed(room.name))
                loadRooms() // the picker shows the new name
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiError) {
                if (e.status == 401 && e.code == "login") { privNameSave.isEnabled = true; loggedOut(); return@launch }
                say(privNameMsg, e.body.optString("message").ifEmpty { if (e.status == 429) T.LIMITED else T.SERVER }, true)
                privNameIn.selectAll()
            } catch (e: Exception) {
                say(privNameMsg, T.NETWORK, true)
            }
            privNameSave.isEnabled = true
        }
    }

    /** Create the room, give it a new password, or (2.8, empty password) make it open: salt and PBKDF2
     *  here, only the proof goes out. Open means anyone with the link, not encrypted: asked first. */
    private fun onPrivateSave() {
        val login = Login.token ?: return
        if (!ownKnown) return
        val pw = privPw.text.toString()
        if (pw != privPw2.text.toString()) { say(privMsg, T.PW_MISMATCH, true); privPw2.selectAll(); return }
        if (pw.isEmpty()) {
            if (own?.open == true) { say(privInfo, null); say(privMsg, T.NOTHING_CHANGED); return }
            MaterialAlertDialogBuilder(this)
                .setMessage(T.PRIV_ASK_OPEN)
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Make it open") { _, _ -> savePrivate(login, "") }
                .show()
            return
        }
        savePrivate(login, pw)
    }

    private fun savePrivate(login: String, pw: String) {
        val before = own // null: a new room
        val creating = before == null
        say(privInfo, null)
        say(privMsg, if (creating) "Creating…" else "Saving…")
        privSave.isEnabled = false
        lifecycleScope.launch {
            try {
                val room = Rooms.setOwn(login, pw, ownIter, listed = creating && privListed.isChecked)
                own = room
                privPw.setText("")
                privPw2.setText("")
                if (creating) prefs.room = room.id // Join goes there next
                say(privMsg, null)
                say(
                    privInfo,
                    when {
                        pw.isEmpty() -> if (creating) T.PRIV_MADE_OPEN else T.PRIV_NOW_OPEN
                        creating -> T.PRIV_CREATED
                        before?.open == true -> T.PRIV_LOCKED
                        else -> T.PRIV_CHANGED
                    },
                )
                scroll.post { scroll.smoothScrollTo(0, (privateCard.top * fit.scale).toInt()) } // the link and what happened, at large text too
                loadRooms()
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiError) {
                if (e.status == 401 && e.code == "login") { privSave.isEnabled = true; loggedOut(); return@launch }
                say(privMsg, if (e.status == 429) T.LIMITED else T.SERVER, true)
            } catch (e: Exception) {
                say(privMsg, T.NETWORK, true)
            }
            privSave.isEnabled = true
            renderPrivate()
        }
    }

    /** In the room list for everyone, or only for people with its link (2.8). */
    private fun onListToggle() {
        val login = Login.token ?: return
        val r = own ?: return
        privListBtn.isEnabled = false
        lifecycleScope.launch {
            try {
                val room = Rooms.listOwn(login, !r.listed)
                own = room
                renderPrivate()
                say(privInfo, if (room.listed) T.PRIV_LISTED_NOW else T.PRIV_UNLISTED_NOW)
                loadRooms()
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiError) {
                if (e.status == 401 && e.code == "login") { privListBtn.isEnabled = true; loggedOut(); return@launch }
                say(privInfo, if (e.status == 429) T.LIMITED else T.SERVER, true)
            } catch (e: Exception) {
                say(privInfo, T.NETWORK, true)
            }
            privListBtn.isEnabled = true
        }
    }

    private fun sharePrivate() {
        val link = own?.link?.takeIf { it.isNotEmpty() } ?: return
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link)
        runCatching { startActivity(Intent.createChooser(send, "Share the link to your private room")) }
    }

    private fun copyPrivate() {
        val link = own?.link?.takeIf { it.isNotEmpty() } ?: return
        getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("Voice Room link", link))
        say(privInfo, T.COPIED)
    }

    private fun askDeletePrivate() {
        if (own == null) return
        MaterialAlertDialogBuilder(this)
            .setTitle("Delete your private room?")
            .setMessage("Everyone in it is disconnected, and its link stops working.")
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Delete") { _, _ -> deletePrivate() }
            .show()
    }

    private fun deletePrivate() {
        val login = Login.token ?: return
        say(privMsg, T.CHECKING)
        privDelete.isEnabled = false
        lifecycleScope.launch {
            try {
                Rooms.deleteOwn(login)
                own = null
                say(privMsg, T.PRIV_DELETED)
                loadRooms() // gone from the picker; chosen, it falls back to the main room
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiError) {
                if (e.status == 401 && e.code == "login") { privDelete.isEnabled = true; loggedOut(); return@launch }
                say(privMsg, if (e.status == 429) T.LIMITED else T.SERVER, true)
            } catch (e: Exception) {
                say(privMsg, T.NETWORK, true)
            }
            privDelete.isEnabled = true
            renderPrivate()
        }
    }

    // ------------------------------------------------------- in-app update
    // One-tap test version, not published (owner 2026-11-23: «create task for one tap»): the app downloads and
    // installs its update itself again, as until 2.15. Updater.kt says what is new and why this is a test.

    companion object {
        private var lastCheck = 0L

        /** 2.18: RingActivity answered a call (Calls.answered holds the reply): enter that room. */
        const val ACTION_ENTER = "com.entrosana.voiceroom.ENTER_CALL"
    }

    /** What the update card shows: the offer; "allow it first"; the download; Android installing; Android's own
     *  question "Update this app?" (always before Android 12, later only when Android decides to ask); a failure. */
    private enum class Upd { OFFER, ALLOW, LOADING, INSTALLING, ASKING, FAILED }

    private val allowHow = "switch on “Allow from this source”, then go back"

    /** Android ends the app when it replaces it and does not start it again (seen on Android 11 and 12). */
    private fun installing(rem: Updater.Remote) = "Installing Voice Room ${rem.name}… Android closes the app for it: open it again afterwards."

    /** [asked]: the version line was tapped, so also say when there is nothing new. */
    private fun checkUpdate(asked: Boolean) {
        if (updating) return
        lastCheck = System.currentTimeMillis()
        if (asked) renderVersion("Checking for updates…")
        lifecycleScope.launch {
            val rem = runCatching { Updater.check() }.getOrNull()
            renderVersion()
            if (rem != null && rem.code > Updater.installedCode) {
                if (updating) return@launch // Update was tapped while this check was under way
                offer = rem
                // asked for before Android's permission page, and Android 11 ended the app there: go on with it
                if (!resumeUpdate()) offerUpdate()
            } else if (asked) {
                renderVersion(if (rem == null) "Couldn't check for updates." else "Voice Room ${BuildConfig.VERSION_NAME} is the latest version.")
                version.postDelayed({ renderVersion() }, 4000)
            }
        }
    }

    /** The version, always visible at the bottom; outside the room it is also the update check. */
    private fun renderVersion(note: String? = null) {
        val base = "Voice Room " + BuildConfig.VERSION_NAME
        version.text = when {
            note != null -> note
            Voice.phase.value != Voice.Phase.IDLE -> base
            else -> SpannableStringBuilder(base).append(" · ")
                .append("Check for updates", UnderlineSpan(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    private fun showUpdate(stage: Upd, text: String, err: Boolean = false, retry: Boolean = true) {
        upd = stage
        updText.text = text
        updText.setTextColor(getColor(if (err) R.color.warn else R.color.ink2))
        updateCard.visibility = if (Voice.phase.value == Voice.Phase.IDLE) View.VISIBLE else View.GONE
        updBtn.text = if (stage == Upd.ALLOW) "Allow" else "Update"
        updBtn.visibility = if (stage == Upd.OFFER || stage == Upd.ALLOW || (stage == Upd.FAILED && retry)) View.VISIBLE else View.GONE
        updBar.visibility = if (stage == Upd.LOADING || stage == Upd.INSTALLING) View.VISIBLE else View.GONE
        updBar.isIndeterminate = stage == Upd.INSTALLING
    }

    /** The card at rest: the new version and, before the first update, what Android will ask. */
    private fun offerUpdate() {
        val rem = offer ?: return
        showUpdate(
            Upd.OFFER,
            if (Updater.canInstall(this)) "Voice Room ${rem.name} is available."
            else "Voice Room ${rem.name} is available. Android asks once whether Voice Room may install its updates: $allowHow.",
        )
    }

    /** The card's button: Update, or Allow while Android's permission is missing. */
    private fun runUpdate() {
        val rem = offer ?: return
        if (updating || Voice.phase.value != Voice.Phase.IDLE) return
        if (Updater.canInstall(this)) {
            startUpdate(rem)
            return
        }
        // Android's page "Install unknown apps" for this app. What was asked for is written down, because that page
        // gives no answer back and Android 11 ends the app when its switch is turned: resumeUpdate() goes on.
        Updater.remember(this, rem, Updater.Stage.ASKED)
        if (Updater.openInstallPermission(this)) {
            showUpdate(Upd.ALLOW, "For Voice Room, $allowHow: the update starts by itself.")
        } else {
            Updater.forget(this) // a phone without that page: the browser downloads it, as 2.16 and 2.17 do
            if (Updater.open(this, rem)) {
                showUpdate(Upd.OFFER, "Voice Room ${rem.name} is downloading in your browser. Open the download to install it.")
            } else {
                showUpdate(Upd.FAILED, "This phone has no way to install it from here. The new version is at ${Updater.BASE}${rem.apk}", true, retry = false)
            }
        }
    }

    /**
     * The update that was asked for goes on by itself: back from Android's permission page (onResume), or at the
     * next start when Android 11 ended the app there (checkUpdate). Never in a room, only for the version that
     * was asked for, and only while the request is good (ten minutes). True when the request was taken up.
     */
    private fun resumeUpdate(): Boolean {
        val rem = offer ?: return false
        if (updating) return true
        val req = Updater.request(this)?.takeIf { it.stage == Updater.Stage.ASKED } ?: return false
        if (Voice.phase.value != Voice.Phase.IDLE || req.code != rem.code) {
            Updater.forget(this)
            return false
        }
        if (Updater.canInstall(this)) {
            startUpdate(rem)
        } else {
            showUpdate(Upd.ALLOW, "Not allowed yet. For Voice Room, $allowHow: the update starts by itself.")
        }
        return true
    }

    private fun startUpdate(rem: Updater.Remote) {
        updating = true
        Updater.status.value = null
        updBar.progress = 0
        showUpdate(Upd.LOADING, "Downloading Voice Room ${rem.name}…")
        val before = updJob // a download called off a moment ago still clears its file away: let it finish first
        updJob = lifecycleScope.launch {
            before?.join()
            try {
                // What is on offer at this moment: the card may be hours old, and publishing puts the new file up
                // before its description, so the file checked against an old description would count as damaged.
                val now = try { Updater.check() } catch (e: Exception) { throw Updater.offline() }
                ensureActive()
                if (now.code <= Updater.installedCode) { // taken back meanwhile: nothing to install
                    updating = false
                    offer = null
                    updateCard.visibility = View.GONE
                    renderVersion("Voice Room ${BuildConfig.VERSION_NAME} is the latest version.")
                    version.postDelayed({ renderVersion() }, 4000)
                    return@launch
                }
                offer = now
                if (upd == Upd.LOADING) updText.text = "Downloading Voice Room ${now.name}…"
                val apk = Updater.download(this@MainActivity, now) { p ->
                    runOnUiThread {
                        if (upd == Upd.LOADING) {
                            updBar.progress = p
                            updText.text = "Downloading Voice Room ${now.name}… $p %"
                        }
                    }
                }
                ensureActive() // called off in the last moment (a room was joined): the card is the offer's again
                showUpdate(Upd.INSTALLING, installing(now))
                Updater.install(this@MainActivity, now, apk)
                // Android answers through Updater.status (onUpdateStatus). When it installs, it ends this app first;
                // the new version then says "Voice Room was updated" (Updater.replaced).
            } catch (e: Updater.Fail) {
                failUpdate(e)
            }
        }
    }

    /** Joining a room calls off an update that is still downloading: nothing is replaced while you talk. */
    private fun stopUpdate() {
        updJob?.cancel()
        updating = false
        Updater.forget(this)
    }

    /** The old version stays; the card says why and what to do. */
    private fun failUpdate(f: Updater.Fail) {
        updating = false
        Updater.forget(this)
        showUpdate(Upd.FAILED, f.text, true, f.retry)
    }

    /** Android's answer to an install the app handed over (Updater.onStatus). */
    private fun onUpdateStatus(s: Updater.Status) {
        Updater.status.value = null
        if (!updating) return
        when (s) {
            is Updater.Status.Ask -> {
                // Android's own "Update this app?": always before Android 12, later whenever Android decides to ask
                showUpdate(Upd.ASKING, "Android asks whether to update Voice Room: say yes there.")
                if (runCatching { startActivity(s.intent) }.isFailure) {
                    failUpdate(Updater.refused(android.content.pm.PackageInstaller.STATUS_FAILURE, "Android's question could not be shown", -1))
                }
            }
            is Updater.Status.Failed -> failUpdate(s.fail)
            Updater.Status.Done -> { // only when Android did not end the app for it
                updating = false
                offer = null
                updateCard.visibility = View.GONE
            }
        }
    }

    // ------------------------------------------- "Tell me when someone joins"

    private fun renderNotify() {
        val can = Notify.available(this)
        // outside the room only next to the join card, not over the log-in forms
        val show = can && (Voice.phase.value != Voice.Phase.IDLE || card == Card.JOIN)
        notifyCard.visibility = if (show) View.VISIBLE else View.GONE
        notifyRow.visibility = if (can) View.VISIBLE else View.GONE
        val on = can && Notify.isOn(this)
        notifySwitch.isChecked = on
        // 2.18.1: no status line under the switch (owner 2026-11-24: «Also remove the disclaimer below "tell me when someone
        // joins"», as in the Windows app since 2026-11-09). Only an error from switching shows there (switchNotify,
        // askNotify); what still keeps a closed app from being woken (2.6) has its buttons below.
        val bg = Notify.background(this)
        val auto = Notify.hasAutostart()
        nInfo.visibility = View.GONE
        // for join notes only: what calls need is with "Calls ring here" (2.18.1, owner: «All the receive calls choice
        // into account settings ... Not visible eslwhere than account settings»)
        bgBtn.visibility = if (on && !bg) View.VISIBLE else View.GONE
        autoBtn.visibility = if (on && auto) View.VISIBLE else View.GONE
        renderCallsRow()
    }

    private fun sayNotify(text: String, err: Boolean) {
        nInfo.visibility = View.VISIBLE
        nInfo.text = text
        nInfo.setTextColor(getColor(if (err) R.color.warn else R.color.muted))
    }

    private fun onNotifySwitch() {
        val on = notifySwitch.isChecked
        if (on && Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            askNotify.launch(Manifest.permission.POST_NOTIFICATIONS)
            return
        }
        switchNotify(on)
    }

    private fun switchNotify(on: Boolean) {
        notifySwitch.isEnabled = false
        sayNotify(T.CHECKING, false)
        lifecycleScope.launch {
            try {
                if (on) Notify.enable(this@MainActivity) else Notify.disable(this@MainActivity)
                renderNotify()
                if (on && !Notify.background(this@MainActivity)) Notify.askBackground(this@MainActivity)
            } catch (e: Notify.Fail) {
                renderNotify()
                sayNotify(e.text, true)
            }
            notifySwitch.isEnabled = true
        }
    }

    // ------------------------------------------- contacts and calls (2.18, CALLS.md)
    // Owner 2026-11-24: «Should be adressable to individual users, adding a contactbook Feature with contacts who
    // connected their Accounts. Then when i am in a room i can open adress book and select connected contacts to
    // call into the room», «Both accept», «Owner sees all also». The address book is a card outside the room
    // (account menu "Contacts"); in the room, Call picks contacts to ring into it, and a line per person follows
    // each call (join.php "call state" every 2 s while any rings). A call to you rings in Calls / RingActivity.

    private fun account() = Login.token != null

    /** join.php: this login no longer works. Logged out here, as everywhere in the app. */
    private fun loginDead(e: ApiError): Boolean {
        if (e.status == 401 && e.code == "login" && account()) {
            loggedOut()
            return true
        }
        return false
    }

    private fun showContacts() {
        if (!account() || Voice.phase.value != Voice.Phase.IDLE) return
        showCard(Card.CONTACTS)
        say(cMsg, null)
        renderContacts(Calls.book.value)
        loadBook()
    }

    private fun loadBook() {
        if (!account()) return
        lifecycleScope.launch {
            try {
                Calls.loadBook()
            } catch (e: ApiError) {
                loginDead(e)
            } catch (e: Exception) { /* the last list stays */ }
        }
    }

    private fun contactRow(name: String, note: String?, vararg acts: Pair<String, () -> Unit>): View {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = ContextCompat.getDrawable(this@MainActivity, R.drawable.bg_row)
            setPadding(dp(14), dp(8), dp(8), dp(8))
            minimumHeight = dp(52)
        }
        val text = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        text.addView(TextView(this).apply {
            this.text = name
            setTextColor(getColor(R.color.ink))
            textSize = 16f
            isSingleLine = true
            ellipsize = TextUtils.TruncateAt.END
        })
        if (note != null) {
            text.addView(TextView(this).apply {
                this.text = note
                setTextColor(getColor(R.color.muted))
                textSize = 13f
            })
        }
        row.addView(text, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        for ((label, act) in acts) {
            val warn = label == "Decline" || label == "Remove"
            row.addView(
                TextView(this).apply {
                    this.text = label
                    textSize = 13f
                    gravity = Gravity.CENTER
                    setTextColor(getColor(if (warn) R.color.warn else R.color.ink2))
                    background = ContextCompat.getDrawable(this@MainActivity, if (warn) R.drawable.pill_warn else R.drawable.pill_ghost)
                    setPadding(dp(12), 0, dp(12), 0)
                    isClickable = true
                    isFocusable = true
                    setOnClickListener { act() }
                },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(34)).apply { marginStart = dp(6) },
            )
        }
        return row
    }

    private fun renderContacts(b: Calls.Book) {
        cOwnerNote.text = T.C_OWNER
        cOwnerNote.visibility = if (Login.token == OWNER) View.VISIBLE else View.GONE
        cReqHead.visibility = if (b.incoming.isEmpty()) View.GONE else View.VISIBLE
        cReqs.removeAllViews()
        for (q in b.incoming) {
            cReqs.addView(contactRow(q.name, "wants to add you",
                "Accept" to { contactAct("accept", q.id, q.name) }, "Decline" to { contactAct("decline", q.id, q.name) }))
        }
        cList.removeAllViews()
        // the owner's list holds every account; Remove only where both accepted (nothing to remove otherwise)
        for (c in b.contacts) cList.addView(if (c.pair) contactRow(c.name, null, "Remove" to { askRemove(c) }) else contactRow(c.name, T.C_NOT_PAIR))
        cEmpty.visibility = if (b.contacts.isEmpty()) View.VISIBLE else View.GONE
        cWaitHead.visibility = if (b.outgoing.isEmpty()) View.GONE else View.VISIBLE
        cWait.removeAllViews()
        for (o in b.outgoing) cWait.addView(contactRow(o.name, null, "Cancel" to { contactAct("cancel", o.rid, o.name) }))
    }

    private fun askRemove(c: Calls.Contact) {
        MaterialAlertDialogBuilder(this)
            .setMessage(T.cAskRemove(c.name))
            .setPositiveButton("Remove") { _, _ -> contactAct("remove", c.id, c.name) }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun contactAct(op: String, id: String, name: String) {
        lifecycleScope.launch {
            try {
                Calls.act(op, id)
                say(cMsg, when (op) { "accept" -> T.cAccepted(name); "remove" -> T.cRemoved(name); else -> null })
            } catch (e: ApiError) {
                if (loginDead(e)) return@launch
                say(cMsg, when {
                    e.status == 409 && e.code == "full" -> T.C_FULL
                    e.status == 404 -> T.C_GONE
                    e.status == 429 -> T.LIMITED
                    else -> T.SERVER
                }, true)
            } catch (e: Exception) {
                say(cMsg, T.NETWORK, true)
            }
            loadBook()
        }
    }

    private fun onContactAdd() {
        val name = cAddName.text.toString().trim()
        if (name.isEmpty() || name.length > 32) {
            say(cMsg, T.BAD_NAME, true)
            cAddName.requestFocus()
            return
        }
        cAddBtn.isEnabled = false
        lifecycleScope.launch {
            try {
                val st = Calls.add(name)
                cAddName.setText("")
                say(cMsg, if (st == "connected") T.cConnected(name) else T.cSent(name))
            } catch (e: ApiError) {
                if (!loginDead(e)) {
                    say(cMsg, when {
                        e.status == 409 && e.code == "self" -> T.C_SELF
                        e.status == 409 && e.code == "already" -> T.C_ALREADY
                        e.status == 409 -> T.C_FULL
                        e.status == 400 -> T.BAD_NAME
                        e.status == 429 -> T.LIMITED
                        else -> T.SERVER
                    }, true)
                }
            } catch (e: Exception) {
                say(cMsg, T.NETWORK, true)
            } finally {
                cAddBtn.isEnabled = true
            }
            loadBook()
        }
    }

    /** The accounts in this room now (LiveKit's participant attribute "person", from join.php). */
    private fun roomPersons(): Set<String> {
        val r = Voice.room ?: return emptySet()
        return (listOf<Participant>(r.localParticipant) + r.remoteParticipants.values)
            .mapNotNull { it.attributes["person"]?.takeIf { p -> p.isNotEmpty() } }.toSet()
    }

    private fun callSay(text: String?, err: Boolean = false) {
        say(callMsg, text, err)
        renderCalls()
    }

    /** "Call into this room": your contacts with tick boxes (those in the room are here, not tickable), then Call. */
    private fun pickCallees() {
        callSay(null)
        lifecycleScope.launch {
            val b = try {
                Calls.loadBook()
            } catch (e: ApiError) {
                if (!loginDead(e)) callSay(T.SERVER, true)
                return@launch
            } catch (e: Exception) {
                callSay(T.NETWORK, true)
                return@launch
            }
            if (Voice.phase.value == Voice.Phase.IDLE) return@launch
            if (b.contacts.isEmpty()) {
                MaterialAlertDialogBuilder(this@MainActivity).setTitle("Call into this room").setMessage(T.CALL_NONE)
                    .setPositiveButton("Close", null).show()
                return@launch
            }
            val here = roomPersons()
            val box = LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(20), dp(8), dp(20), 0)
            }
            val checks = ArrayList<Pair<String, CheckBox>>()
            for (c in b.contacts) {
                val isHere = c.id in here
                val cb = MaterialCheckBox(this@MainActivity).apply {
                    text = if (isHere) "${c.name}  ·  here" else c.name
                    textSize = 16f
                    isEnabled = !isHere
                }
                box.addView(cb)
                if (!isHere) checks += c.id to cb
            }
            val d = MaterialAlertDialogBuilder(this@MainActivity)
                .setTitle("Call into this room")
                .setMessage("They hear it ring for 30 seconds, and answering brings them into this room.")
                .setView(ScrollView(this@MainActivity).apply { addView(box) })
                .setPositiveButton("Call") { _, _ -> ringNow(checks.filter { it.second.isChecked }.map { it.first }.take(11)) }
                .setNegativeButton("Close", null)
                .show()
            val go = d.getButton(AlertDialog.BUTTON_POSITIVE)
            go.isEnabled = false
            for ((_, cb) in checks) cb.setOnCheckedChangeListener { _, _ -> go.isEnabled = checks.any { it.second.isChecked } }
        }
    }

    private fun ringNow(to: List<String>) {
        if (to.isEmpty() || Voice.phase.value == Voice.Phase.IDLE) return
        val room = Voice.where.value.id
        lifecycleScope.launch {
            try {
                for (o in Calls.ring(room, to)) outCalls[o.id ?: "to-${o.to}"] = o
                callSay(null)
                pollCalls()
            } catch (e: ApiError) {
                if (loginDead(e)) return@launch
                callSay(when {
                    e.status == 409 -> T.FULL
                    e.status == 429 -> T.CALLS_TOO_MANY
                    e.status == 404 -> T.ROOM_GONE
                    e.status == 403 -> T.CALL_NOT_IN
                    e.status == 503 -> T.CALL_BUSY
                    else -> T.SERVER
                }, true)
            } catch (e: Exception) {
                callSay(T.NETWORK, true)
            }
        }
    }

    private fun pollCalls() {
        if (callPoll?.isActive == true) return
        callPoll = lifecycleScope.launch {
            while (isActive && Voice.phase.value != Voice.Phase.IDLE) {
                val ids = outCalls.values.filter { it.live }.mapNotNull { it.id }
                if (ids.isEmpty()) break
                delay(2000)
                val st = runCatching { Calls.states(ids) }.getOrNull() ?: continue
                for ((id, state) in st) {
                    val c = outCalls[id] ?: continue
                    if (c.state != state) {
                        c.state = state
                        if (!c.live) c.end = SystemClock.elapsedRealtime()
                    }
                }
                renderCalls()
            }
            callPoll = null
        }
    }

    private fun hangUp() {
        val live = outCalls.values.filter { it.live && it.id != null }
        if (live.isEmpty()) return
        lifecycleScope.launch {
            for (c in live) {
                c.state = runCatching { Calls.cancel(c.id!!) }.getOrDefault("cancelled")
                c.end = SystemClock.elapsedRealtime()
            }
            renderCalls()
        }
    }

    private fun renderCalls() {
        val now = SystemClock.elapsedRealtime()
        // 2.18.1 (owner 2026-11-24: «The account called is only visible while calling and if joined, not after call
        // didnt come trhough»): a line only while it rings and once that person joined; declined, no answer, hung
        // up, over, already here or not a contact: gone at once. "Joined" goes a minute later.
        outCalls.entries.removeAll { val c = it.value; !c.live && (c.state != "answered" || (c.end > 0 && now - c.end > 60_000)) }
        callOut.removeAllViews()
        for (c in outCalls.values) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                background = ContextCompat.getDrawable(this@MainActivity, R.drawable.bg_row)
                setPadding(dp(14), dp(10), dp(14), dp(10))
            }
            row.addView(TextView(this).apply {
                text = c.name.ifEmpty { "…" }
                setTextColor(getColor(R.color.ink))
                textSize = 15f
                isSingleLine = true
                ellipsize = TextUtils.TruncateAt.END
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            row.addView(TextView(this).apply {
                text = T.CALL_STATE[c.state] ?: c.state
                typeface = Typeface.MONOSPACE
                textSize = 13f
                setTextColor(getColor(when (c.state) {
                    "ringing", "answering" -> R.color.seal
                    "answered" -> R.color.verify
                    "declined", "missed" -> R.color.warn
                    else -> R.color.muted
                }))
            })
            callOut.addView(row)
        }
        hangBtn.visibility = if (outCalls.values.any { it.live }) View.VISIBLE else View.GONE
        callFold.visibility = if (outCalls.isEmpty() && callMsg.visibility != View.VISIBLE) View.GONE else View.VISIBLE
        callFade?.cancel()
        callFade = if (outCalls.isNotEmpty() && outCalls.values.none { it.live }) lifecycleScope.launch { delay(61_000); renderCalls() } else null
    }

    // "Calls ring here" (2.18): per phone, on unless switched off (owner 2026-11-24: «Standard is on for call
    // switch»); it needs notifications, and on Android 14 the
    // call screen over the lock screen is a permission of its own. A closed app is woken through Firebase.
    /** "Calls ring here" under "Name and password", for an individual login (owner 2026-11-24: «Locate it where indi
     *  accounts have their settings of profile management», «I said the switch should be only on the page where account
     *  is modified»). The owner's is in the owner dashboard (OwnerDashboardActivity), nowhere on this screen. */
    private fun renderCallsRow() {
        val show = account() && Login.token != OWNER && Notify.available(this)
        callsBox.visibility = if (show) View.VISIBLE else View.GONE
        if (!show) return
        val st = Calls.switchState(this)
        callsSwitch.isChecked = st.on
        cInfo.visibility = View.VISIBLE
        cInfo.text = st.text
        cInfo.setTextColor(getColor(if (st.fix != null) R.color.warn else R.color.muted))
        callsFixBtn.text = st.fix.orEmpty()
        callsFixBtn.visibility = if (st.fix != null) View.VISIBLE else View.GONE
    }

    private fun onCallsSwitch() {
        val on = callsSwitch.isChecked
        callsSwitch.isEnabled = false
        lifecycleScope.launch {
            try {
                Notify.setCalls(this@MainActivity, on)
            } catch (e: Notify.Fail) {
                renderNotify()
                cInfo.text = e.text
                cInfo.setTextColor(getColor(R.color.warn))
            }
            callsSwitch.isEnabled = true
            renderNotify()
            if (on && !Notify.allowed(this@MainActivity) && Build.VERSION.SDK_INT >= 33) askNotifyCalls.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    private fun fixCalls() {
        when (Calls.switchState(this).kind) {
            Calls.Fix.NOTIFY ->
                if (Build.VERSION.SDK_INT >= 33) askNotifyCalls.launch(Manifest.permission.POST_NOTIFICATIONS) else openNotificationSettings()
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

    /** RingActivity answered (ACTION_ENTER), or a contact request's note was tapped ("show": contacts). */
    private fun takeCallIntent(i: Intent?) {
        if (i == null) return
        if (i.action == ACTION_ENTER) {
            i.action = null // once
            val a = Calls.answered ?: return
            Calls.answered = null
            enterFromCall(a)
        }
        if (i.getStringExtra("show") == "contacts" || i.getStringExtra("type") == "contact") {
            i.removeExtra("show")
            i.removeExtra("type")
            if (account()) showContacts()
        }
    }

    private fun enterFromCall(a: Calls.Answered) {
        if (Voice.phase.value != Voice.Phase.IDLE) { // answering while in another room: that one first (CALLS.md)
            VoiceService.send(this, VoiceService.ACTION_LEAVE)
            lifecycleScope.launch {
                withTimeoutOrNull(6000) { Voice.phase.first { it == Voice.Phase.IDLE } }
                delay(300)
                enterAnswered(a.reply, a.key)
            }
        } else {
            enterAnswered(a.reply, a.key)
        }
    }

    /** The answer's reply is a join reply for that room: in, as after Join (doJoin's last steps). */
    private fun enterAnswered(j: JSONObject, key: String?) {
        if (j.optBoolean("e2ee") != (key != null)) { // never into an encrypted room without its key, nor the other way
            Voice.joinMsg.value = Voice.Msg(T.SERVER, true)
            return
        }
        val id = j.optString("room_id", RoomInfo.MAIN)
        val listed = roomList().firstOrNull { it.id == id }
        showCard(Card.JOIN)
        Voice.joinMsg.value = null
        Voice.where.value = Voice.Where(
            id, j.optString("room_name", listed?.name ?: ""), key != null,
            mine = own?.id == id && Login.token != null && Login.token != OWNER,
            link = listed?.link,
        )
        Voice.key = key
        Voice.phase.value = Voice.Phase.JOINING
        try {
            VoiceService.join(this, j)
        } catch (e: Exception) {
            Voice.key = null
            Voice.phase.value = Voice.Phase.IDLE
            Voice.joinMsg.value = Voice.Msg(T.CONNECT_FAIL, true)
        }
    }

    // ------------------------------------------------------------- the room

    private fun renderPhase(ph: Voice.Phase) {
        val inRoom = ph != Voice.Phase.IDLE
        topbar.visibility = if (inRoom) View.GONE else View.VISIBLE // log in / out only outside the room
        roomCard.visibility = if (inRoom) View.VISIBLE else View.GONE
        if (inRoom) {
            roomPicker.close()
            for (v in listOf(joinCard, loginCard, setupCard, accountCard, privateCard, contactsCard)) v.visibility = View.GONE
        } else {
            showCard(card)
            if (wasInRoom) loadRoomsAfterLeave() // back from a room: who is where now
        }
        wasInRoom = inRoom
        callBtn.visibility = if (inRoom && account()) View.VISIBLE else View.GONE // 2.18: Call, for an account
        if (!inRoom && outCalls.isNotEmpty()) { // left the room: what still rings into it stops
            hangUp()
            outCalls.clear()
            say(callMsg, null)
        }
        renderCalls()
        renderRoomHead()
        if (inRoom) {
            // never in a room: a download is called off, and a request waiting for Android's permission is dropped
            if (updating && upd == Upd.LOADING) stopUpdate() else if (!updating) Updater.forget(this)
        } else if (!updating && offer != null && upd != Upd.FAILED) {
            offerUpdate() // back from a room: the offer as it was
        }
        updateCard.visibility = if (!inRoom && (offer != null || updating)) View.VISIBLE else View.GONE
        renderVersion()
        renderNotify()
        when (ph) {
            Voice.Phase.IDLE -> {
                stopTicker()
                clearRows()
                logo.rest()
                busy(false)
                volumeControlStream = AudioManager.USE_DEFAULT_STREAM_TYPE
            }
            Voice.Phase.JOINING -> setStatus(T.CONNECTING, false)
            Voice.Phase.LIVE -> {
                setStatus(T.CONNECTED, true)
                askMutesSoon(0) // your own private room, or as the owner: whom you muted (none yet, or from before a reconnect)
            }
            Voice.Phase.RECONNECTING -> setStatus(T.RECONNECTING, false)
        }
        if (inRoom) {
            volumeControlStream = AudioManager.STREAM_VOICE_CALL // volume keys set the room's volume
            renderQuality()
            startTicker()
        }
    }

    private fun setStatus(text: String, ok: Boolean) {
        status.text = text
        dot.setColor(getColor(if (ok) R.color.verify else R.color.seal))
    }

    private fun startTicker() {
        if (ticker?.isActive == true) return
        ticker = lifecycleScope.launch {
            while (isActive) {
                tick()
                delay(33) // ~30 fps is plenty for a level meter
            }
        }
    }

    private fun stopTicker() {
        ticker?.cancel()
        ticker = null
    }

    private fun tick() {
        val r = Voice.room ?: return
        Meters.sync(r)
        val lp = r.localParticipant
        // 2.15: under "Strong" your own whistle is heard behind RNNoise, as the others get it (Whistle.sent)
        Whistle.sent = if (prefs.ns == NoiseMode.STRONG) lp.identity?.value?.let { Meters.meter(it) }?.whistle else null
        val all = listOf<Participant>(lp) + r.remoteParticipants.values
        roomLvl.fill(0f)
        val seen = HashSet<String>()
        var i = 0
        for (p in all) {
            val id = p.identity?.value ?: continue
            seen += id
            val row = rows.getOrPut(id) { makeRow() }
            val muted = !p.isMicrophoneEnabled
            val name = p.name?.takeIf { it.isNotBlank() } ?: id
            val m = Meters.meter(id)
            m?.update(muted)
            if (m != null && !muted) {
                for (k in 0 until Meter.HALF) if (m.lvl[k] > roomLvl[k]) roomLvl[k] = m.lvl[k]
            }
            bindRow(row, id, name, p === lp, muted, p.isSpeaking && !muted, m, p.attributes["person"] == "owner")
            flock(row, m)
            if (people.getChildAt(i) !== row.view) {
                (row.view.parent as? ViewGroup)?.removeView(row.view)
                people.addView(row.view, i)
            }
            i++
        }
        val gone = rows.keys.filter { it !in seen }
        for (id in gone) rows.remove(id)?.let { people.removeView(it.view) }
        var sum = 0f
        for (k in 0 until Meter.HALF) sum += roomLvl[k]
        logo.feed(roomLvl, sum / Meter.HALF)
        renderMute(lp.isMicrophoneEnabled)
    }

    private fun makeRow(): Row {
        val v = layoutInflater.inflate(R.layout.row_person, people, false)
        val r = Row(
            v, v.findViewById(R.id.ring), v.findViewById(R.id.pname), v.findViewById(R.id.pstate),
            v.findViewById(R.id.acts), v.findViewById(R.id.actMute), v.findViewById(R.id.actKick),
        )
        r.actMute.setOnClickListener { moderate(r, if (r.muted == true) "unmute" else "mute") }
        r.actKick.setOnClickListener {
            MaterialAlertDialogBuilder(this)
                .setMessage("Remove ${r.display} from the room?")
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Remove") { _, _ -> moderate(r, "kick") }
                .show()
        }
        return r
    }

    private fun bindRow(r: Row, id: String, name: String, me: Boolean, muted: Boolean, speaking: Boolean, m: Meter?, isOwner: Boolean) {
        r.identity = id
        r.display = name
        val key = "$name|$me"
        if (r.key != key) {
            r.key = key
            r.initials = initials(name)
            r.name.text = if (me) {
                SpannableStringBuilder(name).append(
                    " (${T.YOU})", ForegroundColorSpan(getColor(R.color.muted)), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE,
                )
            } else {
                name
            }
        }
        if (r.speaking != speaking) { // speaking = the row's frame lights up cyan
            r.speaking = speaking
            r.view.setBackgroundResource(if (speaking) R.drawable.bg_row_speaking else R.drawable.bg_row)
            r.view.setPaddingRelative(dp(2), dp(2), dp(12), dp(2))
        }
        if (r.muted != muted) {
            if (r.muted != null && !me && moderating()) askMutesSoon() // someone (un)muted: whom may you unmute now?
            r.muted = muted
            r.state.text = if (muted) T.MUTED else ""
        }
        // 2.8: your own private room, the others' rows: Mute, Unmute (only whom you muted; someone who
        // muted themselves stays in control), Remove. 2.14: the same for the owner in every room. Never on
        // your own row, never on the owner account's (join.php and owner.php refuse).
        val acting = when {
            me || isOwner || !moderating() -> ""
            !muted -> "mute"
            id in modMuted -> "unmute"
            else -> "remove only"
        }
        if (r.acting != acting) {
            r.acting = acting
            r.acts.visibility = if (acting.isEmpty()) View.GONE else View.VISIBLE
            r.actMute.visibility = if (acting == "remove only") View.GONE else View.VISIBLE
            r.actMute.text = if (acting == "unmute") "Unmute" else "Mute"
        }
        r.ring.show(r.initials, muted, m)
    }

    /** 2.15, an Easter egg (the web page's birds.js): whoever whistles has little birds fly out of their
     *  ring, three when the whistle starts, then one about every seventh of a second, as a flock in two lines.
     *  Whistle.kt hears it, BirdsView.kt draws them; nothing in the app mentions it. */
    private fun flock(r: Row, m: Meter?) {
        val w = m?.whistle
        if (w == null || !w.on) {
            if (r.nextBird != 0L) DebugHooks.whistle(r.display, 0f, false)
            r.nextBird = 0L
            return
        }
        val now = SystemClock.uptimeMillis()
        if (r.nextBird == 0L) {
            DebugHooks.whistle(r.display, w.hz, true)
            r.birdDir = birds.side(r.ring)
            birds.fly(r.ring, r.identity, w.hz, r.birdDir, -1, 0) // the first three leave together
            birds.fly(r.ring, r.identity, w.hz, r.birdDir, 1, 60)
            birds.fly(r.ring, r.identity, w.hz, r.birdDir, -1, 120)
            r.birdLane = -1
            r.nextBird = now + BirdsView.GAP
        } else if (now >= r.nextBird) {
            r.birdLane = -r.birdLane
            birds.fly(r.ring, r.identity, w.hz, r.birdDir, r.birdLane, 0)
            r.nextBird = now + (BirdsView.GAP * (0.7 + 0.6 * Math.random())).toLong()
        }
    }

    private fun clearRows() {
        people.removeAllViews()
        rows.clear()
        modMuted = emptySet()
        modAsk?.cancel()
        Meters.clear()
        muteShown = null
    }

    private fun initials(s: String): String {
        val parts = s.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }
        val words = if (parts.size > 1) listOf(parts.first(), parts.last()) else listOf(parts.firstOrNull() ?: "?")
        return words.joinToString("") { w -> String(Character.toChars(w.codePointAt(0))) }.uppercase()
    }

    private fun renderMute(on: Boolean) {
        if (muteShown == on) return
        muteShown = on
        val color = getColor(if (on) R.color.ink else R.color.warn)
        muteBtn.text = if (on) T.MUTE else T.UNMUTE
        muteBtn.setCompoundDrawablesRelativeWithIntrinsicBounds(if (on) R.drawable.ic_mic else R.drawable.ic_mic_off, 0, 0, 0)
        muteBtn.compoundDrawableTintList = ColorStateList.valueOf(color)
        muteBtn.setTextColor(color)
        muteBtn.setBackgroundResource(if (on) R.drawable.pill_ghost else R.drawable.pill_warn)
    }

    /** "Your microphone" (Gianson 2026-11-11: «include a microphone selection seeable in the
     *  active voice room», then «Not readble from phone»): the device in use in full words. */
    private fun renderOutput() {
        val now = Voice.output.value
        micBtn.text = now
        micBtn.contentDescription = "Your microphone and loudspeaker: $now. Tap to choose another."
        micRow.visibility = if (now.isEmpty()) View.GONE else View.VISIBLE
    }

    /** Everything the phone offers right now, the one in use ticked. Own radio buttons, not
     *  the dialog's built-in list: that one measures a row as one line, so a name wrapping
     *  onto two lines at large text was cut off at the bottom. */
    private fun pickMic() {
        val all = Voice.outputs.value
        if (all.isEmpty()) return
        val dp = resources.displayMetrics.density
        val list = RadioGroup(this).apply { setPadding((16 * dp).toInt(), (8 * dp).toInt(), (24 * dp).toInt(), 0) }
        val dialog = MaterialAlertDialogBuilder(this)
            .setTitle("Your microphone")
            .setView(list)
            .setNegativeButton("Cancel", null)
            .create()
        for (name in all) {
            list.addView(MaterialRadioButton(this).apply {
                id = View.generateViewId()
                text = name
                textSize = 16f
                minHeight = (48 * dp).toInt()
                setPadding((12 * dp).toInt(), (8 * dp).toInt(), 0, (8 * dp).toInt())
                isChecked = name == Voice.output.value
                setOnClickListener {
                    VoiceService.pickOutput(this@MainActivity, name)
                    dialog.dismiss()
                }
            })
        }
        dialog.show()
    }

    private fun pickQuality(q: Quality) {
        if (q == prefs.quality) return
        prefs.quality = q
        renderQuality()
        if (Voice.phase.value != Voice.Phase.IDLE) VoiceService.send(this, VoiceService.ACTION_QUALITY)
    }

    private fun renderQuality() {
        val q = prefs.quality
        Quality.values().forEachIndexed { i, x ->
            val on = x == q
            seg[i].setBackgroundResource(if (on) R.drawable.pill_on else R.drawable.pill_ghost)
            seg[i].setTextColor(getColor(if (on) R.color.sealInk else R.color.ink2))
        }
        val down = Voice.phase.value != Voice.Phase.IDLE && Voice.degraded.value
        val now = if (Voice.bitrate.value > 0) Voice.bitrate.value else q.high
        qInfo.text = if (down) "${kbps(now)} for now: your connection is weak (${kbps(q.high)} when it recovers)" else kbps(now)
        qInfo.setTextColor(getColor(if (down) R.color.warn else R.color.muted))
        renderOpts()
    }

    private fun kbps(bps: Int) = "${(bps + 500) / 1000} kbit/s"

    /** Noise suppression (2.9, as on the web page): remembered, applied at once in the room (VoiceService.applyNs). */
    private fun pickNs(m: NoiseMode) {
        if (m == prefs.ns) return
        prefs.ns = m
        renderNs()
        if (Voice.phase.value != Voice.Phase.IDLE) VoiceService.send(this, VoiceService.ACTION_NS)
    }

    private fun renderNs() {
        val m = prefs.ns
        NoiseMode.values().forEachIndexed { i, x ->
            val on = x == m
            nsSeg[i].setBackgroundResource(if (on) R.drawable.pill_on else R.drawable.pill_ghost)
            nsSeg[i].setTextColor(getColor(if (on) R.color.sealInk else R.color.ink2))
        }
        nsInfo.text = m.info
        nsInfo.setTextColor(getColor(R.color.muted))
        renderOpts()
    }

    /** Volume (2.9): 0–100 % in steps of 5; 50 % = as loud as before, 100 % = twice (VoiceService.applyVolume). */
    private fun renderVolume() {
        val v = prefs.volume
        volBar.progress = v / 5
        volNum.text = "$v%"
        if (Build.VERSION.SDK_INT >= 30) volBar.stateDescription = "$v%"
        renderOpts()
    }

    /** "Options" (2.12, Gianson 2026-11-17: «same for android app», as the web page's opts.js): open or folded as
     *  last left; folded, its line shows the settings inside, e.g. "48 kbit/s · Strong · 50%". */
    private fun renderOpts() {
        val open = prefs.optsOpen
        optsBody.visibility = if (open) View.VISIBLE else View.GONE
        optsChev.rotation = if (open) 180f else 0f
        optsHead.isActivated = open // the cyan border, as the room drop-down when open
        val sum = listOf(
            qInfo.text.toString().substringBefore(" for now"), // also while the link is weak
            nsSeg[prefs.ns.ordinal].text.toString(),
            volNum.text.toString(),
        ).filter { it.isNotBlank() }.joinToString(" · ")
        if (optsSum.text.toString() != sum) optsSum.text = sum
        optsHead.contentDescription = "Options: $sum"
        if (Build.VERSION.SDK_INT >= 30) optsHead.stateDescription = if (open) "open" else "folded"
    }

    private fun say(tv: TextView, text: String?, err: Boolean = false) {
        tv.text = text.orEmpty()
        tv.visibility = if (text.isNullOrEmpty()) View.GONE else View.VISIBLE
        tv.setTextColor(getColor(if (err) R.color.warn else R.color.muted))
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()
}
