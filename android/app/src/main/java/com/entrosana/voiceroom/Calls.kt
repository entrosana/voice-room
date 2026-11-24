package com.entrosana.voiceroom

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/**
 * Contacts and calls (2.18; the contract with the server is CALLS.md in the repository). Owner 2026-11-24:
 * «Should be cost free. Should be adressable to individual users, adding a contactbook Feature with contacts
 * who connected their Accounts. Then when i am in a room i can open adress book and select connected contacts
 * to call into the room», for who sees whom «Both accept», then «Owner sees all also».
 *
 * Accounts only (an individual login or the owner). A ring arrives as a data-only FCM message (notify.php
 * subscribe with caps ["call"], Notify.sync): this app draws it as an incoming call (CallStyle) that opens
 * the ring screen (RingActivity) over the lock screen, its sound (sounds/ring.wav) looping (FLAG_INSISTENT)
 * until it is answered, declined or over, 30 s at most. In a room the note is silent and the room service
 * sounds the ring once every 7 s with the microphone sending silence meanwhile (VoiceService.ringChime), so
 * the others never hear it. "call_end" stops it; missed or hung up, it becomes "Missed call from <name>".
 */
object Calls {
    private const val TAG = "VoiceRoomCalls"
    const val CH_RING = "calls"
    const val CH_RING_QUIET = "calls_in_room"
    const val CH_MISSED = "calls_missed"
    private const val NOTE = 21 // with the tag voice-room-call-<id>: the ring, then its missed note, per call
    const val DECLINE = "com.entrosana.voiceroom.DECLINE_CALL"
    private val ID = Regex("^[A-Za-z0-9_-]{8,40}$")
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    // ------------------------------------------------------------ the account
    fun account() = Login.token != null

    /** join.php's body as the account logged in here: {"login": …}, or {"owner": true} (the owner's cookie). */
    fun acct(b: JSONObject): JSONObject = when (val t = Login.token) {
        null -> throw ApiError(401, "login", JSONObject())
        "owner" -> b.put("owner", true)
        else -> b.put("login", t)
    }

    private suspend fun post(b: JSONObject) = Api.post(Site.JOIN, acct(b))

