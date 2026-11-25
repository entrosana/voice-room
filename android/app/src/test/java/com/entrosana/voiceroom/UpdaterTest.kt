package com.entrosana.voiceroom

import android.content.pm.PackageInstaller
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.File
import java.security.MessageDigest

/**
 * The one-tap test version's updater, the parts that need no phone: a download is kept only when it is the
 * published file (size and SHA-256 from version.json), a request is good for ten minutes, and what Android
 * refuses is told apart (Updater.refused).
 */
class UpdaterTest {
    private val bytes = ByteArray(200_000) { (it * 31 + it / 7).toByte() }

    private fun sha(b: ByteArray) = MessageDigest.getInstance("SHA-256").digest(b).joinToString("") { "%02x".format(it) }

    private fun remote(size: Long = bytes.size.toLong(), sha256: String = sha(bytes)) =
        Updater.Remote(20, "2.18-onetap", "VoiceRoom.apk", sha256, size)

    private fun tmp() = File.createTempFile("vr-update", ".apk").also { it.deleteOnExit() }

    private fun damaged(sent: ByteArray, rem: Updater.Remote, length: Long): File {
        val out = tmp()
        try {
            Updater.fetch(ByteArrayInputStream(sent), out, rem, length, {}, {})
            fail("kept a file that is not the published one")
        } catch (e: Updater.Fail) {
            assertEquals(Updater.Why.DAMAGED, e.why)
            assertTrue(e.retry)
        }
        return out
    }

    @Test
    fun thePublishedFileIsKept() {
        val out = tmp()
        val seen = ArrayList<Int>()
        Updater.fetch(ByteArrayInputStream(bytes), out, remote(), bytes.size.toLong(), {}, { seen += it })
        assertEquals(bytes.size.toLong(), out.length())
        assertEquals(sha(bytes), sha(out.readBytes()))
        assertEquals(100, seen.last())
        assertEquals(seen.sorted(), seen) // the bar only moves forward
    }

    @Test
    fun aVersionFileWithoutSizeStillChecksTheSha() {
        val out = tmp()
        Updater.fetch(ByteArrayInputStream(bytes), out, remote(size = -1), -1, {}, {})
        assertTrue(out.exists())
        assertFalse(damaged(bytes, remote(size = -1, sha256 = sha(bytes.copyOf(10))), -1).exists())
    }

    @Test
    fun aChangedFileOfTheRightSizeIsDeleted() {
        val other = bytes.copyOf().also { it[1234] = (it[1234] + 1).toByte() }
        assertFalse(damaged(other, remote(), bytes.size.toLong()).exists())
    }

    @Test
    fun aDownloadThatStopsEarlyIsDeleted() {
        assertFalse(damaged(bytes.copyOf(150_000), remote(), -1).exists())
    }

    @Test
    fun aLongerFileIsCutOffAndDeleted() {
        val longer = bytes + ByteArray(5_000_000)
        assertFalse(damaged(longer, remote(), -1).exists())
    }

    @Test
    fun anotherAnnouncedSizeIsNotEvenLoaded() {
        val out = tmp().also { it.delete() }
        var read = 0
        val inp = object : ByteArrayInputStream(bytes) {
            override fun read(b: ByteArray): Int = super.read(b).also { read++ }
        }
        try {
            Updater.fetch(inp, out, remote(), bytes.size + 1L, {}, {})
            fail("took a file of another size")
        } catch (e: Updater.Fail) {
            assertEquals(Updater.Why.DAMAGED, e.why)
        }
        assertEquals(0, read)
        assertFalse(out.exists())
    }

    @Test
    fun aCalledOffDownloadStops() {
        val out = tmp()
        var pieces = 0
        try {
            Updater.fetch(ByteArrayInputStream(bytes), out, remote(), -1, { if (++pieces > 2) throw IllegalStateException("off") }, {})
            fail("went on")
        } catch (e: IllegalStateException) {
            assertEquals("off", e.message)
        }
        assertTrue(out.length() < bytes.size)
    }

    @Test
    fun withoutANamedSizeADownloadStillEnds() {
        // version.json names no size and the server says none: the file is cut off at the most this app loads
        val out = tmp()
        try {
            Updater.fetch(ByteArrayInputStream(bytes), out, remote(size = -1), -1, {}, {}, most = 100_000)
            fail("loaded without end")
        } catch (e: Updater.Fail) {
            assertEquals(Updater.Why.DAMAGED, e.why)
        }
        assertFalse(out.exists())
        // and a server that announces more than that is not even asked for the file
        try {
            Updater.fetch(ByteArrayInputStream(bytes), tmp(), remote(size = -1), 100_001, {}, {}, most = 100_000)
            fail("took a file larger than any of ours")
        } catch (e: Updater.Fail) {
            assertEquals(Updater.Why.DAMAGED, e.why)
        }
    }

