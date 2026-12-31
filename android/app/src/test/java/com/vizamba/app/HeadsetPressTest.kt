package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * What a Play/Pause key is. The media library hands the app presses only, never releases, so a press has to count by itself.
 */
class HeadsetPressTest {
    @Test
    fun the_notification_button_is_not_a_headset() {
        // Its key press is made up by the media library and has no time.
        assertEquals(Press.NotAHeadset, headsetPress(eventTime = 0, repeats = 0, heldMs = 0, alreadyLong = false))
    }

    @Test
    fun a_headset_press_counts_without_waiting_for_its_release() {
        assertEquals(Press.One, headsetPress(eventTime = 5_000, repeats = 0, heldMs = 0, alreadyLong = false))
    }

    @Test
    fun a_held_button_is_a_long_press_once() {
        assertEquals(Press.Wait, headsetPress(eventTime = 5_100, repeats = 1, heldMs = 100, alreadyLong = false))
        assertEquals(Press.Long, headsetPress(eventTime = 5_600, repeats = 2, heldMs = 600, alreadyLong = false))
        assertEquals(Press.Wait, headsetPress(eventTime = 5_700, repeats = 3, heldMs = 700, alreadyLong = true))
    }

    @Test
    fun aPartyListenersButtonStillPausesButDrivesNothingElse() {
        assertEquals(false, headsetRefuses(HeadsetAction.PlayPause, following = true, sharedState = true))
        assertEquals(true, headsetRefuses(HeadsetAction.PlayPause, following = true, sharedState = false))
        assertEquals(true, headsetRefuses(HeadsetAction.Next, following = true, sharedState = true))
        assertEquals(false, headsetRefuses(HeadsetAction.Favourite, following = true, sharedState = true))
        assertEquals(false, headsetRefuses(HeadsetAction.Next, following = false, sharedState = false))
    }
}
