package com.vizamba.app

import androidx.media3.common.Player
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WatchControlsTest {
    @Test fun the_transport_a_watch_draws_is_offered() {
        for (c in listOf(Player.COMMAND_PLAY_PAUSE, Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM, Player.COMMAND_SET_REPEAT_MODE, Player.COMMAND_SET_SHUFFLE_MODE, Player.COMMAND_GET_METADATA)) {
            assertTrue("command $c", c in TRANSPORT_COMMANDS)
        }
        assertEquals("none twice", TRANSPORT_COMMANDS.size, TRANSPORT_COMMANDS.toSet().size)
    }

    @Test fun the_favourite_star_is_offered_only_while_a_song_of_the_library_plays_and_repeat_always() {
        assertEquals(listOf(ExtraAction.Favourite(false), ExtraAction.Repeat(Player.REPEAT_MODE_OFF)), extraActions("s1", false, Player.REPEAT_MODE_OFF))
        assertEquals(listOf(ExtraAction.Favourite(true), ExtraAction.Repeat(Player.REPEAT_MODE_ALL)), extraActions("s1", true, Player.REPEAT_MODE_ALL))
        assertEquals("nothing playing, a radio station: no star", listOf(ExtraAction.Repeat(Player.REPEAT_MODE_ONE)), extraActions(null, false, Player.REPEAT_MODE_ONE))
    }
}
