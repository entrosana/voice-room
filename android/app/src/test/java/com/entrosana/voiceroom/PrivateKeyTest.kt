package com.entrosana.voiceroom

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The private-room derivation must match the web page and join.php exactly (vectors from the server side). */
class PrivateKeyTest {
    @Test
    fun vectorsFromTheServerSide() {
        val a = PrivateKey.derive("Anna secret ü 🔒", "AAAAAAAAAAAAAAAAAAAAAA", 310000)
        assertEquals("LJWqhTl1mExJbpczg9kH2-dw5TWISOppa9PpMCIqX4c", a.auth)
        assertEquals("zYy6Aa_Ko926VwCVg4CYfSWzQjF9cfHSZAuNHisljic", a.key)
        val b = PrivateKey.derive("x", "abcdefghijklmnopqrstuv", 100000)
        assertEquals("njyx_CZ0K59N7EjjxMZTPJef4be20JuU5uDmI5BmoHs", b.auth)
        assertEquals("_eJbr5OdSH-oJcvmQsXZTq3rKP9Ek5mBJePzPUJlV5E", b.key)
    }

    /** PBKDF2-HMAC-SHA256 itself, against the published test vectors (RFC 7914 section 11 and the usual SHA-256 set). */
    @Test
    fun pbkdf2KnownAnswers() {
        fun hex(b: ByteArray) = b.joinToString("") { "%02x".format(it) }
        assertEquals(
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b",
            hex(PrivateKey.pbkdf2("password".toByteArray(), "salt".toByteArray(), 1, 32)),
        )
        assertEquals(
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a",
            hex(PrivateKey.pbkdf2("password".toByteArray(), "salt".toByteArray(), 4096, 32)),
        )
        // longer than one block (two SHA-256 blocks)
        assertEquals(
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783",
            hex(PrivateKey.pbkdf2("passwd".toByteArray(), "salt".toByteArray(), 1, 64)),
        )
    }

    @Test
    fun saltsAndRounds() {
        repeat(20) { assertTrue(PrivateKey.acceptable(PrivateKey.newSalt(), 310000)) }
        assertFalse(PrivateKey.acceptable("AAAAAAAAAAAAAAAAAAAAAA", 1000)) // too few rounds: refused, whatever the server says
        assertFalse(PrivateKey.acceptable("AAAAAAAAAAAAAAAAAAAAAA", 3_000_000))
        assertFalse(PrivateKey.acceptable("short", 310000))
    }
}
