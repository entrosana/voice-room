package com.entrosana.voiceroom

import com.entrosana.voiceroom.MicKeys.Act
import com.entrosana.voiceroom.MicKeys.Key
import com.entrosana.voiceroom.MicKeys.Take
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The room's keys with a keyboard attached (owner 2026-11-24: «keyboard shortcuts push to talk»,
 * «Also for the android version»): whose key it is (MicKeys) and what the space bar does to the
 * microphone (MicHold), the way the web page has it (site/app.js, "keys"; bench/keysout.js there).
 */
class MicKeysTest {
    private val left = Take(null, false)

    /** A key in the room with nothing special about it: no repeat, no Ctrl, no field, no button. */
    private fun MicKeys.press(key: Key, repeat: Boolean = false, modified: Boolean = false, typing: Boolean = false, walked: Boolean = false) =
        key(key, true, repeat, modified, typing, walked)

    private fun MicKeys.release(key: Key, modified: Boolean = false, typing: Boolean = false, walked: Boolean = false) =
        key(key, false, false, modified, typing, walked)

    @Test
    fun m_mutes_and_unmutes_once_per_press() {
        val k = MicKeys()
        assertEquals(Take(Act.FLIP, true), k.press(Key.M))
        assertEquals("held down, it repeats: taken, nothing more", Take(null, true), k.press(Key.M, repeat = true))
        assertEquals(left, k.release(Key.M))
        assertEquals(Take(Act.FLIP, true), k.press(Key.M))
    }

    @Test
    fun the_space_bar_talks_from_its_press_to_its_release() {
        val k = MicKeys()
        assertEquals(Take(Act.TALK_DOWN, true), k.press(Key.SPACE))
        repeat(5) { assertEquals(Take(null, true), k.press(Key.SPACE, repeat = true)) }
        assertEquals(Take(Act.TALK_UP, true), k.release(Key.SPACE))
        assertEquals("a release without a press of ours is not ours", left, k.release(Key.SPACE))
    }

    @Test
    fun not_with_ctrl_alt_or_the_search_key_and_not_while_typing() {
        val k = MicKeys()
        for (key in Key.values()) {
            assertEquals(left, k.press(key, modified = true))
            assertEquals(left, k.press(key, typing = true))
        }
        assertNull("nothing was held", k.lost())
    }

    @Test
    fun a_button_the_keyboard_was_walked_to_keeps_the_space_bar_but_not_m() {
        val k = MicKeys()
        assertEquals("the space bar presses that button", left, k.press(Key.SPACE, walked = true))
        assertEquals(left, k.release(Key.SPACE, walked = true))
        assertEquals("M was never a button's key", Take(Act.FLIP, true), k.press(Key.M, walked = true))
    }

    @Test
    fun a_release_ends_the_hold_wherever_the_keyboard_is_by_then() {
        // held to talk, then Tab pressed, a field tapped, or Ctrl added: the release still mutes
        for ((modified, typing, walked) in listOf(Triple(true, false, false), Triple(false, true, false), Triple(false, false, true))) {
            val k = MicKeys()
            assertEquals(Take(Act.TALK_DOWN, true), k.press(Key.SPACE))
            assertEquals(Take(Act.TALK_UP, true), k.release(Key.SPACE, modified, typing, walked))
        }
    }

    @Test
    fun the_window_losing_the_keyboard_ends_the_hold_once() {
        val k = MicKeys()
        assertEquals(Take(Act.TALK_DOWN, true), k.press(Key.SPACE))
        assertEquals(Act.TALK_UP, k.lost())
        assertNull(k.lost())
        assertEquals("the late release changes nothing", left, k.release(Key.SPACE))
    }

    @Test
    fun a_space_bar_that_was_down_before_does_not_begin_a_hold_in_the_middle() {
        val k = MicKeys()
        assertEquals(Take(null, true), k.press(Key.SPACE, repeat = true))
        assertEquals(left, k.release(Key.SPACE))
        assertEquals(Take(Act.TALK_DOWN, true), k.press(Key.SPACE))
    }

    // ---- what the service does with it

    /** The service's side, as VoiceService.toggleMute and talk have it: the microphone, and who holds it. */
    private class Mic(var open: Boolean) {
        val hold = MicHold()
        fun flip() { hold.clear(); open = !open }
        fun down() { if (hold.down(open)) open = true }
        fun up() { if (hold.up() && open) open = false }
    }

    @Test
    fun muted_the_space_bar_opens_the_microphone_only_while_it_is_down() {
        val mic = Mic(open = false)
        mic.down(); assertTrue(mic.open)
        mic.up(); assertFalse(mic.open)
        mic.down(); mic.up() // a short tap, one after the other
        assertFalse("a short tap ends muted", mic.open)
    }

    @Test
    fun not_muted_the_space_bar_changes_nothing() {
        val mic = Mic(open = true)
        mic.down(); assertTrue(mic.open)
        mic.up(); assertTrue("its release must not mute what the button opened", mic.open)
    }

    @Test
    fun m_while_the_space_bar_is_held_mutes_and_the_release_then_changes_nothing() {
        val mic = Mic(open = false)
        mic.down(); assertTrue(mic.open)
        mic.flip(); assertFalse(mic.open)
        mic.up(); assertFalse(mic.open)
        mic.flip(); assertTrue("M again: open, and it stays open", mic.open)
        mic.up(); assertTrue(mic.open)
    }

    @Test
    fun a_microphone_that_would_not_open_is_not_muted_twice() {
        // the press was let through (it was muted), but the microphone did not come on (no permission, busy):
        // the release finds it closed and leaves it
        val hold = MicHold()
        assertTrue(hold.down(open = false))
        assertTrue("the hold ends", hold.up())
        assertFalse("and only once", hold.up())
    }
}
