package com.entrosana.voiceroom

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * Several rooms (2.7; Gianson 2026-11-11: «can you enable different chat rooms? can you
 * enable the owner (me) to create, close and set passwords for specific rooms. every user,
 * also can have one private voice room with a own password i can not access unless i have
 * the pw»). join.php lists the rooms a caller may choose from: the main room, the owner's
 * open rooms, and private rooms (one per individual login; a guest sees one only through
 * its link, "want"). The owner opens, closes and sets passwords on the dashboard.
 * 2.8 (Gianson: «individual rooms should also be able to be without pw»): a private room may be
 * open, without a password; only a private room with one is end-to-end encrypted ("e2ee").
 */
data class RoomInfo(
    val id: String,
    val name: String,
    /** main | owner | private */
    val kind: String,
    /** This caller has to type a password for it (a locked private room: everyone, the owner too). */
    val pw: Boolean,
    /** The room has a password of its own (an owner or private room without one is open to anyone). */
    val own: Boolean,
    /** End-to-end encrypted: a private room with a password, or (2.8) an owner room made encrypted. */
    val e2ee: Boolean,
    /** The caller's own private room. */
    val mine: Boolean,
    /** How many are in it now; null when the server doesn't say (guests, others' private rooms). */
    val people: Int?,
    /** Its link to copy (2.8); null when this caller doesn't get it (someone else's private room). */
    val link: String? = null,
    /** In the room list for everyone (2.8); an unlisted room shows only to its owner and through its link. */
    val listed: Boolean = true,
) {
    val private: Boolean get() = kind == "private"

    companion object {
        const val MAIN = "main"
        private val ID = Regex("^(main|[rx][0-9a-f]{10})$")

        fun validId(id: String?) = id != null && ID.matches(id)

        /** The main room while the list is not known yet: guests type its password, logins don't. */
        fun main(guest: Boolean) = RoomInfo(MAIN, "Main room", "main", guest, true, false, false, null)

        fun of(j: JSONObject): RoomInfo? {
            val id = j.optString("id")
            if (!validId(id)) return null
            val kind = j.optString("kind").takeIf { it == "main" || it == "owner" || it == "private" } ?: return null
            if ((kind == "private") != id.startsWith("x")) return null // private rooms are the x... ids
            val pw = j.optBoolean("pw", true)
            return RoomInfo(
                id = id,
                name = j.optString("name").ifBlank { if (id == MAIN) "Main room" else "Room" },
                kind = kind,
                pw = pw,
                own = j.optBoolean("own", true),
                // join.php says it since 2.8 (private rooms with a password, owner rooms made encrypted);
                // before, every private room had a password and was encrypted
                e2ee = kind != "main" && (if (j.has("e2ee")) j.optBoolean("e2ee") else kind == "private" && pw),
                mine = j.optBoolean("mine", false),
                people = if (j.isNull("people")) null else j.optInt("people"),
                link = if (j.isNull("link")) null else j.optString("link").takeIf { it.startsWith("https://") || it.startsWith("http://") },
                listed = j.optBoolean("listed", true),
            )
        }
    }
}

/** An individual login's own private room, as join.php "private" answers; [open]: no password, not
 *  encrypted (2.8); [label]: the name its owner gave it ("" = the default "<name>'s room"). */
data class OwnRoom(
    val id: String, val name: String, val label: String, val link: String, val open: Boolean, val people: Int?,
    /** In the room list for everyone; unlisted (the default for a new one): only through its link. */
    val listed: Boolean,
) {
    companion object {
        fun of(j: JSONObject?): OwnRoom? {
            if (j == null) return null
            val id = j.optString("id")
            if (!id.startsWith("x") || !RoomInfo.validId(id)) return null
            return OwnRoom(
                id, j.optString("name"), j.optString("label"), j.optString("link"), j.optBoolean("open", false),
                if (j.isNull("people")) null else j.optInt("people"), j.optBoolean("listed", false),
            )
        }
    }
}

object Rooms {
    /** join.php "rooms" for this caller: the list, whether they may have a private room, PBKDF2 rounds
     *  for a new password, and which room the "want" asked about means (null: none, or gone). */
    class Listing(val rooms: List<RoomInfo>, val mayHavePrivate: Boolean, val iter: Int, val want: String?)

    /** A room link's #part as join.php takes it ("want"): the room's name (#games), a private room's
     *  name-id (#annas-room-x0123456789), or an id; the older #r=<id> gives the id. Null: not a room link. */
    fun linkToken(fragment: String): String? {
        Regex("(?:^|&)r=(main|[rx][0-9a-f]{10})(?:&|$)").find(fragment)?.let { return it.groupValues[1] }
        return fragment.takeIf { Regex("^[A-Za-z0-9][A-Za-z0-9-]{0,63}$").matches(it) }?.lowercase()
    }

