package com.vizamba.app

import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PhoneNavTest {
    private val all = listOf(0, 1, 2, 3, 4)

    @Test
    fun savedTabsAreReadBackSafely() {
        assertEquals(listOf(2, 0, 4), TabOrder.parse("2,0,4", all))
        assertEquals(all, TabOrder.parse(null, all))
        assertEquals(all, TabOrder.parse("", all))
        assertEquals(all, TabOrder.parse("9,x", all))
        assertEquals(listOf(1, 3), TabOrder.parse("1,1,7,3", all))
        assertEquals("2,0", TabOrder.write(listOf(2, 0)))
    }

    @Test
    fun theLastTabCannotBeHidden() {
        assertEquals(listOf(0, 2), TabOrder.hide(listOf(0, 1, 2), 1))
        assertEquals(listOf(3), TabOrder.hide(listOf(3), 3))
        assertEquals(listOf(0, 1), TabOrder.hide(listOf(0, 1), 4))
    }

    @Test
    fun aHiddenTabComesBackAtItsOwnPlace() {
        assertEquals(listOf(0, 1, 2, 3), TabOrder.show(listOf(0, 2, 3), 1, all))
        // Before the first shown tab that comes after it by default (4 and 3 are shown, in that order: 2 goes before 4).
        assertEquals(listOf(2, 4, 3), TabOrder.show(listOf(4, 3), 2, all))
        assertEquals(listOf(1, 2, 0, 4), TabOrder.show(listOf(2, 0, 4), 1, all))
        // At the end when none comes after it.
        assertEquals(listOf(1, 0, 4), TabOrder.show(listOf(1, 0), 4, all))
        assertEquals(listOf(1, 0), TabOrder.show(listOf(1, 0), 1, all))
    }

    @Test
    fun tabsMoveOnePlaceAndStopAtTheEnds() {
        assertEquals(listOf(1, 0, 2), TabOrder.move(listOf(0, 1, 2), 1, -1))
        assertEquals(listOf(0, 2, 1), TabOrder.move(listOf(0, 1, 2), 1, 1))
        assertEquals(listOf(0, 1, 2), TabOrder.move(listOf(0, 1, 2), 0, -1))
        assertEquals(listOf(0, 1, 2), TabOrder.move(listOf(0, 1, 2), 2, 1))
        assertEquals(listOf(0, 1, 2), TabOrder.move(listOf(0, 1, 2), 4, 1))
    }

    @Test
    fun editModeListsShownTabsThenHiddenOnes() {
        assertEquals(listOf(3, 1, 0, 2, 4), TabOrder.editing(listOf(3, 1), all))
    }

    @Test
    fun aCornerNeedsItsWholeRadiusAtTheEdgeAndNothingOnceTheThingIsHighEnough() {
        assertEquals(48f, cornerInset(48f, 0f), 0.001f)
        assertEquals(0f, cornerInset(48f, 48f), 0.001f)
        assertEquals(0f, cornerInset(48f, 100f), 0.001f)
        assertEquals(0f, cornerInset(0f, 0f), 0.001f)
        // 24 up a 48 radius: 48 - sqrt(48² - 24²) = 6.43.
        assertEquals(6.43f, cornerInset(48f, 24f), 0.01f)
        // The higher, the less.
        assertTrue(cornerInset(48f, 10f) > cornerInset(48f, 30f))
        // Below the edge counts as the edge.
        assertEquals(48f, cornerInset(48f, -5f), 0.001f)
    }

    @Test
    fun aPlaceLandsWhereItIsDragged() {
        assertEquals(2, dropIndex(0, 220f, 100f, 5))
        assertEquals(0, dropIndex(1, -80f, 100f, 5))
        assertEquals(4, dropIndex(3, 900f, 100f, 5))
        assertEquals(1, dropIndex(1, 40f, 100f, 5))
        assertEquals(2, dropIndex(2, 500f, 0f, 5))
        assertEquals(0, dropIndex(0, 50f, 100f, 0))
    }

    @Test
    fun thePlacesItPassesCloseTheGap() {
        // Dragging place 1 to 3: places 2 and 3 move toward the start.
        assertEquals(listOf(0, 0, -1, -1, 0), List(5) { slideAside(it, 1, 3) })
        // Dragging place 3 to 1: places 1 and 2 move toward the end.
        assertEquals(listOf(0, 1, 1, 0, 0), List(5) { slideAside(it, 3, 1) })
        assertEquals(listOf(0, 0, 0), List(3) { slideAside(it, 1, 1) })
    }

    @Test
    fun reorderingKeepsTheOthersInOrder() {
        assertEquals(listOf("b", "c", "a", "d"), reorder(listOf("a", "b", "c", "d"), 0, 2))
        assertEquals(listOf("c", "a", "b", "d"), reorder(listOf("a", "b", "c", "d"), 2, 0))
        assertEquals(listOf("a", "b"), reorder(listOf("a", "b"), 0, 5))
    }

    @Test
    fun aDragOverShownPlacesMovesTheRightPlaceOfTheBar() {
        val items = listOf(BarItem.Home, BarItem.Library, BarItem.Search, BarItem.Party, BarItem.Profile)
        // The Party is not shown (the shortcut stands for it): moving Profile (shown 3) to Library (shown 1).
        val shown = items - BarItem.Party
        assertEquals(listOf(BarItem.Home, BarItem.Profile, BarItem.Library, BarItem.Search, BarItem.Party), reorderShown(items, shown, 3, 1))
        assertEquals(items, reorderShown(items, shown, 9, 1))
    }

    @Test
    fun theDockStandsClearOfTheEdgeAndOfTheSystemsBar() {
        // No system bar: 16 from the screen's edge. A gesture or a button bar: 8 above it.
        assertEquals(16f, dockLift(0.dp).value, 0f)
        assertEquals(12f, dockLift(4.dp).value, 0f)
        assertEquals(8f, dockLift(24.dp).value, 0f)
        assertEquals(8f, dockLift(48.dp).value, 0f)
    }

    @Test
    fun longNumbersAreReadInGroups() {
        assertEquals("999", grouped(999, "en"))
        assertEquals("120,000", grouped(120_000, "en"))
        assertEquals("120.000", grouped(120_000, "tr"))
        assertEquals("120.000", grouped(120_000, "es"))
    }

    @Test
    fun theWayBackToTheTopIsShort() {
        // Near the top it glides from where it is; far down it jumps close first.
        assertEquals(3, glideFrom(3, true))
        assertEquals(8, glideFrom(400, true))
        // With animations off it is put at the top at once.
        assertEquals(0, glideFrom(400, false))
    }

    @Test
    fun draggingATabReordersTheShownOnes() {
        assertEquals(listOf(1, 2, 0, 3), TabOrder.drag(listOf(0, 1, 2, 3), 0, 2))
        assertEquals(listOf(3, 0, 1, 2), TabOrder.drag(listOf(0, 1, 2, 3), 3, 0))
        assertEquals(listOf(0, 1), TabOrder.drag(listOf(0, 1), 4, 0))
    }
}
