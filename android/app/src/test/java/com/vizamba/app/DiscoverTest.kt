package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DiscoverTest {
    private fun song(id: String) = Song(id, "Song $id", "Artist", "Album", null, null, 180)

    @Test
    fun aRadioStartsWithItsSeedAndLeavesOutRepeatsAndFilesOfThePhone() {
        val queue = radioQueue(listOf(song("seed")), listOf(song("a"), song("seed"), song("b"), song("a"), song("local:x")))
        assertEquals(listOf("seed", "a", "b"), queue?.map { it.id })
    }

    @Test
    fun aRadioWithNothingSimilarLeftIsNullNotTheSeedAlone() {
        assertNull(radioQueue(listOf(song("seed")), emptyList()))
        assertNull(radioQueue(listOf(song("seed")), listOf(song("seed"))))
        // An album or artist radio has no seed: just the songs.
        assertEquals(1, radioQueue(emptyList(), listOf(song("a")))?.size)
    }

    @Test
    fun aRadioIsNoLongerThanTheMostItQueues() {
        val many = (0 until 200).map { song("s$it") }
        assertEquals(RADIO_SIZE, radioQueue(listOf(song("seed")), many)?.size)
    }
}