    @Test
    fun theCardShowsAVersionNotAMessage() {
        for (ok in listOf("2.18", "2.17.2", "2.17-test", "2.18-onetap1", "3")) assertTrue(ok, Updater.versionLike(ok))
        for (bad in listOf("", "2.18 is gone: get the new app at example.org", "2.18\nTap here", " 2.18", "-2", "a".repeat(33), "2.18/../x")) {
            assertFalse(bad, Updater.versionLike(bad))
        }
    }

    @Test
    fun theDownloadIsAskedForAsThePublishedAppAsksForIt() {
        // the published app's browser link: <updates folder>VoiceRoom.apk?v=<version name>, not the versionCode
        assertEquals(Updater.BASE + "VoiceRoom.apk?v=2.18-onetap", Updater.address(remote()))
        assertTrue(Updater.BASE, Updater.BASE.startsWith("http") && Updater.BASE.endsWith("/"))
    }

    @Test
    fun aRequestIsGoodForTenMinutes() {
        val a = Updater.Asked(20, "2.18-onetap", 1_000_000L, Updater.Stage.ASKED)
        assertTrue(a.fresh(1_000_000L))
        assertTrue(a.fresh(1_000_000L + 10 * 60 * 1000 - 1))
        assertFalse(a.fresh(1_000_000L + 10 * 60 * 1000))
        assertFalse(a.fresh(999_999L)) // the phone's clock was set back: not trusted
    }

    @Test
    fun whatAndroidRefusesIsToldApart() {
        fun why(status: Int, msg: String?, developer: Int = -1) = Updater.refused(status, msg, developer)

        // the three faces of STATUS_FAILURE_ABORTED
        why(PackageInstaller.STATUS_FAILURE_ABORTED, "INSTALL_FAILED_ABORTED: User rejected permissions").let {
            assertEquals(Updater.Why.CANCELLED, it.why)
            assertTrue(it.retry)
        }
        why(PackageInstaller.STATUS_FAILURE_ABORTED, "INSTALL_FAILED_VERIFICATION_FAILURE: Install not allowed").let {
            assertEquals(Updater.Why.APP_CHECK, it.why)
            assertFalse(it.retry)
        }
        why(PackageInstaller.STATUS_FAILURE_ABORTED, "whatever", developer = 2).let {
            assertEquals(Updater.Why.DEVELOPER, it.why)
            assertFalse(it.retry)
        }
        assertTrue(why(PackageInstaller.STATUS_FAILURE_ABORTED, null, developer = 1).retry) // no network: later
        assertTrue(why(PackageInstaller.STATUS_FAILURE_ABORTED, null, developer = 0).retry)

        why(PackageInstaller.STATUS_FAILURE_CONFLICT, "INSTALL_FAILED_UPDATE_INCOMPATIBLE: Existing package com.entrosana.voiceroom signatures do not match newer version; ignoring!").let {
            assertEquals(Updater.Why.OTHER_KEY, it.why)
            assertFalse(it.retry)
        }
        why(PackageInstaller.STATUS_FAILURE_INVALID, "INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 19 is older than current 20").let {
            assertEquals(Updater.Why.OLDER, it.why)
            assertFalse(it.retry)
        }
        assertEquals(Updater.Why.INVALID, why(PackageInstaller.STATUS_FAILURE_INVALID, "INSTALL_PARSE_FAILED_NOT_APK: Failed to parse").why)
        assertEquals(Updater.Why.STORAGE, why(PackageInstaller.STATUS_FAILURE_STORAGE, "INSTALL_FAILED_INSUFFICIENT_STORAGE").why)
        assertEquals(Updater.Why.UNFIT, why(PackageInstaller.STATUS_FAILURE_INCOMPATIBLE, "INSTALL_FAILED_NO_MATCHING_ABIS").why)
        assertEquals(Updater.Why.UNKNOWN, why(PackageInstaller.STATUS_FAILURE, null).why)
        // every failure says that nothing was changed
        for (st in 1..8) assertTrue(why(st, null).text.contains("The version you have stays."))
    }
}
