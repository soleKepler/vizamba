package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SideSwipeTest {
    private fun at(dx: Float, dy: Float) = going(dx, dy, 24f, 8f)

    @Test fun `a finger that scrolls never swipes`() {
        assertEquals(Going.Elsewhere, at(3f, 9f))
        assertEquals(Going.Elsewhere, at(-7f, -40f))
        // The arc of a thumb: a little to the side first, then up.
        assertEquals(Going.Unclear, at(12f, 4f))
        assertEquals(Going.Elsewhere, at(14f, 10f))
        // Slanted: as far up as to the side.
        assertEquals(Going.Elsewhere, at(30f, 28f))
    }

    @Test fun `a swipe has to be far enough and clearly sideways`() {
        assertEquals(Going.Unclear, at(23f, 2f))
        assertEquals(Going.Sideways, at(24f, 6f))
        assertEquals(Going.Sideways, at(-60f, 20f))
    }

    @Test fun `letting go counts only past the reach and not after wandering off`() {
        assertFalse(swipeCounts(71f, 0f, 72f))
        assertTrue(swipeCounts(72f, 10f, 72f))
        assertTrue(swipeCounts(-90f, 10f, 72f))
        assertFalse(swipeCounts(80f, 200f, 72f))
    }

    @Test fun `a page swipe leads to the place beside this one and stops at the ends`() {
        val bar = listOf(BarItem.Home, BarItem.Library, BarItem.Search, BarItem.Profile)
        assertEquals(BarItem.Library, placeBeside(bar, BarItem.Home, right = false))
        assertEquals(BarItem.Profile, placeBeside(bar, BarItem.Search, right = false))
        assertEquals(BarItem.Library, placeBeside(bar, BarItem.Search, right = true))
        assertNull(placeBeside(bar, BarItem.Profile, right = false))
        assertNull(placeBeside(bar, BarItem.Home, right = true))
        assertNull(placeBeside(bar, null, right = false))
        assertNull(placeBeside(bar, BarItem.Songs, right = false))
    }
}
