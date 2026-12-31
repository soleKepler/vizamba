package com.vizamba.app

import androidx.compose.ui.input.key.Key
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TvTest {
    @Test fun a_television_is_told_by_its_ui_mode_or_by_the_leanback_feature() {
        assertTrue(isTelevision(uiModeType = 4, hasLeanback = false))
        assertTrue(isTelevision(uiModeType = 1, hasLeanback = true))
        assertFalse("a phone", isTelevision(uiModeType = 1, hasLeanback = false))
        assertFalse("a car's screen", isTelevision(uiModeType = 3, hasLeanback = false))
    }

    private fun places(w: Float, h: Float, tv: Boolean) = placesFor(w, h, lowBelow = 480f, railFrom = 600f, panelFrom = 840f, wideFrom = 720f, tv = tv)

    @Test fun a_phone_keeps_its_layouts() {
        assertEquals(Places(rail = false, wide = false), places(400f, 800f, tv = false))
        assertEquals(Places(rail = true, wide = false), places(700f, 900f, tv = false))
        assertEquals(Places(rail = true, wide = true), places(900f, 900f, tv = false))
        assertEquals("a phone on its side", Places(rail = true, wide = true), places(760f, 400f, tv = false))
    }

    @Test fun a_television_has_the_rail_and_the_player_beside_the_page_at_every_width() {
        for (w in listOf(480f, 640f, 768f, 960f, 1440f, 1920f)) assertEquals("width $w", Places(rail = true, wide = true), places(w, 540f, tv = true))
    }

    @Test fun the_player_beside_the_page_leaves_the_page_room_at_960_dp_and_is_large_at_1920() {
        val least = 320f
        val most = 480f
        // A 960 x 540 dp window (a 1080p television at 320 dpi), less the safe area of 48 dp at each side and the rail of 88.
        val window = 960f - 2 * 48f
        val panel = tvPanelWidthDp(window, least, most)
        assertEquals(least, panel, 0f)
        assertTrue("the page is at least regular (440) wide", window - 88f - panel >= 440f)
        assertEquals(480f, tvPanelWidthDp(1920f - 96f, least, most), 0f)
        assertEquals(1000f * Se.TvPanelShare, tvPanelWidthDp(1000f, least, most), 0.01f)
        assertEquals(480f, tvPanelWidthDp(1440f, least, most), 0f)
    }

    @Test fun left_and_right_seek_by_a_tenth_of_the_song_within_ten_seconds_and_a_minute() {
        assertEquals(10_000L, tvSeekStepMs(30_000))
        assertEquals(24_000L, tvSeekStepMs(240_000))
        assertEquals(60_000L, tvSeekStepMs(3_600_000))
        assertEquals(124_000L, tvSeekTarget(Key.DirectionRight, 100_000, 240_000))
        assertEquals(76_000L, tvSeekTarget(Key.DirectionLeft, 100_000, 240_000))
    }

    @Test fun a_seek_stays_inside_the_song_and_other_keys_are_left_alone() {
        assertEquals(240_000L, tvSeekTarget(Key.DirectionRight, 235_000, 240_000))
        assertEquals(0L, tvSeekTarget(Key.DirectionLeft, 5_000, 240_000))
        assertNull(tvSeekTarget(Key.DirectionUp, 5_000, 240_000))
        assertNull(tvSeekTarget(Key.DirectionCenter, 5_000, 240_000))
        assertNull("no length, nothing to seek", tvSeekTarget(Key.DirectionRight, 0, 0))
    }
}