    private fun JSONArray?.objs(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

    private fun JSONObject.str(k: String): String? = if (isNull(k)) null else optString(k).takeIf { it.isNotEmpty() }

    // ------------------------------------------------------------ contacts
    /** [pair]: both accepted. The owner's list holds every account, pair false where they have not (2026-11-24,
     *  «Owner sees all also»); there is nothing to remove then. */
    data class Contact(val id: String, val name: String, val pair: Boolean)
    data class Request(val id: String, val name: String)
    data class Waiting(val rid: String, val name: String)
    data class Book(val contacts: List<Contact>, val incoming: List<Request>, val outgoing: List<Waiting>) {
        companion object {
            val EMPTY = Book(emptyList(), emptyList(), emptyList())
        }
    }

    /** The address book as last listed (the account menu's count and the call picker read it). */
    val book = MutableStateFlow(Book.EMPTY)

    /** A contact request arrived (FCM "contact"): the screen lists the address book again. */
    val bookStale = MutableStateFlow(false)

    suspend fun loadBook(): Book {
        val j = post(JSONObject().put("contacts", "list"))
        val b = Book(
            j.optJSONArray("contacts").objs().map { Contact(it.optString("id"), it.optString("name"), it.optBoolean("pair", true)) },
            j.optJSONArray("incoming").objs().map { Request(it.optString("id"), it.optString("name")) },
            j.optJSONArray("outgoing").objs().map { Waiting(it.optString("rid"), it.optString("name")) },
        )
        book.value = b
        return b
    }

    /** "sent" (also for a name no account has: names can't be probed) or "connected" (they had asked you).
     *  ApiError: 400 name, 409 self / already / full, 429. */
    suspend fun add(name: String): String = post(JSONObject().put("contacts", "add").put("name", name)).optString("state", "sent")

    /** accept, decline, remove (an account's id), or cancel (your own request's rid). */
    suspend fun act(op: String, id: String) {
        post(JSONObject().put("contacts", op).put(if (op == "cancel") "rid" else "id", id))
    }

    // ------------------------------------------------------------ calling out, from the room you are in
    class Out(val id: String?, val to: String, val name: String, var state: String, var end: Long = 0) {
        val live get() = state == "ringing" || state == "answering"
    }

    suspend fun ring(room: String, to: List<String>): List<Out> {
        val j = post(JSONObject().put("call", "ring").put("room", room).put("to", JSONArray(to)))
        val now = SystemClock.elapsedRealtime()
        return j.optJSONArray("calls").objs().map {
            val st = it.optString("state")
            Out(it.str("id"), it.optString("to"), it.optString("name"), st, if (st == "ringing") 0 else now)
        }
    }

    suspend fun states(ids: List<String>): Map<String, String> =
        post(JSONObject().put("call", "state").put("ids", JSONArray(ids))).optJSONArray("calls").objs()
            .associate { it.optString("id") to it.optString("state") }

    suspend fun cancel(id: String): String = post(JSONObject().put("call", "cancel").put("id", id)).optString("state", "cancelled")

    // ------------------------------------------------------------ calls to you
    class Ring(val id: String, val name: String, val room: String, val roomId: String, val e2ee: Boolean, val until: Long) {
        val who get() = name.ifEmpty { "Someone" }
        val where get() = room + if (e2ee) " · encrypted" else ""
    }

    /** The rings up now, by call id (the ring screen and the room service read it). */
    val rings = MutableStateFlow<Map<String, Ring>>(emptyMap())

    /** A ring that ended here or elsewhere (answered, declined, missed, hung up): the ring screen closes. */
    val ended = MutableSharedFlow<String>(extraBufferCapacity = 16)

    /** The answer the ring screen got, for MainActivity to enter that room with (in memory: the key never
     *  goes into an Intent). */
    class Answered(val reply: JSONObject, val key: String?)

    @Volatile
    var answered: Answered? = null

    private val done = HashMap<String, Long>() // call id -> when it ended here: a late or repeated ring stays away

    @Synchronized
    private fun markDone(id: String) {
        val now = SystemClock.elapsedRealtime()
        done.entries.removeAll { now - it.value > 180_000 }
        done[id] = now
    }

    @Synchronized
    private fun isDone(id: String) = done.containsKey(id)

    suspend fun incoming(): List<Ring> = post(JSONObject().put("call", "incoming")).optJSONArray("calls").objs()
        .filter { it.optString("state", "ringing") == "ringing" }
        .map { Ring(it.optString("id"), it.optString("name"), it.optString("room"), it.optString("room_id"), it.optBoolean("e2ee"), it.optLong("until")) }

    suspend fun answer(id: String, device: String, auth: String?): JSONObject {
        val b = JSONObject().put("call", "answer").put("id", id).put("device", device)
        if (auth != null) b.put("auth", auth)
        return post(b)
    }

    suspend fun decline(id: String) {
        post(JSONObject().put("call", "decline").put("id", id))
    }

    /** FCM "call", data only: {call, caller (the caller's name), room, room_id, e2ee "1"|"", until, title, body, tag}.
     *  2.18.2: the name is "caller". Until then the server sent it as "from", a key FCM refuses (400 "Invalid data
     *  payload key: from"), so no ring reached a phone; the server sends "caller" since 2026-11-24 21:39. */
    fun onRing(ctx: Context, d: Map<String, String>) {
        val id = d["call"].orEmpty()
        if (!ID.matches(id) || !account() || !Notify.callsOn(ctx)) return
        val name = d["caller"] ?: d["from"]
        show(ctx, Ring(id, name.orEmpty(), d["room"].orEmpty(), d["room_id"].orEmpty(), d["e2ee"] == "1", d["until"]?.toLongOrNull() ?: 0))
    }

    /** FCM "call_end", data only: {call, why: answered|declined|missed|cancelled, title, body}. */
    fun onRingEnd(ctx: Context, d: Map<String, String>) {
        gone(ctx, d["call"].orEmpty(), d["why"].orEmpty(), d["title"], d["body"])
    }

    fun show(ctx: Context, r: Ring) {
        val app = ctx.applicationContext
        if (!ID.matches(r.id) || isDone(r.id)) return
        val left = r.until * 1000 - System.currentTimeMillis()
        if (left < -2000) return // over by its own clock
        // FCM's thread and the screen's check can bring the same ring at once: it is added (and shown) once
        var added = false
        rings.update { m -> added = !m.containsKey(r.id); if (added) m + (r.id to r) else m }
        if (!added) return
        val inRoom = Voice.phase.value != Voice.Phase.IDLE
        notify(app, r.id, ringNote(app, r, inRoom))
        if (inRoom) VoiceService.send(app, VoiceService.ACTION_RING)
        Log.i(TAG, "ring ${r.id.take(8)}" + if (inRoom) " (in a room: quiet, chimes)" else "")
        scope.launch { // no word from the server by its end: it goes by itself (the note times out as well)
            delay(left.coerceAtLeast(0) + 4000)
            if (rings.value.containsKey(r.id)) gone(app, r.id, "")
        }
    }

    /** A ring is over. Missed or hung up by the caller: "Missed call from <name>" in its place. */
    fun gone(ctx: Context, id: String, why: String, title: String? = null, body: String? = null) {
        if (id.isEmpty()) return
        val app = ctx.applicationContext
        markDone(id)
        var r: Ring? = null
        rings.update { m -> r = m[id]; m - id }
        val nm = NotificationManagerCompat.from(app)
        nm.cancel("voice-room-call-$id", NOTE)
        if (why == "missed" || why == "cancelled") {
            val t = title?.takeIf { it.isNotEmpty() } ?: "Missed call from ${r?.who ?: "someone"}"
            notify(app, id, missedNote(app, t, body?.takeIf { it.isNotEmpty() } ?: r?.room.orEmpty()))
        }
        if (Voice.phase.value != Voice.Phase.IDLE) VoiceService.send(app, VoiceService.ACTION_RING) // stops the chime when none is left
        ended.tryEmit(id)
        if (r != null) Log.i(TAG, "ring ${id.take(8)} over: ${why.ifEmpty { "gone" }}")
    }

    /** Logged out, or another account: its rings go here. */
    fun clear(ctx: Context) {
        for (id in rings.value.keys.toList()) gone(ctx, id, "")
        book.value = Book.EMPTY
    }

    /** Decline from the ring's note or screen: the ring stops at once, join.php is told on the way. */
    fun declineNow(ctx: Context, id: String, finished: () -> Unit = {}) {
        val app = ctx.applicationContext
        gone(app, id, "declined")
        scope.launch {
            runCatching { decline(id) }.onFailure { Log.w(TAG, "decline", it) }
            finished()
        }
    }

    /** What rings for this account now, from join.php (the app opened, a ring missed by FCM): shown; and the
     *  rings it no longer lists (answered or declined elsewhere) go. */
    fun check(ctx: Context) {
        if (!account() || !Notify.callsOn(ctx)) return
        val app = ctx.applicationContext
        scope.launch {
            val list = runCatching { incoming() }.getOrNull() ?: return@launch
            val ids = list.map { it.id }.toSet()
            for (id in rings.value.keys.toList()) if (id !in ids) gone(app, id, "")
            for (r in list) show(app, r)
        }
    }

    // ------------------------------------------------------------ notes
    fun channels(ctx: Context) {
        val nm = ctx.getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CH_RING) == null) {
            nm.createNotificationChannel(
                NotificationChannel(CH_RING, "Calls", NotificationManager.IMPORTANCE_HIGH).apply {
                    description = "A contact calls you into a room: it rings until you answer or decline, 30 seconds at most."
                    setSound(
                        Uri.parse("android.resource://${ctx.packageName}/raw/ring"),
                        AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                            .build(),
                    )
                    enableVibration(true)
                    vibrationPattern = longArrayOf(0, 700, 500, 700, 500, 700)
                    lockscreenVisibility = Notification.VISIBILITY_PUBLIC
                },
            )
        }
        if (nm.getNotificationChannel(CH_RING_QUIET) == null) {
            nm.createNotificationChannel(
                NotificationChannel(CH_RING_QUIET, "Calls while you are in a room", NotificationManager.IMPORTANCE_HIGH).apply {
                    description = "No ringtone: the room sounds the ring itself, with your microphone sending silence meanwhile."
                    setSound(null, null)
                    enableVibration(false)
                    lockscreenVisibility = Notification.VISIBILITY_PUBLIC
                },
            )
        }
        if (nm.getNotificationChannel(CH_MISSED) == null) {
            nm.createNotificationChannel(
                NotificationChannel(CH_MISSED, "Missed calls", NotificationManager.IMPORTANCE_DEFAULT).apply {
                    description = "A call to you that rang without an answer, or that the caller hung up."
                    setSound(null, null)
                    enableVibration(false)
                },
            )
        }
    }

    private fun code(id: String, what: Int) = (id.hashCode() and 0x0fffffff) * 4 + what

    private fun ringScreen(ctx: Context, id: String, action: String, what: Int): PendingIntent = PendingIntent.getActivity(
        ctx, code(id, what),
        Intent(ctx, RingActivity::class.java).setAction(action).putExtra("call", id)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_USER_ACTION),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    private fun ringNote(ctx: Context, r: Ring, quiet: Boolean): Notification {
        channels(ctx)
        val caller = Person.Builder().setName(r.who).setImportant(true).build()
        val screen = ringScreen(ctx, r.id, RingActivity.SHOW, 0)
        val answer = ringScreen(ctx, r.id, RingActivity.ANSWER, 1)
        val decline = PendingIntent.getBroadcast(
            ctx, code(r.id, 2),
            Intent(ctx, CallActionReceiver::class.java).setAction(DECLINE).putExtra("call", r.id),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val ms = (r.until * 1000 - System.currentTimeMillis() + 2000).coerceAtLeast(2000)
        val n = NotificationCompat.Builder(ctx, if (quiet) CH_RING_QUIET else CH_RING)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(ctx.getColor(R.color.seal))
            .setContentTitle("${r.who} is calling you")
            .setContentText(r.where)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setOngoing(true)
            .setAutoCancel(false)
            .setSilent(quiet)
            .setContentIntent(screen)
            .setFullScreenIntent(screen, true)
            .setTimeoutAfter(ms)
            .setStyle(NotificationCompat.CallStyle.forIncomingCall(caller, decline, answer))
            .build()
        if (!quiet) n.flags = n.flags or Notification.FLAG_INSISTENT // the ring repeats until it is answered or over
        return n
    }

    private fun missedNote(ctx: Context, title: String, body: String): Notification {
        channels(ctx)
        val open = PendingIntent.getActivity(
            ctx, 13, Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(ctx, CH_MISSED)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(ctx.getColor(R.color.seal))
            .setContentTitle(title)
            .setContentText(body)
            .setCategory(NotificationCompat.CATEGORY_MISSED_CALL)
            .setContentIntent(open)
            .setAutoCancel(true)
            .setSilent(true)
            .build()
    }

    private fun notify(ctx: Context, id: String, n: Notification) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            Log.w(TAG, "no notification permission: the call can't ring here")
            return
        }
        try {
            NotificationManagerCompat.from(ctx).notify("voice-room-call-$id", NOTE, n)
        } catch (e: SecurityException) {
            Log.w(TAG, "notification refused", e)
        }
    }

    /** What "Calls ring here" says on this phone and the fix it offers (null: none). The same line under "Name and
     *  password" (an individual login) and in the owner dashboard (the owner, 2.18.1: «I said the switch should be
     *  only on the page where account is modified»). */
    /** Every choice about receiving calls is here, in the account's settings and nowhere else (owner 2026-11-24:
     *  «All the receive calls choice into account settings, also for indi accounts! Not visible eslwhere than account
     *  settings»): since 2.18.1 also Android's battery and the makers' Autostart, which until then the join-notes card
     *  offered for calls too. */
    enum class Fix { NOTIFY, FULL_SCREEN, BACKGROUND, AUTOSTART }

    class SwitchState(val on: Boolean, val text: String, val fix: String?, val kind: Fix?)

    fun switchState(ctx: Context): SwitchState {
        val on = Notify.callsOn(ctx)
        var kind: Fix? = null
        val text = when {
            !on -> "Off for this phone. Switch it on to let calls to you ring here, also when the app is closed."
            !Notify.allowed(ctx) -> { kind = Fix.NOTIFY; "Notifications are off for Voice Room, so calls can't ring here." }
            !fullScreenOk(ctx) -> { kind = Fix.FULL_SCREEN; "Calls ring as a notification. To ring over the lock screen too, allow Voice Room's full-screen notifications." }
            !Notify.callsRegistered(ctx) -> Notify.lastFail?.let { "Calls can't reach this phone: $it" } ?: "Calls ring here once this phone is registered."
            !Notify.background(ctx) -> { kind = Fix.BACKGROUND; "On, but Android may hold calls back while the app is closed." }
            Notify.hasAutostart() -> { kind = Fix.AUTOSTART; "On. On this brand, also switch on Autostart for Voice Room in its app settings, or calls only ring while the app is open." }
            else -> "Calls to you ring on this phone, also when the app is closed."
        }
        val fix = when (kind) {
            Fix.NOTIFY -> "Allow notifications"
            Fix.FULL_SCREEN -> "Allow the call screen"
            Fix.BACKGROUND -> "Allow in the background"
            Fix.AUTOSTART -> "Open app settings"
            null -> null
        }
        return SwitchState(on, text, fix, kind)
    }

    /** Android 14 lets an app show its ring screen over the lock screen only while "full-screen notifications"
     *  are allowed for it. For this app, installed from the site, Android 14 has it off at first (pp34, 2026-11-24:
     *  app-op USE_FULL_SCREEN_INTENT deny); the calls row offers the setting. Without it a ring is a heads-up note. */
    fun fullScreenOk(ctx: Context): Boolean =
        Build.VERSION.SDK_INT < 34 || ctx.getSystemService(NotificationManager::class.java).canUseFullScreenIntent()
}

/** Decline in a ring's note: no screen to open, join.php is told in the background. */
class CallActionReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, i: Intent) {
        if (i.action != Calls.DECLINE) return
        val id = i.getStringExtra("call") ?: return
        val pending = goAsync()
        Calls.declineNow(ctx, id) { pending.finish() }
    }
}
