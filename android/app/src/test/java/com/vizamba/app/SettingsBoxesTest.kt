package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class SettingsBoxesTest {
    @Test fun rowsShareABoxUntilSomethingStandsApart() {
        val r = RowPlace.Row; val w = RowPlace.Whole; val a = RowPlace.Apart; val n = RowPlace.Name
        assertEquals(listOf(0..2), boxesOf(listOf(r, w, r)))
        assertEquals(listOf(1..2, 4..4), boxesOf(listOf(n, r, w, a, w)))
        assertEquals(listOf(0..0, 2..3), boxesOf(listOf(w, n, r, r)))
        assertEquals(emptyList<IntRange>(), boxesOf(listOf(a, n)))
        assertEquals(emptyList<IntRange>(), boxesOf(emptyList()))
    }

    @Test fun theCategoriesStandInTheirGroupsInOrder() {
        val inside = Category.values().groupBy({ it.group }) { it.name }
        assertEquals(listOf(Group.Music, Group.Look, Group.App), inside.keys.toList())
        assertEquals(listOf("Playback", "Server", "MusicSources", "Offline", "Library"), inside[Group.Music])
        assertEquals(listOf("Appearance", "Screen", "Edit"), inside[Group.Look])
        assertEquals(listOf("Online", "Updates", "Advanced", "Changelog", "Support"), inside[Group.App])
        // A group is not begun twice: the list reads the same whether or not it is grouped.
        assertEquals(Category.values().map { it.name }, inside.values.flatten())
    }
}
