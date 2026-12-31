package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class NoticeTest {
    @Test
    fun theAccentPartOfTheCooldownKeepsFractionsOfAPixel() {
        val (start, width) = cooldownSpan(line = 1000f, left = 0.3333f, rtl = false)
        assertEquals(0f, start, 0.001f)
        assertEquals(333.3f, width, 0.001f)
    }

    @Test
    fun theAccentPartStartsAtTheSideTheLanguageDoes() {
        val (start, width) = cooldownSpan(line = 200f, left = 0.25f, rtl = true)
        assertEquals(150f, start, 0.001f)
        assertEquals(50f, width, 0.001f)
    }

    @Test
    fun theAccentPartNeverLeavesTheLine() {
        assertEquals(0f, cooldownSpan(200f, -0.5f, false).second, 0.001f)
        assertEquals(200f, cooldownSpan(200f, 1.5f, false).second, 0.001f)
    }
}
