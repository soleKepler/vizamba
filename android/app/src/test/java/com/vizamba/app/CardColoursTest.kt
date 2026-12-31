package com.vizamba.app

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The shuffle cards' colours and the gradient's limit; the desktop's `card_colours` and `flowfield.rs` ask the same. */
class CardColoursTest {
    private val purple = Color(0.6f, 0.2f, 0.8f)
    private val green = Color(0.2f, 0.8f, 0.3f)
    private val red = Color(0.9f, 0.1f, 0.1f)
    private val grey = Color(0.5f, 0.5f, 0.5f)

    private fun apart(out: List<Pair<Int, Color?>>) = out.indices.all { i -> (i + 1 until out.size).all { coloursApart(out[i].second!!, out[it].second!!) >= Se.Fan.HueNear } }

    @Test fun differentFrontsStayAndADifferentCoverComesForwardBeforeAColourIsMadeUp() {
        fun fan(c: Color) = List<Color?>(3) { c }
        assertEquals(listOf(purple, green, red), cardColours(listOf(fan(purple), fan(green), fan(red))).map { it.second })
        val front = Fan.drawn(3).last()
        val second = MutableList<Color?>(3) { purple }
        second[(front + 1) % 3] = green
        assertEquals((front + 1) % 3 to green, cardColours(listOf(fan(purple), second, fan(red)))[1])
        for (fans in listOf(listOf(fan(purple), fan(purple), fan(purple)), listOf(fan(grey), fan(grey), fan(grey)))) assertTrue(apart(cardColours(fans)))
        // No colour arrived, or no covers: no colour is made up, and such a card takes none from the others.
        assertEquals(listOf(null, null, null), cardColours(listOf(listOf<Color?>(null), listOf<Color?>(null), emptyList())).map { it.second })
        assertEquals(purple, cardColours(listOf(null, fan(purple), fan(green)))[1].second)
        assertEquals(purple, cardColours(listOf(listOf<Color?>(null), fan(purple), fan(green)))[1].second)
    }

    @Test fun theGradientNeverOutshinesWhatTheWordsOnItNeed() {
        val words = Color(0xFF8C8C8C)
        val cap = flowLimit(Color.Black, words)
        for (c in listOf(red, green, purple, Color.White)) for (stop in flowRamp(c, Color.Black, cap)) {
            assertTrue((words.luminance() + 0.05f) / (stop.luminance() + 0.05f) >= 4.4f)
        }
        val light = flowLimit(Color.White, Color(0xFF555555))
        for (stop in flowRamp(purple, Color.White, light)) assertTrue(stop.luminance() >= light - 0.01f)
    }

    @Test fun huesComeBackFromHslAsTheyWere() {
        for (c in listOf(red, green, purple, grey)) {
            val (h, s, l) = hslOf(c)
            val back = colourOfHsl(h, s, l)
            assertTrue(kotlin.math.abs(back.red - c.red) < 0.01f && kotlin.math.abs(back.green - c.green) < 0.01f && kotlin.math.abs(back.blue - c.blue) < 0.01f)
        }
    }

    @Test fun theStepsDifferInBrightnessAndTheClockTurnsBack() {
        val (_, full, low, turned, tail) = flowRamp(purple, Color.Black, flowLimit(Color.Black, Color(0xFF8C8C8C))).map { it.luminance() }
        assertTrue("$full $low $turned $tail", low < full * 0.6f && low < turned * 0.6f && tail < full * 0.4f)
        assertEquals(listOf(0f, 599f, 599f, 0f), listOf(0.0, 599.0, 601.0, 1200.0).map { flowSwing(it, 600.0) })
    }

    /** The cover a card's colour comes from is the one in front, whichever it was dealt as; the others stay. */
    @Test fun theCoverTheColourComesFromIsInFront() {
        val covers = listOf("a", "b", "c", "d")
        for (chosen in 0..2) fronted(covers, chosen).let { assertEquals(covers[chosen], it[Fan.drawn(3).last()]); assertEquals(setOf("a", "b", "c"), it.toSet()) }
        assertEquals(listOf("b", "a"), fronted(listOf("a", "b"), 0))
        assertEquals(listOf("a"), fronted(listOf("a"), 0))
        assertEquals(emptyList<String>(), fronted(emptyList<String>(), 0))
    }

    /** Orange goes with red, not with olive green; every other colour keeps the neighbour it had (the computer's test says the same). */
    @Test
    fun orangeGoesWithRedAndTheOthersKeepTheirNeighbour() {
        for (own in listOf(Color(0xFFFF7A1A), Color(0xFFB84A00))) {
            val red = hslOf(secondColour(own)).first.mod(360f)
            assertTrue("$red", red > 340f || red < 5f)
        }
        for (h in listOf(15f, 25f, 39f)) assertEquals("$h", -40f, secondTurn(h), 0f)
        for (h in listOf(0f, 9f, 45f, 60f, 120f, 210f, 285f, 350f)) assertEquals("$h", 40f, secondTurn(h), 0f)
    }

    /** While one song's colour fades into the next, the second colour never jumps. */
    @Test
    fun theSecondColourNeverJumps() {
        for (i in 0 until 3600) assertTrue("${i / 10f}", kotlin.math.abs(secondTurn(i / 10f) - secondTurn((i + 1) / 10f)) <= 2.5f)
    }
}
