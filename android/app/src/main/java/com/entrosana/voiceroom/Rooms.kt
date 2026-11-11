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
 */
data class RoomInfo(
    val id: String,
    val name: String,
    /** main | owner | private */
    val kind: String,
    /** This caller has to type a password for it (a private room: everyone, the owner too). */
    val pw: Boolean,
    /** The room has a password of its own; an owner room without one takes the main room password. */
    val own: Boolean,
    /** The caller's own private room. */
    val mine: Boolean,
    /** How many are in it now; null when the server doesn't say (guests, others' private rooms). */
    val people: Int?,
) {
    val private: Boolean get() = kind == "private"

    companion object {
        const val MAIN = "main"
        private val ID = Regex("^(main|[rx][0-9a-f]{10})$")

        fun validId(id: String?) = id != null && ID.matches(id)

        /** The main room while the list is not known yet: guests type its password, logins don't. */
        fun main(guest: Boolean) = RoomInfo(MAIN, "Main room", "main", guest, true, false, null)

        fun of(j: JSONObject): RoomInfo? {
            val id = j.optString("id")
            if (!validId(id)) return null
            val kind = j.optString("kind").takeIf { it == "main" || it == "owner" || it == "private" } ?: return null
            if ((kind == "private") != id.startsWith("x")) return null // a private room is always end-to-end encrypted
            return RoomInfo(
                id = id,
                name = j.optString("name").ifBlank { if (id == MAIN) "Main room" else "Room" },
                kind = kind,
                pw = j.optBoolean("pw", true) || kind == "private",
                own = j.optBoolean("own", true),
                mine = j.optBoolean("mine", false),
                people = if (j.isNull("people")) null else j.optInt("people"),
            )
        }
    }
}

/** An individual login's own private room, as join.php "private" answers. */
data class OwnRoom(val id: String, val name: String, val link: String, val people: Int?) {
    companion object {
        fun of(j: JSONObject?): OwnRoom? {
            if (j == null) return null
            val id = j.optString("id")
            if (!id.startsWith("x") || !RoomInfo.validId(id)) return null
            return OwnRoom(id, j.optString("name"), j.optString("link"), if (j.isNull("people")) null else j.optInt("people"))
        }
    }
}

object Rooms {
    /** join.php "rooms" for this caller: the list, whether they may have a private room, PBKDF2 rounds for a new password. */
    class Listing(val rooms: List<RoomInfo>, val mayHavePrivate: Boolean, val iter: Int)

    /** [login]: a device login, or "owner"; [want]: a room from a link, so that a guest sees a private room too. */
    suspend fun list(login: String?, owner: Boolean, want: String?): Listing {
        val body = JSONObject().put("rooms", true)
        when {
            owner -> body.put("owner", true)
            login != null -> body.put("login", login)
        }
        if (want != null && RoomInfo.validId(want) && want != RoomInfo.MAIN) body.put("want", want)
        val j = Api.post(Site.JOIN, body)
        val a = j.optJSONArray("rooms")
        val rooms = (0 until (a?.length() ?: 0)).mapNotNull { i -> a?.optJSONObject(i)?.let { RoomInfo.of(it) } }
        return Listing(rooms, j.optBoolean("private"), j.optInt("iter"))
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
     *  The password stays here: a new salt, PBKDF2 on this phone, and only "auth" goes to the server. */
    suspend fun setOwn(login: String, password: String, iter: Int): OwnRoom {
        val salt = PrivateKey.newSalt()
        if (!PrivateKey.acceptable(salt, iter)) throw ApiError(502, "iter", JSONObject())
        val k = withContext(Dispatchers.Default) { PrivateKey.derive(password, salt, iter) }
        val j = Api.post(
            Site.JOIN,
            JSONObject().put("private", "set").put("login", login).put("salt", salt).put("iter", iter).put("auth", k.auth),
        )
        return OwnRoom.of(j.optJSONObject("room")) ?: throw ApiError(502, "room", j)
    }

    suspend fun deleteOwn(login: String) {
        Api.post(Site.JOIN, JSONObject().put("private", "delete").put("login", login))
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
