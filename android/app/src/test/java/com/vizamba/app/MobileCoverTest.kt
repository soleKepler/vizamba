package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class MobileCoverTest {
    @Test
    fun aListCoverIsAskedForAsUsualUnderTheUsualName() {
        assertEquals(256 to "cover:al-1:256", mobileCover("al-1", 256))
    }

    @Test
    fun aLargeCoverComesInMediumSizeUnderANameOfItsOwn() {
        assertEquals(384 to "cover:al-1:384:m", mobileCover("al-1", 512))
    }

    /** The original is asked for as size 0, which must not be taken for the smallest one. */
    @Test
    fun theOriginalComesInMediumSizeToo() {
        assertEquals(384 to "cover:al-1:384:m", mobileCover("al-1", ORIGINAL_PX))
    }

    @Test
    fun thePlayerAsksForTheOriginalUnlessItIsSwitchedOff() {
        assertEquals(ORIGINAL_PX, playerCoverPx(original = true))
        assertEquals(SHARP_PX, playerCoverPx(original = false))
    }

    @Test
    fun aCoverInTheMemoryIsDrawnAtOnceOnlyWhereItIsSharpEnough() {
        assertEquals(true, coverSharp(128, sampled = true, need = 126))
        assertEquals(false, coverSharp(128, sampled = true, need = 300))
        assertEquals(true, coverSharp(256, sampled = false, need = 300))
        assertEquals(false, coverSharp(256, sampled = true, need = null))
    }

    @Test fun `a picture fills its place and is cut evenly, never stretched`() {
        org.junit.Assert.assertEquals(Triple(0.5f, 0f, 0f), cropOf(256, 256, 128f, 128f))
        // A wide one loses its sides, a tall one its top and foot.
        org.junit.Assert.assertEquals(Triple(1f, -50f, 0f), cropOf(200, 100, 100f, 100f))
        org.junit.Assert.assertEquals(Triple(1f, 0f, -50f), cropOf(100, 200, 100f, 100f))
    }
}
