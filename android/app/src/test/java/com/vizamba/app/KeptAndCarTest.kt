package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeptAndCarTest {
    @Test fun undoKnowsWhatWasKept() {
        assertEquals("album" to "a1", keptParts("album:a1"))
        assertEquals("song" to "content://x:y", keptParts("song:content://x:y"))
        // A rule's own list is made again by the rules.
        assertNull(keptParts("auto:favourites"))
        assertNull(keptParts("auto:playlist:p1"))
    }

    @Test fun theLastSectionStaysInTheCar() {
        val one = listOf(CarSection.Albums)
        assertEquals(one, switchSection(one, CarSection.Albums, false))
        assertEquals(listOf(CarSection.Albums, CarSection.Artists), switchSection(one, CarSection.Artists, true))
        assertEquals(one, switchSection(listOf(CarSection.Albums, CarSection.Artists), CarSection.Artists, false))
    }
}
