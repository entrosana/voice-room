package com.entrosana.voiceroom

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.ceil

/**
 * The size the page is drawn at (FitLayout, 2.16), and what open Options do to it: nothing (owner
 * 2026-11-23: «it zoomes out when i open options. that shouldnt be. keep original view»).
 */
class FitLayoutTest {
    /** A page: [fixed] px whatever its width, and text that takes [text] px at full size and less in a
     *  wider column (drawn at size s the column is 1/s as wide, so the text is about s as tall). */
    private fun page(fixed: Int, text: Int): (Float) -> Int = { s -> fixed + ceil(text * s).toInt() }

    @Test
    fun a_page_that_fits_is_drawn_at_full_size() {
        assertEquals(1f, fitScale(800, 0.75f, page(600, 100)), 0f)
        assertEquals(1f, fitScale(800, 0.75f, page(700, 100)), 0f) // exactly as tall as the screen
    }

    @Test
    fun a_little_too_tall_is_drawn_smaller_and_fits() {
        val tall = page(700, 180) // 880 px at full size, the screen has 800
        val s = fitScale(800, 0.75f, tall)
        assertTrue("smaller, not below the floor: $s", s < 1f && s >= 0.75f)
        assertTrue("it fits: ${tall(s) * s}", tall(s) * s <= 800)
    }

    @Test
    fun a_page_of_fixed_height_gets_exactly_the_size_that_fits() {
        assertEquals(0.8f, fitScale(800, 0.75f, page(1000, 0)), 0.0001f)
    }

    @Test
    fun never_below_the_floor_and_never_without_a_known_room() {
        assertEquals(0.75f, fitScale(800, 0.75f, page(2000, 0)), 0f)
        assertEquals(1f, fitScale(0, 0.75f, page(2000, 0)), 0f)
    }

    @Test
    fun open_options_leave_the_page_as_it_is() {
        // the room page: 760 px with Options folded on a screen with 800 px of room; their body adds 330 px
        val folded = page(660, 100)
        val body = 330
        val open: (Float) -> Int = { s -> folded(s) + body }
        // FitLayout takes the open part's height off before it chooses, so both give the same size
        val whenFolded = fitScale(800, 0.75f, folded)
        val whenOpen = fitScale(800, 0.75f) { s -> open(s) - body }
        assertEquals(whenFolded, whenOpen, 0f)
        assertEquals(1f, whenOpen, 0f)
        // counted in, as until 2.17.1, the page shrank to the floor: that was the "zoom"
        assertEquals(0.75f, fitScale(800, 0.75f, open), 0f)
    }

    @Test
    fun a_page_already_drawn_smaller_keeps_that_size_with_options_open() {
        // the join page before logging in: 880 px on a screen with 800: drawn smaller; a part folding open
        // on it must not change that size either
        val folded = page(700, 180)
        val body = 200
        assertEquals(fitScale(800, 0.75f, folded), fitScale(800, 0.75f) { s -> (folded(s) + body) - body }, 0f)
    }
}
