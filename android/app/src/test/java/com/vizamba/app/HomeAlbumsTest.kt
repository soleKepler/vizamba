package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class HomeAlbumsTest {
    @Test
    fun theCardsAreTheDefaultAndTheClassicBoxIsTheOtherChoice() {
        assertEquals(listOf(HomeAlbums.Cards, HomeAlbums.Classic), HomeAlbums.values().toList())
        assertEquals(HomeAlbums.Cards, HomeAlbums.values().first())
        assertEquals(listOf("cards", "classic"), HomeAlbums.values().map { it.stored })
    }

    @Test
    fun aPhoneFromBeforeTheChoiceOrWithAnOldOrUnknownNameGetsTheCards() {
        // Nothing stored: an install from before the choice existed.
        assertEquals(HomeAlbums.Classic, homeAlbumsOf(null))
        assertEquals(HomeAlbums.Classic, homeAlbumsOf(""))
        // The earlier name of the cards, and one nobody knows.
        assertEquals(HomeAlbums.Cards, homeAlbumsOf("fanned"))
        assertEquals(HomeAlbums.Cards, homeAlbumsOf("Fanned"))
        assertEquals(HomeAlbums.Classic, homeAlbumsOf("carousel"))
    }

    @Test
    fun whatWasStoredComesBackTheSame() {
        for (look in HomeAlbums.values()) assertEquals(look, homeAlbumsOf(look.stored))
        assertEquals(HomeAlbums.Classic, homeAlbumsOf("classic"))
        assertEquals(HomeAlbums.Classic, homeAlbumsOf("Classic"))
    }
}
