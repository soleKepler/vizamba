package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FanTest {
    @Test fun threeCoversAreHeldLikeCardsAndTheMiddleOneIsOnTop() {
        assertEquals(listOf(-1f, 0f, 1f), Fan.seats(3))
        assertEquals(setOf(0, 1, 2), Fan.drawn(3).toSet())
        assertEquals(1, Fan.drawn(3).last())
    }

    @Test fun fewerCoversAreFannedAsTheyAreAndNoneIsNothing() {
        assertEquals(listOf(0f), Fan.seats(1))
        assertEquals(listOf(-0.5f, 0.5f), Fan.seats(2))
        assertEquals(emptyList<Float>(), Fan.seats(0))
        assertEquals(3, Fan.seats(9).size)
        assertEquals(listOf(0), Fan.drawn(1))
        // Of two, the right one is on top.
        assertEquals(listOf(0, 1), Fan.drawn(2))
        assertEquals(emptyList<Int>(), Fan.drawn(0))
    }

    @Test fun theOuterCoversSlideOutAndStraightenWhenSpread() {
        val side = Se.Size.FanLead.value
        val (rest, open) = Fan.place(side, 1f, 0f) to Fan.place(side, 1f, 1f)
        assertEquals(Se.Fan.Rest * side, rest.x, 0f)
        assertEquals(Se.Fan.Tilt, rest.tilt, 0f)
        assertEquals(Se.Fan.Spread * side, open.x, 0f)
        assertEquals(Se.Fan.TiltSpread, open.tilt, 0f)
        assertEquals(-rest.x, Fan.place(side, -1f, 0f).x, 0f)
        assertEquals(-Se.Fan.Tilt, Fan.place(side, -1f, 0f).tilt, 0f)
        // The middle cover stays where it is.
        assertEquals(Fan.place(side, 0f, 0f), Fan.place(side, 0f, 1f))
        assertTrue(open.x > rest.x)
    }

    @Test fun aSpreadFanNeverLeavesItsCard() {
        // From the narrowest pair of small cards up to a card across a wide page.
        for (card in listOf(130f, 158f, 183f, 288f, 379f, 800f)) {
            val side = Fan.sideFor(card, Se.Size.FanLead.value)
            assertTrue("$card: $side", side > 0f && side <= Se.Size.FanLead.value && side % 4f == 0f)
            assertTrue("$card", Fan.width(side) <= card)
            for (spread in listOf(0f, 0.5f, 1f)) {
                val outer = Fan.place(side, 1f, spread)
                assertTrue("$card at $spread", outer.x + Fan.tilted(side, outer.tilt) / 2f <= Fan.width(side) / 2f + 0.001f)
            }
        }
    }

    @Test fun theFootCutsTheCoversOff() {
        val side = Se.Size.FanLead.value
        val shown = Fan.shown(side)
        assertTrue(shown < side)
        // Also the lowest corner of an outer cover ends under the foot, so no cover's bottom edge shows.
        assertTrue(Fan.place(side, 1f, 0f).top + side - (Fan.tilted(side, Se.Fan.Tilt) - side) / 2f > shown)
    }
}