    /** [login]: a device login, or "owner"; [want]: a room link's token or a room id, so that a guest
     *  sees a private room too and the answer says which room a link means. */
    suspend fun list(login: String?, owner: Boolean, want: String?): Listing {
        val body = JSONObject().put("rooms", true)
        when {
            owner -> body.put("owner", true)
            login != null -> body.put("login", login)
        }
        if (!want.isNullOrEmpty() && want != RoomInfo.MAIN && want.length <= 64) body.put("want", want)
        val j = Api.post(Site.JOIN, body)
        val a = j.optJSONArray("rooms")
        val rooms = (0 until (a?.length() ?: 0)).mapNotNull { i -> a?.optJSONObject(i)?.let { RoomInfo.of(it) } }
        val means = if (j.isNull("want")) null else j.optString("want").takeIf { RoomInfo.validId(it) }
        return Listing(rooms, j.optBoolean("private"), j.optInt("iter"), means)
    }

    /** A private room's password into its proof ("auth") and frame key: join.php "unlock" gives salt and
     *  rounds, then PBKDF2 runs off the main thread (about a second on a phone). */
    suspend fun unlock(id: String, password: String): PrivateKey.Keys {
        val j = Api.post(Site.JOIN, JSONObject().put("unlock", id))
        val salt = j.optString("salt")
        val iter = j.optInt("iter")
        if (!PrivateKey.acceptable(salt, iter)) throw ApiError(502, "unlock", j)
        return withContext(Dispatchers.Default) { PrivateKey.derive(password, salt, iter) }
    }

    /** Your private room, or null; and the rounds a new password gets. */
    suspend fun own(login: String): Pair<OwnRoom?, Int> {
        val j = Api.post(Site.JOIN, JSONObject().put("private", "get").put("login", login))
        return OwnRoom.of(j.optJSONObject("room")) to j.optInt("iter")
    }

    /** Creates your private room, or gives it a new password (everyone in it is disconnected then).
     *  The password stays here: a new salt, PBKDF2 on this phone, and only "auth" goes to the server.
     *  An empty password (2.8): an open room, no password, not encrypted (join.php "open": true). */
    suspend fun setOwn(login: String, password: String, iter: Int, listed: Boolean = false): OwnRoom {
        // "listed" counts only when this creates the room (join.php): in the room list for everyone, or only via its link
        if (password.isEmpty()) {
            val j = Api.post(Site.JOIN, JSONObject().put("private", "set").put("login", login).put("open", true).put("listed", listed))
            return OwnRoom.of(j.optJSONObject("room")) ?: throw ApiError(502, "room", j)
        }
        val salt = PrivateKey.newSalt()
        if (!PrivateKey.acceptable(salt, iter)) throw ApiError(502, "iter", JSONObject())
        val k = withContext(Dispatchers.Default) { PrivateKey.derive(password, salt, iter) }
        val j = Api.post(
            Site.JOIN,
            JSONObject().put("private", "set").put("login", login).put("salt", salt).put("iter", iter).put("auth", k.auth)
                .put("listed", listed),
        )
        return OwnRoom.of(j.optJSONObject("room")) ?: throw ApiError(502, "room", j)
    }

    suspend fun deleteOwn(login: String) {
        Api.post(Site.JOIN, JSONObject().put("private", "delete").put("login", login))
    }

    /** Gives your private room its own name (2.8; "" = "<your name>'s room"), shown in the room list and in
     *  its link. A taken name: ApiError 409 with join.php's "message". */
    suspend fun nameOwn(login: String, name: String): OwnRoom {
        val j = Api.post(Site.JOIN, JSONObject().put("private", "name").put("login", login).put("name", name))
        return OwnRoom.of(j.optJSONObject("room")) ?: throw ApiError(502, "room", j)
    }

    /** Your private room in the room list for everyone, or only for people with its link (2.8). */
    suspend fun listOwn(login: String, listed: Boolean): OwnRoom {
        val j = Api.post(Site.JOIN, JSONObject().put("private", "listed").put("login", login).put("listed", listed))
        return OwnRoom.of(j.optJSONObject("room")) ?: throw ApiError(502, "room", j)
    }

    /** In your own private room (2.8): whom you muted, the only ones you may unmute. */
    suspend fun mutes(login: String, room: String): Set<String> {
        val a = Api.post(Site.JOIN, JSONObject().put("mutes", room).put("login", login)).optJSONArray("muted")
        return (0 until (a?.length() ?: 0)).mapNotNull { a?.optString(it)?.takeIf { s -> s.isNotEmpty() } }.toSet()
    }

