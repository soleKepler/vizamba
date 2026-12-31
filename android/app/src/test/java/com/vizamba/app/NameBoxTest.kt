package com.vizamba.app

import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NameBoxTest {
    @Test
    fun wordsAreReadOnAnyColourInEveryTheme() {
        val steps = listOf(0, 40, 90, 128, 170, 215, 255)
        val grounds = BuiltInThemes.flatMap { listOf(paletteOf(it, false, builtIn(it, false)), paletteOf(it, true, builtIn(it, true))) }.map { it.base } + listOf(Color.Black, Color.White)
        for (r in steps) for (g in steps) for (b in steps) for (base in grounds) {
            val i = boxInks(base, Color(r, g, b))
            val least = minOf(contrast(i.words, i.from), contrast(i.words, i.to))
            assertTrue("$r $g $b on $base: $least", least >= 4.49f)
        }
    }

    @Test
    fun aDarkCoverGetsWhiteWordsAndABrightOneBlack() {
        assertEquals(Color.White, boxInks(Color.Black, Color(20, 40, 160)).words)
        assertEquals(Color.Black, boxInks(Color.Black, Color(250, 220, 90)).words)
    }

    @Test
    fun theCardsTopCornersFollowTheTheme() {
        assertEquals(0f, cardTopFor(0f), 0f)
        assertEquals(16f, cardTopFor(4f), 0f)
        assertEquals(24f, cardTopFor(8f), 0f)
    }

    @Test
    fun aSettledBoxHasTheCoversOwnColourWhateverTheFadeEndedOn() {
        val goal = Color(176, 82, 186)
        assertEquals(goal, settledOn(Color(175, 83, 185), goal))
        assertEquals(Color(150, 82, 186), settledOn(Color(150, 82, 186), goal))
    }
}
