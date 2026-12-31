package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ElsewhereTest {
    private fun device(id: String, title: String?, playing: Boolean) = OtherDevice(id, id, true, title, "A", playing, true)

    @Test fun the_one_that_plays_comes_before_the_paused_one() {
        assertEquals("b", shownElsewhere(listOf(device("a", "One", false), device("b", "Two", true)), null)?.id)
    }

    @Test fun a_paused_computer_is_still_shown_unless_this_phone_is_playing_that_song() {
        assertEquals("a", shownElsewhere(listOf(device("a", "One", false)), null)?.id)
        assertEquals("a", shownElsewhere(listOf(device("a", "One", false)), "Two")?.id)
        assertNull(shownElsewhere(listOf(device("a", "One", false)), "One"))
        assertEquals("a", shownElsewhere(listOf(device("a", "One", true)), "One")?.id)
    }

    @Test fun a_device_without_a_song_is_not_shown() {
        assertNull(shownElsewhere(listOf(device("a", null, false), device("b", "", false)), null))
    }
}
