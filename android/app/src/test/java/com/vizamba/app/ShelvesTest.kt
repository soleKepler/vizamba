package com.vizamba.app

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ShelvesTest {
    private val all = LibraryTabs.all.map { it.id }

    @Test fun albumsLeadAndRadioIsARowAtTheEnd() =
        assertEquals(Shelves(1, listOf(listOf(0, 2), listOf(3, 4)), listOf(RADIO)), shelves(TabOrder.parse(null, all), true))

    @Test fun whatWasHiddenBeforeStaysHiddenAndTheFirstOneLeads() {
        val order = TabOrder.parse("0,2,4", all)
        assertEquals(Shelves(0, listOf(listOf(2, 4)), emptyList()), shelves(order, true))
        assertEquals(listOf(0, 2, 4, 1, 3, 5), TabOrder.editing(order, all))
    }

    @Test fun aServerWithoutRadioHasNoRow() = assertEquals(emptyList<Int>(), shelves(all, false).rows)

    @Test fun radioNeverLeads() = assertEquals(Shelves(2, emptyList(), listOf(RADIO)), shelves(listOf(RADIO, 2), true))

    @Test fun aWidePageStandsThemThreeInARow() =
        assertEquals(listOf(listOf(0, 2), listOf(3, 4)), shelves(all, true, 3).pairs)

    @Test fun oneOfThemLeadsAloneAndAnOddOneIsAlone() {
        assertEquals(Shelves(3, emptyList(), emptyList()), shelves(listOf(3), true))
        assertEquals(listOf(listOf(0, 2), listOf(3)), shelves(listOf(1, 0, 2, 3), true).pairs)
        assertNull(shelves(listOf(RADIO), true).lead)
    }

    @Test fun aKindOpenedFromTheLastRunHasTheLibraryUnderIt() {
        assertEquals(listOf(Page.Library, Page.LibraryTab(1)), withLibrary(listOf(Page.LibraryTab(1)), emptySet()))
        // One with a place of its own in the bar stands alone, as when it is pressed there.
        assertEquals(listOf(Page.LibraryTab(1)), withLibrary(listOf(Page.LibraryTab(1)), setOf(1)))
        assertEquals(listOf(Page.Home, Page.LibraryTab(1)), withLibrary(listOf(Page.Home, Page.LibraryTab(1)), emptySet()))
        assertEquals(Page.LibraryTab(1), pageNamed("LibraryTab:1"))
        assertEquals(Page.Library, pageNamed(pageName(Page.Library)))
    }

    @Test fun theBarLightsAKindsOwnPlaceElseTheLibrary() {
        val before = BarLayout.items.toList()
        assertEquals(BarItem.Library, BarLayout.selected(Page.LibraryTab(1)))
        assertEquals(BarItem.Library, BarLayout.selected(Page.Library))
        BarLayout.items.add(BarItem.Albums)
        assertEquals(BarItem.Albums, BarLayout.selected(Page.LibraryTab(1)))
        assertEquals(BarItem.Library, BarLayout.selected(Page.LibraryTab(0)))
        BarLayout.items.clear(); BarLayout.items.addAll(before)
    }

    @Test fun aShelfIsCarriedOntoTheNearestOne() {
        val places = mapOf(1 to Rect(0f, 0f, 400f, 180f), 0 to Rect(0f, 190f, 195f, 330f), 2 to Rect(205f, 190f, 400f, 330f))
        assertEquals(1, shelfUnder(Offset(150f, 100f), places, listOf(1, 0, 2)))
        assertEquals(2, shelfUnder(Offset(290f, 240f), places, listOf(1, 0, 2)))
        // One that does not move (hidden) is no place to go.
        assertEquals(1, shelfUnder(Offset(290f, 240f), places, listOf(1)))
    }

    @Test fun noCardStandsAloneOnAWidePagesLastRow() {
        assertEquals(listOf(listOf(0, 2), listOf(3, 4)), shelves(listOf(1, 0, 2, 3, 4, 5), true, across = 3).pairs)
        assertEquals(listOf(listOf(0, 2, 3)), shelves(listOf(1, 0, 2, 3), true, across = 3).pairs)
        assertEquals(listOf(listOf(0)), shelves(listOf(1, 0), true, across = 3).pairs)
    }
}
