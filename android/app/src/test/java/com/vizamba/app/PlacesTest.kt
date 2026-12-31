package com.vizamba.app

import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The widths of the places along the bottom: the current one opens to its name, the others are icons. */
class PlacesTest {
    private fun open(total: Float, named: Float, count: Int) = openWidth(total, named, count, least = 128f, target = 48f)

    @Test fun aShortNameTakesTheUsualWidthAndALongOneItsOwn() {
        assertEquals(128f, open(379f, 96f, 5)!!, 0f)
        assertEquals(150f, open(379f, 150f, 5)!!, 0f)
    }

    @Test fun theIconsNeverGoUnderAFingersWidth() {
        // 379 less four targets leaves 187 for the name.
        assertEquals(187f, open(379f, 187f, 5)!!, 0f)
        assertNull(open(379f, 188f, 5))
        assertEquals(110f, open(302f, 96f, 5)!!, 0f)
    }

    @Test fun oneOpenPlaceLeavesTheOthersAlike() {
        val w = placeWidths(379f, listOf(128f, null, null, null, null), listOf(1f, 0f, 0f, 0f, 0f))
        assertEquals(128f, w[0], 0.01f)
        for (i in 1..4) assertEquals((379f - 128f) / 4, w[i], 0.01f)
    }

    @Test fun theBarIsFullAtEveryMomentOfASlide() {
        val open = listOf(128f, 150f, 128f, 128f, 140f)
        for (t in listOf(0f, 0.2f, 0.5f, 0.9f, 1f)) {
            val w = placeWidths(379f, open, listOf(1f - t, 0f, 0f, t, 0f))
            assertEquals(379f, w.sum(), 0.01f)
            assertTrue(w.all { it > 48f })
        }
    }

    @Test fun withNoneOpenAllAreAlike() {
        placeWidths(300f, List(3) { null }, List(3) { 0f }).forEach { assertEquals(100f, it, 0.01f) }
        // The only place there is takes all of it.
        assertEquals(300f, placeWidths(300f, listOf(300f), listOf(1f))[0], 0.01f)
    }

    /** The name in the current place's box is read over all of it, in every theme and for any cover. */
    @Test fun theNameInTheBoxIsReadInEveryTheme() {
        val covers = listOf(Color(0xFF58D3C7), Color(0xFFCC57E8), Color(0xFF1428A0), Color(0xFFFADC5A), Color(0xFFD0D0D0), Color(0xFFB02020))
        for (style in ThemeStyle.entries.filter { it != ThemeStyle.Mine }) for (light in listOf(false, true)) {
            val p = paletteOf(style, light, builtIn(ThemeStyle.Vizamba, false))
            for (accent in listOf(p.accent) + covers.map { shownOn(it, p.base) }) {
                val i = placeInks(accent, p.overlay)
                for (t in listOf(0f, 0.5f, 1f)) assertTrue("$style light=$light $accent at $t", contrast(i.words, mix(i.from, i.to, t)) >= 4.5f)
            }
        }
    }
}