    /** Mute, unmute or remove ("kick") someone in your own private room: whether it worked, and join.php's
     *  message for the screen. A refusal (409) is an answer too; other errors throw. */
    suspend fun moderate(login: String, room: String, action: String, identity: String): Pair<Boolean, String> = try {
        val j = Api.post(
            Site.JOIN,
            JSONObject().put("moderate", action).put("login", login).put("room", room).put("identity", identity),
        )
        j.optBoolean("ok", true) to j.optString("message")
    } catch (e: ApiError) {
        if (e.status != 409) throw e
        false to e.body.optString("message")
    }

    /** As the owner (2.14): whom the owner muted, the only ones the owner may unmute, over every room the
     *  owner may act in (owner.php GET, by the owner cookie this app holds). Empty once that cookie no longer counts. */
    suspend fun ownerMutes(): Set<String> {
        val a = Api.get(Site.OWNER).optJSONArray("muted")
        return (0 until (a?.length() ?: 0)).mapNotNull { a?.optString(it)?.takeIf { s -> s.isNotEmpty() } }.toSet()
    }

    /** As the owner (2.14): mute, unmute or remove ("kick") someone in the room the owner is in, as the web
     *  page does. owner.php checks the owner cookie each time and never acts on the owner account itself.
     *  A refusal (409) is an answer too; other errors throw (403 "owner": the cookie no longer counts). */
    suspend fun ownerModerate(room: String, action: String, identity: String): Pair<Boolean, String> = try {
        val j = Api.post(Site.OWNER, JSONObject().put("action", action).put("identity", identity).put("room", room))
        j.optBoolean("ok", true) to j.optString("message")
    } catch (e: ApiError) {
        if (e.status != 409) throw e
        false to e.body.optString("message")
    }
}

/**
 * A private room's password, turned on this phone (the same way as the web page) into
 *   master = PBKDF2-HMAC-SHA256(password, "voice-room-private|" + salt, iter, 32 bytes)
 *   auth   = base64url(HMAC-SHA256(master, "auth"))   proves the password to join.php (it keeps only a hash)
 *   key    = base64url(HMAC-SHA256(master, "e2ee"))   LiveKit's shared frame key; never sent anywhere
 * all strings as UTF-8 bytes, base64url without padding. Plain JVM code, so a unit test checks it.
 */
object PrivateKey {
    class Keys(val auth: String, val key: String)

    private const val PREFIX = "voice-room-private|"
    private val SALT = Regex("^[A-Za-z0-9_-]{22}$")
    /** Rounds accepted from the server (join.php PRIVATE_ITER_MIN / _MAX): fewer would make the password cheap to guess from "auth". */
    const val ITER_MIN = 100_000
    const val ITER_MAX = 2_000_000

    fun acceptable(salt: String, iter: Int) = SALT.matches(salt) && iter in ITER_MIN..ITER_MAX

    fun derive(password: String, salt: String, iter: Int): Keys {
        val master = pbkdf2(password.toByteArray(Charsets.UTF_8), (PREFIX + salt).toByteArray(Charsets.UTF_8), iter, 32)
        try {
            return Keys(b64(hmac(master, "auth")), b64(hmac(master, "e2ee")))
        } finally {
            master.fill(0)
        }
    }

    /** 16 random bytes, base64url without padding: 22 characters. */
    fun newSalt(): String = b64(ByteArray(16).also { SecureRandom().nextBytes(it) })

    /** PBKDF2-HMAC-SHA256 over raw bytes (RFC 8018), not SecretKeyFactory, whose char[] input is not UTF-8 everywhere. */
    fun pbkdf2(password: ByteArray, salt: ByteArray, iter: Int, len: Int): ByteArray {
        require(iter >= 1 && len >= 1)
        val mac = Mac.getInstance("HmacSHA256")
        // HMAC pads its key with zeros, so one zero byte is the same key as none (SecretKeySpec refuses an empty one)
        mac.init(SecretKeySpec(if (password.isEmpty()) byteArrayOf(0) else password, "HmacSHA256"))
        val h = mac.macLength
        val out = ByteArray(len)
        val u = ByteArray(h)
        val t = ByteArray(h)
        var block = 1
        var pos = 0
        while (pos < len) {
            mac.update(salt)
            mac.update(byteArrayOf((block ushr 24).toByte(), (block ushr 16).toByte(), (block ushr 8).toByte(), block.toByte()))
            mac.doFinal(u, 0)
            u.copyInto(t)
            for (n in 1 until iter) {
                mac.update(u)
                mac.doFinal(u, 0)
                for (k in 0 until h) t[k] = (t[k].toInt() xor u[k].toInt()).toByte()
            }
            val take = minOf(h, len - pos)
            t.copyInto(out, pos, 0, take)
            pos += take
            block++
        }
        u.fill(0)
        t.fill(0)
        return out
    }

    private fun hmac(key: ByteArray, what: String): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        return mac.doFinal(what.toByteArray(Charsets.UTF_8))
    }

    private fun b64(b: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(b)
}
